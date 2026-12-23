//! OG DSL ⇄ IR (SPEC §4.1, §4.3).
//!
//! Transcribed (D-9) from OG `src/main/frontend/db/query_dsl.cljs` at the
//! read-only checkout of upstream Logseq commit `6e7afa8eb`
//! (`git describe`: `1.0.0-12-g6e7afa8eb`): `pre-transform` (`:452-472`),
//! `simplify-query` (`:505-516`), `build-query` (`:377-445`) and its
//! `build-*` helpers, `parse-property-value` (`:242-252`),
//! `build-all-page-tags` (`:322-325`), and the `blocks?` anchor rule
//! (`:388-393`). The serializer lives in [`super::print`]; its escaping and
//! single-child `and` simplification were transcribed from `toDsl` in
//! `src/query/queryBuilder.ts` (up to `52cb16fe`). String operands use the
//! shared EDN decoder, as OG's `parse` uses `reader/read-string` (L7s1-03).
//!
//! **The unknown head no longer truncates.** OG's `build-query` returns `nil`
//! for an unrecognised head and the old Tine parser propagated that as "the
//! whole parse failed from here", silently dropping the rest of the query
//! (`(and (task TODO) (frobnicate x))` ran as `(task TODO)`). An unknown head
//! is now a [`Filter::Raw`] leaf plus an `UnknownHead` diagnostic, which makes
//! the query invalid and returns zero results — the rest of the tree is still
//! parsed and shown.

use crate::ir::{
    Anchor, Attr, CmpOp, Diagnostic, DiagnosticKind, Field, Filter, Leaf, Quant, Query, Rel,
    SortDir, Source, Span, Value, ViewSettings,
};
use tine_base::edn::{self, Edn, Kind};
use tine_base::property_key::fold_property_key;
use tine_config::date::{JournalDate, JournalFormat};

use super::QUERY_NESTING_MAX;
use std::cell::Cell;
use std::ops::Range;

pub const DATE_WINDOW_REFUSAL: &str = "Logseq ignores scheduled/deadline date windows in this query form, so this query cannot run here as written. Convert it to a Tine query to keep its date-window meaning.";

// ---------------------------------------------------------------------------
// pre-transform (OG query_dsl.cljs:452-472), transcribed
// ---------------------------------------------------------------------------
//
// **This block is the ORACLE, not the pipeline.** OG rewrites the query text
// before reading it; Tine's tokenizer implements the same net effect directly
// so that `Raw` spans stay exact offsets into the text the author wrote. The
// transcription is kept verbatim beside the tokenizer and the two are pinned
// against each other by `pre_transform_equivalent_shapes` — so it is compiled
// under `cfg(test)`, where a reader can see it is evidence rather than a second
// code path (I-11).

#[cfg(test)]
const TAG_PLACEHOLDER: &str = "~~~tag-placeholder~~~";

/// OG `gp-util/wrapped-by-quotes?` (`graph_parser/util.cljs:78`).
#[cfg(test)]
fn wrapped_by_quotes(v: &str) -> bool {
    v.len() >= 2 && v.starts_with('"') && v.ends_with('"')
}

/// OG `page-ref/get-page-name` (`util/page_ref.cljs:47`): the inner text of a
/// whole-string `[[…]]`, else `None`.
fn get_page_name(s: &str) -> Option<&str> {
    s.strip_prefix("[[")?.strip_suffix("]]")
}

/// OG `page-ref/get-page-name!`: the inner text, falling back to the argument.
fn get_page_name_bang(s: &str) -> &str {
    get_page_name(s).unwrap_or(s)
}

/// Replace every non-greedy `[[(.*?)]]` match, OG `page-ref/page-ref-re`.
#[cfg(test)]
fn replace_page_refs(s: &str, mut replace: impl FnMut(&str) -> String) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index..].starts_with(b"[[") {
            if let Some(offset) = s[index + 2..].find("]]") {
                let inner = &s[index + 2..index + 2 + offset];
                out.push_str(&replace(inner));
                index += 2 + offset + 2;
                continue;
            }
        }
        let ch = s[index..].chars().next().expect("char boundary");
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

/// OG's `text-util/between-re` = `#"\(between ([^\)]+)\)"`: rewrite each
/// `(between …)` argument list, keywordizing signed or unit-suffixed tokens.
#[cfg(test)]
fn replace_between(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find("(between ") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "(between ".len()..];
        let Some(close) = after.find(')') else {
            out.push_str(rest);
            return out;
        };
        let inner = &after[..close];
        let shaped = inner
            .split(' ')
            .filter(|token| !token.trim().is_empty())
            .map(|token| {
                // In ClojureScript `(first "…")` is a one-character STRING, so
                // OG's `(contains? #{"+" "-"} (first x))` really does fire.
                let first = token.chars().next().unwrap_or(' ');
                let signed = first == '+' || first == '-';
                let unit_suffixed = first.is_ascii_digit()
                    && ["y", "m", "d", "h", "min"]
                        .iter()
                        .any(|unit| token.ends_with(unit));
                if signed || unit_suffixed {
                    format!(":{token}")
                } else {
                    token.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        out.push_str(&format!("(between {shaped})"));
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Replace `#` with the placeholder inside every `"[^"]+"` run, OG's fourth step.
#[cfg(test)]
fn protect_hashes_in_strings(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('"') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('"') {
            // `[^"]+` requires at least one character between the quotes.
            Some(close) if close > 0 => {
                out.push('"');
                out.push_str(&after[..close].replace('#', TAG_PLACEHOLDER));
                out.push('"');
                rest = &after[close + 1..];
            }
            _ => {
                out.push_str(&rest[open..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

/// OG `pre-transform` (`query_dsl.cljs:452-472`), transcribed verbatim in order.
///
/// Its net effect on the token stream — `[[x]]` and `#x` both become page refs,
/// `#` inside a string stays literal — is what [`tokenize`] implements directly,
/// which is why the parser runs on the ORIGINAL text (spans stay exact) while
/// `pre_transform_equivalent_shapes` pins the two against each other.
#[cfg(test)]
fn pre_transform(s: &str) -> String {
    if wrapped_by_quotes(s) {
        return s.to_string();
    }
    let quoted = replace_page_refs(s, |inner| {
        format!("\"[[{}]]\"", inner.replace('#', TAG_PLACEHOLDER))
    });
    let betweened = replace_between(&quoted);
    let protected = protect_hashes_in_strings(&betweened);
    let tagged = protected.replace(" #", " #tag ");
    let tagged = match tagged.strip_prefix('#') {
        Some(rest) => format!("#tag {rest}"),
        None => tagged,
    };
    tagged.replace(TAG_PLACEHOLDER, "#")
}

// ---------------------------------------------------------------------------
// Tokenizer (spans are byte offsets into the ORIGINAL form text)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    LParen,
    RParen,
    /// `[[name]]`, `"[[name]]"` (what `pre-transform` produces) or `#name` /
    /// `#tag name` — all four are OG page refs (Q2).
    PageRef(String),
    Word(String),
    Str(String),
    InvalidString,
}

#[derive(Debug, Clone)]
struct Spanned {
    pub(crate) tok: Tok,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// Tokenize an OG DSL form. Recognises exactly the token classes OG's reader
/// sees after `pre-transform`: bare and quoted `[[x]]`, `#x`, `#tag x`, quoted
/// strings with EDN escapes, parentheses, and bare words.
fn tokenize(src: &str) -> Vec<Spanned> {
    let bytes = src.as_bytes();
    let mut out: Vec<Spanned> = Vec::new();
    let mut i = 0usize;
    let push = |out: &mut Vec<Spanned>, tok, start, end| out.push(Spanned { tok, start, end });
    while i < bytes.len() {
        let ch = src[i..].chars().next().expect("char boundary");
        if ch.is_whitespace() {
            i += ch.len_utf8();
        } else if ch == '(' {
            push(&mut out, Tok::LParen, i, i + 1);
            i += 1;
        } else if ch == ')' {
            push(&mut out, Tok::RParen, i, i + 1);
            i += 1;
        } else if src[i..].starts_with("[[") {
            let (name, end) = read_page_ref(src, i);
            push(&mut out, Tok::PageRef(name), i, end);
            i = end;
        } else if ch == '#' {
            let start = i;
            if src[i..].starts_with("#[[") {
                let (name, end) = read_page_ref(src, i + 1);
                push(&mut out, Tok::PageRef(name), start, end);
                i = end;
            } else {
                let mut j = i + 1;
                while j < bytes.len() {
                    let c = src[j..].chars().next().expect("char boundary");
                    if c.is_alphanumeric() || matches!(c, '-' | '_' | '/' | '.') {
                        j += c.len_utf8();
                    } else {
                        break;
                    }
                }
                let name = src[i + 1..j].to_string();
                i = j;
                // `#tag foo` is OG's own reader macro (`custom-readers`,
                // `query_dsl.cljs:519`): pre-transform emits it for every ` #x`,
                // so accept the spelled-out form as the same page ref.
                if name == "tag" {
                    let after = skip_ws(src, j);
                    if let Some((inner, end)) = read_bare_name(src, after) {
                        push(&mut out, Tok::PageRef(inner), start, end);
                        i = end;
                        continue;
                    }
                }
                push(&mut out, Tok::PageRef(name), start, i);
            }
        } else if ch == '"' {
            let (text, end) = read_string(src, i);
            // OG's `page-ref?` in `build-query` treats a STRING that is a page
            // ref as a page ref — this is exactly how pre-transform's quoting
            // survives the reader.
            match text {
                Some(text) => match get_page_name(&text) {
                    Some(name) => push(&mut out, Tok::PageRef(name.to_string()), i, end),
                    None => push(&mut out, Tok::Str(text), i, end),
                },
                None => push(&mut out, Tok::InvalidString, i, end),
            }
            i = end;
        } else {
            let mut j = i;
            while j < bytes.len() {
                let c = src[j..].chars().next().expect("char boundary");
                if c.is_whitespace() || matches!(c, '(' | ')') {
                    break;
                }
                j += c.len_utf8();
            }
            push(&mut out, Tok::Word(src[i..j].to_string()), i, j);
            i = j;
        }
    }
    out
}

fn skip_ws(src: &str, mut at: usize) -> usize {
    while at < src.len() {
        let c = src[at..].chars().next().expect("char boundary");
        if c.is_whitespace() {
            at += c.len_utf8();
        } else {
            break;
        }
    }
    at
}

/// A bare word after `#tag`, stopping at whitespace or a paren.
fn read_bare_name(src: &str, at: usize) -> Option<(String, usize)> {
    let mut j = at;
    while j < src.len() {
        let c = src[j..].chars().next().expect("char boundary");
        if c.is_whitespace() || matches!(c, '(' | ')') {
            break;
        }
        j += c.len_utf8();
    }
    (j > at).then(|| (src[at..j].to_string(), j))
}

/// Read `[[…]]` starting at `at`, returning the inner name and the end offset.
fn read_page_ref(src: &str, at: usize) -> (String, usize) {
    let inner_start = at + 2;
    match src[inner_start..].find("]]") {
        Some(offset) => (
            src[inner_start..inner_start + offset].to_string(),
            inner_start + offset + 2,
        ),
        None => (src[inner_start..].to_string(), src.len()),
    }
}

/// Keep authored extents while decoding values as OG's EDN reader does.
fn read_string(src: &str, at: usize) -> (Option<String>, usize) {
    match edn::macro_form_at(src, at) {
        Ok(form) => (
            form.leaf.as_ref().and_then(Edn::text).map(str::to_owned),
            form.span.end,
        ),
        Err(_) => (None, edn::string_end(src, at).unwrap_or(src.len())),
    }
}

/// OG's `name` of one member of a collection argument, read by the shared EDN
/// reader as `read-string` reads it after `pre-transform` (`#tag` and `[[page]]`
/// are page refs there); `None` for a nested collection, which has no name.
pub(crate) fn collection_name(src: &str, form: &edn::Form) -> Option<(String, Range<usize>)> {
    let name = match (form.kind, form.leaf.as_ref()?) {
        (Kind::String, Edn::Str(text)) => text.clone(),
        (Kind::Atom, Edn::Keyword(name)) => name.clone(),
        (Kind::Atom, Edn::Symbol(raw)) => {
            get_page_name_bang(raw.strip_prefix('#').unwrap_or(raw)).to_string()
        }
        (_, _) => src[form.span.clone()].to_owned(),
    };
    Some((name, form.span.clone()))
}

// ---------------------------------------------------------------------------
// parse-property-value (OG query_dsl.cljs:242-252), transcribed
// ---------------------------------------------------------------------------

/// OG `parse-property-value`: a `#tag` loses its `#`, a `[[page]]` loses its
/// brackets, everything else is the trimmed text.
///
/// OG additionally *types* `"true"`/`"false"`/`^\d+$` here
/// (`text/parse-non-string-property-value`, `text.cljs:87-96`). Tine keeps the
/// text form in the IR because a property atom is typed by the registry's
/// **effective type** (§6.3) at evaluation, not by the query's spelling: the
/// same `(property size 5)` compares as a number under a number key and as
/// text under a text key.
fn parse_property_value(value: &str) -> String {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix('#') {
        return rest.trim().to_string();
    }
    get_page_name_bang(value).trim().to_string()
}

/// A property KEY as OG's query DSL normalizes it: drop a leading `:`,
/// lowercase, map spaces/underscores to dashes.
pub(crate) fn normalize_prop_key(key: &str) -> String {
    fold_property_key(key.trim_start_matches(':'))
}

// ---------------------------------------------------------------------------
// build-query (OG query_dsl.cljs:377-445), transcribed onto the IR
// ---------------------------------------------------------------------------

struct OgParse<'a> {
    toks: Vec<Spanned>,
    pos: usize,
    src: &'a str,
    format: &'a JournalFormat,
    view: ViewSettings,
    diagnostics: Vec<Diagnostic>,
    /// OG's `blocks?` atom (`build-query:388-393`): the anchor rule.
    blocks: bool,
    /// Every argument the parse read as a page name, as (authored byte range
    /// of its token, name): a `[[x]]`/`#x` page ref anywhere, the name of
    /// `(page x)`, `(page-ref x)`, `(tag x)`, `(namespace x)` and each name of
    /// `(page-tags …)`, and a page-ref property value. A rename rewrites
    /// exactly these (D-20261031-CMQ); a bare search string is none of them.
    page_names: Vec<(Range<usize>, String)>,
    /// Where the last span ended ([`Span::counted_from`]).
    spanned: Cell<(usize, u32)>,
}

/// Wrap a page-row filter so it reads through a block's owning page. At the
/// `@page` anchor these wrappers are unwrapped again by [`rebase_to_page`],
/// which is how one parse serves both anchors without a second traversal.
fn through_page(filter: Filter) -> Filter {
    Filter::rel(Rel::Page, Quant::Any, filter)
}

/// `@page` anchor: the page row IS the current row, so every `page` hop the
/// parser inserted collapses away. OG's DSL has no `children`/`blocks`
/// relation, so this only ever meets boolean nodes and page hops. The TQL
/// printer applies the same collapse to a block filter shown under `@page`.
pub(crate) fn rebase_to_page(filter: Filter) -> Filter {
    match filter {
        Filter::Leaf {
            leaf:
                Leaf::Rel {
                    rel: Rel::Page,
                    quant: Quant::Any,
                    pred,
                },
        } => *pred,
        Filter::And { items } => Filter::and(items.into_iter().map(rebase_to_page).collect()),
        Filter::Or { items } => Filter::or(items.into_iter().map(rebase_to_page).collect()),
        Filter::Not { inner } => Filter::not(rebase_to_page(*inner)),
        Filter::Off { inner } => Filter::off(rebase_to_page(*inner)),
        other => other,
    }
}

impl<'a> OgParse<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos).map(|t| &t.tok)
    }

    fn span_at(&self, index: usize) -> Option<Span> {
        self.toks
            .get(index)
            .map(|t| Span::counted_from(self.src, &self.spanned, t.start..t.end))
    }

    fn diagnose(&mut self, kind: DiagnosticKind, message: impl Into<String>, span: Option<Span>) {
        self.diagnostics
            .push(Diagnostic::new(kind, message).with_span(span));
    }

    /// A bare name token: word, string, or page ref (OG's `get-page-name!`).
    fn name(&mut self) -> Option<String> {
        let value = match self.peek()? {
            Tok::Word(w) => w.clone(),
            Tok::Str(s) => s.clone(),
            Tok::PageRef(p) => p.clone(),
            _ => return None,
        };
        self.pos += 1;
        Some(value)
    }

    /// [`Self::name`], recorded as a page-name argument.
    fn page_name(&mut self) -> Option<String> {
        let token = self.toks.get(self.pos).map(|t| t.start..t.end)?;
        let name = self.name()?;
        self.page_names.push((token, name.clone()));
        Some(name)
    }

    fn opt_word_or_string(&mut self) -> Option<String> {
        match self.peek() {
            Some(Tok::Word(_)) | Some(Tok::Str(_)) => self.name(),
            _ => None,
        }
    }

    /// Every remaining name token before the closing paren.
    fn names(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        while matches!(
            self.peek(),
            Some(Tok::Word(_)) | Some(Tok::Str(_)) | Some(Tok::PageRef(_))
        ) {
            if let Some(name) = self.name() {
                out.push(name);
            }
        }
        out
    }

    /// OG `build-task` / `build-priority` / `build-page-tags`
    /// (`query_dsl.cljs:279-320`): `(if (coll? (first (rest e))) (first (rest e))
    /// (rest e))`. The FIRST argument, when it is any Clojure collection the
    /// reader accepts (vector `[A B]`, set `#{A B}`, list `(A B)`), supplies the
    /// whole list and everything after it is ignored; otherwise the names are
    /// variadic. Elements go through `name`, so a keyword loses its `:`
    /// (`(task :todo)`), while a quoted string keeps it. Commas are whitespace
    /// to Clojure's reader.
    /// `pages` records each name as a page-name argument. `None`, with a
    /// diagnostic, for a collection Logseq's reader refuses: its names are unknown.
    fn vector_or_names(&mut self, pages: bool) -> Option<Vec<String>> {
        let opens = self.toks.get(self.pos).is_some_and(|t| {
            let rest = &self.src[t.start..];
            t.tok == Tok::LParen
                || rest.starts_with("#{")
                || (rest.starts_with('[') && !rest.starts_with("[["))
        });
        if !opens {
            return Some(self.variadic_names(pages));
        }
        // OG's reader takes the collection whole (a duplicate set member, an
        // unreadable token or a missing close refuses it).
        let at = self.toks[self.pos].start;
        let read = edn::macro_form_at(self.src, at)
            .map_err(|stop| match stop == self.src.len() {
                true => ("this collection is never closed", stop),
                false => ("Logseq's reader refuses this collection", stop),
            })
            .and_then(|form| {
                let names: Vec<_> = form
                    .children
                    .iter()
                    .map_while(|f| collection_name(self.src, f))
                    .collect();
                match form.children.get(names.len()) {
                    None => Ok((names, form.span.end)),
                    Some(nested) => Err((
                        "a nested collection is not a name, so Logseq cannot run this query",
                        nested.span.start + 1,
                    )),
                }
            });
        let (names, end) = match read {
            Ok(read) => read,
            Err((message, end)) => {
                let span = Some(Span::counted_from(self.src, &self.spanned, at..end));
                self.diagnose(DiagnosticKind::Syntax, message, span);
                return None;
            }
        };
        // The collection was read from the source text, so the tokens the
        // tokenizer cut out of it (it knows nothing of brackets) are dropped and
        // the rest of the form is tokenized afresh from where the collection
        // ended; spans stay offsets into the original text.
        self.toks.truncate(self.pos);
        self.toks
            .extend(tokenize(&self.src[end..]).into_iter().map(|t| Spanned {
                tok: t.tok,
                start: t.start + end,
                end: t.end + end,
            }));
        // Whatever follows the collection is ignored by OG; consume it so the
        // form still closes cleanly (an ignored argument may itself be a list).
        self.skip_args();
        if pages {
            self.page_names.extend(
                names
                    .iter()
                    .map(|(name, range)| (range.clone(), name.clone())),
            );
        }
        Some(names.into_iter().map(|(name, _)| name).collect())
    }

    /// Skip every argument up to, not including, the `)` that closes the form
    /// being read, stepping over nested lists whole.
    fn skip_args(&mut self) {
        let mut depth = 0usize;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::LParen => depth += 1,
                Tok::RParen if depth == 0 => return,
                Tok::RParen => depth -= 1,
                _ => {}
            }
            self.pos += 1;
        }
    }

    /// The variadic spelling: every remaining name token. A bare keyword
    /// (`:todo`) is a Clojure keyword, whose `name` has no colon; a quoted
    /// string is a string and is taken as written.
    fn variadic_names(&mut self, pages: bool) -> Vec<String> {
        let mut out = Vec::new();
        loop {
            let keyword = matches!(self.peek(), Some(Tok::Word(w)) if w.starts_with(':'));
            let name = if pages { self.page_name() } else { self.name() };
            match name {
                Some(name) if keyword => out.push(name.trim_start_matches(':').to_string()),
                Some(name) => out.push(name),
                None => break,
            }
        }
        out
    }

    /// The token or form at `at`, which the parse cannot read, kept as its exact
    /// source text: the one answer to an unreadable part, so an edit of another
    /// part writes it back. The diagnostics since `told` name the reason.
    fn unread(&mut self, at: usize, told: usize, depth: usize) -> Filter {
        self.pos = at + 1;
        if self.toks[at].tok == Tok::LParen {
            self.skip_to_close();
        }
        let (start, end) = (self.toks[at].start, self.toks[self.pos - 1].end);
        let span = Some(Span::counted_from(self.src, &self.spanned, start..end));
        let mut kind = DiagnosticKind::Syntax;
        // Inside a group a bare head (`(property)`) adds no condition: OG builds nothing
        // for it ([`Filter::is_dropped_clause`]), so it is no error. A `(sample x)` whose
        // one argument is no count limits nothing anywhere.
        let form: Vec<_> = self.toks[at..self.pos].iter().map(|t| &t.tok).collect();
        let bare = match form[..] {
            [Tok::LParen, _, Tok::RParen] if depth > 0 => true,
            [Tok::LParen, Tok::Word(head), ref args @ ..] => {
                let args = args.strip_suffix(&[&Tok::RParen]).unwrap_or(args);
                head.eq_ignore_ascii_case("sample") && args.len() < 2 && args != [&Tok::LParen]
            }
            _ => false,
        };
        if self.diagnostics.len() == told && bare {
            kind = DiagnosticKind::NotApplicable;
        // An invalid string was reported when the text was tokenized.
        } else if self.diagnostics.len() == told && self.toks[at].tok != Tok::InvalidString {
            self.diagnose(DiagnosticKind::Syntax, "the query does not parse", span);
        }
        for told in &mut self.diagnostics[told..] {
            kind = told.kind;
            told.span = told.span.or(span);
        }
        Filter::Raw {
            text: self.src[start..end].to_string(),
            kind,
            span,
        }
    }

    /// Skip to just past the `)` closing the form that opened at depth 0 here.
    fn skip_to_close(&mut self) {
        let mut depth = 1usize;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::LParen => depth += 1,
                Tok::RParen => {
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        return;
                    }
                    continue;
                }
                _ => {}
            }
            self.pos += 1;
        }
    }

    fn list(&mut self, depth: usize) -> Vec<Filter> {
        let mut out = Vec::new();
        while let Some(tok) = self.peek() {
            if *tok == Tok::RParen {
                break;
            }
            out.push(self.expr(depth));
        }
        out
    }

    /// The condition at the current token: read whole, or [`Self::unread`].
    fn expr(&mut self, depth: usize) -> Filter {
        let (at, told) = (self.pos, self.diagnostics.len());
        if depth > QUERY_NESTING_MAX {
            let span = self.span_at(at);
            self.diagnose(DiagnosticKind::Depth, "the query nests too deeply", span);
            return self.unread(at, told, depth);
        }
        (self.form(depth)).unwrap_or_else(|| self.unread(at, told, depth))
    }

    /// Nothing is left of the form being read. A directive asks before it sets
    /// the view, so a refused one leaves the view as it was.
    fn ends(&self) -> Option<()> {
        matches!(self.peek(), None | Some(Tok::RParen)).then_some(())
    }

    fn form(&mut self, depth: usize) -> Option<Filter> {
        match self.toks[self.pos].tok.clone() {
            Tok::PageRef(_) => {
                let name = self.page_name()?;
                self.blocks = true;
                Some(Filter::page_ref(name))
            }
            // A bare string (or a macro-decoded bare word) is OG's block-content
            // full-text search. Fold ONCE here so the evaluator compares against
            // an already-folded term instead of re-folding per candidate block.
            Tok::Str(text) | Tok::Word(text) => {
                self.pos += 1;
                self.blocks = true;
                Some(content_like(&text))
            }
            Tok::LParen => {
                let open = self.pos;
                self.pos += 1;
                let Some(Tok::Word(head)) = self.peek() else {
                    let span = self.span_at(open);
                    self.diagnose(
                        DiagnosticKind::Syntax,
                        "a query form must start with a head word",
                        span,
                    );
                    return None;
                };
                let head = head.to_lowercase();
                self.pos += 1;
                let filter = self.head(&head, open, depth)?;
                // Arguments the head did not read are not conditions beside it.
                self.ends()?;
                self.pos += usize::from(self.peek().is_some());
                Some(filter)
            }
            Tok::RParen | Tok::InvalidString => None,
        }
    }

    fn head(&mut self, head: &str, open: usize, depth: usize) -> Option<Filter> {
        let filter = match head {
            "and" => Filter::and(lift_directives(self.list(depth + 1))),
            "or" => Filter::or(lift_directives(self.list(depth + 1))),
            // OG `build-and-or-not` (`query_dsl.cljs:128-142,174-202`) emits a
            // datalog `(not c1 c2 ...)`, which excludes a row only when ALL its
            // clauses hold: `not` is variadic and negates their conjunction.
            "not" => {
                let operands = lift_directives(self.list(depth + 1));
                // A `not` of nothing but directives has no clause (OG drops it).
                match operands.len() {
                    0 => Filter::True,
                    1 => Filter::not(operands.into_iter().next().expect("one operand")),
                    _ => Filter::not(Filter::and(operands)),
                }
            }
            // OG `build-task` / `build-priority` (`query_dsl.cljs:279-296`)
            // return nil when no marker is given, and `build-and-or-not`
            // (`:174-182`) drops a nil clause from its group; `blocks?` is set
            // before the dispatch (`:394-397`), so the anchor still flips. The
            // bare form is kept in the tree as a membership test against an
            // EMPTY list so it prints back as written; evaluation removes it
            // structurally ([`Filter::is_dropped_clause`], D-18, GH #422).
            "task" | "todo" => {
                self.blocks = true;
                let markers = self.vector_or_names(false)?;
                Filter::attr(Attr::Task, CmpOp::In, text_list(markers))
            }
            "priority" => {
                self.blocks = true;
                let levels = self.vector_or_names(false)?;
                Filter::attr(Attr::Priority, CmpOp::In, text_list(levels))
            }
            // Tine-only spellings of a bare `[[x]]` / `#x`. OG's `blocks?` rule
            // only knows the bare token, so Tine's extension heads set the flag
            // themselves — every one of them tests a BLOCK row.
            "page-ref" | "tag" => {
                self.blocks = true;
                Filter::page_ref(self.page_name()?)
            }
            "page" => {
                self.blocks = true;
                through_page(Filter::attr(
                    Attr::Name,
                    CmpOp::Eq,
                    Value::text(self.page_name()?),
                ))
            }
            // OG's simple-query `(namespace x)` is the IMMEDIATE-parent rule
            // (rules.cljc:124-127: `[?p :block/namespace ?parent] [?parent
            // :block/name "x"]`): `x/a` matches, `x/a/b` does not. The recursive
            // rule (rules.cljc:7-12) is reachable only from advanced queries,
            // which lower to a name prefix in `advanced_patterns.rs`.
            "namespace" => through_page(Filter::attr(
                Attr::Namespace,
                CmpOp::Eq,
                Value::text(self.page_name()?),
            )),
            "property" => {
                self.blocks = true;
                let key = normalize_prop_key(&self.name()?);
                let value = self.opt_property_value();
                property_leaf(key, value)
            }
            "page-property" => through_page({
                let key = normalize_prop_key(&self.name()?);
                let value = self.opt_property_value();
                property_leaf(key, value)
            }),
            "page-tags" | "tags" => through_page(page_tags_filter(self.vector_or_names(true)?)),
            // OG `build-all-page-tags` (`:322-325`) + `rules.cljc:96-98`
            // `[_ :block/tags ?p]`: every page that some page uses as a tag.
            // The relation is INCOMING (the page is named by another page's
            // `tags::`), so it is the graph-wide `used_as_tag` page attribute,
            // never a property of the page's own header. It takes no arguments.
            "all-page-tags" => {
                let extra = self.names();
                if !extra.is_empty() {
                    let span = self.span_at(open);
                    self.diagnose(
                        DiagnosticKind::Syntax,
                        "(all-page-tags) takes no arguments",
                        span,
                    );
                    return None;
                }
                through_page(Filter::attr(
                    Attr::UsedAsTag,
                    CmpOp::Eq,
                    Value::Bool { value: true },
                ))
            }
            // Tine extensions, kept parsing for existing files, never OG-expressible.
            "search" => {
                self.blocks = true;
                Filter::attr(Attr::Content, CmpOp::Match, Value::text(self.name()?))
            }
            "content-regex" => {
                self.blocks = true;
                Filter::attr(Attr::Content, CmpOp::Regex, Value::text(self.name()?))
            }
            "scheduled" => {
                self.blocks = true;
                Filter::attr(Attr::Scheduled, CmpOp::IsSet, Value::None)
            }
            "deadline" => {
                self.blocks = true;
                Filter::attr(Attr::Deadline, CmpOp::IsSet, Value::None)
            }
            "journal" => {
                self.blocks = true;
                through_page(Filter::attr(
                    Attr::Journal,
                    CmpOp::Eq,
                    Value::Bool { value: true },
                ))
            }
            "between" => {
                self.blocks = true;
                self.between()?
            }
            "sample" => {
                // OG `build-sample` (`query_dsl.cljs:327-332`) only reads an integer.
                let count = self.name()?.trim().parse().ok()?;
                self.ends()?;
                self.view.sample = Some(count);
                Filter::True
            }
            "sort-by" => {
                let field = self.name().unwrap_or_default();
                // OG `build-sort-by` (`query_dsl.cljs:335-348`): the order is
                // `:asc` only when the keyword is exactly `asc`; anything else,
                // including no order at all, is `:desc`.
                let dir = match self.opt_word_or_string() {
                    Some(d) if d.trim_start_matches(':') == "asc" => SortDir::Asc,
                    _ => SortDir::Desc,
                };
                self.ends()?;
                self.view.sort = vec![(Field::new(field), dir)];
                Filter::True
            }
            "aggregate" => {
                use crate::ir::AggFn;
                let pair = match self.name() {
                    Some(k) => match k.to_ascii_lowercase().as_str() {
                        "sum" => (Field::new(self.name().unwrap_or_default()), AggFn::Sum),
                        "avg" | "average" => {
                            (Field::new(self.name().unwrap_or_default()), AggFn::Avg)
                        }
                        _ => (Field::new(""), AggFn::Count),
                    },
                    None => (Field::new(""), AggFn::Count),
                };
                self.ends()?;
                self.view.aggregates = vec![pair];
                Filter::True
            }
            "group-by" => {
                let field = self.name().unwrap_or_else(|| "page".to_string());
                self.ends()?;
                self.view.group_by = Some(Field::new(field));
                Filter::True
            }
            unknown => {
                // THE CATALOGUED BUG: OG returns nil here and Tine used to drop
                // the rest of the query with it.
                let what = format!("`{unknown}` is not a query filter");
                self.diagnose(DiagnosticKind::UnknownHead, what, None);
                return None;
            }
        };
        Some(filter)
    }

    /// A property VALUE: like a name, but a `[[page]]` / `#tag` token is unwrapped
    /// exactly as OG's `parse-property-value` unwraps it.
    fn opt_property_value(&mut self) -> Option<String> {
        match self.peek() {
            Some(Tok::PageRef(_)) => self.page_name().map(|raw| parse_property_value(&raw)),
            Some(Tok::Word(_)) | Some(Tok::Str(_)) => {
                self.name().map(|raw| parse_property_value(&raw))
            }
            _ => None,
        }
    }

    /// `(between [FIELD] START END)`. OG's fieldless form is journal-only.
    /// Scheduled/deadline windows retain their old tree for explicit conversion,
    /// but refuse execution: OG `build-between-three-arg` (:214-229) ignores them.
    fn between(&mut self) -> Option<Filter> {
        #[derive(Clone, Copy, PartialEq)]
        enum BetweenField {
            Journal,
            Scheduled,
            Deadline,
            Any,
        }
        // OG's three-argument form: the field names a block TIMESTAMP property,
        // spelled `created-at` / `created_at` / `last-modified-at` /
        // `last_modified_at` in any case (`->timestamp`'s `string/replace "-"
        // "_"`), and both bounds must resolve (query_dsl.cljs:214-229).
        if let Some(Tok::Word(w)) = self.peek() {
            let key = w.to_ascii_lowercase().replace('-', "_");
            let attr = match key.as_str() {
                "created_at" => Some(Attr::CreatedAt),
                "last_modified_at" => Some(Attr::LastModifiedAt),
                _ => None,
            };
            if let Some(attr) = attr {
                self.pos += 1;
                return self.timestamp_between(attr);
            }
        }
        let field = match self.peek() {
            Some(Tok::Word(w)) => match w.to_ascii_lowercase().as_str() {
                "journal" => {
                    self.pos += 1;
                    BetweenField::Journal
                }
                "scheduled" => {
                    self.pos += 1;
                    BetweenField::Scheduled
                }
                "deadline" => {
                    self.pos += 1;
                    BetweenField::Deadline
                }
                "any" => {
                    self.pos += 1;
                    BetweenField::Any
                }
                _ => BetweenField::Journal,
            },
            _ => BetweenField::Journal,
        };
        if matches!(field, BetweenField::Scheduled | BetweenField::Deadline) {
            self.diagnose(
                DiagnosticKind::Syntax,
                DATE_WINDOW_REFUSAL.to_string(),
                None,
            );
        }
        // OG's `pre-transform` keywordizes a signed or unit-suffixed bound
        // (`-7d` → `:-7d`) before its own reader sees it, and a query saved by
        // OG carries the keyword form on disk. Tine parses the original text,
        // so it accepts both spellings and stores one.
        let bound = |token: Option<String>| -> Option<String> {
            token.map(|token| token.strip_prefix(':').unwrap_or(&token).to_string())
        };
        let at = self.pos;
        let low = bound(self.name());
        let high = bound(self.name());
        for (index, token) in [low.as_deref(), high.as_deref()].into_iter().enumerate() {
            if let Some(token) = token {
                if crate::RelativeDate::parse(token) == Some(crate::RelativeDate::OutOfRange) {
                    let span = self.span_at(at + index);
                    self.diagnose(
                        DiagnosticKind::Syntax,
                        format!(
                            "date offset `{token}` is out of range (at most {} years)",
                            crate::MAX_DATE_OFFSET_YEARS
                        ),
                        span,
                    );
                }
            }
        }
        let range = |attr: Attr| bounded(attr, low.as_deref(), high.as_deref());
        Some(match field {
            BetweenField::Journal => through_page(range(Attr::Day)),
            BetweenField::Scheduled => range(Attr::Scheduled),
            BetweenField::Deadline => range(Attr::Deadline),
            BetweenField::Any => Filter::or(vec![
                through_page(range(Attr::Day)),
                range(Attr::Scheduled),
                range(Attr::Deadline),
            ]),
        })
    }
}

impl OgParse<'_> {
    /// The two bounds of `(between created-at START END)`. A missing or
    /// unresolvable bound makes the query invalid, as OG's `when (and start
    /// end)` makes it produce no clause.
    fn timestamp_between(&mut self, attr: Attr) -> Option<Filter> {
        let at = self.pos;
        let low = self
            .name()
            .map(|t| t.strip_prefix(':').unwrap_or(&t).to_string());
        let high = self
            .name()
            .map(|t| t.strip_prefix(':').unwrap_or(&t).to_string());
        for (index, token) in [&low, &high].into_iter().enumerate() {
            let ok = token
                .as_deref()
                .is_some_and(|tok| crate::is_timestamp_token(tok, self.format));
            if !ok {
                let span = self.span_at(at + index);
                let shown = token.as_deref().unwrap_or("(missing)");
                self.diagnose(
                    DiagnosticKind::Syntax,
                    format!(
                        "`{shown}` is not a timestamp bound (`now`, `today`, `yesterday`, \
                         `tomorrow`, a journal page, or an offset such as `-7d`, `-3h`, `-30n`)"
                    ),
                    span,
                );
                return None;
            }
        }
        Some(bounded(attr, low.as_deref(), high.as_deref()))
    }
}

/// A date range leaf. Bounds stay UNRESOLVED in the IR (`Value::Date` carries
/// the literal); an open side becomes the one-sided comparison and two open
/// sides become plain presence, which is what today's `(between)` with two
/// unresolvable bounds already means.
fn bounded(attr: Attr, low: Option<&str>, high: Option<&str>) -> Filter {
    match (low, high) {
        (Some(low), Some(high)) => Filter::attr(
            attr,
            CmpOp::Between,
            Value::List {
                items: vec![Value::date(low), Value::date(high)],
            },
        ),
        (Some(low), None) => Filter::attr(attr, CmpOp::Ge, Value::date(low)),
        (None, Some(high)) => Filter::attr(attr, CmpOp::Le, Value::date(high)),
        (None, None) => Filter::attr(attr, CmpOp::IsSet, Value::None),
    }
}

/// OG `(page-tags …)` on a page row (`rules.cljc:90-94`): the page's own
/// `tags::` names one of `tags`, compared literally (no alias resolution). The
/// one definition, shared with the Tagged Pages section (GH #715).
pub fn page_tags_filter(tags: Vec<String>) -> Filter {
    Filter::rel(
        Rel::Props,
        Quant::Any,
        Filter::and(vec![
            Filter::attr(Attr::Key, CmpOp::Eq, Value::text("tags")),
            Filter::attr(Attr::Value, CmpOp::In, text_list(tags)),
        ]),
    )
}

fn text_list(values: Vec<String>) -> Value {
    Value::List {
        items: values.into_iter().map(Value::text).collect(),
    }
}

/// `(property k)` / `(property k v)` in the one shape §3.3 defines: a `props`
/// relation whose predicate is the key equality, optionally conjoined with one
/// atom test.
pub(crate) fn property_leaf(key: String, value: Option<String>) -> Filter {
    let key_test = Filter::attr(Attr::Key, CmpOp::Eq, Value::text(key));
    let pred = match value {
        Some(value) => Filter::and(vec![
            key_test,
            Filter::attr(Attr::Value, CmpOp::Eq, Value::text(value)),
        ]),
        None => key_test,
    };
    Filter::rel(Rel::Props, Quant::Any, pred)
}

/// A bare string is a case-insensitive substring test on the block's visible
/// content — SQL's `content like '%x%'`, with `%`/`_` in the user's text escaped.
fn content_like(text: &str) -> Filter {
    Filter::attr(
        Attr::Content,
        CmpOp::Like,
        Value::text(format!("%{}%", crate::text::escape_like_literal(text))),
    )
}

/// The inverse of [`crate::text::escape_like_literal`] for a pattern that is exactly `%<literal>%`.
pub(crate) fn plain_like_substring(pattern: &str) -> Option<String> {
    let inner = pattern.strip_prefix('%')?.strip_suffix('%')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push(chars.next()?),
            '%' | '_' => return None,
            other => out.push(other),
        }
    }
    Some(out)
}

/// Tokenize and read one OG DSL form (no trailing options map): the parse
/// state and the top-level filters, in order.
fn read<'a>(form: &'a str, format: &'a JournalFormat) -> (OgParse<'a>, Vec<Filter>) {
    let mut toks = tokenize(form);
    // OG reader/read-string reads the first form; the trailing table marker
    // selects presentation in components/query.cljs, never another predicate.
    if toks.len() > 1 && matches!(toks.last().map(|t| &t.tok), Some(Tok::Word(w)) if w == "table") {
        toks.pop();
    }
    let spanned = Cell::default();
    let diagnostics = toks
        .iter()
        .filter(|t| t.tok == Tok::InvalidString)
        .map(|t| {
            Diagnostic::new(DiagnosticKind::Syntax, "invalid EDN string in query")
                .with_span(Some(Span::counted_from(form, &spanned, t.start..t.end)))
        })
        .collect();
    let mut parse = OgParse {
        toks,
        pos: 0,
        src: form,
        spanned,
        format,
        view: ViewSettings::default(),
        diagnostics,
        blocks: false,
        page_names: Vec::new(),
    };
    let mut items = Vec::new();
    while parse.pos < parse.toks.len() {
        // A stray `)` is unreadable too.
        items.push(parse.expr(0));
    }
    (parse, items)
}

/// The page-name arguments of one OG DSL form (no trailing options map), as
/// (authored byte range of the token, name) in source order: what the parse
/// reads as a page name ([`OgParse::page_names`]). The rename reads these so it
/// rewrites a query's page names and leaves its search text (D-20261031-CMQ).
/// One tokenize and parse of `form`, O(form).
pub fn page_name_arguments(form: &str, format: &JournalFormat) -> Vec<(Range<usize>, String)> {
    let mut names = read(form, format).0.page_names;
    names.sort_by_key(|(range, _)| (range.start, range.end));
    names.dedup();
    names
}

/// Parse one OG `{{query …}}` macro argument into the IR and its view settings.
///
/// `text` is the macro argument (or, from the `macro_query` dispatch, the form
/// slice it already split). The trailing OG options map is split off by the one
/// shared `split_trailing_map` (§4.3.1 W3) and preserved verbatim in
/// `Source::Og.og_options`; `Source::Og.original` is the exact FORM slice
/// without it (§3.1), so a caller re-emits the pair rather than re-deriving the
/// boundary. Splitting a form that has no trailing map is a no-op, so the
/// dispatch may split first and still call in here.
pub(crate) fn parse_og(
    text: &str,
    _today: JournalDate,
    format: &JournalFormat,
) -> (Query, ViewSettings) {
    let (form, og_options) = split_trailing_map(text, format);
    let (parse, items) = read(&form, format);
    let had_clauses = !items.is_empty();
    let items = lift_directives(items);
    // OG parses a query made only of directives (`(sort-by x)`, `(sample 3)`,
    // `(and (sort-by x))`) to a nil query, which runs nothing and renders no
    // results (`query_dsl.cljs:521-547`, `query` returns nil). Not "everything".
    let only_directives = had_clauses
        && match items.as_slice() {
            [] => true,
            [Filter::And { items } | Filter::Or { items }] => items.is_empty(),
            _ => false,
        };
    let filter = match items.len() {
        _ if only_directives => Filter::False,
        0 => Filter::True,
        1 => items.into_iter().next().expect("one"),
        _ => Filter::and(items),
    };
    let anchor = if parse.blocks {
        Anchor::Block
    } else {
        Anchor::Page
    };
    let filter = match anchor {
        Anchor::Block => filter,
        Anchor::Page => rebase_to_page(filter),
    };
    let query = Query {
        anchor,
        filter,
        diagnostics: parse.diagnostics,
        source: Source::Og {
            original: form.clone(),
            og_options,
        },
    };
    let view = parse.view;
    (query, view)
}

/// **A view directive contributes no filter operand** (§3.5). `sort-by`,
/// `sample`, `aggregate` and `group-by` are lifted into [`ViewSettings`]; the
/// head handler returns `Filter::True` as its "nothing here" value, and this
/// removes it from the group it appeared in. The OG DSL has no boolean literal,
/// so every `True` an OG parse produces IS a lifted directive — which is why
/// this belongs here and not in `normalized()`, where dropping a constant would
/// change what a disabled sibling means (R2).
fn lift_directives(items: Vec<Filter>) -> Vec<Filter> {
    items
        .into_iter()
        .filter(|item| *item != Filter::True)
        .collect()
}

/// The OG half of the ONE `split_trailing_map` (§4.3.1 W3).
///
/// The scan itself moved to [`crate::macro_text`] when TQL and advanced
/// forms gained a trailing options map too: one splitter, parameterized by the
/// language family, rather than a second copy per grammar (I-12, D-14).
fn split_trailing_map(arg: &str, format: &tine_config::date::JournalFormat) -> (String, String) {
    crate::macro_text::split_trailing_map(arg, crate::FormFamily::Edn, format)
}

/// The inverse of [`rebase_to_page`]: put every page-row leaf of a
/// `@page`-anchored filter back behind a `page` hop, so the legacy block-group
/// walk evaluates it exactly as it always has (a `(page-property …)` query
/// returns the BLOCKS of the matching pages). At the `@page` anchor every leaf
/// is a page-row leaf, so the wrap is total and exact.
pub fn rebase_to_block(filter: &Filter) -> Filter {
    match filter {
        Filter::And { items } => Filter::and(items.iter().map(rebase_to_block).collect()),
        Filter::Or { items } => Filter::or(items.iter().map(rebase_to_block).collect()),
        Filter::Not { inner } => Filter::not(rebase_to_block(inner)),
        Filter::Off { inner } => Filter::off(rebase_to_block(inner)),
        Filter::Leaf { .. } => through_page(filter.clone()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reader B (og 14 Q2): an out-of-range relative `between` bound is a
    /// diagnostic, not a garbage day.
    #[test]
    fn an_out_of_range_between_bound_is_a_diagnostic() {
        let query = parse("(between scheduled -9223372036854775807d today)");
        assert!(
            query
                .diagnostics
                .iter()
                .any(|d| d.message.contains("out of range")),
            "{:?}",
            query.diagnostics
        );
        assert!(!parse("(between -7d today)").is_invalid());
    }

    fn parse(source: &str) -> Query {
        parse_og(
            source,
            JournalDate::from_ordinal(20260904),
            &tine_config::date::JournalFormat::default(),
        )
        .0
    }

    #[test]
    fn authored_same_kind_boolean_groups_are_exact_parse_state() {
        let and_query = parse("(and (and [[beta]] [[alpha]]) (and [[gamma]] [[delta]]))");
        assert_eq!(
            and_query.filter,
            Filter::And {
                items: vec![
                    Filter::And {
                        items: vec![Filter::page_ref("beta"), Filter::page_ref("alpha")],
                    },
                    Filter::And {
                        items: vec![Filter::page_ref("gamma"), Filter::page_ref("delta")],
                    },
                ],
            }
        );

        let or_query = parse("(or (or [[beta]] [[alpha]]) (or [[gamma]] [[delta]]))");
        assert_eq!(
            or_query.filter,
            Filter::Or {
                items: vec![
                    Filter::Or {
                        items: vec![Filter::page_ref("beta"), Filter::page_ref("alpha")],
                    },
                    Filter::Or {
                        items: vec![Filter::page_ref("gamma"), Filter::page_ref("delta")],
                    },
                ],
            }
        );
    }

    #[test]
    fn authored_groups_survive_not_and_both_anchor_rebases_exactly() {
        let nested_not = parse("(not (and (and [[a]] [[b]]) [[c]]))");
        assert_eq!(
            nested_not.filter,
            Filter::not(Filter::And {
                items: vec![
                    Filter::And {
                        items: vec![Filter::page_ref("a"), Filter::page_ref("b")],
                    },
                    Filter::page_ref("c"),
                ],
            })
        );

        let page_query = parse("(and (and (namespace Alpha) (namespace Beta)) (namespace Gamma))");
        let namespace = |name: &str| Filter::attr(Attr::Namespace, CmpOp::Eq, Value::text(name));
        let page_filter = Filter::And {
            items: vec![
                Filter::And {
                    items: vec![namespace("Alpha"), namespace("Beta")],
                },
                namespace("Gamma"),
            ],
        };
        assert_eq!(page_query.anchor, Anchor::Page);
        assert_eq!(page_query.filter, page_filter);
        assert_eq!(
            rebase_to_block(&page_query.filter),
            Filter::And {
                items: vec![
                    Filter::And {
                        items: vec![
                            through_page(namespace("Alpha")),
                            through_page(namespace("Beta")),
                        ],
                    },
                    through_page(namespace("Gamma")),
                ],
            }
        );

        let block_query = parse("(and (and (page Alpha) (page Beta)) \"needle\")");
        assert_eq!(block_query.anchor, Anchor::Block);
        assert_eq!(
            block_query.filter,
            Filter::And {
                items: vec![
                    Filter::And {
                        items: vec![
                            through_page(
                                Filter::attr(Attr::Name, CmpOp::Eq, Value::text("Alpha"),)
                            ),
                            through_page(Filter::attr(Attr::Name, CmpOp::Eq, Value::text("Beta"),)),
                        ],
                    },
                    content_like("needle"),
                ],
            }
        );
    }

    /// The parser runs on the ORIGINAL text so `Raw` spans stay exact offsets
    /// into what the author wrote, while OG rewrites the text first. The two
    /// must agree on every shape `pre-transform` touches — that agreement is the
    /// only reason the tokenizer is allowed to skip the rewrite (D-9).
    #[test]
    fn pre_transform_equivalent_shapes() {
        for form in [
            "[[Alpha]]",
            "#Alpha",
            "(and #Alpha #Beta)",
            "(and [[Alpha]] #Beta)",
            "(property note \"a #b c\")",
            "(between scheduled -7d today)",
            "(between journal 2026-01-01 2026-12-31)",
            "(task TODO)",
            "(and (task TODO) [[Alpha]])",
            "\"a plain string\"",
            "(page-tags a b)",
        ] {
            let direct = parse(form);
            let rewritten = parse(&pre_transform(form));
            assert_eq!(
                rewritten.normalized().filter,
                direct.normalized().filter,
                "{form:?} rewrote to {:?}",
                pre_transform(form)
            );
        }
    }

    /// GH #422, D-18: a bare `(task)` / `(todo)` / `(priority)` reads as OG's
    /// dropped clause — kept in the tree (so it prints back as written), still
    /// flipping OG's `blocks?` anchor, and removed by the evaluable filter, so
    /// alone it matches nothing and beside other clauses it adds nothing.
    #[test]
    fn bare_task_and_priority_are_ogs_dropped_clause() {
        for form in [
            "(task)",
            "(todo)",
            "(TASK)",
            "(task [])",
            "(priority)",
            "(priority #{})",
        ] {
            let query = parse(form);
            assert_eq!(query.anchor, Anchor::Block, "{form}: OG sets blocks? first");
            assert!(
                query.filter.is_dropped_clause(),
                "{form}: {:?}",
                query.filter
            );
            assert!(!query.is_invalid(), "{form}");
            assert_eq!(
                query.evaluable_filter(),
                Filter::False,
                "{form} alone runs nothing"
            );
        }
        let evaluated = |form: &str| {
            let query = parse(form);
            Query::new(query.anchor, query.evaluable_filter(), Source::Builder)
                .normalized()
                .filter
        };
        let without = evaluated("[[project]]");
        for form in [
            "(and (task) [[project]])",
            "(or (priority) [[project]])",
            "(and [[project]] (not (todo)))",
            "(and (and (task)) [[project]])",
        ] {
            assert_eq!(evaluated(form), without, "{form}");
        }
        // Explicit forms are unchanged; tine-index, which owns the marker list,
        // checks `(task <marker>)` for every marker.
        assert_eq!(
            parse("(priority A)").filter,
            Filter::attr(Attr::Priority, CmpOp::In, text_list(vec!["A".to_string()]))
        );
    }

    /// D-18: an OG query with no condition at all is OG's nil query (`parse`
    /// returns nil for a blank string), not "every page".
    #[test]
    fn a_blank_og_query_runs_nothing() {
        for form in ["", "   "] {
            let query = parse(form);
            assert_eq!(query.evaluable_filter(), Filter::False, "{form:?}");
        }
    }

    /// REG-P0-QUERY-UNKNOWN-HEAD-001. OG's `build-query` returns `nil` for an
    /// unrecognised head; the old Tine parser propagated that as "the parse
    /// failed from here" and silently ran a DIFFERENT, shorter query.
    #[test]
    fn an_unknown_head_keeps_the_rest_of_the_query_and_reports_itself() {
        let query = parse("(and (task TODO) (frobnicate x))");
        assert!(
            query.is_invalid(),
            "an unknown head must invalidate, not narrow: {:?}",
            query.diagnostics
        );
        assert!(
            query
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::UnknownHead),
            "{:?}",
            query.diagnostics
        );
        let Filter::And { items } = &query.filter else {
            panic!("the conjunction survives: {:?}", query.filter);
        };
        assert_eq!(items.len(), 2, "{:?}", query.filter);
        assert!(
            matches!(&items[1], Filter::Raw { .. }),
            "the unknown head is preserved as `Raw`: {:?}",
            items[1]
        );
    }

    #[test]
    fn an_unknown_head_alone_is_raw_and_spanned() {
        let query = parse("(frobnicate x)");
        let Filter::Raw { text, span, kind } = &query.filter else {
            panic!("{:?}", query.filter);
        };
        assert_eq!(text, "(frobnicate x)");
        assert!(span.is_some(), "the raw node carries its source span");
        assert_eq!(
            *kind,
            DiagnosticKind::UnknownHead,
            "the capsule retains the kind that rejected it (§4.3.2)"
        );
    }

    /// REG-P0-QUERY-ALL-PAGE-TAGS-001. OG has `(all-page-tags)`; Tine did not,
    /// so a graph carrying one silently returned nothing.
    /// OG `rules.cljc:96-98`: `(all-page-tags)` is the INCOMING relation (pages
    /// some page uses as a tag), spelled `used_as_tag` in the IR, never a test
    /// of the page's own `tags::` (og lane qfix #2a).
    #[test]
    fn all_page_tags_is_the_pages_some_page_uses_as_a_tag() {
        let query = parse("(all-page-tags)");
        assert!(!query.is_invalid(), "{:?}", query.diagnostics);
        assert_eq!(query.anchor, Anchor::Page);
        assert_eq!(
            query.normalized().filter,
            Filter::attr(Attr::UsedAsTag, CmpOp::Eq, Value::Bool { value: true })
        );
    }

    #[test]
    fn all_page_tags_takes_no_arguments() {
        let query = parse("(all-page-tags extra)");
        assert!(query
            .diagnostics
            .iter()
            .any(|d| d.message.contains("takes no arguments")));
    }

    #[test]
    fn collection_members_preserve_authored_atom_text() {
        let src = r"(tags [01 1.0 0x10 1/2 +2 5M 1e2 0N -0 2r101 36rZ \a 1:30 1#Old])";
        let query = parse(src);
        assert!(
            query.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            query.diagnostics
        );
        let want = [
            "01", "1.0", "0x10", "1/2", "+2", "5M", "1e2", "0N", "-0", "2r101", "36rZ", r"\a",
            "1:30", "1#Old",
        ];
        let pages: Vec<String> = page_name_arguments(src, &JournalFormat::default())
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert_eq!(pages, want);
        let Filter::Leaf {
            leaf: Leaf::Rel { pred, .. },
        } = &query.filter
        else {
            panic!("expected tags relation filter, got {:?}", query.filter);
        };
        let Filter::And { items } = pred.as_ref() else {
            panic!("expected key/value conjunction, got {:?}", pred);
        };
        let Filter::Leaf {
            leaf:
                Leaf::Attr {
                    value: Value::List { items: vals },
                    ..
                },
        } = &items[1]
        else {
            panic!("expected value list, got {:?}", items[1]);
        };
        let got: Vec<&str> = vals
            .iter()
            .map(|v| match v {
                Value::Text { text } => text.as_str(),
                other => panic!("expected text value, got {other:?}"),
            })
            .collect();
        assert_eq!(got, want);
    }

    #[test]
    fn collection_follows_edn_reader_rules() {
        let days = JournalFormat::default();
        for invalid in [
            "(task #{TODO TODO})",
            "(page-tags [::a])",
            "(page-tags [2024-01-01])",
            "(tags [2026Plan])",
            "(tags [^:x 1:30])",
        ] {
            let query = parse(invalid);
            assert!(
                !query.diagnostics.is_empty(),
                "expected syntax refusal for {invalid}"
            );
            assert!(
                page_name_arguments(invalid, &days).is_empty(),
                "expected no page names for {invalid}"
            );
        }
        let names = |src: &str| -> Vec<String> {
            page_name_arguments(src, &days)
                .into_iter()
                .map(|(_, name)| name)
                .collect()
        };
        assert_eq!(names("(page-tags [a ;c\n b])"), ["a", "b"]);
        assert_eq!(names("(page-tags [a #_b c])"), ["a", "c"]);
        assert_eq!(
            crate::query_edn::split_trailing_map("(page-tags #foo) {:collapsed? true}", &days),
            (
                "(page-tags #foo)".to_owned(),
                "{:collapsed? true}".to_owned()
            )
        );
    }
}
