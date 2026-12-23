//! Reader-owned site spelling and edit proposal for page renames (T12, Q35).
//! Both the span writer (`crate::refs::rename`) and P2 validation
//! (`crate::cm_check`) ask this single owner for how a site spells a
//! renamed target and whether the candidate reads back faithfully.

use std::ops::Range;

use tine_text::block_regions::is_linkable_property_separator;
use tine_text::tags::tag_for;

use super::RenameMap;

/// A file label as the reader sees it: its complete link (including the
/// target, image prefix and formatting), label extent, and the unique run
/// spelling the old name. A split name has no run. All offsets are in `node`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileLabel {
    pub node: String,
    pub label: Range<usize>,
    pub run: Option<Range<usize>>,
    org: bool,
}

impl FileLabel {
    /// Recognize the label of a parser-reported file link. Page targets
    /// (`[[page]]`, Org `[[page][label]]`, Markdown `[label]([[page]])`)
    /// name their target instead and return `None`. O(link bytes).
    pub fn read(
        raw: &str,
        reference: &tine_text::reference_evidence::SlottedPageRef,
        org: bool,
    ) -> Option<Self> {
        reference.slot.label.as_ref()?;
        let relative =
            |r: &Range<usize>| r.start - reference.range.start..r.end - reference.range.start;
        let label = relative(&reference.slot.extent);
        let run = reference.slot.run().map(relative);
        Some(Self {
            node: raw[reference.range.clone()].to_owned(),
            label,
            run,
            org,
        })
    }

    /// The replacement for `run`, or no faithful spelling here. Preserve
    /// formatting and try the name, then Markdown punctuation escapes. The
    /// complete candidate must parse as one link naming exactly `to`.
    /// No line break can be written into a name run. At most two parses of
    /// this link node; no page or graph scan and no edit application.
    pub fn spelling(&self, to: &str) -> Option<String> {
        let run = self.run.as_ref()?;
        reference_spelling(&self.node, run.clone(), to, self.org, "explicit_link", &[])
    }
}

/// Which tag syntax form a tag site carries (Q35).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TagForm {
    /// Plain `#tag` syntax; may promote to `#[[tag]]` when required.
    Bare,
    /// Explicitly bracketed `#[[tag]]` syntax; keeps bracketed form.
    Bracketed,
    /// Org headline tag `:tag:`.
    OrgHeadline,
}

impl TagForm {
    /// Classify a parser-reported tag site from its native source text.
    pub fn of_native(text: &str) -> Self {
        if !text.starts_with('#') {
            Self::OrgHeadline
        } else if text
            .strip_prefix("#[[")
            .is_some_and(|rest| rest.ends_with("]]"))
        {
            Self::Bracketed
        } else {
            Self::Bare
        }
    }
}

/// The kind of a rename site (shared by the spelling owner and P2 observation).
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
    /// The destination of a link that can lead to a page's file.
    FilePath,
    Title,
    AliasName,
}

/// A parsed rename site described by its reader-supplied coordinates and context.
pub struct SiteSpec<'a> {
    pub kind: SiteKind,
    pub native: &'a str,
    pub slot: Range<usize>,
    pub org: bool,
    pub nested: bool,
    pub split_line: bool,
    pub rule: &'a str,
    pub label: Option<&'a FileLabel>,
    /// The references inside the site but outside its name, which a respelling keeps.
    pub inner: &'a [(&'a str, &'a str)],
}

impl<'a> SiteSpec<'a> {
    pub fn new(
        kind: SiteKind,
        native: &'a str,
        slot: Range<usize>,
        org: bool,
        rule: &'a str,
    ) -> Self {
        Self {
            kind,
            native,
            slot,
            org,
            nested: false,
            split_line: false,
            rule,
            label: None,
            inner: &[],
        }
    }
}

/// One validated spelling edit produced by [`propose`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposedEdit {
    /// Byte range within `SiteSpec::native` replaced by `replacement`.
    pub range: Range<usize>,
    /// Minimal replacement bytes for `range`.
    pub replacement: String,
    /// Complete site native text after applying `replacement`.
    pub native: String,
}

impl ProposedEdit {
    fn at(site: &SiteSpec<'_>, replacement: String) -> Self {
        let native = replace_in(site.native, &site.slot, &replacement);
        Self {
            range: site.slot.clone(),
            replacement,
            native,
        }
    }
}

/// Why a covered substitution could not be faithfully realized in native syntax,
/// or (`KeySpelling`) was written in key spelling (O7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteRefusal {
    HeadlineTag,
    PropertyKey,
    StoredQuery,
    CrossPiece,
    MacroLink,
    KeySpelling,
    LinkLabel,
    NativeSpelling,
    /// The place already has a row with the new property key.
    KeyClash,
}

/// The property key a page named `to` is written as (OG `replace-property-ref!`):
/// lower-cased, whitespace runs hyphenated.
pub(crate) fn key_spelling(to: &str) -> String {
    let words: Vec<_> = to.split_whitespace().map(str::to_lowercase).collect();
    words.join("-")
}

/// Propose the single validated replacement for a parsed rename site (T12).
/// Shared by the span writer and P2 translation validation so neither carries a
/// second site printer. A spelling that would turn a link into plain text is
/// refused ([`unlinks`]).
pub fn propose(site: &SiteSpec<'_>, to: &str) -> Result<ProposedEdit, SiteRefusal> {
    let edit = spell(site, to)?;
    if unlinks(site, to, &edit.native) {
        return Err(SiteRefusal::NativeSpelling);
    }
    Ok(edit)
}

/// Whether `native` loses a link that the site's name holds and `to` still
/// writes, as an escaped spelling does. One parse of the site, only when both
/// names write `[[` and `native` does not hold `to` as it is.
fn unlinks(site: &SiteSpec<'_>, to: &str, native: &str) -> bool {
    let name = site.native.get(site.slot.clone());
    if !to.contains("[[") || native.contains(to) || !name.is_some_and(|name| name.contains("[[")) {
        return false;
    }
    let mut block = tine_text::doc::DocBlock::new(site.native);
    block.set_org(site.org);
    block.read_for_rename().explicit.iter().any(|r| {
        !r.slot.encoding && site.slot.start <= r.range.start && r.range.end <= site.slot.end && {
            let link = &site.native[r.range.clone()];
            to.contains(link) && !native.contains(link)
        }
    })
}

fn spell(site: &SiteSpec<'_>, to: &str) -> Result<ProposedEdit, SiteRefusal> {
    if site.nested || site.split_line {
        return Err(SiteRefusal::NativeSpelling);
    }
    if site.kind == SiteKind::Embed && site.slot.is_empty() {
        return Err(SiteRefusal::NativeSpelling);
    }
    if let Some(label) = site.label {
        let Some(spelling) = label.spelling(to) else {
            return Err(SiteRefusal::LinkLabel);
        };
        if site.kind == SiteKind::MacroArg && (to.contains('}') || spelling.contains('}')) {
            return Err(SiteRefusal::MacroLink);
        }
        let range = label.run.clone().unwrap_or_else(|| site.slot.clone());
        let native = replace_in(site.native, &site.slot, &spelling);
        return Ok(ProposedEdit {
            range,
            replacement: spelling,
            native,
        });
    }
    match site.kind {
        SiteKind::PropertyKey => {
            // Refused, as adding a row is, when Logseq's parser cannot read it back as a key in this format,
            // and when it is one of Logseq's own keys, which name no page.
            let key = key_spelling(to);
            use tine_text::property_keys as keys;
            if keys::block_property_key_formats(&key) & (1 << site.org as u8) == 0
                || keys::is_og_built_in_property_key(&key)
            {
                return Err(SiteRefusal::PropertyKey);
            }
            Ok(ProposedEdit::at(site, key))
        }
        SiteKind::Tag => propose_tag(site, to),
        SiteKind::Link | SiteKind::MacroArg => propose_link(site, to),
        SiteKind::PropertyValue | SiteKind::AliasName => {
            if site.native.starts_with("[[") {
                propose_link(site, to)
            } else if site.native.starts_with('#') {
                propose_tag(site, to)
            } else {
                let spelling = member_spelling(to, site.org).ok_or(SiteRefusal::NativeSpelling)?;
                Ok(ProposedEdit {
                    range: site.slot.clone(),
                    native: spelling.clone(),
                    replacement: spelling,
                })
            }
        }
        SiteKind::Embed | SiteKind::Title => Ok(ProposedEdit::at(site, to.to_owned())),
        SiteKind::Task | SiteKind::Priority | SiteKind::Query | SiteKind::FilePath => {
            Err(SiteRefusal::NativeSpelling)
        }
    }
}

fn propose_tag(site: &SiteSpec<'_>, to: &str) -> Result<ProposedEdit, SiteRefusal> {
    let form = TagForm::of_native(site.native);
    match form {
        TagForm::OrgHeadline => {
            if !headline_tag_ok(to) {
                return Err(SiteRefusal::HeadlineTag);
            }
            Ok(ProposedEdit::at(site, to.to_owned()))
        }
        TagForm::Bare | TagForm::Bracketed => {
            let full = emit_tag(to, form, site.org).ok_or(SiteRefusal::NativeSpelling)?;
            let replacement = if site.slot.start == 3 {
                full[3..full.len() - 2].to_owned()
            } else {
                full[1..].to_owned()
            };
            Ok(ProposedEdit {
                range: site.slot.clone(),
                replacement,
                native: full,
            })
        }
    }
}

fn propose_link(site: &SiteSpec<'_>, to: &str) -> Result<ProposedEdit, SiteRefusal> {
    if site.slot.is_empty() {
        return Err(SiteRefusal::NativeSpelling);
    }
    let spelling = reference_spelling(
        site.native,
        site.slot.clone(),
        to,
        site.org,
        site.rule,
        site.inner,
    )
    .ok_or(SiteRefusal::NativeSpelling)?;
    if site.kind == SiteKind::MacroArg && (to.contains('}') || spelling.contains('}')) {
        return Err(SiteRefusal::MacroLink);
    }
    Ok(ProposedEdit::at(site, spelling))
}

fn replace_in(base: &str, slot: &Range<usize>, replacement: &str) -> String {
    let mut out = String::with_capacity(base.len() + replacement.len());
    out.push_str(&base[..slot.start]);
    out.push_str(replacement);
    out.push_str(&base[slot.end..]);
    out
}

/// One proposed edit inside a query macro's argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryTokenEdit {
    /// Minimal byte range in the block's raw text to replace.
    pub range: Range<usize>,
    /// Original parsed page name.
    pub from: String,
    /// Target renamed page name.
    pub to: String,
    /// Replacement bytes for `range`.
    pub replacement: String,
}

/// Propose and validate all page-name token edits for one query macro together
/// (O7: a macro's tokens follow together or it keeps its bytes).
///
/// Returns `Ok(edits)` when the spliced candidate argument validates, or
/// `Err(ranges)` listing the unrealized token ranges when validation fails.
#[allow(clippy::too_many_arguments)]
pub(crate) fn propose_query_macro(
    raw: &str,
    argument: &str,
    argument_start: usize,
    tokens: &[(Range<usize>, String)],
    map: &RenameMap,
    head: &str,
    queries: &dyn super::QueryMacros,
    days: &tine_config::date::JournalFormat,
) -> Result<Vec<QueryTokenEdit>, Vec<Range<usize>>> {
    let mut local = Vec::new();
    for (range, name) in tokens {
        let Some(to) = map.map_site(name) else {
            continue;
        };
        let token = &raw[range.clone()];
        let spelled = queries.respell_operand(head, token, &to, &tag_for(&to));
        let (edit_range, replacement) =
            if let Some(at) = token.find(name.as_str()).filter(|_| !name.is_empty()) {
                let prefix = &token[..at];
                let suffix = &token[at + name.len()..];
                if spelled == format!("{prefix}{to}{suffix}") {
                    (
                        range.start + at..range.start + at + name.len(),
                        to.to_string(),
                    )
                } else {
                    (range.clone(), spelled)
                }
            } else {
                (range.clone(), spelled)
            };
        local.push(QueryTokenEdit {
            range: edit_range,
            from: name.clone(),
            to: to.into_owned(),
            replacement,
        });
    }
    if local.is_empty() {
        return Ok(local);
    }
    let mut candidate = argument.to_owned();
    for edit in local.iter().rev() {
        candidate.replace_range(
            edit.range.start - argument_start..edit.range.end - argument_start,
            &edit.replacement,
        );
    }
    let validate = || {
        if !queries.check_argument(head, &candidate, days) {
            return false;
        }
        let wrapped = format!("{{{{{head} {candidate}}}}}");
        let read = queries.page_names(&wrapped, &Default::default(), false, days);
        let [one] = read.as_slice() else { return false };
        one.argument == candidate
            && one.names.len() == tokens.len()
            && one
                .names
                .iter()
                .zip(tokens)
                .all(|((_, got), (_, old))| map.map_site(old).as_deref().unwrap_or(old) == got)
    };
    if validate() {
        Ok(local)
    } else {
        Err(local.into_iter().map(|edit| edit.range).collect())
    }
}

/// Emit a validated tag replacement for `to` in `form` (Q35).
/// Keeps bracketed form when already bracketed; otherwise tries bare/wrapped
/// convention and confirms the whole tag reads back as `to`.
pub fn emit_tag(to: &str, form: TagForm, org: bool) -> Option<String> {
    if form == TagForm::Bare {
        let candidate = tag_for(to);
        if reads_reference(
            &candidate,
            org,
            "explicit_tag",
            to,
            Some(0..candidate.len()),
        ) {
            return Some(candidate);
        }
    }
    reference_spelling("#[[Old]]", 3..6, to, org, "explicit_tag", &[])
        .map(|name| format!("#[[{name}]]"))
}

/// A linkable property member: bare when it stays one member, else `[[to]]`.
pub fn member_spelling(to: &str, org: bool) -> Option<String> {
    let candidate = if to.contains(is_linkable_property_separator)
        || to.starts_with(['#', '"'])
        || to.contains("[[")
        || to.contains("]]")
    {
        format!("[[{}]]", bracket_name(to, org)?)
    } else {
        to.to_owned()
    };
    let reads = |value: &str| {
        // Alias members use the same separated-member reader as linkable
        // properties; this probe is parsed in memory, never written.
        let node = if org {
            format!("h\n:PROPERTIES:\n:alias: {value}\n:END:")
        } else {
            format!("alias:: {value}")
        };
        reads_reference(&node, org, "implicit_linkable_property", to, None)
            || reads_reference(&node, org, "explicit_link", to, None)
    };
    if reads(&candidate) {
        Some(candidate)
    } else {
        let wrapped = format!("[[{}]]", bracket_name(to, org)?);
        reads(&wrapped).then_some(wrapped)
    }
}

/// Whether the parser reads one Org headline tag; otherwise O7 leaves and reports it.
pub fn headline_tag_ok(to: &str) -> bool {
    !to.is_empty()
        && !to.contains(['\n', '\r'])
        && reads_reference(
            &format!("h :{to}:"),
            true,
            "explicit_tag",
            to,
            Some(3..3 + to.len()),
        )
}

/// A name run in one parser-reported reference, kept in its real node.
/// Return a replacement only if that complete reference still reads the
/// new name and the references outside the name are `outside` (name and native text, in preorder).
/// What the parser reads inside the name is the new name's own: a name holding
/// links is written plain. The plain spelling first, then in Markdown the escaped one. At most two
/// local projections; no edit application.
pub fn reference_spelling(
    node: &str,
    run: Range<usize>,
    to: &str,
    org: bool,
    rule: &str,
    outside: &[(&str, &str)],
) -> Option<String> {
    if to.contains(['\n', '\r']) {
        return None;
    }
    std::iter::once(to.to_owned())
        .chain((!org).then(|| markdown_escaped(to)))
        .find(|spelling| {
            let candidate = format!("{}{spelling}{}", &node[..run.start], &node[run.end..]);
            reads_reference_inner(
                &candidate,
                org,
                rule,
                to,
                Some(0..candidate.len()),
                Some((run.start..run.start + spelling.len(), outside)),
            )
        })
}

/// A bracketed page name, including escapes when Markdown reads them away.
pub fn bracket_name(to: &str, org: bool) -> Option<String> {
    reference_spelling("[[Old]]", 2..5, to, org, "explicit_link", &[])
}

/// A Markdown link that reads as exactly one reference to `name`.
/// At most two local parses, returning `None` when neither spelling works.
pub fn markdown_page_link(name: &str) -> Option<String> {
    bracket_name(name, false).map(|spelling| format!("[[{spelling}]]"))
}

/// The parser's one outermost reference of `rule` (either link rule for a
/// link) has exactly `name`, optionally at the required range. Used for site-specific name spellings.
pub fn reads_reference(
    node: &str,
    org: bool,
    rule: &str,
    name: &str,
    range: Option<Range<usize>>,
) -> bool {
    reads_reference_inner(node, org, rule, name, range, None)
}

fn reads_reference_inner(
    node: &str,
    org: bool,
    rule: &str,
    name: &str,
    range: Option<Range<usize>>,
    inner: Option<(Range<usize>, &[(&str, &str)])>,
) -> bool {
    let mut block = tine_text::doc::DocBlock::new(node);
    block.set_org(org);
    let source = block.read_for_rename();
    let link = |rule| matches!(rule, "explicit_link" | "explicit_nested_link");
    let mut references = source.explicit.iter().filter(|r| {
        (r.rule == rule || link(rule) && link(r.rule))
            && !r.slot.nested
            && range.as_ref().is_none_or(|range| &r.range == range)
    });
    let (Some(reference), None) = (references.next(), references.next()) else {
        return false;
    };
    reference.name == name
        && inner.is_none_or(|(name_at, outside)| {
            source
                .explicit
                .iter()
                .filter(|r| {
                    !r.slot.encoding
                        && r.range != reference.range
                        && reference.range.start <= r.range.start
                        && r.range.end <= reference.range.end
                        // Inside the name, the references are the name's own.
                        && (r.range.start < name_at.start || r.range.end > name_at.end)
                })
                .map(|r| (r.name.as_str(), &node[r.range.clone()]))
                .eq(outside.iter().copied())
        })
}

/// CommonMark's backslash-escaped ASCII punctuation; the parser, rather
/// than this candidate generator, decides whether it spells the name.
fn markdown_escaped(to: &str) -> String {
    let mut out = String::with_capacity(to.len() * 2);
    for c in to.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
