//! Reader-owned site spelling and edit proposal for page renames (T12, Q35).
//! Both the span writer (`crate::refs::rename`) and P2 validation
//! (`crate::cm_check`) ask this single owner for how a site spells a
//! renamed target and whether the candidate reads back faithfully.

use std::ops::Range;

use tine_config::FileNameFormat;
use tine_text::block_regions::is_linkable_property_separator;

use super::Substitution;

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
    OrgFile,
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
    pub file_link: Option<&'a str>,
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
            file_link: None,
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
}

/// Propose the single validated replacement for a parsed rename site (T12).
/// Shared by the span writer and P2 translation validation so neither carries a
/// second site printer.
pub fn propose(
    site: &SiteSpec<'_>,
    to: &str,
    names: FileNameFormat,
) -> Result<ProposedEdit, SiteRefusal> {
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
            // OG `replace-property-ref!`'s key: lower-cased, whitespace runs hyphenated. Refused,
            // as adding a row is, when Logseq's parser cannot read it back as a key in this format.
            let key = to
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("-");
            if tine_text::property_keys::block_property_key_formats(&key) & (1 << site.org as u8)
                == 0
            {
                return Err(SiteRefusal::PropertyKey);
            }
            Ok(ProposedEdit::at(site, key))
        }
        SiteKind::OrgFile => {
            let link = site.file_link.ok_or(SiteRefusal::NativeSpelling)?;
            let spelling =
                file_stem_spelling(link, to, names).ok_or(SiteRefusal::NativeSpelling)?;
            Ok(ProposedEdit {
                range: site.slot.clone(),
                native: spelling.clone(),
                replacement: spelling,
            })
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
        SiteKind::Task | SiteKind::Priority | SiteKind::Query => Err(SiteRefusal::NativeSpelling),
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
pub fn propose_query_macro(
    raw: &str,
    argument: &str,
    argument_start: usize,
    tokens: &[(Range<usize>, String)],
    substitution: &Substitution<'_>,
    mut respell: impl FnMut(&str, &str) -> String,
    validate: impl FnOnce(&str) -> bool,
) -> Result<Vec<QueryTokenEdit>, Vec<Range<usize>>> {
    let mut local = Vec::new();
    for (range, name) in tokens {
        let Some(to) = substitution.map_site(name) else {
            continue;
        };
        let token = &raw[range.clone()];
        let spelled = respell(token, &to);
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
    if validate(&candidate) {
        Ok(local)
    } else {
        Err(local.into_iter().map(|edit| edit.range).collect())
    }
}

/// Propose and validate all page-name token edits for one query macro through
/// `queries`: transport check (`check_argument`) and read-back through the
/// query reader (`page_names`, which uses `edn::macro_form_at` for collections)
/// confirming every member reads back with the renamed names in place.
#[allow(clippy::too_many_arguments)]
pub(crate) fn propose_query_macro_with(
    raw: &str,
    macro_name: &str,
    argument: &str,
    argument_start: usize,
    tokens: &[(Range<usize>, String)],
    substitution: &Substitution<'_>,
    queries: &dyn super::QueryMacros,
    days: &tine_config::date::JournalFormat,
) -> Result<Vec<QueryTokenEdit>, Vec<Range<usize>>> {
    propose_query_macro(
        raw,
        argument,
        argument_start,
        tokens,
        substitution,
        |token, to| queries.respell_operand(macro_name, token, to),
        |candidate| {
            if !queries.check_argument(macro_name, candidate, days) {
                return false;
            }
            let wrapped = format!("{{{{{macro_name} {candidate}}}}}");
            let empty = tine_text::block_regions::BlockRegions::default();
            let read_back = queries.page_names(&wrapped, &empty, false, days);
            read_back.len() == 1
                && read_back[0].argument == candidate
                && read_back[0].names.len() == tokens.len()
                && read_back[0]
                    .names
                    .iter()
                    .zip(tokens.iter())
                    .all(|((_, got), (_, orig))| {
                        let want = substitution
                            .map_site(orig)
                            .unwrap_or(std::borrow::Cow::Borrowed(orig.as_str()));
                        got.as_str() == want.as_ref()
                    })
        },
    )
}

/// `#to` if `to` is a bare-tag-safe name, else `#[[to]]`.
pub fn tag_for(to: &str) -> String {
    let bare = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '/' | '.');
    if !to.is_empty() && to.chars().all(bare) {
        format!("#{to}")
    } else {
        format!("#[[{to}]]")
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
/// new name and exactly the expected inner occurrences (name and native text,
/// in preorder). At most two local projections; no edit application.
pub fn reference_spelling(
    node: &str,
    run: Range<usize>,
    to: &str,
    org: bool,
    rule: &str,
    inner: &[(&str, &str)],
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
                Some(inner),
            )
        })
}

/// O1/Lean `nsSubst`: keep sites outside the replaced name prefix. Input is
/// in preorder, with native ranges; dropping a site drops its descendants.
/// The spelling confirmation and P2's expected side share this one rule.
pub fn retained_inner<T>(
    slot: Range<usize>,
    prefix: usize,
    sites: impl Iterator<Item = (Range<usize>, T)>,
) -> impl Iterator<Item = (Range<usize>, T)> {
    let mut dropped_until = 0;
    sites.filter(move |(range, _)| {
        if range.start < dropped_until {
            return false;
        }
        let keep = !(slot.start <= range.start && range.end <= slot.end)
            || slot.start + prefix <= range.start;
        if !keep {
            dropped_until = range.end;
        }
        keep
    })
}

/// An Org file stem must remain a parser-reported file link, and decode
/// through the graph's codec to the new name. A delimiter in the encoded
/// stem that destroys that link has no spelling here (O7).
pub fn file_stem_spelling(node: &str, to: &str, names: FileNameFormat) -> Option<String> {
    let fref = crate::link::file_reference(node, names)?;
    let spelling = crate::identity::encode_page_name(to, names);
    let candidate = fref.replace_stem(node, &spelling);
    let reading = |text: &str| {
        let mut block = tine_text::doc::DocBlock::new(text);
        block.set_org(true);
        block
            .projection()
            .reference_source()
            .explicit
            .iter()
            .map(|r| (r.rule, r.name.clone()))
            .collect::<Vec<_>>()
    };
    // A delimiter in the stem can keep a FileLink target yet swallow its
    // label. The other names of the link must retain their old reading.
    if reading(node) != reading(&candidate) {
        return None;
    }
    let targets = tine_text::reference_evidence::rename_targets(&candidate, true);
    targets
        .into_iter()
        .any(|target| match target {
            tine_text::reference_evidence::RewriteTarget::FileLink(range)
                if range == (0..candidate.len()) =>
            {
                crate::link::file_reference(&candidate, names)
                    .is_some_and(|fref| fref.page_name() == to)
            }
            _ => false,
        })
        .then_some(spelling)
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

/// The parser's one reference of `rule` has exactly `name`, optionally at
/// the required range. Used for site-specific name spellings.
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
    inner: Option<&[(&str, &str)]>,
) -> bool {
    let mut block = tine_text::doc::DocBlock::new(node);
    block.set_org(org);
    let source = block.read_for_rename();
    let mut references = source.explicit.iter().filter(|r| {
        (r.rule == rule || matches!((rule, r.rule), ("explicit_nested_link", "explicit_link")))
            && range.as_ref().is_none_or(|range| &r.range == range)
    });
    let (Some(reference), None) = (references.next(), references.next()) else {
        return false;
    };
    reference.name == name
        && inner.is_none_or(|inner| {
            source
                .explicit
                .iter()
                .filter(|r| {
                    !r.slot.encoding
                        && r.range != reference.range
                        && reference.range.start <= r.range.start
                        && r.range.end <= reference.range.end
                })
                .map(|r| (r.name.as_str(), &node[r.range.clone()]))
                .eq(inner.iter().copied())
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
