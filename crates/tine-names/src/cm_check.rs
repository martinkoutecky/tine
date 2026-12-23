//! The conceptual model's P2 check for a rename or merge (model r6,
//! D-20261116-CM536): what each changed file must read as, computed from how
//! the input read, and the comparison with how the output reads.
//!
//! Translation validation: [`expected`] is a transcription of the Lean
//! `expectedContent` (`cm-cut6k/lean/src/CutObserve.lean`), function by
//! function; every function names its Lean source. It works on observations
//! only and shares no code with the text rewriter or the merge writer; the
//! name-level rules (what a name becomes, the day pin, the key and member
//! spellings) are the single functions in `refs.rs` / `refs_rename.rs` that
//! the writer also uses, so this check does not catch an error in them (the
//! witness-matrix tests do).
//!
//! The interface: [`observe`] or [`observe_parsed`] (a page to [`Content`], given its
//! folder, which its relative links start from), [`expected`],
//! [`matches`], [`expected_path`] and [`skip_file`]. Pure: no I/O, no graph
//! state.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use crate::link::FileLink;
use crate::rename::{propose, QueryMacros, RenameMap, SiteSpec};
use tine_base::format::Format;
use tine_config::FileNameFormat;

mod observe;
pub(crate) use observe::observe_with_readings;
pub use observe::{observe, observe_parsed};

/// Count one step (see `counters::STEPS`).
fn step() {
    #[cfg(test)]
    counters::STEPS.with(|n| n.set(n.get() + 1));
}

/// Lean `SiteKind`, owned by `crate::rename::SiteKind`.
pub type SiteKind = crate::rename::SiteKind;

/// Lean `Context`, the contexts [`observe`] produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Context {
    Ordinary,
    MdTag,
    OrgHeadlineTag,
    SplitLine,
    QueryArg,
    MacroArgument,
}

/// Lean `Site`. `slot` is where the name is written inside `native`; like the
/// Lean `start`/`stop` it is a coordinate, erased before any comparison, and
/// so are `within` and the ranges of `inner`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Site {
    pub kind: SiteKind,
    pub context: Context,
    pub name: String,
    pub native: String,
    pub slot: std::ops::Range<usize>,
    /// Reader-owned nesting and rule, used only for the O7 spelling decision.
    pub nested: bool,
    pub rule: Option<&'static str>,
    /// Written in a property value, which reads its members only: no site
    /// inside a member's name (reader-owned, erased before comparison).
    pub in_property: bool,
    /// For a `Query` site, the macro its token is written in, shared by every
    /// site of that macro, and where the token starts in its argument: whether
    /// a spelling is legal there depends on the whole macro (Lean
    /// `Observations.spell` sees the site; this is the part of the file the
    /// spelling rule reads).
    pub within: Option<(Arc<QueryMacro>, usize)>,
    /// A file label's original parsing context and name run. Like `within`,
    /// this is input to the spelling rule, erased before comparison.
    pub label: Option<Arc<crate::rename::FileLabel>>,
    /// Syntax, and a [`SiteKind::FilePath`]'s whole link, used only for spelling.
    pub org: bool,
    pub file_link: Option<Arc<FileLink>>,
    /// The sites the parser reports inside this one, each with its range in
    /// `native`, in source order: the inner levels of a nested link (the
    /// enclosing name is a site too), the link that spells a tag `#[[x]]`.
    pub inner: Vec<(std::ops::Range<usize>, Site)>,
}

/// The query macro around `Query` sites: its name, its argument as written,
/// and every page-name token in it (where it starts in the argument, its
/// text, the name it reads).
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct QueryMacro {
    pub name: String,
    pub argument: String,
    pub tokens: Vec<(usize, String, String)>,
}

/// One part of a title: Lean `String ⊕ Site`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Text(String),
    Site(Site),
}

/// Lean `Atom`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Atom {
    Text(String),
    Site(Site),
    Title(Site, Vec<Part>),
}

/// Lean `HeaderRole`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeaderRole {
    Title,
    Property,
    Aliases,
    Other,
}

/// Lean `NativeForm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NativeForm {
    Markdown,
    Directive,
    Drawer,
}

/// Lean `Header`, with its key (see [`header_key`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Header {
    pub role: HeaderRole,
    pub form: NativeForm,
    /// The parser's property key, normalized as the parser compares keys
    /// (`tine_base::property_key::fold_property_key`).
    pub key: String,
    pub text: Vec<Atom>,
}

/// Lean `Block`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub depth: usize,
    pub body: Vec<Atom>,
    pub under_header: bool,
}

/// Lean `Content`: one file as the parser reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    pub header: Vec<Header>,
    pub blocks: Vec<Block>,
}

/// Lean `Semantic`: what P2 compares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Semantic {
    pub header: Vec<Header>,
    pub alias_names: Vec<String>,
    pub alias_declarations: usize,
    pub blocks: Vec<Block>,
}

/// The rename every site is checked against: Lean `old` and
/// `Plan.destination` as the rename's one map; an empty map is the plan of a
/// merge that renames nothing (`merge_pages`).
pub struct Rename<'a> {
    map: &'a RenameMap,
    queries: &'a dyn QueryMacros,
    /// Each query macro read so far ([`Self::macro_legal`]), held by its
    /// observation (the `Arc` keeps the address from being reused).
    macros: std::cell::RefCell<HashMap<usize, (Arc<QueryMacro>, bool)>>,
}

impl<'a> Rename<'a> {
    pub fn new(map: &'a RenameMap, queries: &'a dyn QueryMacros) -> Self {
        Self {
            map,
            queries,
            macros: Default::default(),
        }
    }

    /// Whether `q`, with every page-name token whose name the rename maps
    /// respelled, still reads as that macro (the writer's rule: a macro's
    /// tokens follow together or it keeps its bytes, O7). One reading per
    /// macro, however many tokens it holds.
    fn macro_legal(&self, q: &Arc<QueryMacro>) -> bool {
        let key = Arc::as_ptr(q) as usize;
        if let Some((_, legal)) = self.macros.borrow().get(&key) {
            return *legal;
        }
        #[cfg(test)]
        counters::MACRO_READINGS.with(|n| n.set(n.get() + 1));
        let tokens: Vec<(std::ops::Range<usize>, String)> = q
            .tokens
            .iter()
            .map(|(at, native, name)| (*at..*at + native.len(), name.clone()))
            .collect();
        let mut fallback = None;
        let days = (self.map.days())
            .unwrap_or_else(|| fallback.insert(tine_config::date::JournalFormat::default()));
        let legal = crate::rename::propose_query_macro(
            &q.argument,
            &q.argument,
            0,
            &tokens,
            self.map,
            &q.name,
            self.queries,
            days,
        )
        .is_ok();
        self.macros.borrow_mut().insert(key, (Arc::clone(q), legal));
        legal
    }

    /// Lean `nameMap` / `mappedName`: a day stays, else `nsSubst`.
    fn mapped_name<'s>(&'s self, name: &'s str) -> Cow<'s, str> {
        self.map.map_site(name).unwrap_or(Cow::Borrowed(name))
    }

    /// Lean `Date13.target P D [] s`: a day, else the page key.
    fn identity(&self, name: &str) -> Result<tine_config::date::JournalDate, String> {
        self.map
            .days()
            .and_then(|days| days.parse_written(name))
            .ok_or_else(|| crate::page_key(name).into_string())
    }
}

/// What a check is asked about one file the plan keeps (Lean `expectedContent`).
pub enum Expect<'a> {
    /// A file that is neither the merge's source nor its survivor; `skip` is
    /// [`skip_file`].
    File { content: &'a Content, skip: bool },
    /// A merge's survivor, with the source it absorbs.
    Survivor {
        source: &'a Content,
        target: &'a Content,
    },
}

/// A query argument's token respelled for `name`, if its macro, with every
/// token the rename maps respelled, still reads as that macro
/// ([`Rename::macro_legal`], one reading per macro).
fn query_spelling(rename: &Rename, site: &Site, name: &str) -> Option<String> {
    if site.nested || site.context == Context::SplitLine {
        return None;
    }
    let (q, _) = site.within.as_ref()?;
    rename.macro_legal(q).then(|| {
        rename
            .queries
            .respell_operand(&q.name, &site.native, name, &tine_text::tags::tag_for(name))
    })
}

/// Lean `siteResult` (the site only; dispositions are reports, not P2).
/// Delegates every site spelling decision to `tine_names::rename::propose`.
fn site_result(rename: &Rename, skip: bool, s: &Site) -> Site {
    if matches!(s.kind, SiteKind::Task | SiteKind::Priority) || skip {
        return s.clone();
    }
    if let Some(link) = &s.file_link {
        return match rename.map.map_link(link) {
            Some(Ok(to)) => Site {
                slot: 0..to.len(),
                name: to.clone(),
                native: to,
                ..s.clone()
            },
            _ => s.clone(),
        };
    }
    let s = inner_results(rename, s);
    let n = if s.kind == SiteKind::PropertyKey {
        rename
            .map
            .map_property_key(&s.name)
            .unwrap_or(Cow::Borrowed(&s.name))
    } else {
        rename.mapped_name(&s.name)
    };
    if n == s.name {
        return s.into_owned();
    }
    let proposed = if s.kind == SiteKind::Query {
        query_spelling(rename, &s, &n).map(|raw| (n.into_owned(), raw))
    } else {
        let owner_kind = if s.context == Context::OrgHeadlineTag {
            SiteKind::Tag
        } else {
            s.kind
        };
        fn flatten<'a>(site: &'a Site, out: &mut Vec<(&'a str, &'a str)>) {
            // A link's path is no reference (`reads_reference`'s inner names).
            if site.kind != SiteKind::FilePath {
                out.push((&site.name, &site.native));
            }
            for (_, child) in &site.inner {
                flatten(child, out);
            }
        }
        let mut inner = Vec::new();
        if matches!(
            owner_kind,
            SiteKind::Link | SiteKind::MacroArg | SiteKind::PropertyValue | SiteKind::AliasName
        ) {
            // The writer's expectation: the references outside the name.
            let outside =
                (s.inner.iter()).filter(|(r, _)| r.start < s.slot.start || r.end > s.slot.end);
            for (_, child) in outside {
                flatten(child, &mut inner);
            }
        }
        let spec = SiteSpec {
            nested: s.nested,
            split_line: s.context == Context::SplitLine,
            label: s.label.as_deref(),
            inner: &inner,
            ..SiteSpec::new(
                owner_kind,
                &s.native,
                s.slot.clone(),
                s.org,
                s.rule.unwrap_or("explicit_link"),
            )
        };
        propose(&spec, &n).ok().map(|edit| {
            let name = if s.kind == SiteKind::PropertyKey {
                edit.replacement
            } else {
                n.into_owned()
            };
            (name, edit.native)
        })
    };
    match proposed {
        Some((k, raw)) => Site {
            inner: respelled_inner(rename, &s, &k, &raw),
            slot: 0..raw.len(),
            name: k,
            native: raw,
            ..s.into_owned()
        },
        None => s.into_owned(),
    }
}

/// `s` with each site inside it replaced by its [`site_result`]. A site
/// written inside `s`'s name changes the name with it. One pass over
/// `s.native`.
fn inner_results<'s>(rename: &Rename, s: &'s Site) -> Cow<'s, Site> {
    if s.inner.is_empty() {
        return Cow::Borrowed(s);
    }
    let slot = &s.slot;
    let (mut native, mut inner, mut at) = (String::new(), Vec::new(), 0);
    let (mut start, mut end) = (slot.start, slot.end);
    for (r, i) in &s.inner {
        step();
        let t = site_result(rename, false, i);
        native.push_str(&s.native[at..r.start]);
        let from = native.len();
        native.push_str(&t.native);
        // The name's ends move with every change before them.
        let moved = |x: usize| x + t.native.len() - r.len();
        if r.end <= slot.start {
            start = moved(start);
        }
        if r.end <= slot.end {
            end = moved(end);
        }
        inner.push((from..native.len(), t));
        at = r.end;
    }
    native.push_str(&s.native[at..]);
    Cow::Owned(Site {
        native,
        slot: start..end,
        inner,
        ..s.clone()
    })
}

/// The inner sites of `s` respelled as `raw`, naming `name`: in a link or tag
/// whose new name holds a link, those the reader finds in the new text (one
/// parse of it); else, and in a file link's label or anywhere in a property
/// value, those outside the old name.
fn respelled_inner(
    rename: &Rename,
    s: &Site,
    name: &str,
    raw: &str,
) -> Vec<(std::ops::Range<usize>, Site)> {
    let read = || observe::inner_sites(raw, s.org, rename.queries);
    let holds_links = s.label.is_none() && !s.in_property && name.contains("[[");
    match s.kind {
        SiteKind::Link | SiteKind::Tag if holds_links => read(),
        // In a macro argument every level is read as that argument.
        SiteKind::MacroArg if holds_links => {
            let mut sites = read();
            as_macro_argument(&mut sites);
            sites
        }
        _ => (s.inner.iter())
            .filter(|(r, _)| r.start < s.slot.start || r.end > s.slot.end)
            .cloned()
            .collect(),
    }
}

fn as_macro_argument(sites: &mut [(std::ops::Range<usize>, Site)]) {
    for (_, site) in sites {
        site.kind = SiteKind::MacroArg;
        site.context = Context::MacroArgument;
        as_macro_argument(&mut site.inner);
    }
}

/// Lean `compact`: adjacent text atoms merge; an empty text atom goes.
fn compact(text: Vec<Atom>) -> Vec<Atom> {
    let mut out: Vec<Atom> = Vec::with_capacity(text.len());
    for atom in text {
        match (out.last_mut(), atom) {
            (_, Atom::Text(t)) if t.is_empty() => {}
            (Some(Atom::Text(last)), Atom::Text(t)) => last.push_str(&t),
            (_, atom) => out.push(atom),
        }
    }
    out
}

/// Lean `compactParts`.
fn compact_parts(parts: Vec<Part>) -> Vec<Part> {
    compact(parts.into_iter().map(part_atom).collect())
        .into_iter()
        .map(|atom| match atom {
            Atom::Text(t) => Part::Text(t),
            Atom::Site(s) => Part::Site(s),
            Atom::Title(s, _) => Part::Text(s.native),
        })
        .collect()
}

/// Lean `partText`.
fn part_text(part: &Part) -> &str {
    match part {
        Part::Text(t) => t,
        Part::Site(s) => &s.native,
    }
}

/// Lean `partAtom`.
fn part_atom(part: Part) -> Atom {
    match part {
        Part::Text(t) => Atom::Text(t),
        Part::Site(s) => Atom::Site(s),
    }
}

/// Lean `dropParts`: drop the first `n` bytes of the parts.
fn drop_parts(mut n: usize, parts: &[Part]) -> Vec<Part> {
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if n == 0 {
            out.extend_from_slice(&parts[i..]);
            break;
        }
        let text = part_text(part);
        if text.len() <= n {
            n -= text.len();
        } else {
            // Lean `byteString (drop n)`: the prefix ends inside this part.
            out.push(Part::Text(text[n..].to_owned()));
            out.extend_from_slice(&parts[i + 1..]);
            break;
        }
    }
    out
}

/// Lean `titleParts`.
fn title_parts(rename: &Rename, skip: bool, s: &Site, parts: &[Part]) -> Vec<Part> {
    if skip {
        return parts.to_vec();
    }
    // Lean `titlePrefix`: the bytes the old name (or its namespace prefix)
    // occupies in the title's spelling; none for a day or no match.
    let (head, n) = (rename.map.map_prefix(&s.name)).map_or((None, 0), |(to, n)| (Some(to), n));
    let head = head.map(|to| Part::Text(to.to_owned()));
    head.into_iter()
        .chain(drop_parts(n, parts).into_iter().map(|part| match part {
            Part::Text(t) => Part::Text(t),
            Part::Site(t) => Part::Site(site_result(rename, false, &t)),
        }))
        .collect()
}

/// Lean `mapAtom`.
fn map_atom(rename: &Rename, skip: bool, atom: &Atom) -> Atom {
    match atom {
        Atom::Text(t) => Atom::Text(t.clone()),
        Atom::Site(s) => Atom::Site(site_result(rename, skip, s)),
        Atom::Title(s, parts) => {
            let parts = compact_parts(title_parts(rename, skip, s, parts));
            let raw: String = parts.iter().map(part_text).collect();
            let whole = Site {
                slot: 0..raw.len(),
                name: raw.clone(),
                native: raw,
                ..s.clone()
            };
            Atom::Title(whole, parts)
        }
    }
}

/// Lean `mapContent` (with `mapHeader` and `mapBody`): Lean `transformed`
/// once the caller has decided `skip`.
fn map_content(rename: &Rename, skip: bool, c: &Content) -> Content {
    let map = |text: &[Atom]| text.iter().map(|a| map_atom(rename, skip, a)).collect();
    Content {
        header: c
            .header
            .iter()
            .map(|h| {
                let text: Vec<Atom> = map(&h.text);
                // Lean `mapHeader`: the first key site's result names the key,
                // else the key stays. The model's key site is named by the
                // parser's key; this reader's is named by the authored
                // spelling (`Old::` is `Old`), so its result is normalized as
                // the parser normalizes a key.
                let key = text_sites(&text)
                    .find(|s| s.kind == SiteKind::PropertyKey)
                    .map_or_else(
                        || h.key.clone(),
                        |s| tine_base::property_key::fold_property_key(&s.name),
                    );
                Header {
                    key,
                    text,
                    ..h.clone()
                }
            })
            .collect(),
        blocks: c
            .blocks
            .iter()
            .map(|b| Block {
                body: map(&b.body),
                ..b.clone()
            })
            .collect(),
    }
}

/// Lean `eraseSite`.
fn erase_site(s: &Site) -> Site {
    Site {
        kind: s.kind,
        context: s.context,
        name: s.name.clone(),
        native: s.native.clone(),
        slot: 0..0,
        within: None,
        label: None,
        org: false,
        file_link: None,
        nested: false,
        rule: None,
        in_property: false,
        inner: s.inner.iter().map(|(_, i)| (0..0, erase_site(i))).collect(),
    }
}

/// Lean `eraseAtom`.
fn erase_atom(atom: &Atom) -> Atom {
    match atom {
        Atom::Text(t) => Atom::Text(t.clone()),
        Atom::Site(s) => Atom::Site(erase_site(s)),
        Atom::Title(s, parts) => Atom::Title(
            erase_site(s),
            parts
                .iter()
                .map(|p| match p {
                    Part::Text(t) => Part::Text(t.clone()),
                    Part::Site(t) => Part::Site(erase_site(t)),
                })
                .collect(),
        ),
    }
}

/// Lean `eraseHeader` / `eraseBlock` (with `normalizeBody`): both compact.
fn erase_text(text: &[Atom]) -> Vec<Atom> {
    compact(text.iter().map(erase_atom).collect())
}

/// Lean `atomSites` / `textSites`.
fn text_sites(text: &[Atom]) -> impl Iterator<Item = &Site> {
    text.iter().flat_map(|atom| {
        let (whole, parts): (Option<&Site>, &[Part]) = match atom {
            Atom::Text(_) => (None, &[]),
            Atom::Site(s) => (Some(s), &[]),
            Atom::Title(s, parts) => (Some(s), parts),
        };
        whole
            .into_iter()
            .chain(parts.iter().filter_map(|p| match p {
                Part::Site(s) => Some(s),
                Part::Text(_) => None,
            }))
    })
}

/// Lean `textString`.
fn text_string(text: &[Atom]) -> String {
    text.iter()
        .map(|atom| match atom {
            Atom::Text(t) => t.as_str(),
            Atom::Site(s) | Atom::Title(s, _) => s.native.as_str(),
        })
        .collect()
}

/// Lean `headerKey` (`Header.key`, cm-cut6k): the entry's property key as the
/// parser reads it, present also for a key with no key site (an OG built-in
/// key such as `icon`); manager ruling Q-c, 2026-11-16. A renamed key site
/// renames the key ([`map_content`], Lean `mapHeader`).
fn header_key(h: &Header) -> &str {
    &h.key
}

/// Whether an aliases header declares a member (Lean, inside `semantic`).
fn declares_alias(h: &Header) -> bool {
    h.role == HeaderRole::Aliases && text_sites(&h.text).any(|s| s.kind == SiteKind::AliasName)
}

/// Lean `meaningfulHeader`.
fn meaningful_header(h: &Header) -> bool {
    let text: String = text_string(&h.text)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    !text.is_empty() && text != "-" && text != "*"
}

/// Lean `semantic` (with Lean `aliases`).
fn semantic(c: &Content) -> Semantic {
    Semantic {
        header: c
            .header
            .iter()
            .filter(|h| meaningful_header(h) && !declares_alias(h))
            .map(|h| Header {
                text: erase_text(&h.text),
                ..h.clone()
            })
            .collect(),
        alias_names: c
            .header
            .iter()
            .filter(|h| h.role == HeaderRole::Aliases)
            .flat_map(|h| text_sites(&h.text))
            .filter(|s| s.kind == SiteKind::AliasName)
            .map(|s| s.name.clone())
            .collect(),
        alias_declarations: c.header.iter().filter(|h| declares_alias(h)).count(),
        blocks: c
            .blocks
            .iter()
            .map(|b| Block {
                body: erase_text(&b.body),
                ..b.clone()
            })
            .collect(),
    }
}

/// Lean `uniqueNames`: one name per reading identity, the first kept. One
/// identity per name, kept in a set.
fn unique_names(rename: &Rename, names: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    names
        .into_iter()
        .filter(|n| {
            step();
            seen.insert(rename.identity(n))
        })
        .collect()
}

/// Lean `allocate`: a property whose key is not yet taken joins and takes
/// its key; every other header entry is left over. Input order kept; the
/// taken keys are a set.
fn allocate<'h>(mut keys: HashSet<&'h str>, headers: &'h [Header]) -> (Vec<Header>, Vec<Header>) {
    let (mut joined, mut left) = (Vec::new(), Vec::new());
    for h in headers {
        step();
        if h.role == HeaderRole::Property && keys.insert(header_key(h)) {
            joined.push(h.clone());
        } else {
            left.push(h.clone());
        }
    }
    (joined, left)
}

/// Lean `demoteAtom`.
fn demote_atom(atom: &Atom) -> Vec<Atom> {
    match atom {
        Atom::Site(s) if s.kind == SiteKind::Title => vec![Atom::Text(s.native.clone())],
        Atom::Title(_, parts) => parts.iter().cloned().map(part_atom).collect(),
        atom => vec![atom.clone()],
    }
}

/// Lean `leftoverPayload`.
fn leftover_payload(headers: &[Header]) -> Vec<Atom> {
    let mut out = Vec::new();
    for (i, h) in headers.iter().enumerate() {
        if i > 0 {
            out.push(Atom::Text("\n".into()));
        }
        out.extend(h.text.iter().flat_map(demote_atom));
    }
    out
}

/// Lean `leftoverBody`.
fn leftover_body(format: Format, headers: &[Header]) -> Vec<Atom> {
    let org = format == Format::Org;
    let mut body = vec![Atom::Text(
        if org { "\n#+BEGIN_QUOTE\n" } else { "\n" }.into(),
    )];
    body.extend(leftover_payload(headers));
    if org {
        body.push(Atom::Text("\n#+END_QUOTE".into()));
    }
    compact(body)
}

/// Lean `allocation`.
fn allocation(source: &Semantic, target: &Semantic) -> (Vec<Header>, Vec<Header>) {
    let keys = target
        .header
        .iter()
        .filter(|h| h.role == HeaderRole::Property)
        .map(header_key)
        .collect();
    allocate(keys, &source.header)
}

/// Lean `mergeContent` (with `middle` and `needsLeftover`).
fn merge_content(rename: &Rename, format: Format, source: Semantic, target: Semantic) -> Semantic {
    let (joined, left) = allocation(&source, &target);
    let names = unique_names(
        rename,
        target
            .alias_names
            .iter()
            .chain(&source.alias_names)
            .cloned()
            .collect(),
    );
    let middle = (!left.is_empty()).then(|| Block {
        depth: 0,
        body: leftover_body(format, &left),
        under_header: false,
    });
    Semantic {
        header: target.header.into_iter().chain(joined).collect(),
        alias_declarations: usize::from(!names.is_empty()),
        alias_names: names,
        blocks: target
            .blocks
            .into_iter()
            .chain(middle)
            .chain(source.blocks.into_iter().map(|b| Block {
                under_header: false,
                ..b
            }))
            .collect(),
    }
}

/// Lean `expectedContent`: what a file the plan keeps must read as. `format`
/// is the file's (for a survivor, the survivor's).
pub fn expected(rename: &Rename, format: Format, input: Expect<'_>) -> Semantic {
    // Lean `transformed`, then `semantic`; source and survivor never skip.
    let t = |content: &Content, skip| semantic(&map_content(rename, skip, content));
    match input {
        Expect::File { content, skip } => t(content, skip),
        Expect::Survivor { source, target } => {
            merge_content(rename, format, t(source, false), t(target, false))
        }
    }
}

/// Lean `ContentMatches` over `semantic (O.content h)`: exact, except that a
/// merge survivor's header (`survivor`, Lean `headerFlexible`) may be any
/// permutation of the expected one.
pub fn matches(expected: &Semantic, observed: &Content, survivor: bool) -> bool {
    let observed = semantic(observed);
    let rest = observed.alias_names == expected.alias_names
        && observed.alias_declarations == expected.alias_declarations
        && observed.blocks == expected.blocks;
    rest && if survivor {
        is_permutation(&observed.header, &expected.header)
    } else {
        observed.header == expected.header
    }
}

/// Lean `List.Perm`: the same entries with the same multiplicities, counted
/// in a map (each entry hashed once).
fn is_permutation(a: &[Header], b: &[Header]) -> bool {
    let mut count: HashMap<&Header, usize> = HashMap::new();
    for h in b {
        step();
        *count.entry(h).or_default() += 1;
    }
    a.len() == b.len()
        && a.iter().all(|h| {
            step();
            count.get_mut(h).is_some_and(|n| {
                let left = *n > 0;
                *n = n.saturating_sub(1);
                left
            })
        })
}

/// Lean `expectedPath`: where a file the plan keeps must be. `path` is
/// graph-relative with `/`; `page` is the name the file's page has (Lean
/// `P.name f`); `fixed` is Lean's "a journal or the merge survivor".
pub fn expected_path(
    rename: &Rename,
    names: FileNameFormat,
    path: &str,
    page: &str,
    fixed: bool,
) -> String {
    let n = rename.mapped_name(page);
    if fixed || n == page {
        return path.to_owned();
    }
    // Lean `movedPath`: parent ++ encode n ++ extension.
    let stem_start = path.rfind('/').map_or(0, |at| at + 1);
    let extension = path[stem_start..]
        .rfind('.')
        .map_or("", |at| &path[stem_start + at..]);
    format!(
        "{}{}{extension}",
        &path[..stem_start],
        crate::encode_page_name(&n, names)
    )
}

/// Lean `skipFile` for a file that is neither the merge's source nor its
/// survivor: it holds VCS conflict markers and does not move, so its sites
/// stay as they are.
pub fn skip_file(has_vcs_markers: bool, path: &str, expected_path: &str) -> bool {
    has_vcs_markers && path == expected_path
}

#[cfg(test)]
mod counters {
    thread_local! {
        /// Steps of the loops over a file's sites and header entries on this
        /// thread: one per element visited or compared (tests reset it).
        pub(super) static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// Query macros read for the legality of their respelled tokens.
        pub(super) static MACRO_READINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
}

#[cfg(test)]
mod site_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod witness_tests;
