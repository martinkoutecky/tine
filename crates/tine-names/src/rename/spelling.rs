//! Reader-owned site spelling and edit proposal for page renames (T12, Q35).
//! Both the span writer (`tine-core::refs_rename`) and P2 validation
//! (`tine-core::cm_check`) ask this single owner for how a site spells a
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
            let key = property_key_spelling(to).ok_or(SiteRefusal::PropertyKey)?;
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

/// OG `replace-property-ref!`'s key: lower-cased, whitespace runs hyphenated.
/// `None` when that is no property key (empty, or holding a `:`).
pub fn property_key_spelling(to: &str) -> Option<String> {
    let key = to
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    (!key.is_empty() && !key.contains(':')).then_some(key)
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

#[cfg(test)]
mod link_extent_probe_tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Exact copy of develop's deleted link-extent helper (test oracle only).
    fn legacy_extent(node: &str, org: bool) -> Option<Range<usize>> {
        if node.len() < 4 {
            return None;
        }
        if org {
            return Some(2..node.find("][").unwrap_or(node.len() - 2));
        }
        if node.starts_with("[[") {
            return Some(2..node.len() - 2);
        }
        let split = node.rfind("](")?;
        let target = node.get(split + 2..node.len() - 1)?;
        let lead = target.len() - target.trim_start().len();
        let start = split + 2 + lead + 2;
        Some(start..start + target.trim().len().checked_sub(4)?)
    }

    #[test]
    fn dest_span_rename_equivalence_matrix_has_zero_regressions() {
        let md_wrappers: &[(&str, &str, &str)] = &[
            ("plain", "", ""),
            ("after_line", "first line\n", ""),
            ("blockquote", "> ", ""),
            ("bullet", "- ", ""),
            ("ordered", "1. ", ""),
            ("table", "| a | ", " |"),
            ("heading", "# ", ""),
            ("bold", "**", "**"),
            ("italic", "*", "*"),
            ("crlf", "line1\r\n", "\r\nline2"),
            ("prop_tags", "tags:: ", ""),
            ("prop_ref", "ref:: ", ""),
            ("prop_body", "title:: Page\n", ""),
            ("unicode_pre", "αβγ ", " δ"),
            ("two_links", "[[a]] and ", " and [[b]]"),
            ("after_code", "`code` ", ""),
            ("in_quote_crlf", "> first\r\n> ", ""),
            ("in_list_sub", "- top\n  - ", ""),
            ("md_begin_quote", "#+BEGIN_QUOTE\n", "\n#+END_QUOTE"),
        ];
        let md_shapes: &[(&str, &str)] = &[
            ("wikilink", "[[x]]"),
            ("wikilink_spaces", "[[ x ]]"),
            ("wikilink_slash", "[[a/x]]"),
            ("wikilink_unicode", "[[x]]"),
            ("wikilink_esc_bracket", r"[[x\]]]"),
            ("wikilink_trailing_bs", r"[[x\]]"),
            ("md_pageref", "[l]([[x]])"),
            ("md_pageref_spaces", "[l]( [[x]] )"),
            ("md_pageref_lead_space", "[l]( [[x]])"),
            ("md_pageref_trail_space", "[l]([[x]] )"),
            ("md_pageref_tabs", "[l](\t[[x]]\t)"),
            ("md_pageref_title", r#"[l]([[x]] "t")"#),
            ("md_pageref_meta", "[l]([[x]]){:a 1}"),
            ("md_pageref_title_meta", r#"[l]([[x]] "t"){:a 1}"#),
            ("md_pageref_space_meta", "[l]( [[x]] ){:a 1}"),
            ("md_pageref_angle", "[l](<[[x]]>)"),
            ("md_pageref_angle_title", r#"[l](<[[x]]> "t")"#),
            ("md_pageref_angle_meta", "[l](<[[x]]>){:a 1}"),
            ("md_pageref_img", "![l]([[x]])"),
            ("md_pageref_img_spaces", "![l]( [[x]] )"),
            ("md_pageref_empty_label", "[]([[x]])"),
            ("md_pageref_empty_label_spaces", "[]( [[x]] )"),
            ("md_pageref_esc_label", r"[a\]b]([[x]])"),
            ("md_pageref_esc_label_spaces", r"[a\]b]( [[x]] )"),
            ("md_pageref_nested_label", "[**l**]([[x]])"),
            ("md_pageref_nested_label_spaces", "[**l**]( [[x]] )"),
            ("tag_bracket", "#[[x]]"),
            ("tag_md_link", "#[l]([[x]])"),
            ("embed", "{{embed [[x]]}}"),
            ("macro_arg", "{{renderer [[x]]}}"),
        ];
        let org_wrappers: &[(&str, &str, &str)] = &[
            ("org_plain", "", ""),
            ("org_after_line", "first line\n", ""),
            ("org_heading", "* ", ""),
            ("org_list", "- ", ""),
            ("org_quote", "#+BEGIN_QUOTE\n", "\n#+END_QUOTE"),
            ("org_crlf", "first\r\n", "\r\nsecond"),
            ("org_table", "| a | ", " |"),
            ("org_prop_tags", ":PROPERTIES:\n:tags: ", "\n:END:"),
            ("org_prop_ref", ":PROPERTIES:\n:ref: ", "\n:END:"),
            ("org_unicode_pre", "αβγ ", " δ"),
        ];
        let org_shapes: &[(&str, &str)] = &[
            ("org_wikilink", "[[x]]"),
            ("org_labeled", "[[x][l]]"),
            ("org_labeled_bracket", "[[x][a]b]]"),
            ("org_wrapped", "[[ [[x]] ]]"),
            ("org_wrapped_labeled", "[[ [[x]] ][l]]"),
            ("org_tag_bracket", "#[[x]]"),
            ("org_embed", "{{embed [[x]]}}"),
            ("org_esc", r"[[x\]]"),
        ];

        let mut total_sites = 0usize;
        let mut by_class: BTreeMap<(bool, String), (usize, usize, usize, usize, usize)> =
            BTreeMap::new();
        let mut regressions: Vec<String> = Vec::new();

        let mut run_case = |org: bool,
                            wname: &str,
                            pre: &str,
                            suf: &str,
                            sname: &str,
                            shape: &str| {
            let raw = format!("{pre}{shape}{suf}");
            let mut block = tine_text::doc::DocBlock::new(&raw);
            block.set_org(org);
            let source = block.read_for_rename();
            for r in &source.explicit {
                if r.rule != "explicit_link" || !r.name.contains('x') {
                    continue;
                }
                let node = &raw[r.range.clone()];
                if node.starts_with("file:") || node.contains("(file:") || node.contains(".md)") {
                    continue;
                }
                total_sites += 1;
                let branch_rel = r
                    .slot
                    .run()
                    .filter(|run| run.start >= r.range.start && run.end <= r.range.end)
                    .map(|run| run.start - r.range.start..run.end - r.range.start);
                let dev_rel = legacy_extent(node, org);
                let branch_ok = branch_rel
                    .as_ref()
                    .and_then(|run| reference_spelling(node, run.clone(), "y", org, r.rule, &[]))
                    .is_some();
                let dev_ok = dev_rel
                    .as_ref()
                    .and_then(|run| reference_spelling(node, run.clone(), "y", org, r.rule, &[]))
                    .is_some();
                let entry = by_class.entry((org, sname.to_owned())).or_default();
                entry.0 += 1;
                if dev_rel != branch_rel {
                    entry.1 += 1;
                }
                if dev_ok && !branch_ok {
                    entry.2 += 1;
                    regressions.push(format!(
                        "REGRESSION org={org} wrapper={wname} shape={sname} node={node:?} dev={dev_rel:?} branch={branch_rel:?}"
                    ));
                } else if !dev_ok && branch_ok {
                    entry.3 += 1;
                } else if dev_rel != branch_rel && !dev_ok && !branch_ok {
                    entry.4 += 1;
                }
            }
        };

        for (wname, pre, suf) in md_wrappers {
            for (sname, shape) in md_shapes {
                run_case(false, wname, pre, suf, sname, shape);
            }
        }
        for (wname, pre, suf) in org_wrappers {
            for (sname, shape) in org_shapes {
                run_case(true, wname, pre, suf, sname, shape);
            }
        }

        // Also probe property_refs::members directly across all grammars.
        let mut prop_sites = 0usize;
        let mut prop_by_class: BTreeMap<(bool, String), (usize, usize, usize, usize, usize)> =
            BTreeMap::new();
        for (org, shapes) in [(false, md_shapes), (true, org_shapes)] {
            for grammar in [
                tine_text::property_refs::Grammar::Linkable,
                tine_text::property_refs::Grammar::Parsed,
                tine_text::property_refs::Grammar::Literal,
            ] {
                for (sname, shape) in shapes {
                    for m in tine_text::property_refs::members(shape, org, grammar) {
                        if m.kind != tine_text::property_refs::Kind::Link || !m.name.contains('x') {
                            continue;
                        }
                        prop_sites += 1;
                        let node = &shape[m.token.clone()];
                        let branch_rel = m
                            .run
                            .filter(|run| run.start >= m.token.start && run.end <= m.token.end)
                            .map(|run| run.start - m.token.start..run.end - m.token.start);
                        let dev_rel = legacy_extent(node, org);
                        let branch_ok = branch_rel
                            .as_ref()
                            .and_then(|run| {
                                reference_spelling(
                                    node,
                                    run.clone(),
                                    "y",
                                    org,
                                    "explicit_link",
                                    &[],
                                )
                            })
                            .is_some();
                        let dev_ok = dev_rel
                            .as_ref()
                            .and_then(|run| {
                                reference_spelling(
                                    node,
                                    run.clone(),
                                    "y",
                                    org,
                                    "explicit_link",
                                    &[],
                                )
                            })
                            .is_some();
                        let entry = prop_by_class.entry((org, (*sname).to_owned())).or_default();
                        entry.0 += 1;
                        if dev_rel != branch_rel {
                            entry.1 += 1;
                        }
                        if dev_ok && !branch_ok {
                            entry.2 += 1;
                            regressions.push(format!(
                                "PROP REGRESSION org={org} grammar={grammar:?} shape={sname} node={node:?} dev={dev_rel:?} branch={branch_rel:?}"
                            ));
                        } else if !dev_ok && branch_ok {
                            entry.3 += 1;
                        } else if dev_rel != branch_rel && !dev_ok && !branch_ok {
                            entry.4 += 1;
                        }
                    }
                }
            }
        }

        eprintln!(
            "TOTAL sites probed: {} (body/walk={}, property_refs={})",
            total_sites + prop_sites,
            total_sites,
            prop_sites
        );
        for ((org, sname), (sites, diff_ext, reg, fix, both_ref)) in &by_class {
            if *diff_ext > 0 || *reg > 0 || *fix > 0 || *both_ref > 0 {
                eprintln!(
                    "  walk org={org} shape={sname}: sites={sites} diff_ext={diff_ext} reg={reg} fix={fix} both_refused={both_ref}"
                );
            }
        }
        for ((org, sname), (sites, diff_ext, reg, fix, both_ref)) in &prop_by_class {
            if *diff_ext > 0 || *reg > 0 || *fix > 0 || *both_ref > 0 {
                eprintln!(
                    "  prop org={org} shape={sname}: sites={sites} diff_ext={diff_ext} reg={reg} fix={fix} both_refused={both_ref}"
                );
            }
        }
        assert!(
            regressions.is_empty(),
            "Found {} rename regressions:\n{}",
            regressions.len(),
            regressions.join("\n")
        );
        // Space-padded Markdown links must rename to [[y]] in every wrapper.
        assert_eq!(
            reference_spelling("[l]( [[x]] )", 7..8, "y", false, "explicit_link", &[]).as_deref(),
            Some("y")
        );
        let block = tine_text::doc::DocBlock::new("> [l]( [[x]] )");
        let source = block.read_for_rename();
        let site = source
            .explicit
            .iter()
            .find(|r| r.rule == "explicit_link")
            .unwrap();
        assert_eq!(&"> [l]( [[x]] )"[site.slot.run().unwrap().clone()], "x");
    }
}
