//! The text a page rename writes: every place the one reference answer
//! (`reference_evidence`, the walker over the lsdoc parse of each block) says
//! names a renamed page, plus the page-name arguments of queries and macros,
//! respelled for the new name. Nothing else changes (conceptual model step 2,
//! batch 6; design note `cm-step2-rename-scanner-design.md`).
//!
//! **Classes.** A *reference* (link, tag, embed, nested-link name, Org labelled
//! link, Org headline tag, linkable property member, property key) is
//! rewritten; task markers and priorities are references that are never
//! rewritten (D-20261019-M2(4)). Bare `alias::`/`aliases::` members follow
//! too (D-20261105-CM13, a deliberate OG difference). A *rewrite target*
//! is not a reference but names a page: a
//! query's page-name arguments (`[[x]]`, `#x`, `(page x)`, `(page-ref x)`,
//! `(namespace x)`, `(page-tags …)` and a TQL page-name literal; D-20261031-CMQ),
//! a `[[x]]` in the argument of any other macro but `embed` (cloze, renderer,
//! plugin macros; manager ruling Q2), and the stem of an Org `file:` link
//! (`reference_evidence::rename_targets`). Plain query search text is neither.
//! A query macro inside code stays as written, whether the code is in the
//! block's text, a fence, or a property's value (`query_edits`).
//!
//! **Intentional OG differences** (manager ruling Q2/Q3/Q4, 2026-11-03; a veto
//! item for Martin). OG's `replace-page-ref!` replaces a literal `[[old]]`
//! anywhere in a referencing block's text, and `replace-tag-ref!` a regex
//! `#old`. Here only the parser's references are rewritten, so a `[[old]]`
//! inside math, an HTML comment, inline HTML, after a `\[[` escape, in a
//! `:LOGBOOK:` drawer or in code stays as written, while `word#old`, an Org
//! `[[old][label]]`, Org headline tags and an Org drawer `:tags:` value (which
//! OG's literal replace misses) are rewritten.
//! O7 also leaves and reports a reference inside another reference's name:
//! changing it would repoint that enclosing reference. This follows the
//! confirmed model's nested-reference ruling; Logseq's additional rename
//! of the enclosing pages is the pending decision [CM-NESTED].
//!
//! **Offsets.** Each block's parser offsets are in its raw text (the header line
//! after its structural prefix, continuation lines dedented); they are mapped
//! back to the page text line by line, and an LF offset back to the file's own
//! bytes past each CRLF, so every byte that is not a rewritten name is kept.
//!
//! Cost: one source parse per distinct raw block, shared with the observation;
//! local candidate confirmations and query/property reads remain bounded by
//! their sites. O(page bytes). Pure.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use tine_base::format::Format;

use crate::rename::{
    propose, propose_query_macro, retained_inner, FileLabel, QueryMacros,
    SiteKind as OwnerSiteKind, SiteRefusal, SiteSpec, Substitution,
};
use tine_text::block_text::text_format;
use tine_text::doc::DocBlock;
use tine_text::reference_evidence::RewriteTarget;
use tine_text::text_trace::{TextTrace, TraceError};

/// A covered site model r6 O7 reports: one the span writer cannot faithfully
/// realize (left as it is), or a property key written in key spelling that
/// differs from the new name. B3 decides admission; this writer reports the
/// evidence without refusing the site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub range: Range<usize>,
    pub reason: Unrealized,
    /// What kind of name site it is (model `SiteKind`).
    pub kind: SiteKind,
}

/// Why a covered substitution did not have a faithful native spelling, or
/// (`KeySpelling`) had one only in key spelling. Owned by `crate::rename::SiteRefusal`.
pub type Unrealized = SiteRefusal;

/// The kind of a reported name site (the model's `SiteKind`, the kinds a
/// report can carry: task markers and priorities are fixed sites, O2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SiteKind {
    Link,
    Tag,
    Embed,
    PropertyKey,
    PropertyValue,
    Query,
    MacroArg,
}

impl SiteKind {
    /// The kind of an explicit reference by its rule.
    fn of_rule(rule: &str) -> Self {
        match rule {
            "explicit_tag" => SiteKind::Tag,
            "explicit_embed" => SiteKind::Embed,
            "explicit_property_key" => SiteKind::PropertyKey,
            "implicit_linkable_property" => SiteKind::PropertyValue,
            _ => SiteKind::Link,
        }
    }
}

/// The kind of the name site at `range` of `block` (raw offsets): the
/// explicit reference holding it, else the query macro holding it, else a
/// macro argument (the rewrite targets no reference selects).
fn site_kind_at(
    raw: &str,
    block: &DocBlock,
    range: &Range<usize>,
    queries: &dyn QueryMacros,
) -> SiteKind {
    let within = |outer: &Range<usize>| outer.start <= range.start && range.end <= outer.end;
    if let Some(reference) = block
        .projection()
        .reference_source()
        .explicit
        .iter()
        .find(|reference| within(&reference.range))
    {
        return SiteKind::of_rule(reference.rule);
    }
    if queries.in_query_macro(raw, range) {
        SiteKind::Query
    } else {
        SiteKind::MacroArg
    }
}

/// One physical file's span rewrite and complete-text evidence, all ephemeral.
#[derive(Clone, Debug)]
pub struct RenameProposal {
    pub text: String,
    pub trace: TextTrace,
    pub unrealized: Vec<Site>,
    pub rewritten: HashSet<(String, String)>,
    /// The model's reading of the proposal's input text, from the page parse
    /// the rewrite read; `None` on a proposal rebuilt from a prepared step.
    pub observed: Option<std::sync::Arc<crate::cm_check::Content>>,
}

impl RenameProposal {
    /// Rebind the own title through the reader's title-name span. The title
    /// is one edit, and this is its one producer: `name` (the page's new
    /// identity) with every reference written inside the title rebound, as
    /// it is everywhere else (`old/[[old]]` for `Old/[[Old]]` renamed to
    /// `old`). `name` keeps a tail of the old title verbatim (its namespace
    /// suffix); a reference there is rebound in place. A rebound reference
    /// outside that tail fails encoding/partition validation. Rebinding that changes the title's identity
    /// (`Old/[[Old]]` renamed to `New`: the name says `New/[[Old]]`, its
    /// reference says `[[New]]`), has no faithful image: `TitleIdentity` (Q-TITLE).
    /// Key, spacing and terminators remain protected, as for reference edits.
    /// O(page pieces).
    pub fn rebind_title(&mut self, org: bool, name: &str) -> Result<(), TraceError> {
        let original = &self.trace.inputs[0];
        let format = if org { Format::Org } else { Format::Md };
        let Some(range) = crate::page_title::title_name_span(original, format) else {
            return Ok(());
        };
        self.rebind_title_at(range, name)
    }

    /// Rebind using the native title coordinates already returned by the
    /// reader. Same span writer as `rebind_title`, without reading the input.
    pub(crate) fn rebind_title_at(
        &mut self,
        range: Range<usize>,
        name: &str,
    ) -> Result<(), TraceError> {
        let original = &self.trace.inputs[0];
        let kept = common_suffix_len(&original[range.clone()], name);
        let tail = range.end - kept;
        let mut edits = Vec::new();
        let mut wrappers = HashSet::new();
        let mut rebound = String::new();
        let mut at = tail;
        for (id, p) in self.trace.pieces.iter().enumerate() {
            let Some(to) = self.trace.substitution.get(&id) else {
                continue;
            };
            let wrapped = self.trace.wrappers.contains(&id);
            if p.range.end <= range.start || p.range.start >= range.end {
                if wrapped {
                    wrappers.insert(p.range.clone());
                }
                edits.push((p.range.clone(), to.clone()));
            } else if p.range.start < range.start || p.range.end > range.end {
                return Err(TraceError::Partition);
            } else if p.range.start < tail {
                return Err(TraceError::Substitution);
            } else {
                rebound.push_str(&original[at..p.range.start]);
                let (open, close) = if wrapped { ("[[", "]]") } else { ("", "") };
                rebound.push_str(open);
                rebound.push_str(to);
                rebound.push_str(close);
                at = p.range.end;
            }
        }
        rebound.push_str(&original[at..range.end]);
        let title = format!("{}{rebound}", &name[..name.len() - kept]);
        if !crate::refs::same_page(&title, name) {
            return Err(TraceError::TitleIdentity);
        }
        let at = edits.partition_point(|(r, _)| r.start < range.start);
        edits.insert(at, (range, title));
        let mut trace = TextTrace::default();
        trace.add_input(original, &edits, &[])?;
        trace.wrappers = trace
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| wrappers.contains(&p.range))
            .map(|(id, _)| id)
            .collect();
        trace.ordered_output();
        self.text = trace.render()?;
        trace.check_shadow(&self.text)?;
        self.trace = trace;
        Ok(())
    }
}

/// Byte length of the longest common suffix of `a` and `b`, at a character
/// boundary of both.
fn common_suffix_len(a: &str, b: &str) -> usize {
    a.chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum()
}

/// One rename, prepared once per text via [`Substitution`].
struct Renames<'a> {
    substitution: Substitution<'a>,
    queries: &'a dyn QueryMacros,
    record: bool,
    unrealized: std::cell::RefCell<Vec<Site>>,
}

/// Whether a held block or pre-block needs a rename write or an O7 report.
/// Target-only sites (macro arguments, queries, Org file stems) may have no
/// reference selecting their page; unspellable ones still need a report.
/// Reuses the local rewrite walk and its spelling decisions, O(text bytes),
/// without a page parse, graph scan or I/O.
pub fn rename_target_needs_report_or_write(
    raw: &str,
    org: bool,
    pre: bool,
    pages: &HashMap<String, String>,
    format: crate::refs::RenameFormat<'_>,
) -> bool {
    let renames = Renames::new(pages, format, false);
    let text = if pre {
        rewrite_pre_block(raw, org, &renames, None)
    } else {
        rewrite_block(raw, org, &renames, None)
    };
    text != raw || !renames.unrealized.borrow().is_empty()
}

impl<'a> Renames<'a> {
    /// `pages` maps `page_key(old)` to the new display name.
    fn new(
        pages: &'a HashMap<String, String>,
        format: crate::refs::RenameFormat<'a>,
        record: bool,
    ) -> Self {
        Self {
            substitution: Substitution::from_keyed(pages.clone(), format.names, format.days),
            queries: format.queries,
            record,
            unrealized: Default::default(),
        }
    }

    fn page(&self, name: &str) -> Option<Cow<'_, str>> {
        self.substitution.map_site(name)
    }

    /// The new name of a property key via [`Substitution::map_property_key`].
    fn key(&self, name: &str) -> Option<Cow<'_, str>> {
        self.substitution.map_property_key(name)
    }

    fn edit(&self, range: Range<usize>, name: &str, to: &str, spelling: String) -> Edit {
        (
            range,
            spelling,
            self.record
                .then(|| Box::new((name.to_owned(), to.to_owned()))),
        )
    }

    fn miss(&self, range: Range<usize>, reason: Unrealized, kind: SiteKind) {
        self.unrealized.borrow_mut().push(Site {
            range,
            reason,
            kind,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn propose_into(
        &self,
        spec: &SiteSpec<'_>,
        base: usize,
        miss_range: Range<usize>,
        from: &str,
        to: &str,
        kind: SiteKind,
        edits: &mut Vec<Edit>,
    ) -> Option<String> {
        match propose(spec, to, self.substitution.file_name_format()) {
            Ok(proposed) => {
                let edit_range = base + proposed.range.start..base + proposed.range.end;
                edits.push(self.edit(edit_range, from, to, proposed.replacement.clone()));
                Some(proposed.replacement)
            }
            Err(refusal) => {
                self.miss(miss_range, refusal, kind);
                None
            }
        }
    }
}

type Edit = (Range<usize>, String, Option<Box<(String, String)>>);

/// The one reference rewrite a page rename applies to a page's text: every
/// place the reference evidence says names a renamed page (links, tags,
/// embeds, nested-link names, linkable property members, property keys) and
/// every page-name argument of a query or macro, respelled for the new name;
/// every other byte is kept. Keys are raw old names, normalized here; values
/// are display names. Pure, O(text).
pub fn rename_rewrite(
    text: &str,
    is_org: bool,
    renames: &[(String, String)],
    format: crate::refs::RenameFormat<'_>,
) -> String {
    rename_rewrite_recording(text, is_org, renames, format, None)
}

/// [`rename_rewrite`] that also records its edits: if supplied, `rewritten`
/// receives distinct old/new logical-name pairs of edits actually spliced into
/// the text (including macro/query/file-link targets).
pub fn rename_rewrite_recording(
    text: &str,
    is_org: bool,
    renames: &[(String, String)],
    format: crate::refs::RenameFormat<'_>,
    rewritten: Option<&mut HashSet<(String, String)>>,
) -> String {
    let renames: HashMap<String, String> = renames
        .iter()
        .map(|(from, to)| (crate::refs::normalize(from), to.clone()))
        .collect();
    let r = Renames::new(&renames, format, rewritten.is_some());
    rewrite_page(text, is_org, &r, rewritten)
}

/// [`rename_rewrite`] with the renames already keyed by `normalize(old)`.
pub fn rename_rewrite_keyed(
    text: &str,
    is_org: bool,
    renames: &HashMap<String, String>,
    format: crate::refs::RenameFormat<'_>,
) -> String {
    let r = Renames::new(renames, format, false);
    rewrite_page(text, is_org, &r, None)
}

/// Rewrite a whole page `text` (`.md` or `.org`). Returns `text` unchanged when
/// nothing names a renamed page.
fn rewrite_page(
    text: &str,
    is_org: bool,
    renames: &Renames<'_>,
    rewritten: Option<&mut HashSet<(String, String)>>,
) -> String {
    if renames.substitution.is_empty() {
        return text.to_owned();
    }
    // The page parse reads LF text (`doc::normalize_line_endings`): find the
    // edits there and place them in the file's own bytes. Normalizing drops the
    // `\r` of each CRLF and turns a lone `\r` into `\n`, so an LF offset moves
    // by the CRLFs before it.
    let readings = tine_text::doc::RenameReadings::default();
    let lf = tine_text::doc::normalize_line_endings(text);
    let edits = page_edits(&lf, is_org, renames, &readings, None);
    if edits.is_empty() {
        return text.to_owned();
    }
    let crlf = lf_offsets_of_crlf(text);
    let original = |at: usize| at + crlf.partition_point(|lf_at| *lf_at < at);
    splice(
        text,
        edits
            .into_iter()
            .map(|(range, to, name)| (original(range.start)..original(range.end), to, name)),
        rewritten,
    )
}

/// Prepare the physical span rewrite with its checked complete-text certificate
/// and covered sites that could not be realized. O(page bytes), no I/O.
pub fn rename_proposal(
    text: &str,
    is_org: bool,
    renames: &HashMap<String, String>,
    format: crate::refs::RenameFormat<'_>,
) -> Result<RenameProposal, TraceError> {
    let r = Renames::new(renames, format, true);
    proposal_read(text, is_org, &r, false, |_, _| ()).map(|(proposal, ())| proposal)
}

/// A rename proposal and native reader coordinates from its same input parse.
/// Merge allocation needs both; neither caller parses the input again.
/// O(file bytes + projections), transient file-local data, no I/O.
pub fn rename_described_proposal(
    text: &str,
    is_org: bool,
    renames: &HashMap<String, String>,
    format: crate::refs::RenameFormat<'_>,
) -> Result<(RenameProposal, tine_text::doc::native::NativeDocument), TraceError> {
    let r = Renames::new(renames, format, true);
    let (mut proposal, mut native) = proposal_read(text, is_org, &r, true, |doc, map| {
        tine_text::doc::native::NativeDocument::from_read(
            text,
            is_org,
            doc,
            map.expect("mapped read"),
        )
    })?;
    if let Some(mapped) = native
        .title
        .as_ref()
        .and_then(|title| r.substitution.map_name(title).map(|n| n.into_owned()))
    {
        if let Some(range) = &native.title_range {
            proposal.rebind_title_at(range.clone(), &mapped)?;
        }
    }
    if is_org {
        standing_header_references(&mut native, text, &proposal.trace)?;
    }
    Ok((proposal, native))
}

/// The references an Org header entry carries where a merge places it alone
/// (O6's leftover): an entry this rename edits, and a non-field line, are
/// read as they will stand, the edited text in its own drawer, through the
/// pre-block reader. A non-field line can sit inside a construct its
/// neighbours open (a quote), which its leftover line leaves; a whole-title
/// replacement can remove or introduce inner references. An unedited field
/// keeps the document reader's reading in context. Linear in header lines
/// and read entry bytes; transient entry buffers.
fn standing_header_references(
    native: &mut tine_text::doc::native::NativeDocument,
    text: &str,
    trace: &tine_text::text_trace::TextTrace,
) -> Result<(), TraceError> {
    let edits: Vec<_> = trace
        .pieces
        .iter()
        .enumerate()
        .take_while(|(_, p)| p.range.start < native.end)
        .filter_map(|(id, p)| trace.substitution.get(&id).map(|s| (&p.range, s)))
        .collect();
    let mut cursor = 0;
    for n in 0..native.lines.len() {
        let (line, edit) = (&native.lines[n], |c: usize| edits.get(c).map(|(r, _)| *r));
        while edit(cursor).is_some_and(|r| r.end <= line.content.start) {
            cursor += 1;
        }
        let field = line.property.is_some() || line.drawer.is_some() || line.frame || line.blank;
        if field && !edit(cursor).is_some_and(|r| r.start < line.content.end) {
            continue;
        }
        let mut raw = String::new();
        let drawer = line.drawer.map(|d| native.drawers[d]);
        if let Some((open, _)) = drawer {
            raw.push_str(&text[native.lines[open].content.clone()]);
        }
        let mut at = line.content.start;
        while let Some((range, value)) = edits
            .get(cursor)
            .filter(|(r, _)| r.start < line.content.end)
        {
            if range.start < at || range.end > line.content.end {
                return Err(TraceError::Partition);
            }
            raw.push_str(&text[at..range.start]);
            raw.push_str(value);
            at = range.end;
            cursor += 1;
        }
        let close = drawer.map(|(_, close)| native.lines[close].content.clone());
        for part in [Some(at..line.content.end), close].into_iter().flatten() {
            raw.push_str(&text[part]);
            if tine_text::doc::line_terminator(&raw).is_empty() {
                raw.push('\n');
            }
        }
        let raw = tine_text::org::lone_cr_to_lf(&raw);
        let entries = tine_text::page_properties::pre_block_projections(&raw, true);
        let mut references = Vec::new();
        for (_, block) in entries {
            for r in block.projection().reference_source().explicit {
                if !matches!(r.rule, "explicit_task_marker" | "explicit_priority") {
                    let (name, rule) = (r.name.clone(), r.rule);
                    references.push(tine_text::doc::native::NativeReference { name, rule });
                }
            }
        }
        native.lines[n].references = references;
    }
    Ok(())
}

fn proposal_read<T>(
    text: &str,
    is_org: bool,
    renames: &Renames<'_>,
    mapped: bool,
    carry: impl FnOnce(tine_text::doc::Document, Option<tine_text::doc::SourceMap>) -> T,
) -> Result<(RenameProposal, T), TraceError> {
    let readings = tine_text::doc::RenameReadings::default();
    let tine_text::doc::Outlined {
        lf,
        document: doc,
        headers,
        map,
    } = tine_text::doc::read_native_page(text, is_org, mapped);
    let format = if is_org { Format::Org } else { Format::Md };
    let observed = crate::cm_check::observe_with_readings(
        &doc,
        format,
        renames.substitution.file_name_format(),
        renames.substitution.days(),
        &readings,
        renames.queries,
    );
    let edits = if renames.substitution.is_empty() {
        Vec::new()
    } else {
        page_edits(&lf, is_org, renames, &readings, Some((&headers, &doc)))
    };
    let crlf = lf_offsets_of_crlf(text);
    let original = |at: usize| at + crlf.partition_point(|lf_at| *lf_at < at);
    let mut rewritten = HashSet::new();
    let mut wrappers = HashSet::new();
    let edits: Vec<_> = edits
        .into_iter()
        .map(|(range, to, name)| {
            let range = original(range.start)..original(range.end);
            if text[range.clone()] != to {
                if let Some(name) = name {
                    rewritten.insert(*name);
                }
            }
            // Encoders return native wrappers; the substitution itself names
            // only the semantic token. Keep their inserts explicit in evidence.
            let to = if let Some(inner) = to.strip_prefix("[[").and_then(|s| s.strip_suffix("]]")) {
                if text[range.clone()] != *inner {
                    wrappers.insert(range.clone());
                    inner.to_owned()
                } else {
                    to
                }
            } else {
                to
            };
            (range, to)
        })
        .collect();
    let mut trace = TextTrace::default();
    trace.add_input(text, &edits, &[])?;
    trace.wrappers = trace
        .pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| wrappers.contains(&p.range))
        .map(|(id, _)| id)
        .collect();
    trace.ordered_output();
    let text = trace.render()?;
    trace.check_shadow(&text)?;
    let unrealized = renames
        .unrealized
        .take()
        .into_iter()
        .map(|site| Site {
            range: original(site.range.start)..original(site.range.end),
            ..site
        })
        .collect();
    Ok((
        RenameProposal {
            text,
            trace,
            unrealized,
            rewritten,
            observed: Some(std::sync::Arc::new(observed)),
        },
        carry(doc, map),
    ))
}

/// [`rename_rewrite_keyed`] for one held block's raw body.
/// `rewritten` records applied edits as [`rename_rewrite_recording`] does.
pub fn rename_block_raw(
    raw: &str,
    is_org: bool,
    renames: &HashMap<String, String>,
    format: crate::refs::RenameFormat<'_>,
    rewritten: Option<&mut HashSet<(String, String)>>,
) -> String {
    let r = Renames::new(renames, format, rewritten.is_some());
    rewrite_block(raw, is_org, &r, rewritten)
}

/// [`rename_rewrite_keyed`] for a held page DTO's `pre_block`: its page
/// properties. `rewritten` records applied edits as
/// [`rename_rewrite_recording`] does.
pub fn rename_pre_block(
    pre: &str,
    is_org: bool,
    renames: &HashMap<String, String>,
    format: crate::refs::RenameFormat<'_>,
    rewritten: Option<&mut HashSet<(String, String)>>,
) -> String {
    let r = Renames::new(renames, format, rewritten.is_some());
    rewrite_pre_block(pre, is_org, &r, rewritten)
}

/// Rewrite one held block's raw text for rename inspection.
fn rewrite_block(
    raw: &str,
    is_org: bool,
    renames: &Renames<'_>,
    rewritten: Option<&mut HashSet<(String, String)>>,
) -> String {
    let readings = tine_text::doc::RenameReadings::default();
    let mut block = DocBlock::new(raw);
    block.set_org(is_org);
    splice(
        raw,
        settle(block_edits(raw, is_org, &block, renames, &readings)),
        rewritten,
    )
}

/// Rewrite a held page's pre-block text for rename inspection.
fn rewrite_pre_block(
    pre: &str,
    is_org: bool,
    renames: &Renames<'_>,
    rewritten: Option<&mut HashSet<(String, String)>>,
) -> String {
    let readings = tine_text::doc::RenameReadings::default();
    splice(
        pre,
        settle(pre_block_edits(pre, is_org, renames, &readings)),
        rewritten,
    )
}

/// The LF-text offset of the `\n` of every CRLF in `text`.
fn lf_offsets_of_crlf(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (removed, (at, _)) in text.match_indices("\r\n").enumerate() {
        out.push(at - removed);
    }
    out
}

/// Apply source-ordered, non-overlapping edits.
fn splice(
    text: &str,
    edits: impl DoubleEndedIterator<Item = Edit>,
    mut rewritten: Option<&mut HashSet<(String, String)>>,
) -> String {
    let mut out = text.to_owned();
    for (range, to, name) in edits.rev() {
        if let (Some(names), Some(name)) = (&mut rewritten, name) {
            if text[range.clone()] != to {
                names.insert(*name);
            }
        }
        out.replace_range(range, &to);
    }
    out
}

/// Source order, one edit per place: an edit inside an earlier, wider one is
/// dropped (the outer node is respelled whole, as `#[[x]]` is by its tag).
fn settle(mut edits: Vec<Edit>) -> std::vec::IntoIter<Edit> {
    edits.sort_by(|a, b| {
        a.0.start
            .cmp(&b.0.start)
            .then_with(|| b.0.end.cmp(&a.0.end))
    });
    let mut out: Vec<Edit> = Vec::with_capacity(edits.len());
    for edit in edits {
        if out.last().is_some_and(|last| edit.0.start < last.0.end) {
            continue;
        }
        out.push(edit);
    }
    out.into_iter()
}

/// Settled LF page edits. `parsed` supplies the outline and blocks; `readings`
/// shares their reader evidence with the check's input observation.
fn page_edits(
    text: &str,
    is_org: bool,
    renames: &Renames<'_>,
    readings: &tine_text::doc::RenameReadings,
    parsed: Option<(&[tine_text::Slot], &tine_text::doc::Document)>,
) -> Vec<Edit> {
    #[cfg(feature = "test-counters")]
    tine_text::text_trace::work::page_walk();
    // An outline lsdoc cannot represent has no blocks: the page parse reads the
    // whole text as the pre-block (`doc::parse`), and so does the rename.
    let headers = match parsed {
        Some((headers, _)) => headers.to_vec(),
        None => tine_text::doc::headers(text, text_format(is_org)).unwrap_or_default(),
    };
    let mut parsed_blocks = Vec::new();
    if let Some((_, doc)) = parsed {
        fn flat<'d>(blocks: &'d [DocBlock], out: &mut Vec<&'d DocBlock>) {
            for block in blocks {
                out.push(block);
                flat(&block.children, out);
            }
        }
        flat(&doc.roots, &mut parsed_blocks);
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    let lines: Vec<&str> = if body.is_empty() {
        Vec::new()
    } else {
        body.split('\n').collect()
    };
    let mut line_starts = vec![0usize];
    line_starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
    let mut edits = Vec::new();
    let first = headers.first().map_or(lines.len(), |header| header.line);
    if first > 0 {
        let pre_end = line_starts.get(first).copied().unwrap_or(text.len());
        edits.extend(pre_block_edits(&text[..pre_end], is_org, renames, readings));
    }
    for (n, header) in headers.iter().enumerate() {
        let end = headers.get(n + 1).map_or(lines.len(), |next| next.line);
        // Mirror `outline::blocks`: the header line after its prefix, then each
        // continuation dedented; remember where each piece starts in the page.
        let first_line = &lines[header.line][header.prefix..];
        let mut raw = first_line.to_string();
        let mut pieces = vec![(0usize, line_starts[header.line] + header.prefix)];
        for (k, line) in lines.iter().enumerate().take(end).skip(header.line + 1) {
            let kept = tine_text::doc::continuation_raw(line, header.dedent);
            raw.push('\n');
            pieces.push((raw.len(), line_starts[k] + line.len() - kept.len()));
            raw.push_str(kept);
        }
        let own;
        let block = match parsed_blocks.get(n).filter(|block| block.raw() == raw) {
            Some(block) => *block,
            None => {
                let mut block = DocBlock::new(raw.as_str());
                block.set_org(is_org);
                own = block;
                &own
            }
        };
        let misses = renames.unrealized.borrow().len();
        for (range, to, name) in block_edits(&raw, is_org, block, renames, readings) {
            let at = pieces.partition_point(|(start, _)| *start <= range.start) - 1;
            let (piece_start, page_start) = pieces[at];
            let piece_end = pieces.get(at + 1).map_or(raw.len(), |(start, _)| start - 1);
            if range.end <= piece_end {
                let shift = page_start - piece_start;
                edits.push((range.start + shift..range.end + shift, to, name));
            } else {
                let kind = site_kind_at(&raw, block, &range, renames.queries);
                renames.miss(range, Unrealized::CrossPiece, kind);
            }
        }
        for site in &mut renames.unrealized.borrow_mut()[misses..] {
            let mapped = |at| {
                let (start, page) = pieces[pieces.partition_point(|(start, _)| *start <= at) - 1];
                page + at - start
            };
            site.range = mapped(site.range.start)..mapped(site.range.end);
        }
    }
    settle(edits).collect()
}

/// The edits of a pre-block, in its own offsets: its page properties' and its
/// prose's (the two blocks the store reads there, batch 8), unsettled.
/// Parses `pre` once through `tine_text::page_properties::read_pre_block_header`.
fn pre_block_edits(
    pre: &str,
    is_org: bool,
    renames: &Renames<'_>,
    readings: &tine_text::doc::RenameReadings,
) -> Vec<Edit> {
    let header = tine_text::page_properties::read_pre_block_header(pre, is_org);
    let mut edits = property_edits(pre, is_org, &header, renames, readings);
    if let Some(range) = header.prose {
        let raw = &pre[range.clone()];
        let mut block = DocBlock::new(raw);
        block.set_org(is_org);
        let misses = renames.unrealized.borrow().len();
        edits.extend(
            block_edits(raw, is_org, &block, renames, readings)
                .into_iter()
                .map(|(r, to, name)| (r.start + range.start..r.end + range.start, to, name)),
        );
        for site in &mut renames.unrealized.borrow_mut()[misses..] {
            site.range = site.range.start + range.start..site.range.end + range.start;
        }
    }
    edits
}

/// The edits of a pre-block's page properties, in its own offsets, using the
/// single-parse header projection (`PreBlockHeader`).
fn property_edits(
    pre: &str,
    is_org: bool,
    header: &tine_text::page_properties::PreBlockHeader,
    renames: &Renames<'_>,
    readings: &tine_text::doc::RenameReadings,
) -> Vec<Edit> {
    let Some(pieces) = &header.pieces else {
        return Vec::new();
    };
    if header.raw.is_empty() {
        return Vec::new();
    }
    let raw = &header.raw;
    let block = tine_text::page_properties::property_projection(raw, is_org);
    let misses = renames.unrealized.borrow().len();
    let edits = block_edits(raw, is_org, &block, renames, readings);
    for site in &mut renames.unrealized.borrow_mut()[misses..] {
        if let Some((start, _, at)) = pieces
            .iter()
            .find(|(start, end, _)| *start <= site.range.start && site.range.end <= *end)
        {
            site.range = site.range.start - start + at..site.range.end - start + at;
        } else {
            site.reason = Unrealized::CrossPiece;
            site.range = 0..pre.len();
        }
    }
    edits
        .into_iter()
        .filter_map(|(range, to, name)| {
            let Some((start, _, at)) = pieces
                .iter()
                .find(|(start, end, _)| *start <= range.start && range.end <= *end)
            else {
                let kind = site_kind_at(raw, &block, &range, renames.queries);
                renames.miss(0..pre.len(), Unrealized::CrossPiece, kind);
                return None;
            };
            Some((range.start - start + at..range.end - start + at, to, name))
        })
        .collect()
}

/// The edits of one block, in its raw offsets (unsettled).
/// Every site spelling and read-back decision delegates to
/// `tine_names::rename::propose` and `tine_names::rename::propose_query_macro`.
fn block_edits(
    raw: &str,
    is_org: bool,
    block: &DocBlock,
    renames: &Renames<'_>,
    readings: &tine_text::doc::RenameReadings,
) -> Vec<Edit> {
    #[cfg(test)]
    tests::BLOCK_WALKS.with(|walks| walks.set(walks.get() + 1));
    let source = readings.read(block);
    let projection = block.projection();
    let file_name_format = renames.substitution.file_name_format();
    let mut edits = Vec::new();
    for (index, reference) in source.explicit.iter().enumerate() {
        // A property member in a macro is rewritten as its macro argument.
        if reference.slot.encoding || reference.slot.in_macro {
            continue;
        }
        let range = reference.range.clone();
        let Some(node) = raw.get(range.clone()) else {
            continue;
        };
        if reference.slot.nested {
            if renames.page(&reference.name).is_some() {
                renames.miss(
                    reference.slot.extent.clone(),
                    Unrealized::NativeSpelling,
                    SiteKind::of_rule(reference.rule),
                );
            }
            continue;
        }
        match reference.rule {
            // Permanent exceptions (D-20261019-M2(4)).
            "explicit_task_marker" | "explicit_priority" => {}
            "explicit_property_key" => {
                if let Some(to) = renames.key(&reference.name) {
                    let spec = SiteSpec::new(
                        OwnerSiteKind::PropertyKey,
                        node,
                        0..node.len(),
                        is_org,
                        reference.rule,
                    );
                    if let Some(key) = renames.propose_into(
                        &spec,
                        range.start,
                        range.clone(),
                        &reference.name,
                        &to,
                        SiteKind::PropertyKey,
                        &mut edits,
                    ) {
                        if key != to.as_ref() {
                            renames.miss(range, Unrealized::KeySpelling, SiteKind::PropertyKey);
                        }
                    }
                }
            }
            "implicit_linkable_property" => {
                if let Some(to) = renames.page(&reference.name) {
                    let spec = SiteSpec::new(
                        OwnerSiteKind::PropertyValue,
                        node,
                        0..node.len(),
                        is_org,
                        reference.rule,
                    );
                    renames.propose_into(
                        &spec,
                        range.start,
                        range,
                        &reference.name,
                        &to,
                        SiteKind::PropertyValue,
                        &mut edits,
                    );
                }
            }
            "explicit_tag" => {
                let Some(to) = renames.page(&reference.name) else {
                    continue;
                };
                let slot = if node.starts_with('#') {
                    reference.slot.extent.start - range.start
                        ..reference.slot.extent.end - range.start
                } else {
                    0..node.len()
                };
                let spec = SiteSpec::new(OwnerSiteKind::Tag, node, slot, is_org, reference.rule);
                renames.propose_into(
                    &spec,
                    range.start,
                    range,
                    &reference.name,
                    &to,
                    SiteKind::Tag,
                    &mut edits,
                );
            }
            "explicit_link" | "explicit_nested_link" => propose_link_site(
                raw,
                reference,
                source.explicit[index + 1..].iter(),
                is_org,
                OwnerSiteKind::Link,
                SiteKind::Link,
                renames,
                &mut edits,
            ),
            "explicit_embed" => {
                if let Some(to) = renames.page(&reference.name) {
                    let slot = reference
                        .slot
                        .run()
                        .map(|r| r.start - range.start..r.end - range.start)
                        .unwrap_or(0..0);
                    let spec =
                        SiteSpec::new(OwnerSiteKind::Embed, node, slot, is_org, reference.rule);
                    renames.propose_into(
                        &spec,
                        range.start,
                        range,
                        &reference.name,
                        &to,
                        SiteKind::Embed,
                        &mut edits,
                    );
                }
            }
            _ => {}
        }
    }
    let mut fallback = None;
    let days = renames
        .substitution
        .days()
        .unwrap_or_else(|| fallback.insert(tine_config::date::JournalFormat::default()));
    for query in renames
        .queries
        .page_names(raw, &projection.regions, is_org, days)
    {
        let macro_name = &query.name;
        match propose_query_macro(
            raw,
            &query.argument,
            query.argument_start,
            &query.names,
            &renames.substitution,
            macro_name,
            renames.queries,
            days,
        ) {
            Ok(query_edits) => {
                for edit in query_edits {
                    edits.push(renames.edit(edit.range, &edit.from, &edit.to, edit.replacement));
                }
            }
            Err(failed_ranges) => {
                for range in failed_ranges {
                    renames.miss(range, Unrealized::StoredQuery, SiteKind::Query);
                }
            }
        }
    }
    for (index, target) in source.targets.iter().cloned().enumerate() {
        match target {
            RewriteTarget::FileLink(range) => {
                if let Some(fref) = raw
                    .get(range.clone())
                    .and_then(|slice| crate::link::file_reference(slice, file_name_format))
                {
                    let stem_range = fref.stem_range();
                    let stem = range.start + stem_range.start..range.start + stem_range.end;
                    if let Some(to) = renames.page(fref.page_name()) {
                        let spec = SiteSpec {
                            file_link: Some(&raw[range]),
                            ..SiteSpec::new(
                                OwnerSiteKind::OrgFile,
                                &raw[stem.clone()],
                                0..stem.len(),
                                true,
                                "file_link",
                            )
                        };
                        renames.propose_into(
                            &spec,
                            stem.start,
                            stem,
                            fref.page_name(),
                            &to,
                            SiteKind::Link,
                            &mut edits,
                        );
                    }
                }
            }
            // A `}` would end the macro early: retain its old bytes.
            RewriteTarget::MacroLink(reference) => {
                let inner = source.targets[index + 1..]
                    .iter()
                    .filter_map(|target| match target {
                        RewriteTarget::MacroLink(r) => Some(r),
                        _ => None,
                    });
                propose_link_site(
                    raw,
                    &reference,
                    inner,
                    is_org,
                    OwnerSiteKind::MacroArg,
                    SiteKind::MacroArg,
                    renames,
                    &mut edits,
                );
            }
        }
    }
    edits
}

#[allow(clippy::too_many_arguments)]
fn propose_link_site<'a>(
    raw: &str,
    reference: &tine_text::reference_evidence::SlottedPageRef,
    following: impl Iterator<Item = &'a tine_text::reference_evidence::SlottedPageRef>,
    is_org: bool,
    owner_kind: OwnerSiteKind,
    report_kind: SiteKind,
    renames: &Renames<'_>,
    edits: &mut Vec<Edit>,
) {
    let range = reference.range.clone();
    let name = &reference.name;
    let Some(to) = renames.page(name) else {
        return;
    };
    if reference.slot.nested {
        renames.miss(
            reference.slot.extent.clone(),
            Unrealized::NativeSpelling,
            report_kind,
        );
        return;
    }
    let node = &raw[range.clone()];
    let file_name_format = renames.substitution.file_name_format();
    if let Some(label) = FileLabel::read(raw, reference, is_org) {
        let slot = label.run.clone().unwrap_or(0..0);
        let spec = SiteSpec {
            label: Some(&label),
            ..SiteSpec::new(owner_kind, node, slot, is_org, reference.rule)
        };
        match propose(&spec, &to, file_name_format) {
            Ok(proposed) => {
                edits.push(renames.edit(
                    range.start + proposed.range.start..range.start + proposed.range.end,
                    name,
                    &to,
                    proposed.replacement,
                ));
            }
            Err(SiteRefusal::MacroLink) => {
                let run = label.run.as_ref().unwrap_or(&label.label);
                renames.miss(
                    range.start + run.start..range.start + run.end,
                    Unrealized::MacroLink,
                    report_kind,
                );
            }
            Err(refusal) => renames.miss(
                range.start + label.label.start..range.start + label.label.end,
                refusal,
                report_kind,
            ),
        }
        return;
    }
    if let Some(at) = reference.slot.run() {
        let inner = at.start - range.start..at.end - range.start;
        let mut following = following
            .take_while(|r| r.range.start < range.end)
            .filter(|r| !r.slot.encoding && r.range.end <= range.end)
            .peekable();
        let prefix = if following.peek().is_some() {
            renames.substitution.map_prefix(name)
        } else {
            0
        };
        let expected_inner: Vec<_> =
            retained_inner(at.clone(), prefix, following.map(|r| (r.range.clone(), r)))
                .map(|(_, r)| (r.name.as_str(), &raw[r.range.clone()]))
                .collect();
        let spec = SiteSpec {
            inner: &expected_inner,
            ..SiteSpec::new(owner_kind, node, inner, is_org, reference.rule)
        };
        renames.propose_into(
            &spec,
            range.start,
            at.clone(),
            name,
            &to,
            report_kind,
            edits,
        );
    } else {
        renames.miss(
            reference.slot.extent.clone(),
            Unrealized::NativeSpelling,
            report_kind,
        );
    }
}

#[cfg(test)]
mod tests {
    //! Rename reads a property value for code once, however many query macros
    //! it holds (qs-leftovers-1109 round 2; PC-1, PC-3, PC-5).
    use super::{HashMap, HashSet};
    use crate::refs::RenameFormat;
    use crate::rename::TestQueryMacros;
    use std::time::{Duration, Instant};
    use tine_base::format::Format;
    use tine_config::FileNameFormat;

    thread_local! {
        pub(super) static BLOCK_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn test_fmt() -> RenameFormat<'static> {
        RenameFormat::with_names(FileNameFormat::TripleLowbar, &TestQueryMacros)
    }

    /// O2 per site (round 2 finding 1): page `2026 10 26` is no day, but its
    /// property-key spelling `2026-10-26` is, and a query argument spelled as a
    /// day is a day site too. Both keep their spelling, as a `[[2026-10-26]]`
    /// link does; the ordinary sites around them follow the rename.
    #[test]
    fn a_day_spelled_property_key_stays() {
        let days = tine_config::date::JournalFormat::default();
        let format = RenameFormat::new(FileNameFormat::TripleLowbar, &days, &TestQueryMacros);
        let pages = HashMap::from([("2026 10 26".into(), "New".into())]);
        let text = "- [[2026 10 26]]\n  2026-10-26:: value\n";
        let got = crate::refs::rename_proposal(text, false, &pages, format);
        assert_eq!(got.unwrap().text, "- [[New]]\n  2026-10-26:: value\n");
    }

    /// A rename rewrites exactly a property value's members (the one owner).
    /// `**[[a]]**` is no member (OG's property references are top level), so
    /// it names no page and OG's rename (`page.cljs` `rename-update-refs!`,
    /// which rewrites only the blocks in the page's `:block/_refs`) leaves it;
    /// a macro's link is a member and follows as the macro's argument.
    #[test]
    fn a_rename_rewrites_exactly_the_property_members() {
        let pages = HashMap::from([("a".into(), "New".into())]);
        for (org, text, want) in [
            (
                false,
                "alias:: **[[a]]**\n\n- b\n",
                "alias:: **[[a]]**\n\n- b\n",
            ),
            (true, "#+alias: /[[a]]/\n* b\n", "#+alias: /[[a]]/\n* b\n"),
            (
                false,
                "- b\n  foo:: {{renderer [[a]]}}, {{embed [[a]]}}\n  tags:: x, [[a]]\n",
                "- b\n  foo:: {{renderer [[New]]}}, {{embed [[New]]}}\n  tags:: x, [[New]]\n",
            ),
        ] {
            let got = crate::refs::rename_proposal(text, org, &pages, test_fmt()).unwrap();
            assert_eq!(got.text, want, "{text:?}");
            assert!(got.unrealized.is_empty(), "{text:?}: {:?}", got.unrealized);
        }
    }

    /// REG-MD-DIRECTIVE-RENAME-WS: a rename replaces only the bytes of the old
    /// name in a property or directive key or value, keeping the whitespace
    /// around it, over the generated cases (`key_ref_tests`) and the past
    /// findings' inputs (the reviews of eeaea2fee F6 and a1ce3f8cd F1).
    #[test]
    fn a_rename_writes_the_new_name_in_the_name_slot_only() {
        let pages = HashMap::from([("old".into(), "New".into())]);
        let rename = |text: &str, org| {
            crate::refs::rename_proposal(text, org, &pages, test_fmt())
                .map(|p| p.text)
                .ok()
        };
        let cases = crate::key_ref_tests::cases();
        let wrong = (cases.iter())
            .filter(|case| rename(&case.text, case.org).as_deref() != Some(&*case.want))
            .map(|case| (&case.text, rename(&case.text, case.org)))
            .collect::<Vec<_>>();
        let n = cases.len();
        assert!(wrong.is_empty(), "{} of {n}: {wrong:?}", wrong.len());
        for text in [
            "- Title\n  \u{1a}#+ old : value\n",
            "- Title\n  \u{1a}#+\told\t: value\n",
            "- Title\n  \u{1a}#+\u{c}old: value\n",
            "- Title\n   \u{1a} #+old: value\n",
            "- Title\n  #+tags: \u{1a}Old\n",
            "Title\n#+ old: value\nBody\n",
            "Title\r\n#+\u{85}old: value\r\nBody\r\n",
        ] {
            let want = text.replace("old", "new").replace("Old", "New");
            assert_eq!(rename(text, false), Some(want), "{text:?}");
        }
    }

    /// REG-PROP-VALUE-LEAD: a value's rename replaces only `Old`, keeping the edges the value
    /// reader drops (`tags:: \u{1a}Old` → `tags:: \u{1a}New`), over the value lines that name
    /// `Old` (`key_ref_tests::value_cases`), the bare-CR pages (renamed as on develop) and the
    /// NEL-led prose (D7: its links rename, its `#+key` never).
    #[test]
    fn a_value_rename_keeps_the_edges_the_value_drops() {
        use crate::key_ref_tests as table;
        let pages = HashMap::from([("old".into(), "New".into())]);
        let rename = |text: &str, org| {
            crate::refs::rename_proposal(text, org, &pages, test_fmt())
                .map(|p| p.text)
                .ok()
        };
        let values = table::value_cases().into_iter().map(|v| v.case);
        let mut cases: Vec<_> = values.filter(|c| c.text.contains("Old")).collect();
        cases.extend(table::bare_cr_pages());
        for (text, _, want) in table::NEL_PROSE {
            let (text, want) = (text.into(), want.into());
            cases.push(table::Case {
                text,
                org: false,
                want,
            });
        }
        let wrong = (cases.iter())
            .filter(|case| rename(&case.text, case.org).as_deref() != Some(&*case.want))
            .map(|case| (&case.text, rename(&case.text, case.org)))
            .collect::<Vec<_>>();
        let n = cases.len();
        assert!(wrong.is_empty(), "{} of {n}: {wrong:?}", wrong.len());
        // R2e: the row and its evidence name `\u{1a}Old` (Logseq's name too), but the page
        // header rename re-parses its rows written as native lines and skips the second U+001A
        // there: the concepts KNA row (a second answerer), recorded as it is, not a goal.
        let text = "#+tags: \u{1a}\u{feff}\u{1a}Old\n* B";
        assert_eq!(
            rename(text, true).as_deref(),
            Some("#+tags: \u{1a}\u{feff}\u{1a}New\n* B")
        );
    }

    #[test]
    fn a_day_spelled_query_argument_stays() {
        let days = tine_config::date::JournalFormat::default();
        let format = || RenameFormat::new(FileNameFormat::TripleLowbar, &days, &TestQueryMacros);
        let pages = HashMap::from([
            ("other".into(), "New".into()),
            ("2026-10-26".into(), "New".into()),
        ]);
        let text = "- {{query [[2026-10-26]]}} [[Other]]\n";
        let got = crate::refs::rename_proposal(text, false, &pages, format());
        assert_eq!(got.unwrap().text, "- {{query [[2026-10-26]]}} [[New]]\n");
    }

    #[test]
    fn query_collection_rename_quotes_edn_tokens_and_preserves_protected_operands() {
        let rewrite = |text: &str, from: &str, to: &str| -> String {
            let map = HashMap::from([(from.to_lowercase(), to.to_owned())]);
            crate::refs::rename_proposal(text, false, &map, test_fmt())
                .unwrap()
                .text
        };
        assert_eq!(
            rewrite("- {{query (tags [#Old])}}\n", "Old", "_foo"),
            "- {{query (tags [#[[_foo]]])}}\n"
        );
        for to in ["a]b", "01", "true", "nil", "a;b", "2026Plan"] {
            assert_eq!(
                rewrite("- {{query (tags [Old])}}\n", "Old", to),
                format!("- {{{{query (tags [\"{to}\"])}}}}\n")
            );
        }
        assert_eq!(
            rewrite("- {{query (tags [#_ Old Keep])}}\n", "Old", "New"),
            "- {{query (tags [#_ Old Keep])}}\n"
        );
        assert_eq!(
            rewrite(
                "- {{query (tags [Old])}} {{query (tags [^:x Old])}}\n",
                "Old",
                "Two Words"
            ),
            "- {{query (tags [\"Two Words\"])}} {{query (tags [^:x Old])}}\n"
        );
        assert_eq!(
            rewrite("- {{query (tags [^:x 1:30])}}\n", "1:30", "Renamed"),
            "- {{query (tags [^:x 1:30])}}\n"
        );
        assert_eq!(
            rewrite("- {{query (tags [01])}}\n", "1", "Renamed"),
            "- {{query (tags [01])}}\n"
        );
    }

    /// A query reads fewer characters in a bare tag than a line of text does (`og::tokenize`).
    #[test]
    fn a_renamed_query_tag_is_bare_only_when_the_query_reads_it_whole() {
        let map = |to: &str| HashMap::from([("old".into(), to.to_owned())]);
        for (to, text_tag, query_tag) in [
            ("New", "#New", "#New"),
            ("a/b_c.d-e", "#a/b_c.d-e", "#a/b_c.d-e"),
            ("Two Words", "#[[Two Words]]", "#[[Two Words]]"),
            ("c++", "#c++", "#[[c++]]"),
            ("C&C", "#C&C", "#[[C&C]]"),
            ("\u{1f4da}Books", "#\u{1f4da}Books", "#[[\u{1f4da}Books]]"),
            ("a[b", "#[[a[b]]", "#[[a[b]]"),
        ] {
            for query in [
                "#Old",
                "(and #Old [[Q]])",
                "(or #Old [[Q]])",
                "(not #Old)",
                "(page-tags #Old)",
            ] {
                let text = format!("- #Old {{{{query {query}}}}}\n");
                let got = crate::refs::rename_proposal(&text, false, &map(to), test_fmt());
                let want = format!("- {text_tag} {{{{query {query}}}}}\n");
                let want = want.replace("#Old", query_tag);
                assert_eq!(got.unwrap().text, want, "{to} in {query}");
            }
        }
    }

    #[test]
    fn query_collection_joined_tokens_and_invalid_multibyte_escapes() {
        let days = tine_config::date::JournalFormat::default();
        let today = tine_config::date::JournalDate::from_ordinal(20260904);
        let rewrite = |text: &str, from: &str, to: &str| -> String {
            let map = HashMap::from([(from.to_lowercase(), to.to_owned())]);
            crate::refs::rename_proposal(text, false, &map, test_fmt())
                .unwrap()
                .text
        };

        // F3: `\` and `^` inside a running macro token keep the whole authored word as one name.
        let joined: &[(&str, &[&str])] = &[
            (r"(tags [Old\B])", &[r"Old\B"]),
            (r"(page-tags (:Old\space))", &[r"Old\space"]),
            (r"(tags [#Old\u0041])", &[r"Old\u0041"]),
            ("(tags [Old^:x Next])", &["Old^:x", "Next"]),
            (r"(tags [Old\東京])", &[r"Old\東京"]),
            ("(tags [Old^:x])", &["Old^:x"]),
        ];
        for (form, want_names) in joined {
            let (query, _) =
                tine_query::parse_query_text(form, tine_query::QueryDialect::Og, today);
            assert!(
                query.diagnostics.is_empty(),
                "{form}: unexpected diagnostics {:?}",
                query.diagnostics
            );
            let got_names: Vec<String> = tine_query::og::page_name_arguments(form, &days)
                .into_iter()
                .map(|(_, name)| name)
                .collect();
            assert_eq!(got_names, *want_names, "{form}");
            let doc = format!("- {{{{query {form}}}}}\n");
            assert_eq!(
                rewrite(&doc, "Old", "New"),
                doc,
                "{form}: renaming Old must leave joined token as written"
            );
        }
        // Writer still quotes new names that Logseq's EDN reader cannot read bare (D-20261221-QRQ).
        assert_eq!(
            rewrite("- {{query (tags [Old])}}\n", "Old", r"A\B"),
            "- {{query (tags [\"A\\\\B\"])}}\n"
        );
        assert_eq!(
            rewrite("- {{query (tags [Old])}}\n", "Old", "a^b"),
            "- {{query (tags [\"a^b\"])}}\n"
        );
        // `\` and `^` at the start of a token keep character and metadata meaning.
        assert_eq!(
            rewrite("- {{query (tags [^:x Old])}}\n", "Old", "New"),
            "- {{query (tags [^:x New])}}\n"
        );
        assert_eq!(
            rewrite("- {{query (tags [\\a])}}\n", "a", "New"),
            "- {{query (tags [\\a])}}\n"
        );

        // F1: invalid multibyte string escapes report a char boundary and diagnose without panicking.
        let invalid_escapes = [
            "(tags [\"\\é\"])",
            "(task (\"\\汉\"))",
            "(priority #{\"\\😀\"})",
            "(page-tags [#_ \"\\é\" A])",
            "(tags [^\"\\é\" A])",
        ];
        for form in invalid_escapes {
            let (query, _) =
                tine_query::parse_query_text(form, tine_query::QueryDialect::Og, today);
            assert!(
                query
                    .diagnostics
                    .iter()
                    .any(|d| d.kind == tine_query::ir::DiagnosticKind::Syntax),
                "{form}: expected Syntax diagnostic, got {:?}",
                query.diagnostics
            );
            assert!(
                tine_query::og::page_name_arguments(form, &days).is_empty(),
                "{form}: expected no page names"
            );
            let doc = format!("- {{{{query {form}}}}}\n");
            assert_eq!(rewrite(&doc, "Old", "New"), doc, "{form}");
        }
    }

    #[test]
    fn certificates_keep_the_minimum_partition_and_linear_rewrite_budget() {
        for n in [1, 64, 512] {
            let text = "- [[Old]]\n".repeat(n);
            let map = HashMap::from([("old".into(), "New".into())]);
            let start = Instant::now();
            let p = crate::refs::rename_proposal(&text, false, &map, test_fmt()).unwrap();
            assert_eq!(p.text, "- [[New]]\n".repeat(n));
            assert_eq!(p.trace.inputs.len(), 1);
            assert_eq!(
                p.trace.pieces.len(),
                2 * n + 1,
                "one edit and one intervening protected piece per site, plus the leading piece"
            );
            assert_eq!(p.trace.output.len(), p.trace.pieces.len());
            assert_eq!(p.trace.substitution.len(), n);
            assert!(start.elapsed()<Duration::from_secs(1),"PC-3: 512 references, including partition/render/check, keep the existing one-second rewrite budget");
        }
    }

    #[test]
    fn own_title_rebinding_certifies_only_the_name_span() {
        for (text, want, org) in [
            (
                "TITLE::  Old  \r\n- body\r\n",
                "TITLE::  New  \r\n- body\r\n",
                false,
            ),
            (
                "#+TITLE:  Old  \r\n* body\r\n",
                "#+TITLE:  New  \r\n* body\r\n",
                true,
            ),
        ] {
            let format = if org { Format::Org } else { Format::Md };
            let span = crate::page_title::own_title_span(text, format, "Old").unwrap();
            assert_eq!(&text[span], "Old");
            let mut p =
                crate::refs::rename_proposal(text, org, &HashMap::new(), test_fmt()).unwrap();
            p.rebind_title(org, "New").unwrap();
            assert_eq!(p.text, want);
            assert_eq!(p.trace.substitution.len(), 1);
            let id = *p.trace.substitution.keys().next().unwrap();
            assert_eq!(p.trace.original(id), "Old");
        }
    }

    /// Review r6 F1: a case-only rename of namespace `Old` to `old` reaches a
    /// child whose title holds `[[old]]`; that reference's substitution is
    /// byte-identical and must not overlap the whole-title edit.
    #[test]
    fn rebind_title_ignores_a_byte_identical_reference_inside_the_title() {
        for (text, org, want) in [
            (
                "title:: Old/[[old]]\n- body\n",
                false,
                "title:: old/[[old]]\n- body\n",
            ),
            (
                "#+TITLE: Old/[[old]]\n* body\n",
                true,
                "#+TITLE: old/[[old]]\n* body\n",
            ),
        ] {
            let map = HashMap::from([("old".into(), "old".into())]);
            let mut p = crate::refs::rename_proposal(text, org, &map, test_fmt()).unwrap();
            p.rebind_title(org, "old/[[old]]").unwrap();
            assert_eq!(p.text, want);
        }
    }

    /// Review r7 F1 (the r6 family): the title is one edit holding the new
    /// identity with its inner references rebound, so no inner reference edit
    /// can overlap it; an identity the rebound title would not name refuses.
    #[test]
    fn rebind_title_is_one_edit_with_its_references_rebound() {
        for org in [false, true] {
            let (key, bullet) = if org {
                ("#+TITLE: ", "*")
            } else {
                ("title:: ", "-")
            };
            let page = |title: &str| format!("{key}{title}\n{bullet} [[Old]]\n");
            let case = HashMap::from([("old".into(), "old".into())]);
            let new = HashMap::from([("old".into(), "New".into())]);
            for (map, title, name, want) in [
                (&case, "Old/[[Old]]", "old/[[Old]]", Some("old/[[old]]")),
                (&case, "Old/[[old]]", "old/[[old]]", Some("old/[[old]]")),
                (
                    &case,
                    "Old/[[Old]] [[OLD]]",
                    "old/[[Old]] [[OLD]]",
                    Some("old/[[old]] [[old]]"),
                ),
                (&new, "Old/[[X]]", "New/[[X]]", Some("New/[[X]]")),
                (&new, "Old/[[Old]]", "New/[[Old]]", None),
            ] {
                let text = page(title);
                let mut p = crate::refs::rename_proposal(&text, org, map, test_fmt()).unwrap();
                let to = map["old"].clone();
                match want {
                    Some(want) => {
                        p.rebind_title(org, name).unwrap();
                        assert_eq!(p.text, format!("{key}{want}\n{bullet} [[{to}]]\n"));
                        let title_edits = p
                            .trace
                            .substitution
                            .keys()
                            .filter(|id| p.trace.original(**id).starts_with("Old/"))
                            .count();
                        assert_eq!(title_edits, 1, "{title}");
                    }
                    None => assert_eq!(
                        p.rebind_title(org, name),
                        Err(tine_text::text_trace::TraceError::TitleIdentity),
                        "{title}"
                    ),
                }
            }
        }
    }

    #[test]
    fn rebind_title_refuses_an_inner_edit_outside_the_kept_tail() {
        let links = HashMap::from([("old".into(), "New".into())]);
        let mut proposal = crate::refs::rename_proposal(
            "title:: Old/[[Old]]\n- body\n",
            false,
            &links,
            test_fmt(),
        )
        .unwrap();
        assert_eq!(
            proposal.rebind_title(false, "New/Child"),
            Err(tine_text::text_trace::TraceError::Substitution)
        );
    }

    /// Model r6 O1 ("every reference") with O7 ("a site that can spell the new
    /// name is rewritten; one that cannot is left and reported"): a Markdown
    /// file link is a link named by its label (`[Old](file:x.md)`,
    /// `[Old](../pages/x.md)`), so its label is respelled like an Org file
    /// link's. A `]` is written escaped, the spelling the parser reads back as
    /// `a]b` (residual F1 ruling: the parser confirms the spelling, no
    /// character list refuses it); a new name no label spelling holds (a line
    /// break) leaves it as it is and reports the site.
    #[test]
    fn a_markdown_file_link_label_follows_the_rename_or_is_reported() {
        for target in ["file:x.md", "../pages/x.md"] {
            let text = format!("- see [Old]({target})\n");
            let map = HashMap::from([(crate::page_key("Old").into_string(), "New".to_owned())]);
            let p = crate::refs::rename_proposal(&text, false, &map, test_fmt()).unwrap();
            assert_eq!(p.text, format!("- see [New]({target})\n"), "{target}");
            assert!(p.unrealized.is_empty(), "{target}: {:?}", p.unrealized);
            let proposal = |to: &str| {
                let map = HashMap::from([(crate::page_key("Old").into_string(), to.to_owned())]);
                crate::refs::rename_proposal(&text, false, &map, test_fmt()).unwrap()
            };
            let p = proposal("a]b");
            assert_eq!(p.text, format!("- see [a\\]b]({target})\n"), "{target}");
            assert!(p.unrealized.is_empty(), "{target}: {:?}", p.unrealized);
            let parsed = tine_text::render::parse_projection(&p.text, false);
            let names: Vec<String> =
                tine_text::reference_evidence::project(&p.text, false, &parsed.0)
                    .explicit
                    .iter()
                    .map(|reference| reference.name.clone())
                    .collect();
            assert_eq!(names, ["a]b"], "{target}: the reader's name");
            let p = proposal("a\nb");
            assert_eq!(p.text, text, "{target}: no label holds a line break");
            let [site] = p.unrealized.as_slice() else {
                panic!("{target}: one reported site: {:?}", p.unrealized);
            };
            assert_eq!(site.kind, super::SiteKind::Link, "{target}");
            assert_eq!(&text[site.range.clone()], "Old", "{target}");
        }
    }

    /// M6b (TX-walk-runs): file-link labels follow OG `get-page-reference` /
    /// `lsdoc::refs::first_label_value` — formatted labels (`[**Old**](file:x.md)`,
    /// `[[file:x.org][*Old*]]`) and split markup labels are not page references,
    /// so rename leaves them untouched with zero unrealized reports; plain labels
    /// still respell or report when a new name cannot be spelled.
    #[test]
    fn a_formatted_file_link_label_is_respelled_in_its_run_or_reported() {
        let proposal = |text: &str, org: bool, to: &str| {
            let map = HashMap::from([(crate::page_key("Old").into_string(), to.to_owned())]);
            crate::refs::rename_proposal(text, org, &map, test_fmt()).unwrap()
        };
        for (text, org, to) in [
            ("- [**Old**](file:x.md)\n", false, "New"),
            ("- [*Old*](../pages/x.md)\n", false, "New"),
            ("* h [[file:x.org][*Old*]]\n", true, "New"),
            ("- [**Ol**_d_](file:x.md)\n", false, "New"),
            ("- [Ol`d`](file:x.md)\n", false, "New"),
            ("* h [[file:x.org][*Ol*d]]\n", true, "New"),
            ("- [**Ol**d](file:x.md)\n", false, "New"),
        ] {
            let p = proposal(text, org, to);
            assert_eq!(p.text, text, "{text}");
            assert!(p.unrealized.is_empty(), "{text}: {:?}", p.unrealized);
        }
        // Plain label with a new name no spelling of the label holds: reported.
        let text = "- [Old](file:x.md)\n";
        let p = proposal(text, false, "a\nb");
        assert_eq!(p.text, text);
        let [site] = p.unrealized.as_slice() else {
            panic!("{text}: one reported site: {:?}", p.unrealized);
        };
        assert_eq!(site.reason, super::Unrealized::LinkLabel);
        assert_eq!(site.kind, super::SiteKind::Link);
        assert_eq!(&text[site.range.clone()], "Old");
    }

    /// Review round 2, residual F1 (manager ruling, 2026-11-16): a label's
    /// new spelling is confirmed by the parser, never by a character list. A
    /// destination holding a Markdown escape (`New\\Tail`, `a\#b`, `a\*b`)
    /// or other inline syntax is either written so that the link reads as
    /// exactly that name, or the label is left and reported: never a label
    /// that reads as another name. Plain and formatted labels, an image, Org.
    #[test]
    fn a_label_respelling_reads_as_the_new_name_or_is_reported() {
        let name_of = |text: &str, org: bool| -> Vec<String> {
            let parsed = tine_text::render::parse_projection(text, org);
            tine_text::reference_evidence::project(text, org, &parsed.0)
                .explicit
                .iter()
                .filter(|reference| reference.rule == "explicit_link")
                .map(|reference| reference.name.clone())
                .collect()
        };
        let mut respelled = Vec::new();
        for (text, org) in [
            ("- [Old](file:x.md)\n", false),
            ("- ![Old](../pages/x.md)\n", false),
            ("* h [[file:x.org][Old]]\n", true),
        ] {
            for to in [
                r"New\\Tail",
                r"a\#b",
                r"a\*b",
                "a*b",
                "a]b",
                "a_b",
                "&amp;",
                "New",
            ] {
                let map = HashMap::from([(crate::page_key("Old").into_string(), to.to_owned())]);
                let p = crate::refs::rename_proposal(text, org, &map, test_fmt()).unwrap();
                if p.text == text {
                    let [site] = p.unrealized.as_slice() else {
                        panic!("{text} -> {to}: left, so one report: {:?}", p.unrealized);
                    };
                    assert_eq!(site.reason, super::Unrealized::LinkLabel, "{text} -> {to}");
                } else {
                    assert_eq!(name_of(&p.text, org), [to], "{text} -> {to}: {}", p.text);
                    assert!(
                        p.unrealized.is_empty(),
                        "{text} -> {to}: {:?}",
                        p.unrealized
                    );
                    respelled.push((text, to));
                }
            }
        }
        // The known failing family is now written faithfully in Markdown:
        // the escaped spelling reads back as the name.
        for to in [r"New\\Tail", r"a\#b", r"a\*b"] {
            assert!(
                respelled.contains(&("- [Old](file:x.md)\n", to)),
                "{to}: {respelled:?}"
            );
        }
        assert!(respelled.contains(&("* h [[file:x.org][Old]]\n", "New")));
    }

    /// Review round 2 follow-up: an image link is a site only when the parser
    /// names a page by it. Then its label follows like a file link's;
    /// otherwise it is no site: untouched and unreported. Either way nothing
    /// the parser named is dropped silently.
    #[test]
    fn an_image_link_is_a_site_only_when_the_parser_names_it() {
        for target in ["../assets/x.png", "file:x.md", "../pages/x.md"] {
            let text = format!("- ![Old]({target})\n");
            let parsed = tine_text::render::parse_projection(&text, false);
            let named = tine_text::reference_evidence::project(&text, false, &parsed.0)
                .explicit
                .iter()
                .any(|reference| reference.name == "Old");
            let map = HashMap::from([(crate::page_key("Old").into_string(), "New".to_owned())]);
            let p = crate::refs::rename_proposal(&text, false, &map, test_fmt()).unwrap();
            let want = if named {
                format!("- ![New]({target})\n")
            } else {
                text.clone()
            };
            assert_eq!(p.text, want, "{target}: parser names it: {named}");
            assert!(p.unrealized.is_empty(), "{target}: {:?}", p.unrealized);
        }
    }

    #[test]
    fn proposal_reports_each_unrealized_covered_site() {
        use super::SiteKind as K;
        use crate::rename::SiteRefusal::*;
        // Model r6 O7: a key respelled into key spelling is reported as such
        // (slice 2; it was `PropertyKey`, which now means a key that cannot
        // hold the new name), and every site carries its kind.
        for (text, org, old, to, reason, kind) in [
            (
                "* heading :Old:\n",
                true,
                "Old",
                "two words",
                HeadlineTag,
                K::Tag,
            ),
            (
                "- Old:: value\n",
                false,
                "Old",
                "Two Words",
                KeySpelling,
                K::PropertyKey,
            ),
            // D-20261220-QA6 IM4: a key Logseq's parser cannot read back.
            (
                "- Old:: value\n",
                false,
                "Old",
                "a(b",
                PropertyKey,
                K::PropertyKey,
            ),
            (
                "- {{query (page [[Old]])}}\n",
                false,
                "Old",
                "bad}name",
                StoredQuery,
                K::Query,
            ),
            (
                "- {{renderer [[Old]]}}\n",
                false,
                "Old",
                "bad}name",
                MacroLink,
                K::MacroArg,
            ),
            (
                "- {{query (page \"Old\n  name\")}}\n",
                false,
                "Old\nname",
                "New",
                CrossPiece,
                K::Query,
            ),
        ] {
            let map = HashMap::from([(crate::page_key(old).into_string(), to.to_owned())]);
            let p = crate::refs::rename_proposal(text, org, &map, test_fmt()).unwrap();
            assert!(
                p.unrealized
                    .iter()
                    .any(|s| s.reason == reason && s.kind == kind),
                "{reason:?} {kind:?}: {:?}",
                p.unrealized
            );
            p.trace.check(&p.text, &p.trace.substitution).unwrap();
        }
    }

    #[test]
    fn recording_applied_names_reuses_the_rewrite_walk_within_the_budget() {
        let map = vec![("Old".into(), "New".into())];
        for n in [1, 64, 512] {
            let text = "- [[Old/link]] #Old/tag {{renderer [[Old/macro]]}} {{query (page [[Old/query]])}}\n".repeat(n);
            BLOCK_WALKS.with(|walks| walks.set(0));
            let plain = crate::refs::rename_rewrite_recording(&text, false, &map, test_fmt(), None);
            let walks = BLOCK_WALKS.with(|walks| walks.replace(0));
            let mut names = HashSet::new();
            let start = Instant::now();
            let recorded = crate::refs::rename_rewrite_recording(
                &text,
                false,
                &map,
                test_fmt(),
                Some(&mut names),
            );
            assert!(
                start.elapsed() < Duration::from_secs(1),
                "PC-3: recording 512 blocks must keep the existing one-second rewrite budget"
            );
            assert_eq!(recorded, plain);
            assert_eq!(walks, n);
            assert_eq!(BLOCK_WALKS.with(|walks| walks.replace(0)), n);
            assert_eq!(
                names.len(),
                4,
                "repeated edits retain one pair per distinct rewrite"
            );
            for (from, to) in names {
                assert_eq!(to, from.replacen("Old/", "New/", 1));
            }
            let start = Instant::now();
            let proposal = crate::refs::rename_proposal(
                &text,
                false,
                &HashMap::from([("old".into(), "New family".into())]),
                test_fmt(),
            )
            .unwrap();
            assert_eq!(BLOCK_WALKS.with(|walks| walks.replace(0)), n);
            assert_eq!(
                proposal.trace.wrappers.len(),
                n,
                "one explicit tag wrapper per block"
            );
            proposal.trace.check_shadow(&proposal.text).unwrap();
            assert!(
                start.elapsed() < Duration::from_secs(1),
                "PC-3: ordered certificates keep the one-second rewrite budget"
            );
        }
        // Macro safety rejects these proposed edits; collecting at lookup
        // time would incorrectly report both names as moved.
        let mut names = HashSet::new();
        let text = "- {{renderer [[Old/macro]]}} {{query (page [[Old/query]])}}\n";
        assert_eq!(
            crate::refs::rename_rewrite_recording(
                text,
                false,
                &[("Old".into(), "Bad}name".into())],
                test_fmt(),
                Some(&mut names)
            ),
            text
        );
        assert!(names.is_empty());
    }

    const OLD: &str = "{{tine-query @page and name = 'Old'}}";
    const NEW: &str = "{{tine-query @page and name = 'New'}}";

    fn rename(text: &str, is_org: bool) -> String {
        crate::refs::rename_rewrite(
            text,
            is_org,
            &[("Old".to_owned(), "New".to_owned())],
            test_fmt(),
        )
    }

    /// `n` macros side by side in one value, every second one inside a code
    /// span written with `mark`: the value before and after the rename.
    fn value_of(n: usize, mark: &str) -> (String, String) {
        let spelled = |renamed: bool| {
            (0..n)
                .map(|i| match (i % 2, renamed) {
                    (1, _) => format!("{mark}{OLD}{mark}"),
                    (_, true) => NEW.to_owned(),
                    _ => OLD.to_owned(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        (spelled(false), spelled(true))
    }

    /// A value is read once, whether it holds one macro or four hundred, in a
    /// Markdown property and in an Org drawer; the answer is the same as one
    /// read per macro gave: the macros outside code follow, those in code stay.
    /// (The `VALUE_PARSES == 1` counter check moved to `tine_query::page_names`.)
    #[test]
    fn a_value_with_many_macros_is_read_once() {
        for n in [1, 2, 10, 400] {
            let (md, md_to) = value_of(n, "`");
            let (org, org_to) = value_of(n, "~");
            for (text, want, is_org) in [
                (
                    format!("- x\n  q:: {md}\n"),
                    format!("- x\n  q:: {md_to}\n"),
                    false,
                ),
                (
                    format!("* x\n:PROPERTIES:\n:Q: {org}\n:END:\n"),
                    format!("* x\n:PROPERTIES:\n:Q: {org_to}\n:END:\n"),
                    true,
                ),
            ] {
                assert_eq!(rename(&text, is_org), want, "n = {n}, org = {is_org}");
            }
        }
    }

    /// A value without a query macro is not read, and neither is a macro in the
    /// block's text. (Counter check lives in `tine_query::page_names`.)
    #[test]
    fn values_without_a_macro_are_not_read() {
        let text = format!("- {OLD}\n  a:: plain\n  b:: `code`\n  c:: {{{{embed [[Keep]]}}}}\n");
        assert_eq!(rename(&text, false), text.replace(OLD, NEW));
    }

    /// Exactly one read per value that holds a macro, in a page property and in
    /// block properties, and none for the values and text beside them.
    /// (Counter check lives in `tine_query::page_names`.)
    #[test]
    fn each_value_holding_a_macro_is_read_once() {
        let text = format!(
            "type:: {OLD} {OLD}\n\n- x {OLD}\n  a:: {OLD} `{OLD}` {OLD}\n  b:: plain `code`\n  c:: `{OLD}`\n- y\n  d:: {OLD}\n"
        );
        let want = format!(
            "type:: {NEW} {NEW}\n\n- x {NEW}\n  a:: {NEW} `{OLD}` {NEW}\n  b:: plain `code`\n  c:: `{OLD}`\n- y\n  d:: {NEW}\n"
        );
        assert_eq!(rename(&text, false), want);
    }

    /// PC-1/PC-3 timing budget, in the form of sync_diff_tests.rs's
    /// `similarity_pairing_is_bounded_on_giant_single_line_blocks` (an
    /// `Instant`, a bound, a message naming the rule): a 76 kB value of 2000
    /// macros renames in time linear in its length, about 0.06 s unoptimized
    /// (the bound leaves 16x for a busy host). Reading it once per macro
    /// (round 1) took 11.6 s here.
    #[test]
    fn a_value_with_many_macros_renames_within_the_budget() {
        let (before, after) = value_of(2000, "`");
        let text = format!("- x\n  q:: {before}\n");
        let start = Instant::now();
        let got = rename(&text, false);
        let took = start.elapsed();
        assert_eq!(got, format!("- x\n  q:: {after}\n"));
        assert!(
            took < Duration::from_secs(1),
            "PC-3: a property value is read once for all its macros, not once per macro ({took:?})"
        );
    }
}
