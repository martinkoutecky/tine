//! IR → text (SPEC §4.3).
//!
//! Two printers, one entry: [`query_print`]. TQL is total — every IR the
//! parsers can build has a TQL spelling. The OG DSL is **partial** and says so:
//! it is defined only where [`og_expressible`] holds, and returns a
//! `NotApplicable` diagnostic everywhere else rather than emitting a query that
//! means something different (I-12: one canonical answer).
//!
//! The OG serialization was transcribed (D-9) from the frontend's own `toDsl`
//! in `src/query/queryBuilder.ts` — its `quoteStr`/`needsQuote` escaping, its
//! `dateBound` bare-vs-`[[…]]` rule, and its single-child `and` simplification
//! (which matches OG `simplify-query`). **That printer no longer exists**: it
//! was deleted (last present at commit `52cb16fe`) when the builder moved to the
//! IR, precisely so that this module is the only place a query is printed
//! (I-12). The rules it transcribed are now defined HERE, and pinned against the
//! reader by [`super::og`] round-tripping every og-expressible query
//! (`tests::og_expressible_queries_round_trip_through_the_og_printer`,
//! `tests::a_quoted_value_survives_the_og_escaping`) rather than by agreement
//! with a second implementation.
//!
//! **Deviation from §4.3, recorded (D-14 would otherwise apply):** the TQL
//! printer emits text directly instead of `Display`-ing a rebuilt `sqlparser`
//! AST. `sqlparser`'s `Display` cannot produce either of the two things the
//! canonical form is defined by — `[[x]]` restored for a `refs` leaf, and the
//! K10 line layout with `-- ` prefixes — so a rebuilt AST would be
//! post-processed into unrecognisability. Semantic round-trip is pinned over
//! every parser shape, and editable TQL additionally preserves n-ary sibling
//! lists and explicit same-operator parentheses exactly: those boundaries are
//! controls in the query sheet even when boolean evaluation could flatten them.

use crate::ir::{
    Anchor, Attr, CmpOp, Diagnostic, DiagnosticKind, Filter, Leaf, Quant, Query, Rel, SortDir,
    Source, Value, ViewSettings,
};
use crate::tql::{capsule, carried, read_condition, take_anchor, Scope};
use crate::tql_scan::{has_note, Piece, Scan};
use crate::{macro_text, FormFamily};
use tine_config::date::JournalFormat;

/// The printed forms of a query (§4.3, §7.1).
///
/// All but one of them are MACRO dialects — they produce the bytes that go inside a
/// `{{…}}` in a document — and every one of those validates its final argument
/// before returning (§4.3.1). `Tql` is the text PANE's rendering: the editing
/// form, multi-line, never options, never checked for macro safety because it
/// is never written to a document.
///
/// The serde names (`og`, `tql`, `tql_macro`, `advanced_macro`) are the
/// `query_print` command's wire values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PrintDialect {
    /// The OG DSL, for `{{query …}}`. Partial: defined only where
    /// [`og_expressible`] holds.
    Og,
    /// The text pane's layout (K10): one root operand per line,
    /// connector-leading, disabled operands as `-- ` lines.
    Tql,
    /// The persisted TQL macro form (X1): one line, always anchored,
    /// every `Off` inline as `off(…)`, options appended once.
    TqlMacro,
    /// A `{{query [:find …]}}` advanced macro, printed from its authored source
    /// rather than regenerated from the IR.
    AdvancedMacro,
}

/// Print a query in the requested dialect (§4.3, §7.1).
///
/// `view` is explicit because two view directives, `sort-by` (single key) and
/// `sample`, live outside the filter and are re-emitted into the OG text (M15).
/// `aggregate` and `group-by` are NEVER printed: they persist only as
/// `tine.col-aggregates::` / `tine.group-by::` block properties, which the
/// caller must write; columns and the view kind likewise. A multi-key sort makes
/// the OG dialect refuse (`og_expressible` is false). The macro dialects append
/// the options map verbatim from `query.source.og_options()`, never derived from
/// `view`; `TqlMacro` ignores `view` entirely.
///
/// `preserve_form` is the **source-preserving** path: a title-only edit must not
/// convert the author's filter. It re-emits `source.original` plus the changed
/// options map once, without re-lowering the IR and without consulting
/// `og_expressible`, so an unsupported authored query can still have its title
/// edited. It requires a source-backed query whose macro dialect matches the
/// source variant; a `Builder` query is refused, because there is no authored
/// form to preserve. What the file cannot take again is refused, never coded.
/// `advanced_macro` is source-preserving whether or not the
/// flag is set — Q13 keeps advanced filters read-only.
///
/// Every macro dialect validates its final argument before returning: the
/// lexical rule ([`macro_text::macro_safe`]) and then the real document parser
/// ([`macro_text::recognizable_macro`]). A refusal is a located diagnostic and
/// nothing is written (I-4).
pub fn query_print(
    query: &Query,
    view: &ViewSettings,
    dialect: PrintDialect,
    preserve_form: bool,
    format: &JournalFormat,
    parse_inline: macro_text::InlineParse,
) -> Result<String, Diagnostic> {
    if matches!(dialect, PrintDialect::Tql | PrintDialect::TqlMacro) && query.filter.has_exists() {
        return Err(Diagnostic::new(
            DiagnosticKind::NotApplicable,
            "Independent advanced clauses have no TQL spelling",
        ));
    }
    if dialect == PrintDialect::Tql {
        if preserve_form {
            return Err(Diagnostic::new(
                DiagnosticKind::NotApplicable,
                "the text pane has no authored form to preserve",
            ));
        }
        // The pane is not a document: no options, no view directives, no
        // macro-safety check.
        return Ok(pane_text(query));
    }
    let argument = if preserve_form || dialect == PrintDialect::AdvancedMacro {
        let argument = preserved_form(query, dialect)?;
        match refused_whole(query) {
            // Its macro may hold the text in coded form.
            Some((text, _)) => {
                typed_argument(text, query.source.og_options(), format, parse_inline)
            }
            None => argument,
        }
    } else if let Some((_, reason)) = refused_whole(query) {
        return Err(reason.clone());
    } else {
        match dialect {
            PrintDialect::Og => {
                let options = query.source.og_options();
                with_options(print_og(query, view, !options.is_empty(), format)?, options)
            }
            PrintDialect::TqlMacro => with_options(
                print_tql_macro(&tql_reading(query), &|text| {
                    macro_text::guard_page_ref_arguments(text) == text
                        && macro_text::check_macro_argument(
                            &format!("@block and {text}"),
                            FormFamily::Tql,
                            format,
                            parse_inline,
                        )
                        .is_ok()
                }),
                query.source.og_options(),
            ),
            PrintDialect::Tql | PrintDialect::AdvancedMacro => {
                unreachable!("handled above")
            }
        }
    };
    let family = if dialect == PrintDialect::TqlMacro {
        FormFamily::Tql
    } else {
        FormFamily::Edn
    };
    fits(argument, family, format, parse_inline)
}

/// `argument`, when a macro of this family can hold it.
fn fits(
    argument: String,
    family: FormFamily,
    format: &JournalFormat,
    parse_inline: macro_text::InlineParse,
) -> Result<String, Diagnostic> {
    if !crate::query_source_within_limit(&argument) {
        return Err(Diagnostic::new(
            DiagnosticKind::Size,
            "the query source is too large",
        ));
    }
    macro_text::check_macro_argument(&argument, family, format, parse_inline)?;
    Ok(argument)
}

/// How the block of a query keeps a text typed for it, and in which macro: the
/// first of these that the macro can hold, whatever stops the ones before it.
/// Without a mistake, the query in the language of the macro it stands in
/// (`stands_in`: `Og` or `TqlMacro`), then in TQL; else the text itself, in
/// `{{tine-query}}`, as typed or in coded form. Pure, linear in the text.
pub fn print_typed(
    query: &Query,
    view: &ViewSettings,
    stands_in: PrintDialect,
    format: &JournalFormat,
    parse_inline: macro_text::InlineParse,
) -> Result<(PrintDialect, String), Diagnostic> {
    let mut refused = None;
    if !query.is_invalid() {
        for dialect in [stands_in, PrintDialect::TqlMacro] {
            match query_print(query, view, dialect, false, format, parse_inline) {
                Ok(argument) => return Ok((dialect, argument)),
                Err(why) => refused = Some(why),
            }
        }
    }
    let Source::Tql {
        original,
        og_options,
    } = &query.source
    else {
        return Err(refused.unwrap_or_else(|| {
            Diagnostic::new(DiagnosticKind::NotApplicable, "not a text of the text pane")
        }));
    };
    let argument = typed_argument(original, og_options, format, parse_inline);
    let argument = fits(argument, FormFamily::Tql, format, parse_inline)?;
    Ok((PrintDialect::TqlMacro, argument))
}

/// The text of a TQL query refused as a whole, and why. It has no conditions,
/// so whatever a caller made of its tree, only its text can be edited.
fn refused_whole(query: &Query) -> Option<(&str, &Diagnostic)> {
    let Source::Tql { original, .. } = &query.source else {
        return None;
    };
    let reason = query.diagnostics.iter().find(|d| !d.disabled)?;
    let refused = query.filter == Filter::False || crate::tql::refused_whole(original);
    refused.then_some((original, reason))
}

/// What the text pane shows. A query with a mistake whose tree nothing changed
/// is shown as it was typed, unless a condition of it is written as a capsule.
fn pane_text(query: &Query) -> String {
    if let Some((original, _)) = refused_whole(query) {
        return original.to_string();
    }
    if let Source::Tql { original, .. } = &query.source {
        let read = crate::tql::parse_tql(original, &()).0;
        if query.is_invalid()
            && (read.anchor, &read.filter) == (query.anchor, &query.filter)
            && !names_capsule(original)
        {
            return original.clone();
        }
    }
    print_tql(&tql_reading(query))
}

/// Whether `text` calls `raw_hex` anywhere but in a quoted text.
fn names_capsule(text: &str) -> bool {
    let (mut scan, mut at) = (Scan::new(text), 0);
    while at < text.len() {
        let (piece, end) = scan.piece(at);
        if piece == Piece::Code && text[at..end].eq_ignore_ascii_case("raw_hex") {
            return true;
        }
        at = end;
    }
    false
}

/// How a `{{tine-query …}}` macro holds the typed text `original`: as it is, when
/// it is read back as it is, and with a mistake also shown as it is; else as one
/// capsule.
fn typed_argument(
    original: &str,
    options: &str,
    format: &JournalFormat,
    parse_inline: macro_text::InlineParse,
) -> String {
    // Blanks around a text are no part of it.
    let text = original.trim();
    let as_typed = with_options(text.to_string(), options);
    if macro_text::check_macro_argument(&as_typed, FormFamily::Tql, format, parse_inline).is_ok() {
        let (form, map) = macro_text::split_trailing_map(&as_typed, FormFamily::Tql, format);
        let query = crate::tql::parse_tql_macro(&form, map, &()).0;
        if (query.source.original(), query.source.og_options()) == (Some(text), options)
            && (!query.is_invalid() || pane_text(&query) == text)
        {
            return as_typed;
        }
    }
    with_options(carried(original), options)
}

/// Whether `candidate` reads back through the shared EDN macro reader as one
/// whole bare symbol denoting `expected` (no trivia, metadata, or trailing bytes),
/// and contains no EDN reader dispatch (`\`, `^`) that Logseq's reader would split.
fn reads_as_macro_symbol(candidate: &str, expected: &str) -> bool {
    !candidate.contains(['\\', '^'])
        && matches!(
            tine_base::edn::macro_form_at(candidate, 0),
            Ok(form)
                if form.span == (0..candidate.len())
                    && matches!(form.leaf, Some(tine_base::edn::Edn::Symbol(_)))
                    && crate::og::collection_name(candidate, &form).is_some_and(|(name, _)| name == expected)
        )
}

/// Respell the operand of an authored page selector in its existing family.
/// The caller supplies `to` written as a tag (`tag`), for a tag operand.
/// Reads only the candidate operand through the EDN reader, with no I/O.
pub fn respell_page_operand(family: FormFamily, token: &str, to: &str, tag: &str) -> String {
    if family == FormFamily::Tql {
        sql_string(to)
    } else if token.starts_with("\"[[") {
        quote_str(&format!("[[{to}]]"))
    } else if token.starts_with("[[") {
        format!("[[{to}]]")
    } else if let Some(name) = (token.strip_prefix("#tag"))
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map(str::trim_start)
        .filter(|_| reads_as_macro_symbol(to, to))
    {
        // Logseq's written-out reader tag, `#tag Old`: only its name changes.
        format!("{}{to}", &token[..token.len() - name.len()])
    } else if token.starts_with('#') {
        // A query reads fewer characters in a bare tag than a line of text does.
        let whole = |(range, name): &(_, String)| *range == (0..tag.len()) && name == to;
        let read = crate::og::page_name_arguments(tag, &JournalFormat::default());
        if reads_as_macro_symbol(tag, to) && matches!(&read[..], [one] if whole(one)) {
            tag.to_owned()
        } else {
            format!("#[[{to}]]")
        }
    } else if token.starts_with('"') || needs_quote(to) || !reads_as_macro_symbol(to, to) {
        quote_str(to)
    } else {
        to.to_string()
    }
}

/// **The OG query as Tine's dialect must spell it (D-18, GH #422).** An OG
/// source's dropped bare `(task)` / `(priority)` ([`Filter::is_dropped_clause`])
/// adds no condition, but TQL reads `task in ()` literally as an empty set. So
/// a crossing to TQL leaves the dropped clauses out, by OG's own structural
/// rule ([`Filter::without_og_dropped_clauses`]; `Off` subtrees stay, I-4); the
/// remaining clauses mean exactly
/// what they meant. A tree with nothing left is the builder's blank slate
/// ([`Filter::True`]), as an empty OG query crossing already is. Any other
/// source prints as it is.
fn tql_reading(query: &Query) -> std::borrow::Cow<'_, Query> {
    if !matches!(query.source, Source::Og { .. }) {
        return std::borrow::Cow::Borrowed(query);
    }
    let filter = query
        .filter
        .without_og_dropped_clauses()
        .unwrap_or(Filter::True);
    if filter == query.filter {
        return std::borrow::Cow::Borrowed(query);
    }
    std::borrow::Cow::Owned(Query {
        filter,
        ..query.clone()
    })
}

/// The source-preserving argument: `source.original` plus the changed options
/// map, once. It deliberately does not consult `og_expressible` and does not
/// re-lower the IR — title editing is not a filter conversion (§4.3.1).
fn preserved_form(query: &Query, dialect: PrintDialect) -> Result<String, Diagnostic> {
    let matches = matches!(
        (&query.source, dialect),
        (Source::Og { .. }, PrintDialect::Og)
            | (Source::Tql { .. }, PrintDialect::TqlMacro)
            | (Source::Advanced { .. }, PrintDialect::AdvancedMacro)
    );
    if !matches {
        return Err(Diagnostic::new(
            DiagnosticKind::NotApplicable,
            "preserving the authored form needs a query read from that macro dialect",
        ));
    }
    let original = query.source.original().expect("matched a source variant");
    Ok(with_options(
        original.to_string(),
        query.source.og_options(),
    ))
}

/// Append the opaque options map ONCE, verbatim (§4.3, Y2). It is the author's
/// text, not something a printer re-derives (I-4).
fn with_options(form: String, options: &str) -> String {
    if options.is_empty() {
        return form;
    }
    if form.is_empty() {
        return options.to_string();
    }
    format!("{form} {options}")
}

/// **The persisted TQL macro form (X1).** One line, because the document parser
/// does not carry a macro across a line break — measured, not assumed.
///
/// It ALWAYS starts with `@block` or `@page`. That is not decoration: a macro
/// argument beginning with a page reference takes the document parser's other
/// argument alternative, so `{{tine-query [[a]] and task = 'TODO'}}` is not a
/// macro at all while the anchored form is (§4.3.1, measured in both Markdown
/// and Org). ` and <filter>` follows unless the filter is exactly `True`, when
/// the anchor alone says the same thing. Every `Off` prints inline as `off(…)`;
/// the `-- ` layout is the pane's, not the document's. A page-reference operand
/// after a comma (`any(children, [[a]])`) is spelled in parentheses
/// ([`macro_text::guard_page_ref_arguments`]): the parser would otherwise read
/// `[[a]])` as a malformed argument and the save would be refused.
fn print_tql_macro(query: &Query, fits: &dyn Fn(&str) -> bool) -> String {
    let anchor = match query.anchor {
        Anchor::Block => "@block",
        Anchor::Page => "@page",
    };
    let filter = tql_filter(query, fits);
    if tql_root_is_true(&filter) {
        return anchor.to_string();
    }
    macro_text::guard_page_ref_arguments(&format!("{anchor} and {}", tql_expr(&filter, Prec::Or)))
}

/// The filter as TQL spells it under the query's anchor. A `page` hop from a
/// block row is the row itself at `@page` ([`super::og::rebase_to_page`]),
/// and `@page` accepts only the bare page attribute (`name`, not
/// `page.name`): Pages and blocks prints a block query under `@page` to read
/// its page family, as does the builder's Find switch (GH #619 c6).
///
/// Its refused conditions hold the text they are written as: `fits` says
/// whether typed text can stand in the form that is printed.
fn tql_filter(query: &Query, fits: &dyn Fn(&str) -> bool) -> Filter {
    let mut filter = match query.anchor {
        Anchor::Block => query.filter.clone(),
        Anchor::Page => super::og::rebase_to_page(query.filter.clone()),
    };
    let row = Scope::of(query.anchor);
    let read_about = match &query.source {
        Source::Tql { original, .. } => Scope::of(take_anchor(original).0),
        _ => row,
    };
    let stands = |text: &str, kind: DiagnosticKind, scope: Scope| {
        fits(text)
            && match read_condition(text, scope) {
                Some(Filter::Raw {
                    text: t, kind: k, ..
                }) if t == text && k == kind => true,
                // It did not apply to the row the query was about before. On its
                // own row it is read, and what is read has no place for a note.
                Some(_) => {
                    kind == DiagnosticKind::NotApplicable
                        && scope == row
                        && row != read_about
                        && !has_note(text)
                }
                None => false,
            }
    };
    spell_refused(&mut filter, row, &stands);
    filter
}

/// Turns the text of each refused condition into its spelling: as it was typed
/// where it `stands`, else the capsule that keeps it (§4.3.2).
fn spell_refused(
    filter: &mut Filter,
    scope: Scope,
    stands: &dyn Fn(&str, DiagnosticKind, Scope) -> bool,
) {
    match filter {
        Filter::And { items } | Filter::Or { items } => {
            for item in items {
                spell_refused(item, scope, stands);
            }
        }
        Filter::Not { inner } | Filter::Off { inner } => spell_refused(inner, scope, stands),
        Filter::Leaf { leaf } => match leaf {
            Leaf::Rel { rel, pred, .. } => spell_refused(pred, Scope::within(*rel), stands),
            Leaf::Near { seeds, .. } => spell_refused(seeds, Scope::Page, stands),
            Leaf::Attr { .. } | Leaf::Exists { .. } => {}
        },
        Filter::Raw { text, kind, .. } => {
            if !stands(text, *kind, scope) {
                *text = capsule(text, *kind);
            }
        }
        Filter::True | Filter::False => {}
    }
}

// ---------------------------------------------------------------------------
// IR → TQL
// ---------------------------------------------------------------------------

/// Binding strength, so the printer parenthesizes exactly where SQL needs it.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Prec {
    Or,
    And,
    Not,
    Atom,
}

pub fn print_tql(query: &Query) -> String {
    // Print the editable tree itself. `Query::normalized()` is appropriate for
    // semantic comparison and OG's simplified form, but it flattens an explicit
    // same-kind child group that the sheet must recover after save.
    let anchor = match query.anchor {
        Anchor::Block => "",
        Anchor::Page => "@page",
    };
    let filter = tql_filter(query, &|_| true);
    if tql_root_is_true(&filter) {
        return if anchor.is_empty() {
            "@block".to_string()
        } else {
            anchor.to_string()
        };
    }
    let body = if root_operands(&filter).iter().any(contains_off) {
        print_tql_layered(&filter)
    } else {
        tql_expr(&filter, Prec::Or)
    };
    if anchor.is_empty() {
        body
    } else if body.starts_with("--") || body.contains('\n') {
        format!("{anchor}\nand {body}")
    } else {
        format!("{anchor} and {body}")
    }
}

/// The root's operands: an `And`/`Or` contributes its children, anything else
/// is itself one operand.
fn root_operands(filter: &Filter) -> Vec<&Filter> {
    match filter {
        Filter::And { items } | Filter::Or { items } => items.iter().collect(),
        other => vec![other],
    }
}

fn tql_root_is_true(filter: &Filter) -> bool {
    matches!(filter, Filter::True) || matches!(filter, Filter::And { items } if items.is_empty())
}

fn contains_off(filter: &&Filter) -> bool {
    matches!(filter, Filter::Off { .. })
}

/// K10: one root operand per line, connector-leading, a root `Off` operand's
/// lines prefixed `-- `, and a bare `--` between two consecutive root `Off`
/// siblings so the pre-pass reads them back as two nodes (N2).
fn print_tql_layered(filter: &Filter) -> String {
    let (connector, parent) = match filter {
        Filter::Or { .. } => ("or ", Prec::Or),
        _ => ("and ", Prec::And),
    };
    let operands = root_operands(filter);
    let mut lines: Vec<String> = Vec::new();
    let mut previous_was_off = false;
    for (index, operand) in operands.iter().enumerate() {
        let lead = if index == 0 { "" } else { connector };
        match operand {
            Filter::Off { inner } => {
                if previous_was_off {
                    lines.push("--".to_string());
                }
                let text = tql_expr(off_content(inner), Prec::And);
                // `-- ` reaches to the end of the line, a string may go on, and
                // a note in the line would be about the whole line.
                previous_was_off = !text.contains('\n') && !has_note(&text);
                lines.push(if previous_was_off {
                    format!("-- {lead}{text}")
                } else {
                    format!("{lead}off({text})")
                });
            }
            other => {
                lines.push(format!("{lead}{}", tql_group_item(other, parent)));
                previous_was_off = false;
            }
        }
    }
    lines.join("\n")
}

fn parens(text: String, needed: bool) -> String {
    if needed {
        format!("({text})")
    } else {
        text
    }
}

/// Keep a same-operator child visibly parenthesized. Precedence alone cannot
/// distinguish `a and (b and c)` from `a and b and c`, but the sheet can: the
/// former is a nested authored group and the latter is three siblings.
fn tql_group_item(filter: &Filter, parent: Prec) -> String {
    let text = tql_expr(filter, parent);
    let same_group = match parent {
        Prec::And => matches!(filter, Filter::And { .. }),
        Prec::Or => matches!(filter, Filter::Or { .. }),
        Prec::Not | Prec::Atom => false,
    };
    parens(text, same_group)
}

// Repeated disabling has one persisted representation. Keep this narrow
// canonicalization separate from boolean group structure, which is editable.
fn off_content(mut filter: &Filter) -> &Filter {
    while let Filter::Off { inner } = filter {
        filter = inner;
    }
    filter
}

fn tql_expr(filter: &Filter, context: Prec) -> String {
    match filter {
        Filter::True => "true".to_string(),
        Filter::False => "false".to_string(),
        // Spelled by `spell_refused`, and in brackets where the text reads as
        // something else without them: a note could switch its line off, and
        // `value` has the trouble behind `not` that is told below.
        Filter::Raw { text, .. } => {
            let (_, first) = Scan::new(text).next_token(0);
            let negated_value = context == Prec::Not && first.eq_ignore_ascii_case("value");
            parens(text.clone(), text.starts_with("--") || negated_value)
        }
        // Below the root every `Off` prints inline as the function form, which
        // is legal TQL (§4.2.3) and is what the parser reads back.
        Filter::Off { inner } => format!("off({})", tql_expr(off_content(inner), Prec::Or)),
        Filter::Not { inner } => {
            // sqlparser 0.62 reads `not value between …` / `not value in (…)`
            // as a parse error, so a negated atom test keeps its parentheses.
            let operand = match inner.as_ref() {
                Filter::Leaf {
                    leaf:
                        Leaf::Attr {
                            attr: Attr::Value, ..
                        },
                } => format!("({})", tql_expr(inner, Prec::Or)),
                other => tql_expr(other, Prec::Not),
            };
            parens(format!("not {operand}"), context > Prec::Not)
        }
        Filter::And { items } => {
            if items.is_empty() {
                return "true".to_string();
            }
            let text = items
                .iter()
                .map(|item| tql_group_item(item, Prec::And))
                .collect::<Vec<_>>()
                .join(" and ");
            parens(text, context > Prec::And)
        }
        Filter::Or { items } => {
            if items.is_empty() {
                return "false".to_string();
            }
            let text = items
                .iter()
                .map(|item| tql_group_item(item, Prec::Or))
                .collect::<Vec<_>>()
                .join(" or ");
            parens(text, context > Prec::Or)
        }
        Filter::Leaf { leaf } => tql_leaf(leaf, false),
    }
}

/// `through_page` is set while printing the predicate of a `page` hop: the
/// spellings differ (`name` → `page.name`, `prop` → `page_prop`).
fn tql_leaf(leaf: &Leaf, through_page: bool) -> String {
    match leaf {
        Leaf::Attr { attr, op, value } => {
            let name = tql_attr_name(*attr, through_page);
            tql_comparison(&name, *op, value)
        }
        Leaf::Rel { rel, quant, pred } => tql_rel(*rel, *quant, pred, through_page),
        Leaf::Near { seeds, k, dir } => {
            // The canonical form (docs/contracts/tql-links-near.md): the
            // default direction is not printed.
            let mut text = format!("near({}, {k}", tql_expr(seeds, Prec::Or));
            if *dir != crate::ir::NearDir::Both {
                text.push_str(&format!(", {}", sql_string(dir.tql_name())));
            }
            text.push(')');
            text
        }
        Leaf::Exists { .. } => "exists(…)".into(),
    }
}

fn tql_rel(rel: Rel, quant: Quant, pred: &Filter, through_page: bool) -> String {
    match rel {
        Rel::Page => match pred {
            Filter::Leaf { leaf } => tql_leaf(leaf, true),
            other => tql_expr(other, Prec::Atom),
        },
        Rel::Refs => match pred.ref_name() {
            Some(name) => crate::tql_scan::page_ref(&name),
            None => format!("any(refs, {})", tql_expr(pred, Prec::Or)),
        },
        Rel::DirectRefs => match pred.ref_name() {
            Some(name) if quant == Quant::Any => format!("direct_ref({})", sql_string(&name)),
            _ => format!(
                "{}(direct_refs, {})",
                quant_name(quant),
                tql_expr(pred, Prec::Or)
            ),
        },
        Rel::Tags => match pred.ref_name() {
            Some(name) => format!("tag({})", sql_string(&name)),
            None => format!("any(tags, {})", tql_expr(pred, Prec::Or)),
        },
        Rel::Props => tql_props(quant, pred, through_page),
        Rel::Children
        | Rel::Parent
        | Rel::Ancestors
        | Rel::Descendants
        | Rel::Blocks
        | Rel::Links
        | Rel::LinkedBy => format!(
            "{}({}, {})",
            quant_name(quant),
            rel.tql_name(),
            tql_expr(pred, Prec::Or)
        ),
    }
}

fn quant_name(quant: Quant) -> &'static str {
    match quant {
        Quant::Any => "any",
        Quant::Every => "every",
        Quant::None => "none",
    }
}

fn tql_props(quant: Quant, pred: &Filter, through_page: bool) -> String {
    let Some(key) = pred.props_key() else {
        return format!("{}(props, {})", quant_name(quant), tql_expr(pred, Prec::Or));
    };
    let call = if through_page { "page_prop" } else { "prop" };
    let spelled = format!("{call}({})", sql_string(&key));
    let atom = pred.props_atom_test();
    let shorthand = atom.as_ref().and_then(shorthand_comparison);
    match (quant, &atom, shorthand) {
        (Quant::Any, None, _) => format!("{spelled} is not null"),
        (Quant::None, None, _) => format!("{spelled} is null"),
        (quant, None, _) => format!("{}({spelled}, true)", quant_name(quant)),
        (Quant::Any, Some(atom), _) if blank_test(atom) => format!("{spelled} = ''"),
        (Quant::Any, Some(atom), Some((op, value))) => {
            // A `tags` property whose only test is an equality is the page's
            // tag: the shorter spelling reads back as the same leaf.
            if through_page && key == "tags" {
                if let Some(tag) = single_value_equality(atom) {
                    return format!("page_tag({})", sql_string(&tag));
                }
            }
            tql_comparison(&spelled, op, value)
        }
        // Every other atom test keeps its quantifier: `prop('k') > 1 and
        // prop('k') < 5` would read back as two independent `any` leaves, and
        // `not prop('k') = 'a'` as `not any(…)` (og C3 L02, I-4).
        (quant, Some(atom), _) => format!(
            "{}({spelled}, {})",
            quant_name(quant),
            tql_expr(atom, Prec::Or)
        ),
    }
}

/// The one atom-test shape the `prop('k') op v` shorthand reads back as: a
/// single `value` comparison whose `prop(...)` spelling is not claimed by a
/// property form (`= ''` is IsBlank, `is [not] null` is key presence).
fn shorthand_comparison(atom: &Filter) -> Option<(CmpOp, &Value)> {
    let Filter::Leaf {
        leaf:
            Leaf::Attr {
                attr: Attr::Value,
                op,
                value,
            },
    } = atom
    else {
        return None;
    };
    match op {
        CmpOp::IsSet | CmpOp::IsNotSet | CmpOp::IsBlank => None,
        CmpOp::Eq if *value == Value::text("") => None,
        _ => Some((*op, value)),
    }
}

fn blank_test(atom: &Filter) -> bool {
    matches!(
        atom,
        Filter::Leaf {
            leaf: Leaf::Attr {
                attr: Attr::AtomCount,
                op: CmpOp::Eq,
                value: Value::Number { number },
            },
        } if *number == 0.0
    )
}

fn single_value_equality(atom: &Filter) -> Option<String> {
    match atom {
        Filter::Leaf {
            leaf:
                Leaf::Attr {
                    attr: Attr::Value,
                    op: CmpOp::Eq,
                    value: Value::Text { text },
                },
        } => Some(text.clone()),
        _ => None,
    }
}

fn tql_attr_name(attr: Attr, through_page: bool) -> String {
    let bare = attr.tql_name();
    let page_row = matches!(
        attr,
        Attr::Name | Attr::Journal | Attr::Day | Attr::Namespace | Attr::UsedAsTag
    );
    if through_page && page_row {
        format!("page.{bare}")
    } else {
        bare.to_string()
    }
}

fn tql_comparison(subject: &str, op: CmpOp, value: &Value) -> String {
    match op {
        CmpOp::IsSet => format!("{subject} is not null"),
        CmpOp::IsNotSet => format!("{subject} is null"),
        CmpOp::IsBlank => format!("{subject} = ''"),
        CmpOp::Between => match value {
            Value::List { items } if items.len() == 2 => format!(
                "{subject} between {} and {}",
                tql_value(&items[0]),
                tql_value(&items[1])
            ),
            other => format!("{subject} between {}", tql_value(other)),
        },
        CmpOp::In | CmpOp::NotIn => {
            let spelled = if op == CmpOp::In { "in" } else { "not in" };
            match value {
                Value::List { items } => format!(
                    "{subject} {spelled} ({})",
                    items.iter().map(tql_value).collect::<Vec<_>>().join(", ")
                ),
                other => format!("{subject} {spelled} ({})", tql_value(other)),
            }
        }
        CmpOp::StartsWith => match value {
            Value::Text { text } => format!(
                "{subject} like {}",
                sql_string(&format!("{}%", crate::text::escape_like_literal(text)))
            ),
            other => format!("{subject} like {}", tql_value(other)),
        },
        CmpOp::Like => format!("{subject} like {}", tql_value(value)),
        CmpOp::Match => format!("{subject} match {}", tql_value(value)),
        // `content regexp '…'` (§4.2.3): the TQL spelling of the legacy
        // `(content-regex …)` head, which parses back to the same leaf.
        CmpOp::Regex => format!("{subject} regexp {}", tql_value(value)),
        CmpOp::Eq => format!("{subject} = {}", tql_value(value)),
        CmpOp::NotEq => format!("{subject} != {}", tql_value(value)),
        CmpOp::Lt => format!("{subject} < {}", tql_value(value)),
        CmpOp::Le => format!("{subject} <= {}", tql_value(value)),
        CmpOp::Gt => format!("{subject} > {}", tql_value(value)),
        CmpOp::Ge => format!("{subject} >= {}", tql_value(value)),
    }
}

fn tql_value(value: &Value) -> String {
    match value {
        Value::Text { text } => sql_string(text),
        Value::Number { number } => crate::ir::format_number(*number),
        // `today` is a vocabulary identifier; every other relative or absolute
        // date is a quoted literal (§4.2.1).
        Value::Date { literal } if literal.eq_ignore_ascii_case("today") => "today".to_string(),
        Value::Date { literal } => sql_string(literal),
        Value::Bool { value } => value.to_string(),
        Value::List { items } => format!(
            "({})",
            items.iter().map(tql_value).collect::<Vec<_>>().join(", ")
        ),
        Value::None => "null".to_string(),
    }
}

pub fn sql_string(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

// ---------------------------------------------------------------------------
// IR → OG DSL
// ---------------------------------------------------------------------------

/// Whether the OG DSL can say this query — the precondition of the OG printer
/// and of the Q3 "save as `{{query}}`" policy.
pub fn og_expressible(query: &Query, view: &ViewSettings, format: &JournalFormat) -> bool {
    og_form(query, format).is_some() && og_view(view).is_some()
}

fn print_og(
    query: &Query,
    view: &ViewSettings,
    has_options: bool,
    format: &JournalFormat,
) -> Result<String, Diagnostic> {
    let not_applicable = |what: &str| {
        Err(Diagnostic::new(
            DiagnosticKind::NotApplicable,
            format!("the OG query syntax cannot express {what}"),
        ))
    };
    let Some(form) = og_form(query, format) else {
        return not_applicable("this filter");
    };
    let Some(directives) = og_view(view) else {
        return not_applicable("this view");
    };
    let mut out = form;
    // mldoc's macro grammar takes a leading-page-reference argument alternative,
    // so an argument that STARTS with `[[` and carries ANYTHING after it comes
    // back as plain text rather than a `Macro` node — a view directive is enough,
    // an options map is not required. Measured on mldoc 1.5.7 and lsdoc, in both
    // Markdown and Org. A single-child `and` is the same query (OG's own
    // `simplify-query` collapses it) and IS read back, so wrap rather than refuse:
    // `recognizable_macro` would otherwise reject a form the author may write.
    // Only when something follows — a bare `[[a]]` is already a macro, and
    // rewriting it would churn every such block on its next save. `#tag` takes a
    // different alternative and is unaffected.
    if out.starts_with("[[") && (has_options || !directives.is_empty()) {
        out = format!("(and {out})");
    }
    for directive in directives {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&directive);
    }
    // The options map is NOT appended here: `with_options` in `query_print` is
    // the one appender for every macro dialect (§4.3, Y2), so a map cannot be
    // emitted twice by two printers that each thought they owned it.
    Ok(out)
}

/// `toDsl`'s root rule: a single-child `and` simplifies to the child, matching
/// OG `simplify-query`; an empty root is the empty string.
fn og_form(query: &Query, format: &JournalFormat) -> Option<String> {
    // Print the editable tree itself. `Query::normalized()` is the execution
    // equivalence form and deliberately flattens authored same-kind groups.
    let filter = &query.filter;
    // `@page` is OG's `blocks?` rule reading false — the anchor is implied by
    // the heads, so a page-anchored filter is printable exactly when every one
    // of its leaves is a page-row head.
    let form = match filter {
        Filter::True => Some(String::new()),
        Filter::And { items } if items.is_empty() => Some(String::new()),
        Filter::And { items } if items.len() == 1 => og_clause(&items[0], query.anchor, format),
        other => og_clause(other, query.anchor, format),
    }?;
    // The OG dialect carries no anchor of its own: OG's `blocks?` rule infers it
    // from the form (`query_dsl.cljs:build-query`). A form that would read back
    // under the OTHER anchor is not expressible in OG -- the builder's
    // "Find: blocks" on an empty query printed `{{query }}`, which reads back as
    // pages, so the choice vanished (#615/#619). Such a query is saved in the
    // anchor-carrying `{{tine-query}}` dialect instead.
    //
    // The same re-read guards the MEANING, not only the anchor: a form that
    // reads back as a different normalized filter is refused (the builder then
    // saves TQL) rather than saved as another query. Print-side bugs of that
    // shape (`page-property` printed as `property`, og lane qfix #2) become a
    // refusal instead of a silent meaning change; the generated 760-form test in
    // `print_tests.rs` pins that no ordinary form is refused by it.
    let (reread, _) = super::og::parse_og(&form, tine_config::date::JournalDate::today(), format);
    (reread.anchor == query.anchor && reread.normalized().filter == query.normalized().filter)
        .then_some(form)
}

fn og_clause(filter: &Filter, anchor: Anchor, format: &JournalFormat) -> Option<String> {
    match filter {
        // OG has no boolean literal and an empty nested group is one. The root
        // empty `And` is handled as the historical empty query in `og_form`.
        Filter::And { items } | Filter::Or { items } if items.is_empty() => None,
        Filter::And { items } | Filter::Or { items } => {
            let head = if matches!(filter, Filter::And { .. }) {
                "and"
            } else {
                "or"
            };
            let kids = items
                .iter()
                .map(|item| og_clause(item, anchor, format))
                .collect::<Option<Vec<_>>>()?;
            Some(format!("({head} {})", kids.join(" ")))
        }
        Filter::Not { inner } => Some(format!("(not {})", og_clause(inner, anchor, format)?)),
        Filter::Leaf { leaf } => og_leaf(leaf, anchor, false, format),
        // The author's own text; the re-read in `og_form` refuses text that is
        // not such a part of this language (a TQL capsule).
        Filter::Raw { text, .. } => Some(text.clone()),
        // `Off`, `True` and `False` have no OG spelling: OG has no disabled
        // node and no boolean literal.
        _ => None,
    }
}

fn og_leaf(
    leaf: &Leaf,
    anchor: Anchor,
    through_page: bool,
    format: &JournalFormat,
) -> Option<String> {
    match leaf {
        Leaf::Attr { attr, op, value } => og_attr(
            *attr,
            *op,
            value,
            through_page || anchor == Anchor::Page,
            format,
        ),
        Leaf::Rel { rel, quant, pred } => og_rel(*rel, *quant, pred, anchor, through_page, format),
        // Tine-only (docs/contracts/tql-links-near.md): OG's DSL has no link
        // traversal, so a query using one saves as `{{tine-query}}`.
        Leaf::Near { .. } | Leaf::Exists { .. } => None,
    }
}

/// **The Tine-only heads are deliberately absent (§3.3 B4).** `(scheduled)`,
/// `(deadline)`, `(search …)` and `(content-regex …)` are heads Tine's OG-syntax
/// PARSER accepts so existing files keep working; the printer never emits them,
/// because a `{{query}}` block containing one would not mean the same thing in
/// OG. An edited presence leaf is persisted as `{{tine-query …}}` in TQL, and an
/// untouched block stays byte-stable (I-4).
fn og_attr(
    attr: Attr,
    op: CmpOp,
    value: &Value,
    on_page: bool,
    format: &JournalFormat,
) -> Option<String> {
    match (attr, op) {
        (Attr::Content, CmpOp::Like) => {
            // `(content-like)` does not exist: a bare string IS the substring
            // test, and only the `%x%` shape is that test. The unescaping is
            // The shared LIKE encoder's inverse, never a second copy of it.
            let Value::Text { text } = value else {
                return None;
            };
            crate::og::plain_like_substring(text).map(|plain| quote_str(&plain))
        }
        (Attr::Task, CmpOp::In) => Some(og_words("task", list_of(value)?)),
        (Attr::Priority, CmpOp::In) => Some(og_words("priority", list_of(value)?)),
        // OG build-between-three-arg accepts timestamp properties only;
        // scheduled/deadline return nil, so these windows must save as TQL.
        (Attr::Scheduled | Attr::Deadline, CmpOp::Between) => None,
        (Attr::CreatedAt, CmpOp::Between) => og_timestamp_between("created-at", value, format),
        (Attr::LastModifiedAt, CmpOp::Between) => {
            og_timestamp_between("last-modified-at", value, format)
        }
        (Attr::Day, CmpOp::Between) if on_page => og_between("journal", value, format),
        (Attr::Journal, CmpOp::Eq) if on_page && *value == (Value::Bool { value: true }) => {
            Some("(journal)".to_string())
        }
        (Attr::UsedAsTag, CmpOp::Eq) if on_page && *value == (Value::Bool { value: true }) => {
            Some("(all-page-tags)".to_string())
        }
        (Attr::Name, CmpOp::Eq) if on_page => Some(format!("(page {})", word(text_of(value)?))),
        // OG's simple-query `(namespace x)` is the IMMEDIATE-parent rule
        // (rules.cljc:124-127). The recursive prefix form (`Name StartsWith "x/"`,
        // what an advanced `(namespace ?p "x")` lowers to) has no DSL spelling,
        // so printing it as `(namespace x)` would change its meaning: refuse.
        (Attr::Namespace, CmpOp::Eq) if on_page => {
            Some(format!("(namespace {})", word(text_of(value)?)))
        }
        _ => None,
    }
}

/// `through_page` is `true` below a `Rel::Page`: the leaf is then about the
/// block's PAGE even when the query is block-anchored, which is what
/// `page-property` means (`(and (task TODO) (page-property k v))` is
/// `Rel::Page(Rel::Props …)`). Reading only the anchor printed it as the block
/// `property` head, so a saved edit changed the query's meaning.
fn og_rel(
    rel: Rel,
    quant: Quant,
    pred: &Filter,
    anchor: Anchor,
    through_page: bool,
    format: &JournalFormat,
) -> Option<String> {
    if quant != Quant::Any {
        return None;
    }
    match rel {
        Rel::Refs => Some(format!("[[{}]]", pred.ref_name()?)),
        Rel::Page => match pred {
            Filter::Leaf { leaf } => og_leaf(leaf, anchor, true, format),
            _ => None,
        },
        Rel::Props => og_props(pred, through_page || anchor == Anchor::Page),
        // Inline tags and structural block relations are Tine-only:
        // OG's simple-query DSL has no head for any of them.
        Rel::DirectRefs
        | Rel::Tags
        | Rel::Children
        | Rel::Parent
        | Rel::Ancestors
        | Rel::Descendants
        | Rel::Blocks
        | Rel::Links
        | Rel::LinkedBy => None,
    }
}

fn og_props(pred: &Filter, on_page: bool) -> Option<String> {
    let key = pred.props_key()?;
    let head = if on_page { "page-property" } else { "property" };
    match pred.props_atom_test() {
        None => Some(format!("({head} {})", word(&key))),
        Some(atom) => {
            // `(page-tags …)` is the page's `tags` property with a set test.
            if on_page && key == "tags" {
                if let Filter::Leaf {
                    leaf:
                        Leaf::Attr {
                            attr: Attr::Value,
                            op: CmpOp::In,
                            value,
                        },
                } = &atom
                {
                    let tags = list_of(value)?;
                    return Some(format!("(page-tags {})", tags.join(" ")));
                }
            }
            let Filter::Leaf {
                leaf:
                    Leaf::Attr {
                        attr: Attr::Value,
                        op: CmpOp::Eq,
                        value,
                    },
            } = &atom
            else {
                return None;
            };
            Some(format!("({head} {} {})", word(&key), word(text_of(value)?)))
        }
    }
}

fn og_words(head: &str, items: Vec<String>) -> String {
    if items.is_empty() {
        format!("({head})")
    } else {
        format!("({head} {})", items.join(" "))
    }
}

fn og_between(field: &str, value: &Value, format: &JournalFormat) -> Option<String> {
    let Value::List { items } = value else {
        return None;
    };
    let [low, high] = items.as_slice() else {
        return None;
    };
    let field = if field == "journal" {
        String::new()
    } else {
        format!("{field} ")
    };
    Some(format!(
        "(between {field}{} {})",
        date_bound(low, format)?,
        date_bound(high, format)?
    ))
}

/// `(between created-at START END)`: always the four-token form, since the OG
/// reader only knows a timestamp range with its field named.
fn og_timestamp_between(field: &str, value: &Value, format: &JournalFormat) -> Option<String> {
    let Value::List { items } = value else {
        return None;
    };
    let [low, high] = items.as_slice() else {
        return None;
    };
    let bound = |value: &Value| -> Option<String> {
        let Value::Date { literal } = value else {
            return None;
        };
        let text = literal.trim();
        if !crate::is_timestamp_token(text, format) {
            return None;
        }
        // A journal title is the one shape that needs its brackets back.
        Some(
            if is_bare_date_token(text, format) || !crate::date_token::is_date_token(text, format) {
                text.to_string()
            } else {
                format!("[[{text}]]")
            },
        )
    };
    Some(format!(
        "(between {field} {} {})",
        bound(low)?,
        bound(high)?
    ))
}

/// A bound that resolves on its own is bare; a journal page title is wrapped in
/// `[[ ]]`. Read back by `og`'s `between` parser, which is what defines the
/// distinction now that the frontend's `dateBound` is gone.
fn date_bound(value: &Value, format: &JournalFormat) -> Option<String> {
    let Value::Date { literal } = value else {
        return None;
    };
    let text = literal.trim();
    Some(if is_bare_date_token(text, format) {
        text.to_string()
    } else {
        format!("[[{text}]]")
    })
}

/// Whether `text` prints bare (relative token or stem accepted by `format`);
/// journal page titles and non-date literals are wrapped in `[[ ]]`.
fn is_bare_date_token(text: &str, format: &JournalFormat) -> bool {
    tine_config::date::RelativeDate::parse(text).is_some()
        || (tine_config::date::JournalDate::from_file_stem(text).is_some()
            && format.parse_written(text).is_some())
}

/// A DSL double-quoted string with `\` and `"` escaped, so a value containing a
/// quote round-trips through `og::read_string`.
pub(crate) fn quote_str(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Quote when the value cannot be a bare word — the complement of what
/// `og::read_string` accepts unquoted.
fn needs_quote(text: &str) -> bool {
    text.is_empty()
        || text
            .chars()
            .any(|ch| ch.is_whitespace() || matches!(ch, '(' | ')' | '"'))
}

/// `text` as one OG DSL word: bare when the reader keeps it whole, else an
/// EDN string.
pub fn word(text: &str) -> String {
    if needs_quote(text) {
        quote_str(text)
    } else {
        text.to_string()
    }
}

fn text_of(value: &Value) -> Option<&str> {
    match value {
        Value::Text { text } => Some(text),
        _ => None,
    }
}

fn list_of(value: &Value) -> Option<Vec<String>> {
    let Value::List { items } = value else {
        return None;
    };
    items
        .iter()
        .map(|item| text_of(item).map(str::to_string))
        .collect()
}

/// The view directives OG can carry, in `toDsl`'s order. `None` means the view
/// has something OG cannot say, which is exactly one thing: more than one sort
/// key. A COLUMN SET was never part of that answer — the code below has only
/// ever returned `None` for `view.sort.len() > 1`, and columns have no OG text
/// spelling at all in either direction (nothing parses one, nothing prints
/// one). They live only in block properties, which is why `tine.columns::` can
/// be added without narrowing `og_expressible` (P5A, F1).
fn og_view(view: &ViewSettings) -> Option<Vec<String>> {
    if view.sort.len() > 1 {
        return None;
    }
    let mut out = Vec::new();
    if let Some((field, dir)) = view.sort.first() {
        let dir = match dir {
            SortDir::Asc => "asc",
            SortDir::Desc => "desc",
        };
        out.push(format!("(sort-by {} {dir})", word(field.as_str())));
    }
    if let Some(sample) = view.sample {
        out.push(format!("(sample {sample})"));
    }
    // **Aggregates and `group-by` are NOT re-emitted (§4.3 "Directive migration",
    // Q15).** They live in `tine.col-aggregates::` / `tine.group-by::`, which
    // `merge_block_property_view` reads with absolute precedence over the DSL
    // text. Printing them here as well would put the same view in two places and
    // let the text copy outlive a removal made in the builder. `sort-by` and
    // `sample` keep their text form, because OG itself reads those.
    //
    // This does not narrow `og_view`'s `None` (still only a multi-key sort), so
    // `og_expressible` is unchanged: a query with aggregates stays expressible.
    Some(out)
}

#[cfg(test)]
#[path = "print_tests.rs"]
mod tests;
