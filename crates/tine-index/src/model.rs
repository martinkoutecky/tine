//! Pure graph data types and file-name classification helpers. File I/O lives
//! in `tine-store`; these values can be serialized for clients or exports.

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tine_base::format::Format;
use tine_names::PageKind;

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
    /// The source page's outline stamp ([`PageDto::outline_stamp`]);
    /// none for groups the store did not build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub stamp: Option<String>,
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
            stamp: None,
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
/// entries only; the other counters are protected non-asset recovery files. Both
/// cover `logseq/.recycle` and, for older deletions, `logseq/.tine-trash`.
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
    /// Outline stamp of these blocks ([`PageDto::outline_stamp`]);
    /// none on a page the window made. Ignored by saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub stamp: Option<String>,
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

impl PageDto {
    /// Names one outline: the hash of its blocks' runtime ids, texts and child
    /// counts in order. Two answers about a page carry one stamp exactly when
    /// every block of one is that block of the other. 64 bits, compared only
    /// between versions of one page: n versions meet by chance with probability
    /// n^2/2^65. Checkpointed answers hold it, so it is a fixed hash
    /// (`checkpoint::FORMAT`), the same on every target. The preamble has no blocks and is left out. O(page).
    pub fn outline_stamp(roots: &[tine_text::doc::DocBlock]) -> String {
        fn feed(blocks: &[tine_text::doc::DocBlock], mut hash: u64) -> u64 {
            use tine_base::hash::fnv1a64_extend as extend;
            hash = extend(hash, &(blocks.len() as u64).to_le_bytes());
            for block in blocks {
                for text in [&*block.uuid.text(), block.raw()] {
                    hash = extend(hash, &(text.len() as u64).to_le_bytes());
                    hash = extend(hash, text.as_bytes());
                }
                hash = feed(&block.children, hash);
            }
            hash
        }
        format!("{:016x}", feed(roots, tine_base::hash::fnv1a64(&[])))
    }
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
    /// The graph's key on this device (`tine_owner::register`): it stays when
    /// the graph moves, and names it in settings and records outside the graph.
    /// Its type in the window is one that a path does not have.
    #[cfg_attr(feature = "ts", ts(type = "string & { readonly ofGraph: never }"))]
    pub key: String,
    /// The key's session name, without a path, for device-local graph-scoped
    /// preferences such as launcher ranking.
    pub session_id: String,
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
            key: String::new(),
            session_id: String::new(),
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
            linkable_property_keys: tine_text::property_keys::linkable_property_keys(
                &tine_config::ParseConfig::from_config(config),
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
