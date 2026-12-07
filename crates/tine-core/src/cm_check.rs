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
//! The interface: [`observe`] or [`observe_parsed`] (a page to [`Content`], given the
//! graph's file-name codec, which reads an Org `file:` link's stem), [`expected`],
//! [`matches`], [`expected_path`] and [`skip_file`]. Pure: no I/O, no graph
//! state.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use tine_base::format::Format;
use tine_config::FileNameFormat;
use tine_query::{macro_dialect, FormFamily};

mod observe;
pub(crate) use observe::observe_with_readings;
pub use observe::{observe, observe_parsed};

#[cfg(test)]
mod fixture_reader {
    use super::*;

    thread_local! {
        pub(super) static DOCUMENT_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    pub(super) fn parse(
        format: Format,
        text: &str,
        _: bool,
    ) -> (crate::doc::Document, Option<crate::doc::SerializeOpts>) {
        DOCUMENT_PARSES.with(|n| n.set(n.get() + 1));
        let doc = match format {
            Format::Md => crate::doc::parse(text),
            Format::Org => crate::org::parse_org(text),
        };
        (doc, None)
    }
}

#[cfg(test)]
mod site_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod witness_tests;

#[cfg(test)]
thread_local! {
    /// Steps of the loops over a file's sites and header entries on this
    /// thread: one per element visited or compared (tests reset it).
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Query macros read for the legality of their respelled tokens.
    static MACRO_READINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Count one step (see [`STEPS`]).
fn step() {
    #[cfg(test)]
    STEPS.with(|n| n.set(n.get() + 1));
}

/// Lean `SiteKind`, all of them: every reference rule the evidence walk names
/// and every rewrite target the rename writer respells has one (pinned by
/// `site_tests::every_rewriter_rule_has_an_observed_kind`). `Query` is a
/// query macro's page-name argument, `MacroArg` a page link inside another
/// macro's argument, `OrgFile` the stem of an Org `file:` link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteKind {
    Link,
    Tag,
    Embed,
    PropertyKey,
    PropertyValue,
    Task,
    Priority,
    Query,
    MacroArg,
    OrgFile,
    Title,
    AliasName,
}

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
    /// For a `Query` site, the macro its token is written in, shared by every
    /// site of that macro, and where the token starts in its argument: whether
    /// a spelling is legal there depends on the whole macro (Lean
    /// `Observations.spell` sees the site; this is the part of the file the
    /// spelling rule reads).
    pub within: Option<(Arc<QueryMacro>, usize)>,
    /// A file label's original parsing context and name run. Like `within`,
    /// this is input to the spelling rule, erased before comparison.
    pub label: Option<Arc<crate::refs::FileLabel>>,
    /// Syntax and complete Org file-link context used only for spelling.
    pub org: bool,
    pub file_link: Option<Arc<str>>,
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
    /// (`tine_text::property_keys::fold_property_key`).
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
/// `Plan.destination`, with the graph's journal format (the day pin) and
/// file-name codec (Lean `Observations.encode`). One name map serves every
/// site kind, query arguments included (manager ruling Q-e).
pub struct Rename<'a> {
    destination: &'a str,
    pages: HashMap<String, String>,
    days: Option<&'a tine_config::date::JournalFormat>,
    names: FileNameFormat,
    /// Each query macro read so far ([`Self::macro_legal`]), held by its
    /// observation (the `Arc` keeps the address from being reused).
    macros: std::cell::RefCell<HashMap<usize, (Arc<QueryMacro>, bool)>>,
}

impl<'a> Rename<'a> {
    pub fn new(
        old: &'a str,
        destination: &'a str,
        days: Option<&'a tine_config::date::JournalFormat>,
        names: FileNameFormat,
    ) -> Self {
        let pages = HashMap::from([(tine_names::page_key(old), destination.to_owned())]);
        Self {
            destination,
            pages,
            days,
            names,
            macros: Default::default(),
        }
    }

    /// The empty plan: a merge that renames nothing (`merge_pages`), whose
    /// survivor is checked by [`expected`]'s merge with every site kept.
    pub fn none(days: Option<&'a tine_config::date::JournalFormat>, names: FileNameFormat) -> Self {
        Self {
            destination: "",
            pages: HashMap::new(),
            days,
            names,
            macros: Default::default(),
        }
    }

    /// Whether `q`, with every page-name token whose name the rename maps
    /// respelled, still reads as that macro (the writer's rule: a macro's
    /// tokens follow together or it keeps its bytes, O7). One reading per
    /// macro, however many tokens it holds.
    fn macro_legal(&self, q: &Arc<QueryMacro>) -> bool {
        use tine_query::macro_text::{macro_safe, recognizable_macro};
        let key = Arc::as_ptr(q) as usize;
        if let Some((_, legal)) = self.macros.borrow().get(&key) {
            return *legal;
        }
        #[cfg(test)]
        MACRO_READINGS.with(|n| n.set(n.get() + 1));
        let family = macro_dialect(&q.name);
        let mut argument = q.argument.clone();
        for (at, native, name) in q.tokens.iter().rev() {
            let n = self.mapped_name(name);
            if n != *name {
                argument.replace_range(*at..at + native.len(), &query_token(family, native, &n));
            }
        }
        let legal =
            macro_safe(&argument, family).is_ok() && recognizable_macro(&q.name, &argument).is_ok();
        self.macros.borrow_mut().insert(key, (Arc::clone(q), legal));
        legal
    }

    /// Lean `nameMap` / `mappedName`: a day stays, else `nsSubst`; the one
    /// answer is `refs::renamed_site_name`.
    fn mapped_name<'s>(&'s self, name: &'s str) -> Cow<'s, str> {
        crate::refs::renamed_site_name(name, &self.pages, self.days).unwrap_or(Cow::Borrowed(name))
    }

    /// Lean `Date13.target P D [] s`: a day, else the page key.
    fn identity(&self, name: &str) -> Result<tine_config::date::JournalDate, String> {
        self.days
            .and_then(|days| days.parse_stem(name))
            .ok_or_else(|| tine_names::page_key(name))
    }

    /// Lean `titlePrefix`: bytes of the title's spelling that the old name
    /// (or its namespace prefix) occupies; 0 for a day or no match.
    fn title_prefix(&self, name: &str) -> usize {
        crate::refs::renamed_site_prefix(name, &self.pages, self.days)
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

/// The model's spelling of `name` at `site` (Lean `Observations.spell`), from
/// the writer's own spelling functions; `None` is unspellable.
///
/// A query argument takes the query's own spelling, and it is unspellable
/// when the macro with that token respelled is no longer one macro the parser
/// reads (the writer's `macro_safe` and `recognizable_macro`); a link in
/// another macro's argument is unspellable with a `}` (it would end the
/// macro); an Org file stem is the name through the graph's file-name codec.
fn spell(rename: &Rename, site: &Site, name: &str) -> Option<String> {
    if site.nested
        || (site.kind == SiteKind::Embed && site.slot.is_empty())
        || site.context == Context::SplitLine
        || (site.kind == SiteKind::MacroArg && name.contains('}'))
    {
        return None;
    }
    if let Some(label) = &site.label {
        let mut native = site.native.clone();
        native.replace_range(site.slot.clone(), &label.spelling(name)?);
        return Some(native);
    }
    let replaced = || {
        let mut out = site.native.clone();
        out.replace_range(site.slot.clone(), name);
        out
    };
    let tag = || crate::refs::rename::tag_spelling(name, site.native.starts_with("#[["), site.org);
    let link = || {
        fn flatten<'a>(site: &'a Site, out: &mut Vec<(&'a str, &'a str)>) {
            out.push((&site.name, &site.native));
            for (_, child) in &site.inner {
                flatten(child, out);
            }
        }
        let mut inner = Vec::new();
        for site in kept_inner(rename, site) {
            flatten(site, &mut inner);
        }
        crate::refs::label::reference_spelling(
            &site.native,
            site.slot.clone(),
            name,
            site.org,
            site.rule.unwrap_or("explicit_link"),
            &inner,
        )
        .map(|spelling| {
            let mut out = site.native.clone();
            out.replace_range(site.slot.clone(), &spelling);
            out
        })
    };
    match (site.context, site.kind) {
        (Context::OrgHeadlineTag, _) => crate::refs::rename::headline_tag_ok(name).then(replaced),
        (_, SiteKind::Query) => query_spelling(rename, site, name),
        (_, SiteKind::MacroArg) => link(),
        (_, SiteKind::OrgFile) => {
            crate::refs::label::file_stem_spelling(site.file_link.as_ref()?, name, rename.names)
        }
        (_, SiteKind::Tag) => tag(),
        (_, SiteKind::Link) => link(),
        (_, SiteKind::PropertyValue | SiteKind::AliasName) => {
            if site.native.starts_with("[[") {
                link()
            } else if site.native.starts_with('#') {
                tag()
            } else {
                crate::refs::rename::member_spelling(name, site.org)
            }
        }
        _ => Some(replaced()),
    }
}

/// A query argument's token respelled for `name`, if its macro, with every
/// token the rename maps respelled, still reads as that macro
/// ([`Rename::macro_legal`], one reading per macro).
fn query_spelling(rename: &Rename, site: &Site, name: &str) -> Option<String> {
    let (q, _) = site.within.as_ref()?;
    let family = macro_dialect(&q.name);
    rename
        .macro_legal(q)
        .then(|| query_token(family, &site.native, name))
}

/// A query token respelled for `name`, keeping its form.
fn query_token(family: FormFamily, native: &str, name: &str) -> String {
    match family {
        FormFamily::Tql => tine_query::print::sql_string(name),
        FormFamily::Edn => crate::refs::rename::og_token_spelling(native, name),
    }
}

/// Lean `siteResult` (the site only; dispositions are reports, not P2). The
/// Every level follows its own parser-read name. O7 leaves a name nested
/// inside another name, so transforming inner sites never composes a new
/// enclosing name from the raw rename map.
fn site_result(rename: &Rename, skip: bool, s: &Site) -> Site {
    if matches!(s.kind, SiteKind::Task | SiteKind::Priority) || skip {
        return s.clone();
    }
    let s = inner_results(rename, s);
    let n = rename.mapped_name(&s.name);
    // A day maps to itself (`renamed_site_name`), so `n = s.name` covers it.
    if n == s.name {
        return s.into_owned();
    }
    let k = if s.kind == SiteKind::PropertyKey {
        crate::refs::rename::property_key_spelling(&n)
    } else {
        Some(n.into_owned())
    };
    match k.and_then(|k| spell(rename, &s, &k).map(|raw| (k, raw))) {
        Some((k, raw)) => Site {
            inner: kept_inner(rename, &s).map(|i| (0..0, i.clone())).collect(),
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

/// The inner sites a respelled `s` still holds: those outside its name, and
/// those inside its name past the part the renamed name (or its namespace
/// prefix) occupies, which the new name keeps (Lean `nsSubst`). Their ranges
/// in the respelled text are not kept (coordinates, erased before any
/// comparison).
fn kept_inner<'a>(rename: &Rename, s: &'a Site) -> impl Iterator<Item = &'a Site> {
    crate::refs::label::retained_inner(
        s.slot.clone(),
        rename.title_prefix(&s.name),
        s.inner.iter().map(|(range, site)| (range.clone(), site)),
    )
    .map(|(_, i)| i)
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
    let n = rename.title_prefix(&s.name);
    let head = (n != 0).then(|| Part::Text(rename.destination.to_owned()));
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
                        |s| tine_text::property_keys::fold_property_key(&s.name),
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
pub fn expected_path(rename: &Rename, path: &str, page: &str, fixed: bool) -> String {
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
        tine_names::encode_page_name(&n, rename.names)
    )
}

/// Lean `skipFile` for a file that is neither the merge's source nor its
/// survivor: it holds VCS conflict markers and does not move, so its sites
/// stay as they are.
pub fn skip_file(text: &str, format: Format, path: &str, expected_path: &str) -> bool {
    !crate::concord_queue::vcs_conflict_markers(text, format).is_empty() && path == expected_path
}
