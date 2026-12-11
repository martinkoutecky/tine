//! Pure graph data types and file-name classification helpers. File I/O lives
//! in `tine-store`; these values can be serialized for clients or exports.

use crate::page_header::title_property_in;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use tine_base::format::Format;
use tine_names::PageKind;
use tine_text::block_text::text_format;

/// The stem of an Org `file:` link's path, the part that names a page through
/// the file-name codec ([`tine_names::decode_page_name`]): its range in `link`, the link's
/// whole text (`[[file:dir/stem.ext]]` or `[[file:…][label]]`). `None` for a
/// link with no `file:` path or an empty stem. The one reading for the rename
/// writer and the model check. Cost O(link bytes).
pub fn org_file_link_stem(link: &str) -> Option<std::ops::Range<usize>> {
    let body = link
        .get(2..link.len().saturating_sub(2))?
        .strip_prefix("file:")?;
    let path = &body[..body.find("][").unwrap_or(body.len())];
    let slash = path.rfind('/').map_or(0, |at| at + 1);
    let file = &path[slash..];
    let stem_len = file.rfind('.').unwrap_or(file.len());
    let start = "[[file:".len() + slash;
    (stem_len > 0).then(|| start..start + stem_len)
}

/// First nonempty `title::` in the preamble; Org also accepts `#+title:` and
/// `:title:`. The preamble is exactly the page model's `pre_block`: the text
/// before the first block-opening line as the outline authority
/// (`crate::outline`, lsdoc) reads it. A leading unbulleted `# heading` is
/// a block, so a `title::` under it is that block's property, not the page's
/// (OG `extract.cljc` `get-page-name` takes `title` only from leading
/// properties); a bullet-looking line inside a fence is not a boundary.
/// `content` is the whole file or a prefix that [`preamble_read`] reported
/// settled. `None` when no supported title precedes that boundary. Cost one
/// lsdoc outline parse, O(content bytes); no I/O or error.
pub fn page_title_from_preamble(content: &str, format: Format) -> Option<String> {
    page_title_line(content, format).map(|line| content[line.value].to_owned())
}

/// How much of a page [`page_title_from_preamble`] needs, for a reader that
/// streams whole lines from the start of the file.
#[deny(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreambleRead {
    /// The prefix ends at the first block; its title has been read in the
    /// same outline parse (`None` means the preamble has no title).
    Settled(Option<String>),
    /// Read the next line and ask again.
    More,
    /// Only the whole file decides where the preamble ends.
    Whole,
}

/// Whether `prefix` (whole lines from the start of a page, the last one just
/// read; called once per line) settles the preamble, so that
/// [`page_title_from_preamble`] over it answers as over the whole file.
/// Settled only while every line before the first block is blank, a property
/// line or an Org directive/drawer line: those cannot open a literal region
/// (fence, `#+BEGIN_…`) that a later line closes and that would hide the
/// block line (an unclosed fence in a prefix does not hide it). Any other
/// preamble line answers [`PreambleRead::Whole`]. Cost O(last line) per
/// line; one lsdoc outline parse of the prefix at a line starting with `-`,
/// `#` or `*`. Pure, infallible.
pub fn preamble_read(prefix: &str, format: Format) -> PreambleRead {
    let body = prefix.strip_suffix('\n').unwrap_or(prefix);
    let body = body.strip_suffix('\r').unwrap_or(body);
    let last = body.rsplit(['\r', '\n']).next().unwrap_or("");
    let trimmed = last.trim_start();
    let inert = trimmed.trim_end().is_empty()
        || lsdoc::markdown_property_line(last).is_some()
        || (format == Format::Org && org_meta_line(trimmed));
    if inert {
        return PreambleRead::More;
    }
    if trimmed.starts_with(['-', '#', '*']) {
        let end = preamble_end(prefix, format);
        if end < prefix.len() {
            return PreambleRead::Settled(
                page_title_line_before(prefix, format, end)
                    .map(|line| prefix[line.value].to_owned()),
            );
        }
    }
    PreambleRead::Whole
}

/// An Org `#+key: value` directive (not a `#+BEGIN_…` opener) or a `:key:`
/// drawer line.
fn org_meta_line(trimmed: &str) -> bool {
    let directive = trimmed
        .strip_prefix("#+")
        .and_then(|rest| rest.split_once(':'))
        .is_some_and(|(key, _)| {
            !key.is_empty()
                && !key.to_ascii_lowercase().starts_with("begin")
                && !key.contains(char::is_whitespace)
        });
    let drawer = trimmed
        .strip_prefix(':')
        .and_then(|rest| rest.split_once(':'))
        .is_some_and(|(key, _)| !key.is_empty() && !key.contains(char::is_whitespace));
    directive || drawer
}

/// The span of the page header title's name value (as [`page_title_from_header`]
/// reads it: a `title::` property, Org `#+title:` directive or `:title:`
/// drawer line) when that title still names `old` (`refs::same_page`). `None`:
/// no title, or a title naming another page (user content a rename must not
/// touch). The renamed title's bytes have one producer,
/// `refs::RenameProposal::rebind_title`; this only answers whether the title
/// is the page's own. Cost O(content bytes); no I/O or error.
pub fn own_title_span(content: &str, format: Format, old: &str) -> Option<std::ops::Range<usize>> {
    let value = title_name_span(content, format)?;
    crate::refs::same_page(&content[value.clone()], old).then_some(value)
}

/// The title in the parser-owned page header, before the outline or in its
/// first properties-only root. Uses the same header selection as the model
/// observation and the alias reader. Cost O(content bytes), one outline parse;
/// no I/O. `None` when the selected header has no nonempty title.
pub fn page_title_from_header(content: &str, format: Format) -> Option<String> {
    title_name_span(content, format).map(|value| content[value].to_owned())
}

/// Preamble-only title, used by file classification and streaming reads.
struct TitleLine {
    value: std::ops::Range<usize>,
}

/// Byte length of the page's preamble: where the outline authority opens the
/// first block, else the whole text (as `doc::parse`/`org::parse_org` read it).
fn preamble_end(content: &str, format: Format) -> usize {
    // Same length as `content` (a lone `\r` becomes `\n`), so offsets carry over.
    let text = crate::org::lone_cr_to_lf(content);
    crate::outline::first_header_start(&text, text_format(format.is_org())).unwrap_or(text.len())
}

fn page_title_line(content: &str, format: Format) -> Option<TitleLine> {
    page_title_line_before(content, format, preamble_end(content, format))
}

pub(crate) fn title_name_span(content: &str, format: Format) -> Option<std::ops::Range<usize>> {
    // A necessary token, not header recognition: avoid parsing ordinary
    // referrers with no title key. The parser still owns every candidate.
    if !content
        .as_bytes()
        .windows(5)
        .any(|token| token.eq_ignore_ascii_case(b"title"))
    {
        return None;
    }
    let read = crate::doc::read_native_page(content, format.is_org(), true);
    let doc = &read.document;
    let raw = crate::page_header::page_header_text(
        doc.pre_block.as_deref(),
        doc.roots.first().map(crate::doc::DocBlock::raw),
    )?;
    let regions = tine_text::block_regions::parse_document(raw, format == Format::Org);
    let value = &title_property_in(&regions)?.value_range;
    let (from, to) = (value.0, value.1);
    // The parser owns the header selection and property recognition; the
    // reader's source map places its offset. A native property value is one line.
    let start = read.map?.native(doc.pre_block.is_none().then_some(0), from);
    Some(start..start + to - from)
}

fn page_title_line_before(content: &str, format: Format, end: usize) -> Option<TitleLine> {
    let text = crate::org::lone_cr_to_lf(content);
    let regions = tine_text::block_regions::parse_document(&text[..end], format == Format::Org);
    let p = title_property_in(&regions)?;
    Some(TitleLine {
        value: p.value_range.0..p.value_range.1,
    })
}

/// If `stem` is a sync tool's conflict copy of another file, return the base file
/// stem it shadows. Recognises the GENERATED shapes only (a page whose name
/// merely resembles one stays a real page):
///
/// - Syncthing: `name.sync-conflict-YYYYMMDD-HHMMSS-DEVICEID`
///   (`conflictName` in syncthing `lib/model/folder_sendrecv.go`; the device id
///   is the modifying device's short id — up to 7 base32 chars `[A-Z2-7]`,
///   empty when unknown — and pre-1.1.0 versions omitted `-DEVICEID`).
/// - Seafile: `name (SFConflict [modifier ]YYYY-MM-DD-HH-MM-SS)`
///   (`gen_conflict_path` in seafile `common/vc-common.c`; the modifier is the
///   editing user's id when known).
/// - Dropbox: `name (conflicted copy …)` / `name (<user>'s conflicted copy …)`.
///
/// Deliberately NOT recognized (too ambiguous to distinguish from a real page
/// name, so treating them as conflict copies would deindex real pages):
/// OneDrive's `name-COMPUTERNAME.ext` and Google Drive's `name (1).ext`.
///
/// A conflict copy is NOT a real page — it must be kept out of the page list and
/// the `(kind,name)` cache (otherwise it shows as a garbage page and its shared
/// `id::` values churn the id space), yet remain loadable by path for the
/// conflict-merge UI. So this is threaded through the *listing* sites, never
/// through `is_page_file`/`entry_for_path`/`resolve_rel` (which the merge UI's
/// path-addressed load relies on).
pub fn sync_conflict_base(stem: &str) -> Option<&str> {
    const SYNCTHING_TAG: &str = ".sync-conflict-";
    let mut search = 0;
    while let Some(found) = stem[search..].find(SYNCTHING_TAG) {
        let i = search + found;
        if syncthing_conflict_tail(&stem[i + SYNCTHING_TAG.len()..]) {
            return Some(&stem[..i]);
        }
        search = i + SYNCTHING_TAG.len();
    }
    const SEAFILE_TAG: &str = " (SFConflict ";
    if let Some(inner) = stem.strip_suffix(')') {
        if let Some(i) = inner.rfind(SEAFILE_TAG) {
            let args = &inner[i + SEAFILE_TAG.len()..];
            let timestamp = args.rsplit(' ').next().unwrap_or(args);
            if seafile_conflict_timestamp(timestamp) && !args.contains(')') {
                return Some(&stem[..i]);
            }
        }
    }
    // Dropbox: "<base> (conflicted copy …)" or "<base> (<user>'s conflicted copy …)".
    // Parsed from the END, like Seafile: the base may itself hold parentheses
    // (`Meeting (draft) (X's conflicted copy …)` shadows `Meeting (draft)`, never
    // `Meeting`; C3 L01), and a name that merely contains the words stays a page.
    if let Some(inner) = stem.strip_suffix(')') {
        if let Some(i) = inner.rfind(" (") {
            let args = &inner[i + 2..];
            if args.contains("conflicted copy") && !args.contains(['(', ')']) {
                return Some(&stem[..i]);
            }
        }
    }
    None
}

/// Whether the text after `.sync-conflict-` matches Syncthing's generated
/// `YYYYMMDD-HHMMSS[-DEVICEID]` tail exactly to the end of the stem.
fn syncthing_conflict_tail(tail: &str) -> bool {
    let bytes = tail.as_bytes();
    if bytes.len() < 15
        || !bytes[..8].iter().all(u8::is_ascii_digit)
        || bytes[8] != b'-'
        || !bytes[9..15].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    match &bytes[15..] {
        // Pre-1.1.0 Syncthing: no `-DEVICEID` suffix at all.
        [] => true,
        // The short device id: up to 7 chars of RFC 4648 base32 (`[A-Z2-7]`),
        // empty when the modifying device is unknown (zero ShortID).
        [b'-', device @ ..] => {
            device.len() <= 7
                && device
                    .iter()
                    .all(|&b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b))
        }
        _ => false,
    }
}

/// Whether `text` is Seafile's `%Y-%m-%d-%H-%M-%S` conflict timestamp
/// (`gen_conflict_path` in seafile `common/vc-common.c`).
fn seafile_conflict_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 19
        && bytes.iter().enumerate().all(|(i, &b)| {
            if matches!(i, 4 | 7 | 10 | 13 | 16) {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Whether `stem` names a sync-tool conflict copy (see [`sync_conflict_base`]).
pub fn is_sync_conflict(stem: &str) -> bool {
    sync_conflict_base(stem).is_some()
}

/// Whether `path`'s file stem names a sync-tool conflict copy — the `Path`-level
/// convenience used by the watcher (which works in paths, not stems).
pub fn path_is_sync_conflict(path: &Path) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(is_sync_conflict)
}

/// Editable block tree node and derived display facets.
#[deny(missing_docs)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BlockDto {
    /// Runtime block identity; a persisted `id::` remains in `raw`. Structural
    /// edits can change this identity across graph publications, so reacquire
    /// it after a page changes. A new block may use an empty id; saves derive
    /// identity from the physical page and structural sibling-index path, not
    /// this field or the raw text.
    pub id: String,
    /// Parser-owned presence of an authored block id; omitted for unprojected drafts.
    /// Read-only wire fact: saves derive identity from raw, never this field.
    /// Unit cost: 14–15 compact JSON bytes per projected block; no persisted change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub has_id: Option<bool>,
    /// Derived own numbered-list facet. Unit cost: 20 JSON bytes when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(type = "true"))]
    pub own_numbered: bool,
    /// Raw block text, including properties. Page saves serialize this body;
    /// derived facets and `breadcrumb` do not add text. The `page_property`
    /// flag does not suppress serialization of this raw body.
    pub raw: String,
    /// Whether child blocks are collapsed in the outline. This display facet
    /// alone does not write `collapsed::`; edit `raw` to persist that property.
    #[serde(default)]
    pub collapsed: bool,
    /// Ordered child blocks.
    #[serde(default)]
    pub children: Vec<BlockDto>,
    /// Ancestor first-lines (page-relative path) for search/reference results;
    /// empty for normal page loads. Lets the UI show a "parent › child" trail.
    #[serde(default)]
    pub breadcrumb: Vec<String>,
    /// Synthetic, read-only result row representing references from the source
    /// page's property pre-block rather than an editable outline block. Do not
    /// put such a result row in an editable `PageDto`: save would serialize its
    /// `raw` as an outline block because this flag is only result metadata.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(type = "true"))]
    pub page_property: bool,
    /// Synthetic, read-only result row representing the source page's prose
    /// before its first block (`page_properties::preamble_content_range`), which
    /// every reference question reads as the page's first block (CM step 2
    /// batch 8). It has no outline identity until the page promotes it (GH #85):
    /// the window opens the source page for it. Same save caveat as
    /// `page_property`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(type = "true"))]
    pub page_preamble: bool,
    /// Source thread membership for a detached root: preview/query export
    /// hydration and shallow reference rows (linked, unlinked, block referrers).
    /// Descendants inherit it during export; ordinary page DTOs omit it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(type = "true"))]
    pub comment: bool,
    // --- M1: block-header facets, computed ONCE off the lsdoc projection (the one
    // grammar source) and shipped so the frontend never re-derives them with its
    // own scanner. Derived (not authoritative — `raw` round-trips); the frontend
    // recomputes locally only for the block it is actively editing. Omitted from the
    // wire when empty to keep the payload small (most blocks have no marker/dates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    /// Derived task marker, if present.
    pub marker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    /// Derived priority, if present.
    pub priority: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    /// Derived heading level, if present.
    pub heading_level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    /// Derived scheduled date, if present.
    pub scheduled: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    /// Derived deadline, if present.
    pub deadline: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    /// Derived tags.
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    /// Derived property names and values.
    pub properties: Vec<(String, String)>,
}

/// A group of blocks from one source page — used for both Linked References
/// (backlinks) and `{{query}}` results.
#[deny(missing_docs)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RefGroup {
    /// Source page name.
    pub page: String,
    /// Source page kind.
    pub kind: PageKind,
    /// Source file format, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub format: Option<Format>,
    /// Matching blocks or projected subtrees.
    pub blocks: Vec<BlockDto>,
    /// Result-only source evidence keyed by block id. Empty for ordinary query
    /// groups and when deserializing older values without this field; never
    /// crosses the block write boundary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<ReferenceBlockEvidence>,
}

#[cfg(test)]
mod query_ipc_block_tests {
    use super::*;

    #[test]
    fn query_ipc_uses_the_window_reference_and_block_shapes() {
        let group = RefGroup {
            page: "Tasks".into(),
            kind: PageKind::Page,
            format: None,
            blocks: vec![BlockDto {
                id: "test-block".into(),
                raw: "TODO a task".into(),
                ..BlockDto::default()
            }],
            evidence: Vec::new(),
        };
        assert_eq!(
            serde_json::to_value(group).unwrap(),
            serde_json::json!({
                "page": "Tasks",
                "kind": "page",
                "blocks": [{
                    "id": "test-block", "raw": "TODO a task",
                    "collapsed": false, "children": [], "breadcrumb": []
                }]
            })
        );
    }

    #[test]
    fn optional_ipc_flags_serialize_only_as_true() {
        let block = BlockDto {
            own_numbered: true,
            page_property: true,
            page_preamble: true,
            comment: true,
            ..BlockDto::default()
        };
        assert_eq!(
            serde_json::to_value(block).unwrap(),
            serde_json::json!({
                "id": "", "raw": "", "collapsed": false, "children": [], "breadcrumb": [],
                "own_numbered": true, "page_property": true, "page_preamble": true, "comment": true
            })
        );
        let entry = BacklinkFilterEntry {
            page: "Notes".into(),
            kind: PageKind::Page,
            block_id: "root".into(),
            text: "A link".into(),
            facets: vec![],
            truncated: true,
        };
        let context = BacklinkFilterContext {
            entries: vec![entry],
            truncated: true,
        };
        assert_eq!(
            serde_json::to_value(context).unwrap(),
            serde_json::json!({
                "entries": [{"page": "Notes", "kind": "page", "block_id": "root",
                    "text": "A link", "facets": [], "truncated": true}],
                "truncated": true
            })
        );
        let evidence = ReferenceBlockEvidence {
            block_id: "root".into(),
            occurrences: vec![],
            total: 3,
            truncated: true,
        };
        assert_eq!(
            serde_json::to_value(evidence).unwrap(),
            serde_json::json!({"block_id": "root", "occurrences": [], "total": 3, "truncated": true})
        );
    }
}

/// One backlink root whose visible subtree and co-reference facets can be
/// fetched when the Linked References filter opens. Ordinary backlink results
/// remain shallow until this data is requested.
#[deny(missing_docs)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BacklinkFilterTarget {
    /// Source page name.
    pub page: String,
    /// Source page kind.
    pub kind: PageKind,
    /// Runtime structural root block identity, not a persisted `id::` value.
    pub block_id: String,
}

/// One backlink root with projected text and co-reference facets.
#[deny(missing_docs)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BacklinkFilterEntry {
    /// Source page name.
    pub page: String,
    /// Source page kind.
    pub kind: PageKind,
    /// Runtime structural root block identity, not a persisted `id::` value.
    pub block_id: String,
    /// Projected visible text.
    pub text: String,
    /// Co-reference facet names.
    pub facets: Vec<String>,
    /// Whether the projection omitted content.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(type = "true"))]
    pub truncated: bool,
}

/// Bounded backlink-filter data; inspect `truncated` for omitted entries.
#[deny(missing_docs)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BacklinkFilterContext {
    /// Returned root entries.
    pub entries: Vec<BacklinkFilterEntry>,
    /// Whether entries were omitted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(type = "true"))]
    pub truncated: bool,
}

/// Cache-friendly bounded result metadata. The groups stay behind one `Arc` so
/// routine frontend refreshes can reuse the generation-scoped native result
/// without a deep clone while preserving the construction ceiling's outcome.
#[deny(missing_docs)]
#[derive(Debug, Clone)]
pub struct BoundedRefGroups {
    /// Returned groups.
    pub groups: Arc<Vec<RefGroup>>,
    /// Total matching rows before truncation.
    pub total: usize,
    /// Whether a construction limit was exceeded.
    pub exceeded: bool,
}

/// A deliberately bounded block-reference hover preview. Ordinary query,
/// reference, and batched-resolution results carry shallow block identities;
/// callers that genuinely need a subtree must ask for one explicitly and give
/// it node and byte budgets to bound the returned outline.
// The preview can be multiplied across an IPC bridge, so keep both budgets.
#[deny(missing_docs)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BlockPreview {
    /// Source page and projected subtree.
    pub group: RefGroup,
    /// Number of nodes omitted after either construction budget was reached.
    pub truncated: usize,
}

/// Explicit or plain-text reference evidence.
#[deny(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    /// Parsed link, tag, or embed.
    Explicit,
    /// Unlinked text mention.
    Plain,
}

/// UTF-16 span in matching block text.
#[deny(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReferenceSpan {
    /// UTF-16 code-unit offsets into the matching `BlockDto.raw`.
    pub start: usize,
    /// Exclusive end offset.
    pub end: usize,
}

/// One matched reference and its canonical target.
#[deny(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReferenceOccurrence {
    /// Source spelling matched.
    pub matched_name: String,
    /// Canonical target page name.
    pub canonical: String,
    /// Parsed or plain-text reference.
    pub kind: ReferenceKind,
    /// Match position.
    pub span: ReferenceSpan,
    /// Matching rule identifier.
    pub rule: String,
}

/// Source evidence for one block in a reference result.
#[deny(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReferenceBlockEvidence {
    /// Source block identity.
    pub block_id: String,
    /// Bounded matched occurrences.
    pub occurrences: Vec<ReferenceOccurrence>,
    /// Total parser-owned matches before the bounded evidence cap.
    #[serde(default)]
    pub total: usize,
    /// Whether occurrences were omitted by the evidence cap.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(type = "true"))]
    pub truncated: bool,
}

/// A named template (a block with `template:: <name>`) and the blocks to insert.
#[deny(missing_docs)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TemplateDto {
    /// Template name as written by `template::`. Callers match a configured
    /// default journal template by exact, case-sensitive string equality.
    pub name: String,
    /// Blocks to insert.
    pub blocks: Vec<BlockDto>,
    /// Page the template's defining block lives on (so the UI can jump to edit it).
    pub page: String,
    /// Kind of that page (journal/page), for navigation.
    pub kind: PageKind,
}

/// An orphaned asset file (no block references it) — surfaced so the user can
/// review + trash unused media. `size` in bytes; `modified` is the file's
/// last-modified time as Unix seconds (≈ when it entered the graph), or `None`
/// if the filesystem doesn't report it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AssetInfo {
    pub name: String,
    pub size: u64,
    pub modified: Option<u64>,
}

/// Count + total bytes of recoverable asset trash. `count`/`bytes` are asset
/// entries only; the other counters are protected non-asset recovery files that
/// share `logseq/.tine-trash` for backward compatibility.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrashStats {
    pub count: u64,
    pub bytes: u64,
    pub pages: u64,
    pub journals: u64,
    pub conflicts: u64,
    pub other: u64,
}

/// One file participating in a journal-day conflict: its on-disk filename, a
/// graph-root-relative path (so the UI can navigate straight to THIS file even
/// when it shares a date with the canonical one, #21), a one-line content
/// preview, and whether its name is the canonical date stem (`yyyy_MM_dd`, the
/// one normally kept).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JournalFile {
    pub name: String,
    pub path: String,
    pub preview: String,
    /// The day's keeper: the file the day opens (the claimant order's winner).
    /// Exactly one file of a day carries it, listed first.
    pub canonical: bool,
    /// Why this file's preview could not be read (undecodable, oversized, a
    /// disk error). The file stays listed so the day remains reviewable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub preview_error: Option<String>,
}

/// A journal day that resolves to more than one file (e.g. a canonical
/// `2026_06_26.org` plus a title-named `Friday, 26-06-2026.org`, or a `.md`+`.org`
/// twin). These can't be auto-merged, so they're surfaced for the user to
/// reconcile (delete the redundant one / copy content across).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JournalConflict {
    pub title: String,
    pub files: Vec<JournalFile>,
}

/// A sync-tool conflict copy left in the graph (Syncthing/Dropbox) — a
/// `*.sync-conflict-*.md` (or Dropbox `(conflicted copy)`) file that shadows a
/// real page. Surfaced so the user can review + reconcile it instead of it
/// rotting as a garbage page. See [`sync_conflict_base`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SyncConflict {
    /// Graph-root-relative path of the conflict copy file.
    pub path: String,
    /// Display name of the page it shadows (decoded page name / journal title).
    pub base_name: String,
    /// Graph-root-relative path of the winning (base) file, if it still exists.
    pub base_path: Option<String>,
    /// Kind of the shadowed page (journal/page).
    pub kind: PageKind,
    /// The device/timestamp suffix from the conflict filename (best-effort label).
    pub tag: String,
    /// One-line content preview of the conflict copy.
    pub preview: String,
}

/// Editable page tree. For a new page, the caller builds this value and uses
/// `SaveBase::CreateNew`; the caller applies any journal template before saving.
/// For saves, the target `PageId` controls file identity and format. The
/// pre-block and block raw text/children supply content; metadata fields do
/// not write an implicit `title::` property.
#[deny(missing_docs)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PageDto {
    /// Display name decoded from the file claim when loaded. On save this
    /// field does not rename the target or inject a `title::` property.
    pub name: String,
    /// Journal or ordinary page. The target file area determines save identity.
    pub kind: PageKind,
    /// Display title; not serialized as a `title::` property by the store.
    pub title: String,
    /// Raw page-property pre-block (if any).
    pub pre_block: Option<String>,
    /// Ordered root blocks.
    pub blocks: Vec<BlockDto>,
    /// Raw-byte `FileRev` string of the on-disk content when loaded. The store's
    /// guarded save uses the separate `SaveBase` argument, not this field;
    /// callers should pass the revision they edited from as that base.
    /// `None` for a page with no file yet.
    #[serde(default)]
    pub rev: Option<String>,
    /// On-disk format for editor display. The save serializer uses the target
    /// file extension, even if this field disagrees. New pages default to Markdown.
    #[serde(default)]
    pub format: Format,
    /// True when a loaded Org page cannot round-trip byte-for-byte, for editor
    /// display. Save rechecks current disk bytes; changing this flag cannot
    /// bypass a read-only refusal or make an editable file read-only.
    #[serde(default)]
    pub read_only: bool,
    /// True for bundled in-app Guide pages. A page plan rejects this DTO
    /// before disk access even if the caller supplies a real `PageId`.
    #[serde(default)]
    pub guide: bool,
}
/// Effective graph settings returned when opening a store.
#[deny(missing_docs)]
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GraphMeta {
    /// Ordered Logseq default journal queries.
    pub default_journal_queries: Vec<tine_config::JournalQuery>,
    /// Hide the built-in scheduled/deadline agenda.
    pub disable_scheduled_and_deadline_query: bool,
    /// Signed future agenda horizon from config.edn; None = not set there, so
    /// the device's Settings value (default 7, OG's default) applies.
    pub scheduled_future_days: Option<i32>,
    /// Visible journal config parse diagnostics.
    pub journal_config_diagnostics: Vec<String>,
    /// The reason the authored title pattern was refused, if the default applies.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub journal_title_format_refusal: Option<tine_config::JournalTitleFormatRefusal>,
    /// Canonical graph root for identity, persistence and OS handoff.
    pub root: String,
    /// Presentable spelling, never used for graph identity or filesystem access.
    pub display_root: String,
    /// "now" (LATER/NOW) or "todo" (TODO/DOING) — display form of the
    /// graph configuration's `Workflow`, not an independent edit setting.
    #[cfg_attr(feature = "ts", ts(type = "\"now\" | \"todo\""))]
    pub preferred_workflow: String,
    /// Configured keyboard shortcuts.
    pub shortcuts: std::collections::HashMap<String, tine_config::ShortcutBinding>,
    /// First day of week in Logseq numbering (0=Monday … 6=Sunday); the
    /// frontend converts it to the date picker's JavaScript weekday index.
    pub start_of_week: u32,
    /// Extra property keys to hide from the rendered properties area.
    pub block_hidden_properties: Vec<String>,
    /// OG property-key links; the excludelist affects membership only.
    pub property_pages_enabled: bool,
    /// Backlink count at which a page opens its Linked References collapsed
    /// (`:ref/linked-references-collapsed-threshold`, OG default 100).
    pub linked_references_collapsed_threshold: u32,
    /// Level to which references and query results open by default
    /// (`:ref/default-open-blocks-level`, OG default 2; GH #793). A block at
    /// this level or deeper that has children starts folded in those views;
    /// the file's `collapsed::` is never written for it.
    pub ref_default_open_blocks_level: i32,
    /// Template name for the caller to apply to a new, empty journal page (if
    /// configured); match it exactly against `TemplateDto.name`. The store
    /// does not insert its body on save.
    pub default_journal_template: Option<String>,
    /// Graph home page name from config.edn `:default-home {:page "..."}`,
    /// untrimmed (blank is `None`); the frontend opens it for `g h` and on
    /// graph open when it resolves. A snapshot of config at open.
    pub default_home: Option<String>,
    /// Favorited page names (read from config.edn `:favorites`).
    pub favorites: Vec<String>,
    /// The page holding the Favorites arrangement (`:tine/favorites-page`).
    pub favorites_page: Option<String>,
    /// `:mobile {:gestures/disabled-in-block-with-tags [..]}` (OG): tags that
    /// switch the block swipe gestures off inside a block carrying them.
    pub mobile_gestures_disabled_in_block_with_tags: Vec<String>,
    /// OG `:quick-capture-templates {:text …}`; `None` = the OG default.
    pub quick_capture_template_text: Option<String>,
    /// OG `:quick-capture-templates {:media …}`; `None` = the OG default.
    pub quick_capture_template_media: Option<String>,
    /// OG `:quick-capture-options {:default-page …}`; `None` = none configured.
    pub quick_capture_default_page: Option<String>,
    /// OG `:quick-capture-options {:insert-today? …}`; only a literal `true`.
    pub quick_capture_insert_today: bool,
    /// OG `:quick-capture-options {:redirect-page? …}`; only a literal `true`.
    pub quick_capture_redirect_page: bool,
    /// Effective journal title format (`:journal/page-title-format`, default
    /// `MMM do, yyyy`) — so the frontend formats "today" to match the backend.
    pub journal_page_title_format: String,
    /// Effective journal filename format (`:journal/file-name-format`, default
    /// `yyyy_MM_dd`).
    pub journal_file_name_format: String,
    /// Page file-name format (`:file/name-format`): `"legacy"` (the default)
    /// or `"triple-lowbar"`. The frontend hands it to the shared link policy
    /// (`block_regions::reference_target_name` via wasm) so an Org
    /// `[[file:…]]` link names the page the store names that file.
    #[cfg_attr(feature = "ts", ts(type = "\"legacy\" | \"triple-lowbar\""))]
    pub file_name_format: String,
    /// Format new pages/journals are created in (`"md"` or `"org"`), from
    /// `:preferred-format`. The frontend uses it to label the toggle and pick the
    /// new-page extension. This string reflects the graph configuration's
    /// `Format`; a page DTO's `format` reflects its physical file extension.
    #[cfg_attr(feature = "ts", ts(type = "\"md\" | \"org\""))]
    pub preferred_format: String,
    /// User-defined `:macros {"name" "template"}` — the frontend substitutes
    /// `$1..$N` args into the template and renders the result as markdown.
    pub macros: std::collections::HashMap<String, String>,
    /// `:feature/enable-timetracking?` effective value; default true.
    pub enable_timetracking: bool,
    /// `:feature/enable-search-remove-accents?` effective value; default true.
    pub enable_search_remove_accents: bool,
    /// `:ui/show-brackets?` effective value; default true.
    pub show_brackets: bool,
    /// `:ui/enable-tooltip?` effective value; default true. False turns the
    /// page, tag and block-reference previews off (GH #824).
    pub enable_tooltip: bool,
    /// `:feature/enable-journals?` effective value; default true. False turns
    /// the sidebar's Journals entry into the configured home page (OG
    /// `container.cljs` `home-nav`).
    pub enable_journals: bool,
    /// Normalized keys whose value renders each comma item as a page link: OG's
    /// `separated-by-commas?` (built-in `alias`/`aliases`/`tags` plus
    /// `:property/separated-by-commas`) minus the keys whose references are not
    /// parsed (`:ignored-page-references-keywords`, unparsed built-ins). One
    /// answerer with the index (`query::atom`), so a key the index counts as a
    /// reference is a link on screen (F12).
    pub linkable_property_keys: Vec<String>,
    /// `:shortcut/doc-mode-enter-for-new-block?` effective value; default false.
    pub doc_mode_enter_for_new_block: bool,
    /// `:editor/logical-outdenting?` effective value; default false.
    pub logical_outdenting: bool,
    /// `:logbook/settings :with-second-support?` effective value; default true.
    pub logbook_with_second_support: bool,
    /// `:logbook/settings :enabled-in-timestamped-blocks` effective value.
    pub logbook_enabled_in_timestamped_blocks: bool,
    /// `:logbook/settings :enabled-in-all-blocks` effective value.
    pub logbook_enabled_in_all_blocks: bool,
    /// Tine-owned graph-local flag: whether this graph has already seen the
    /// one-time in-app Guide announcement.
    pub guide_announced: bool,
}
pub fn block_dto_estimated_bytes(block: &BlockDto) -> usize {
    block.id.len()
        + block.raw.len()
        + block.breadcrumb.iter().map(String::len).sum::<usize>()
        + block.tags.iter().map(String::len).sum::<usize>()
        + block
            .properties
            .iter()
            .map(|(key, value)| key.len() + value.len())
            .sum::<usize>()
        + block
            .children
            .iter()
            .map(block_dto_estimated_bytes)
            .sum::<usize>()
        + 128
}

/// Conservative owned-memory estimate for a result payload. Tauri commands use
/// this before serialization as a second guard beside the row cap; derived
/// caches use the same accounting so transport and retention budgets cannot
/// drift apart.
pub fn ref_groups_estimated_bytes(groups: &[RefGroup]) -> usize {
    groups
        .iter()
        .map(|group| {
            group.page.len()
                + group
                    .blocks
                    .iter()
                    .map(block_dto_estimated_bytes)
                    .sum::<usize>()
                + group
                    .evidence
                    .iter()
                    .map(|evidence| {
                        evidence.block_id.len()
                            + evidence
                                .occurrences
                                .iter()
                                .map(|occurrence| {
                                    occurrence.matched_name.len()
                                        + occurrence.canonical.len()
                                        + occurrence.rule.len()
                                        + std::mem::size_of::<ReferenceOccurrence>()
                                })
                                .sum::<usize>()
                    })
                    .sum::<usize>()
                + std::mem::size_of::<RefGroup>() // includes the inline source format
        })
        .sum()
}
impl GraphMeta {
    /// Rebuild display metadata after a config change. Pass the canonical
    /// graph-root string returned by `Store::open` (or its canonical path),
    /// the current config, and a `JournalFormat` built from that config.
    pub fn from_config(
        root: String,
        config: &tine_config::Config,
        journal_format: &tine_config::date::JournalFormat,
    ) -> Self {
        Self {
            display_root: tine_base::graph_paths::display_graph_path(&root),
            root,
            default_journal_queries: config.default_journal_queries.clone(),
            disable_scheduled_and_deadline_query: config.disable_scheduled_and_deadline_query,
            scheduled_future_days: config.scheduled_future_days,
            journal_config_diagnostics: config.journal_config_diagnostics.clone(),
            journal_title_format_refusal: config.journal_title_format_refusal,
            preferred_workflow: match config.preferred_workflow {
                tine_config::Workflow::Todo => "todo".into(),
                tine_config::Workflow::Now => "now".into(),
            },
            shortcuts: config.shortcuts.clone(),
            start_of_week: config.start_of_week,
            block_hidden_properties: config.block_hidden_properties.clone(),
            property_pages_enabled: config.property_pages_enabled,
            linked_references_collapsed_threshold: config.linked_references_collapsed_threshold,
            ref_default_open_blocks_level: config.ref_default_open_blocks_level,
            default_journal_template: config.default_journal_template.clone(),
            default_home: config.default_home.clone(),
            favorites: config.favorites.clone(),
            favorites_page: config.favorites_page.clone(),
            mobile_gestures_disabled_in_block_with_tags: config
                .mobile_gestures_disabled_in_block_with_tags
                .clone(),
            quick_capture_template_text: config.quick_capture_template_text.clone(),
            quick_capture_template_media: config.quick_capture_template_media.clone(),
            quick_capture_default_page: config.quick_capture_default_page.clone(),
            quick_capture_insert_today: config.quick_capture_insert_today,
            quick_capture_redirect_page: config.quick_capture_redirect_page,
            journal_page_title_format: journal_format.title_format().to_string(),
            journal_file_name_format: journal_format.file_format().to_string(),
            file_name_format: match config.file_name_format {
                tine_config::FileNameFormat::Legacy => "legacy",
                tine_config::FileNameFormat::TripleLowbar => "triple-lowbar",
            }
            .into(),
            preferred_format: config.preferred_format.ext().to_string(),
            macros: config.macros.clone(),
            enable_timetracking: config.enable_timetracking,
            enable_search_remove_accents: config.enable_search_remove_accents,
            show_brackets: config.show_brackets,
            enable_tooltip: config.enable_tooltip,
            enable_journals: config.enable_journals,
            linkable_property_keys: crate::query::atom::linkable_property_keys(
                &crate::query::atom::ParseConfig::from_config(config),
            ),
            doc_mode_enter_for_new_block: config.doc_mode_enter_for_new_block,
            logical_outdenting: config.logical_outdenting,
            logbook_with_second_support: config.logbook.with_second_support,
            logbook_enabled_in_timestamped_blocks: config.logbook.enabled_in_timestamped_blocks,
            logbook_enabled_in_all_blocks: config.logbook.enabled_in_all_blocks,
            guide_announced: config.guide_announced,
        }
    }
}

#[cfg(test)]
mod property_key_meta_tests {
    use super::GraphMeta;
    use tine_config::{date::JournalFormat, Config};

    #[test]
    fn graph_meta_serializes_config_choices_and_omits_an_absent_refusal() {
        use tine_base::format::Format;
        use tine_config::{FileNameFormat, JournalTitleFormatRefusal, ShortcutBinding, Workflow};

        let mut config = Config::default();
        let serialize = |config: &Config| {
            serde_json::to_value(GraphMeta::from_config(
                "graph".into(),
                config,
                &JournalFormat::default(),
            ))
            .unwrap()
        };
        let defaults = serialize(&config);
        assert_eq!(defaults["preferred_workflow"], "now");
        assert_eq!(defaults["preferred_format"], "md");
        assert_eq!(defaults["file_name_format"], "legacy");
        assert!(!defaults
            .as_object()
            .unwrap()
            .contains_key("journal_title_format_refusal"));

        config.preferred_workflow = Workflow::Todo;
        config.preferred_format = Format::Org;
        config.file_name_format = FileNameFormat::TripleLowbar;
        config.journal_title_format_refusal = Some(JournalTitleFormatRefusal::MissingYear);
        config
            .shortcuts
            .insert("single".into(), ShortcutBinding::Single("x".into()));
        config.shortcuts.insert(
            "many".into(),
            ShortcutBinding::Multiple(vec!["x".into(), "y".into()]),
        );
        let configured = serialize(&config);
        assert_eq!(configured["preferred_workflow"], "todo");
        assert_eq!(configured["preferred_format"], "org");
        assert_eq!(configured["file_name_format"], "triple-lowbar");
        assert_eq!(configured["journal_title_format_refusal"], "missing-year");
        assert_eq!(
            configured["shortcuts"],
            serde_json::json!({"single": "x", "many": ["x", "y"]})
        );
    }

    #[test]
    fn journals_switch_and_comma_linked_keys_reach_the_frontend() {
        let meta = |edn: &str| {
            GraphMeta::from_config(
                "graph".into(),
                &Config::parse(edn),
                &JournalFormat::default(),
            )
        };
        assert!(meta("{}").enable_journals);
        assert!(!meta("{:feature/enable-journals? false}").enable_journals);
        assert_eq!(
            meta("{}").linkable_property_keys,
            ["alias", "aliases", "tags"]
        );
        let configured = meta(
            "{:property/separated-by-commas #{:technique :Area} :ignored-page-references-keywords #{:tags :area}}",
        );
        assert_eq!(
            configured.linkable_property_keys,
            ["alias", "aliases", "technique"]
        );
    }

    #[test]
    fn property_page_link_policy_reaches_the_frontend() {
        for (edn, enabled) in [
            ("{}", true),
            ("{:property-pages/enabled? false}", false),
            ("{:property-pages/excludelist #{:owner}}", true),
        ] {
            let config = Config::parse(edn);
            let meta = GraphMeta::from_config("graph".into(), &config, &JournalFormat::default());
            assert_eq!(meta.property_pages_enabled, enabled, "{edn}");
        }
    }

    #[test]
    fn graph_metadata_preserves_identity_and_supplies_a_display_path() {
        let config = tine_config::Config::default();
        let format = tine_config::date::JournalFormat::new(None, None);
        let meta = crate::model::GraphMeta::from_config(r"\\?\C:\x".into(), &config, &format);
        assert_eq!(meta.root, r"\\?\C:\x");
        assert_eq!(meta.display_root, r"C:\x");
    }
}

#[cfg(test)]
mod page_title_tests {
    use super::*;
    use crate::reference_evidence::key_ref_tests;
    use tine_text::block_regions;

    /// REG-PROP-VALUE-LEAD: in every form, block and page, a property's row holds the parser's
    /// value trimmed as Logseq trims it, and a page's title reads the same value.
    #[test]
    fn a_property_value_is_the_parsed_value_logseq_trims() {
        let mut wrong = Vec::new();
        for v in key_ref_tests::value_cases() {
            let (text, org) = (&v.case.text, v.case.org);
            let doc = if org {
                crate::org::parse_org(text)
            } else {
                crate::doc::parse(text)
            };
            let rows = if v.page {
                let pre = doc.pre_block.as_deref().unwrap();
                let regions = block_regions::parse_document(pre, org);
                let rows = regions.page_properties().filter(|p| p.key == v.key);
                rows.map(|p| p.value.clone()).collect::<Vec<_>>()
            } else {
                let regions = block_regions::parse(doc.roots[0].raw(), org);
                let rows = regions.properties.into_iter().filter(|p| p.key == v.key);
                rows.map(|p| p.value).collect()
            };
            if rows != Vec::from_iter(v.value.clone()) {
                wrong.push((text.clone(), rows));
            }
            if v.key == "title" {
                let format = if org { Format::Org } else { Format::Md };
                let title = page_title_from_header(text, format);
                if title != v.value.clone().filter(|_| v.page) {
                    wrong.push((text.clone(), Vec::from_iter(title)));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:?}", wrong.len());
    }
}
