// TS mirrors of the Rust DTOs (crates/logseq-core/src/model.rs).

export type PageKind = "journal" | "page";

export interface BlockDto {
  id: string;
  /** Parser-owned identity presence; older/unprojected DTOs leave it unknown. */
  has_id?: boolean;
  raw: string;
  collapsed: boolean;
  children: BlockDto[];
  /** Ancestor first-lines (search/reference results only). */
  breadcrumb?: string[];
  /** Synthetic read-only backlink row sourced from page-level properties. */
  page_property?: boolean;
  /** Synthetic read-only reference row: the source page's prose before its
   *  first block (CM step 2 batch 8). No outline id; it opens its page. */
  page_preamble?: boolean;
  /** Source thread membership of a detached root: native export hydration,
   *  native reference rows, and published-reader previews. */
  comment?: boolean;
  // M1 block-header facets, computed once off the Rust lsdoc projection and shipped
  // so the frontend reads them off the DTO (no parse on load) instead of re-deriving
  // with its own scanner. Omitted by the backend when empty (see model.rs BlockDto).
  marker?: string;
  priority?: string;
  heading_level?: number;
  scheduled?: string;
  deadline?: string;
  tags?: string[];
  properties?: [string, string][];
}

/** Node-and-byte-bounded subtree used only for block-reference previews/exports. */
export interface BlockPreview {
  group: RefGroup;
  /** Nodes omitted after the requested preview construction budget. */
  truncated: number;
}

/** One rendered query macro requested by a Copy / Export session. */
export interface QueryExportSpec {
  key: string;
  query: string;
  /** Dialect of `query`; the `tine-query` macro is TQL. Absent means OG. */
  dialect?: "og" | "tql";
}

/** Native hierarchy projection for one query macro. */
export interface QueryExportResult {
  key: string;
  groups: RefGroup[];
  shown: number;
  total: number;
  omitted_nodes: number;
}

/** Every result in this batch shared one native root/node/byte budget. */
export interface QueryExportBatch {
  results: QueryExportResult[];
  omitted_queries: number;
}

/** One reviewed query publication over the same text and host properties sent
 * to `parseQuery`. Publication writes a graph query leaf, preserves replaced
 * output in recovery and refuses a changed source fingerprint. */
export interface QueryPublicationRequest {
  includeComments?: boolean;
  argument: string;
  dialect: import("./query").QueryTextDialect;
  properties: [string, string][];
  currentPage?: string | null;
  textualCurrentPage?: string;
  hostBlockId?: string | null;
  folder?: string | null;
  replace?: boolean;
  assetBudgetBytes?: number | null;
  /** "Include the query text" (off by default): only then does the export carry the query itself. */
  includeQueryText?: boolean;
  name: string;
}

export interface QueryPublicationPlan {
  includeComments?: boolean;
  usesCurrentPage?: boolean;
  anchor: "block" | "page";
  rowCount: number;
  pages: { name: string; path: string; journal: boolean }[];
  /** Selected by the query but not exported: `public:: false` pages and the exports page. */
  leftOut: { name: string; path: string; reason: "private" | "exportsPage" }[];
  /** The query's own page is among the exported pages. */
  selectsHostPage: boolean;
  folder: string;
  path: string;
  exists: boolean;
  suggestedFolder: string | null;
  fingerprint: string;
  /** Names in the existing leaf snapshot, excluding its synthetic home; absent when unavailable. */
  previousPages?: string[] | null;
}

export interface PublicationReceipt {
  path: string;
  pages: number;
  files: number;
  retired: string | null;
  warnings: string[];
}

/** On-disk page format: markdown (default) or org. */
export type Format = "md" | "org";

export interface PageDto {
  name: string;
  kind: PageKind;
  title: string;
  pre_block: string | null;
  blocks: BlockDto[];
  /** Hash of the on-disk file at load time — the save baseline. `null`/absent for
   *  a page with no file yet. Sent back on save to detect external changes. */
  rev?: string | null;
  /** Format this page is stored in (drives org vs markdown inline rendering). */
  format?: Format;
  /** True for an org page Tine can't round-trip byte-for-byte: shown but not
   *  editable, so Tine never rewrites (and risks corrupting) it. */
  read_only?: boolean;
  /** Bundled in-app Guide page: read-only, ephemeral, and excluded from normal
   *  graph persistence/search/reference surfaces. */
  guide?: boolean;
}

/** A page loaded from one concrete file. Its identity is returned unchanged on save. */
export interface PageRead extends PageDto {
  id: string;
  day?: number;
  proposed?: boolean;
}

/** A physical day read. A proposal keeps its ordinal through host admission. */
export interface JournalDayAnswer {
  page: PageRead | null;
  journal: { day: number; proposed: boolean; unreadable: [string, string] | null };
}

/** Native read provenance, including a source that supplied no page bytes. */
export type PageReadSource = "disk" | "held-bytes" | "held-absent" | "held-unindexed";

/** What the backend rename did; `unchanged`: nothing written — a case-only
 *  rename, an empty old name, or a name no file and no reference uses (e.g. a
 *  never-saved page nobody links to). `touched` lists every page file it moved,
 *  trashed or rewrote, so the frontend refreshes only those (GH #535). */
export interface RenameDone {
  outcome: "renamed" | "merged" | "unchanged";
  touched: RenameTouchedPage[];
  /** Every page identity the rename moved, old name → the name it wrote: the
   *  renamed page, each file-backed namespace descendant, and each
   *  reference-only namespace member whose references the rewrite renamed
   *  (`path: null`; `RenameReport::renamed`). Navigation follows exactly this
   *  map (`followRename`). Empty when `unchanged`. */
  renamed: RenamedPage[];
  /** Referrers left byte-identical because they carry VCS conflict markers
   *  (og 21a, master a8fd4230d): their references still name the old page. */
  skipped_conflicted_referrers?: string[];
  /** Model r6 O7 (`RenameReport::site_exceptions`): every site the rename
   *  left as it was because it cannot spell the new name there
   *  (`unspellable`), and every property key it wrote in key spelling
   *  (`normalizedKey`), at its typed location. */
  site_exceptions?: RenameSiteException[];
  /** The new `:default-home` page when the rename moved the home page with it
   *  (og 22b, OG `rename-page-aux`); null otherwise. */
  home_page?: string | null;
  /** config.edn's favorites after the rename's config step (one answerer:
   *  `pages::commit_config` in Rust). Absent when the step changed none. */
  favorites?: FavoritesAfter;
  /** Why the config step left config.edn alone (malformed or unreadable
   *  config); the page operation itself is complete. */
  config_skipped?: string;
}

/** One O7 site exception (`pages::SiteException`): byte span in `path`'s
 *  text before the rename. */
export interface RenameSiteException {
  path: string;
  start: number;
  end: number;
  kind: "link" | "tag" | "embed" | "propertyKey" | "propertyValue" | "query" | "macroArg";
  disposition: "unspellable" | "normalizedKey";
}

/** Favorites membership and arrangement page as the backend computed them. */
export interface FavoritesAfter {
  names: string[];
  page: string | null;
}

/** What `follow_page_identity` did after a title:: change renamed a page:
 *  config.edn's home and favorites follow the new name (Rust answerer). */
export interface IdentityFollow {
  /** The page's new name; null when nothing followed (same page, or the old
   *  name still names a page). */
  name?: string | null;
  home_page?: string | null;
  favorites?: FavoritesAfter;
  config_skipped?: string;
}

/** An owner-side rename uses the same refresh as the window's own rename. */
export interface OwnerPageRename {
  old: string;
  name: string;
  /** Null for a reference-only source or fileless namespace parent. */
  path: string | null;
  kind: PageKind;
  report: RenameDone;
  binding_generation: number;
}

/** One page identity a rename or merge moved. */
export interface RenamedPage {
  from: string;
  to: string;
  /** Graph-relative path of its file before the rename; null for a renamed
   *  page with no file (reference-only). */
  path: string | null;
}

/** One page file a rename or merge wrote. */
export interface RenameTouchedPage {
  /** Graph-relative path before the rename: the loaded page's `id`. */
  path: string;
  /** The file left this path (moved, or trashed by a merge); otherwise it was
   *  rewritten in place. */
  moved: boolean;
}

/** One text an unsaved page holds (its pre-block, or one block's raw body),
 *  asked of `rename_would_change`. */
export interface RenameProbeText {
  raw: string;
  org: boolean;
  /** The page's pre-block (page properties), rewritten as a pre-block is. */
  preBlock: boolean;
}

/** `page_alias_group`: the other members of one page's alias group
 *  (D-20261019-AL1/AL2), each list sorted case-insensitively. */
export interface AliasGroup {
  /** Names with no file of their own; a link opens the declaring page. */
  aliases: string[];
  /** Names a file claims; a link opens that file. */
  pages: string[];
}

/** Why the backend refused a rename the user can act on
 *  (`pages::RenameBlocked`, model r6): the new name is inside the page's own
 *  namespace and used (CM-OWN-CHILD, M-Q6), its file belongs to another page
 *  (R14), the source is no page and no alias (O0) or a day (O2), the new name
 *  is another page's alias and opens `page` (O3), a moved file with
 *  conflict markers would need a rewrite (O4), a touched name would become
 *  `image`, which the page `page` already holds (O4 capture), or several
 *  files claim a touched name (O4 contested). */
export type RenameRefusal =
  | { kind: "pageWriteBusy"; scope?: "graph" }
  | { kind: "pageWriteUnsaved"; page: string; mention?: string }
  | { kind: "taken"; into: string }
  | { kind: "checkRefused"; guarantee: "P2" | "P3"; file: string }
  | { kind: "headerChildren" | "hiddenOccurrence" | "survivorIdentity" | "titleIdentity" | "bodyLayout" | "indentedBody" | "directiveEscape"; file: string }
  | { kind: "aliasSpelling"; file: string; alias: string }
  | { kind: "ownChild"; old: string; new: string }
  | { kind: "fileTaken"; file: string; page: string }
  | { kind: "notAPage"; name: string }
  | { kind: "day"; name: string }
  | { kind: "aliasHeld"; alias: string; page: string; path: string }
  | { kind: "conflictMarkers"; file: string }
  | { kind: "capture"; name: string; image: string; page: string }
  | { kind: "contested"; name: string; files: string[] }
  | { kind: "staleMerge" | "unindexed" | "readOnlyOrg" | "mergeConflictMarkers" | "sameFile" | "staleSource"; file: string }
  | { kind: "duplicateFiles"; files: string[] }
  | { kind: "differentFormats"; source: string; target: string };

/** What renaming a page asks of the user, answered by the rename's own planner
 *  (`pages::rename_offer`; the window never re-derives it). `merge`: the new
 *  name is one other page's (its file `into`, display `name`), confirmed or
 *  cancelled (model r6 O3: the only answers). */
/** The merge's tag union (D-20261116-TAGH, `pages::TagUnion`): the kept page's
 *  `tags::` value becomes `united` and the source's line goes, both as ordinary
 *  edits before the merge. `survivor`/`source` are the values the backend read. */
export type TagUnion = { survivor: string; source: string; united: string };

/** What one request changes (`pages::Effect`): the pages whose text changes
 *  (listed up to a few, `pageCount` all) and the links that open another page
 *  with their text unchanged. */
export type RenameEffect = {
  pages: string[]; pageCount: number;
  retargeted: { name: string; before: string; after: string; pages: string[]; pageCount: number }[];
};

export type AliasDialogPage = { name: string; path: string | null; journal: boolean; aliases: string[] };

/** One merge the alias dialog offers (`pages::MergeChoice`): the ordinary
 *  request "rename the source to `name`", merging into `into`. */
export type AliasMergeChoice = { into: string; name: string; journal: boolean; tags: TagUnion | null; effect: RenameEffect };

/** One alias line edit of "use the name for this page" (`pages::AliasEdit`). */
export type AliasEdit = { page: string; path: string; journal: boolean; key: string; before: string; after: string | null };

/** The alias dialog (`pages::AliasDialog`, D-20261115-HELP): the model refused
 *  the typed name (`reason`, O3); the component and the requests it allows. */
export type AliasDialogOffer = {
  kind: "alias";
  reason: RenameRefusal; message: string;
  opens: AliasDialogPage; component: AliasDialogPage[]; source: AliasDialogPage;
  merges: AliasMergeChoice[];
  mergesRefused: { name: string; path: string; reason: RenameRefusal }[];
  own: { edits: AliasEdit[]; effect: RenameEffect } | null;
  ownRefused: { kind: "plan"; reason: RenameRefusal } | { kind: "aliasLine"; page: string; path: string } | { kind: "other" } | null;
};

/** The day move (`pages::DayMove`, D-20261111-CMDF, D-20261115-HELP): a day
 *  keeps its date; its blocks can move to the page `name` (`into` an existing
 *  page, else a new one). `references`: pages whose links keep opening the
 *  day. `release`/`retargeted`: the day's own alias becomes the page (MOA). */
export type DayMoveOffer = {
  kind: "dayMove";
  reason: RenameRefusal; message: string;
  day: AliasDialogPage; name: string; journal: boolean; into: AliasDialogPage | null;
  /** The file the notes go to: `into`'s, or the file the new page is created as. */
  path: string;
  references: string[]; referenceCount: number;
  release: AliasEdit | null;
  retargeted: RenameEffect["retargeted"][number] | null;
};

/** Several files claim `name` (`RenameOffer::Contested`): the file merge into
 *  the one the user keeps is offered. `opens`: the file the name opens now. */
export type ContestedOffer = { kind: "contested"; reason: RenameRefusal; message: string; name: string; files: string[]; opens: string | null };

export type RenameOffer =
  | { kind: "rename" }
  | DayMoveOffer
  | ContestedOffer
  | { kind: "merge"; into: string; name: string; journal: boolean; tags?: TagUnion | null }
  | { kind: "refused"; reason: RenameRefusal; message: string }
  | AliasDialogOffer;

export type ResolvedPage =
  | { kind: "existing"; id: string; others: string[] }
  | { kind: "alias"; owners: string[] }
  | { kind: "absent"; id: string };

/** One `page_inventory` row. `key` is `tine_names::page_key(name)`; `target` is
 *  the backend's answer for that name (precedence already decided). */
export interface PageInventoryEntry {
  key: string;
  name: string;
  is_journal: boolean;
  day: number | null;
  target: ResolvedPage;
  /** What a `[[name]]` link opens, when that is not this entry itself: the
   *  store's `WholeGraph::link_target` (an alias's owner, a date spelling's
   *  journal). Absent means the entry itself. */
  link?: { name: string; kind: PageKind };
  /** Set when the entry exists only as the namespace parent of a listed name
   *  (`n` for `n/y`; conceptual model rule 1, `InventoryEntry::namespace_parent`).
   *  Absent means false. */
  namespace_parent?: boolean;
  /** The namespace tree parent candidate (the store's `InventoryEntry::parent`),
   *  before alias opening: the tree attaches the row below it when that typed
   *  row is listed. Absent means no candidate; no view derives one from the
   *  name's prefix. */
  parent?: { name: string; kind: PageKind };
  /** A day shown at the top of the namespace tree when it has no parent, even
   *  with nothing below it (the store's `InventoryEntry::namespace_day`: its
   *  title has a nonempty namespace prefix). Absent means false. */
  namespace_day?: boolean;
  /** Frozen published v1 compatibility. Live inventories never set it. */
  empty_alias?: boolean;
  /** Set when the name contains `/` but is not a namespace name (Logseq's
   *  `namespace-page?`: `./x`, `../x/y`, a URL with an origin), so the namespace
   *  views give it no parent, no children and no node. The store's one answer,
   *  `refs::is_namespace_name` (model round 10, S15); the views never test the
   *  spelling themselves. Absent means false. */
  not_namespace?: boolean;
  namespace_excluded?: boolean;
}

/** What one publication changed in the `page_inventory` answer when no page
 *  file claimed or released a name (cost-model audit 2026-11-02, row 1): drop
 *  the alias and reference-only entries of `keys`, then add `entries` (only
 *  alias and reference-only entries; `existing` ones never travel here). */
export interface PageInventoryDelta {
  keys: string[];
  entries: PageInventoryEntry[];
}

/** `page_inventory` result; `rev` is the graph revision it was read at. */
export interface PageInventory {
  rev: string;
  entries: PageInventoryEntry[];
  /** Graph-relative `path: reason` strings whose page name couldn't be read; left out of `entries`
   *  names but never failing the inventory. */
  unreadable?: string[];
}

/** `page_backlink_counts` result (D-20261102-CM4 CM-COUNT): how many blocks
 *  each page's unfiltered Linked References panel lists, as `[files,
 *  references]`. `files` holds one row per file that owns its name, by
 *  graph-relative path (a non-owner twin has none: All pages shows a dash);
 *  `references` one row per reference-only page, by the name its inventory
 *  entry carries. */
/** The final tuple member orders this snapshot against publication deltas. */
export type PageBacklinkCounts = [files: [string, number][], references: [string, number][], rev: string];

/** `block_ref_counts` result: referrers by durable block id, and the
 *  publication revision the map was read at. */
export interface BlockRefCounts {
  rev: string;
  counts: Record<string, number>;
}

/** `page_modified` result: `[graph-relative path, Unix seconds]` for each page
 *  file whose last-modified time the store holds. A file with no time is absent. */
export interface PageModified {
  rev: string;
  modified: [string, number][];
}

/** One authoritative Journals-feed transaction.  Cursor fields are ordinal
 * journal days, never counts of returned DTOs (a selected file may vanish). */
export interface JournalFeedPage {
  /** Bodies are available; request the referenced-day merge after publication. */
  /** View revision for the indexed window, or null for a live file-only read. */
  view_rev: string | null;
  pages: PageRead[];
  /** Today's physical read or proposal outside the ordinary feed window. */
  today?: PageRead;
  /** Referenced future days, nearest first; returned on the first page only. */
  upcoming?: PageRead[];
  next_before_day: number | null;
  done: boolean;
  as_of_day: number;
  /** Journals this page skipped as unreadable (`path: reason`); absent when none. */
  unreadable?: string[];
}

export interface GuidePage {
  title: string;
  markdown: string;
  page: PageDto;
}

export interface GuideCopyResult {
  name: string;
  created: boolean;
  created_pages?: string[];
  skipped_pages?: string[];
  copied_assets?: string[];
}

export interface TemplateDto {
  name: string;
  blocks: BlockDto[];
  /** Page the template's defining block lives on (to jump to it for editing). */
  page: string;
  kind: PageKind;
}

export interface PageEntry {
  /** Request-local completion evidence; absent on ordinary page inventories. */
  match_class?: ObjectiveMatchClass;
  name: string;
  kind: PageKind;
  date_key: number | null;
  /** Graph-root-relative path of this specific file. Use it to open basename
   *  collisions without re-resolving by display name. */
  path: string;
}

/** An orphaned asset file (no block references it) — for the cleanup UI. */
export interface AssetInfo {
  name: string;
  size: number;
  /** Last-modified time as Unix seconds (≈ when the file entered the graph). */
  modified: number | null;
}

/** Asset trash totals plus protected non-asset recovery entries in logseq/.tine-trash. */
export interface TrashStats {
  count: number;
  bytes: number;
  pages: number;
  journals: number;
  conflicts: number;
  other: number;
}

/** One file in a journal-day conflict (duplicate files for the same date). */
export interface JournalFile {
  name: string;
  /** Graph-root-relative path — lets the UI navigate straight to THIS file even
   *  when it shares a date with the canonical one (#21). */
  path: string;
  preview: string;
  canonical: boolean; // the file the day opens (claimant order) — the one to keep; exactly one per day
  /** Why the preview could not be read; the file stays listed. */
  preview_error?: string;
}

/** A journal day that resolves to >1 file (e.g. a date-stem file + a title-named
 *  one), surfaced so the user can reconcile them. */
export interface JournalConflict {
  title: string;
  files: JournalFile[];
}

/** A sync-tool conflict copy (Syncthing/Dropbox) shadowing a real page — a
 *  `*.sync-conflict-*.md` (or Dropbox `(conflicted copy)`) file. Excluded from
 *  the page list; surfaced here so the user can review + merge it. */
export interface SyncConflict {
  /** Graph-root-relative path of the conflict copy. */
  path: string;
  /** Display name of the page it shadows (decoded page name / journal title). */
  base_name: string;
  /** Graph-root-relative path of the winning file, if it still exists. */
  base_path: string | null;
  kind: PageKind;
  /** Device/timestamp suffix from the conflict filename (best-effort label). */
  tag: string;
  /** One-line content preview of the conflict copy. */
  preview: string;
}

/** How one aligned block differs between the winner and the conflict copy. */
export type RowKind = "unchanged" | "modified" | "added" | "removed";

/** One side of a diff row. */
export interface BlockView {
  /** Persisted `id::`, or empty. */
  uuid: string;
  /** The block's full dedented body (may be multi-line); UI shows the first line. */
  text: string;
  child_count: number;
}

/** One aligned position in the two block trees. `id` is a stable path ("2.1")
 *  that the resolve step reproduces, so a decision maps back to the same block. */
export interface DiffRow {
  id: string;
  kind: RowKind;
  mine: BlockView | null;
  theirs: BlockView | null;
  children: DiffRow[];
  /** 3-way classification against the base (absent on 2-way diffs). */
  verdict?: Diff3Verdict | null;
  /** Decision the base justifies; only pre-selected, never applied unconfirmed. */
  suggestion?: MergeDecision | null;
  /** Merged body offered for a `both-changed` row. Display only: the resolve
   *  re-derives it from the same inputs and never trusts this echo. */
  merged?: MergedProposal | null;
}

/** How a 3-way row relates to the common base. */
export type Diff3Verdict = "mine-only" | "theirs-only" | "both-changed";

/** "computed": two disjoint edits composed here; "artifact": the merge tool's
 *  own suggested resolution (Fossil), which Tine does not vouch for. */
export interface MergedProposal {
  text: string;
  source: "computed" | "artifact";
}

/** The full block-level diff of a conflict's two sides. */
export interface SyncConflictDiff {
  base_rev: string;
  conflict_rev: string;
  rows: DiffRow[];
  mine_pre: string | null;
  theirs_pre: string | null;
  pre_differs: boolean;
  blocks_identical: boolean;
  /** True when rows carry 3-way verdicts against a real base (absent = false). */
  three_way?: boolean;
  /** Identity of the Concord-ledger base a sync-copy 3-way diff used; the
   *  resolve sends it back so a "merged" row is applied only against the base
   *  the user reviewed. Absent on 2-way and marker diffs. */
  merge_base_rev?: string;
}

/** A user's per-row merge decision. */
export type MergeDecision = "mine" | "theirs" | "both" | "merged";

/** Where a conflict object came from: a sync tool's copy, VCS markers, an
 *  editor draft whose save was refused because the file changed (og 8e), or a
 *  journal day with more than one file (master 9dc54e4a7). */
export type ConflictSource = "sync-copy" | "vcs-markers" | "live-save" | "duplicate-journal" | "duplicate-name";

/** The editor draft of a `live-save` conflict object. */
export interface LiveConflictDraft {
  /** Revision the open draft was installed from; selects the ledger base. */
  base_rev: string | null;
}

/** One version of a page participating in a conflict. */
export interface ConflictSide {
  role: "mine" | "theirs" | "base";
  label: string;
  /** Graph-root-relative path, when the side is a file of its own. */
  path?: string | null;
  /** Physical kind for an exact-file name conflict link. */
  kind?: PageKind | null;
}

/** One item of the conflict queue: DERIVED from disk on every refresh and never
 *  persisted, so it survives a restart by being recomputed. */
export interface ConflictObject {
  /** Stable derived id: `copy:<copy path>` / `markers:<path>` / `journal:<keeper path>`. */
  id: string;
  source: ConflictSource;
  page_name: string;
  /** Path of the page to open: the winner, or the marker-bearing file. */
  page_path: string;
  kind: PageKind;
  sides: ConflictSide[];
  /** Rows needing a decision, when computed (absent is not zero). */
  block_conflicts?: number | null;
  /** Marker tokens present, for a `vcs-markers` object. */
  markers?: string[];
  /** The draft, for a `live-save` object (derived from the editor or a capsule). */
  live?: LiveConflictDraft;
}

/** A page file carrying unresolved VCS merge conflict markers. */
export interface VcsMarkerConflict {
  path: string;
  name: string;
  kind: PageKind;
  markers: string[];
}

/** One answer from one walk: the listings and the queue cannot disagree. */
export interface ConflictInventory {
  sync_conflicts: SyncConflict[];
  vcs_markers: VcsMarkerConflict[];
  queue: ConflictObject[];
  /** Files the walk could not list, read or diff (`path: reason`); absent when none. */
  unreadable?: string[];
}

/** A marker-bearing page's own conflict, parsed from its marker sections. */
export interface MarkerConflictDiff {
  mine_label: string;
  theirs_label: string;
  regions: number;
  diff: SyncConflictDiff;
}

export interface RefGroup {
  page: string;
  kind: PageKind;
  /** Format of the source file for native result groups. */
  format?: Format;
  /** Exact owner for path-bearing search presentations; absent for native groups. */
  path?: string;
  blocks: BlockDto[];
  evidence?: ReferenceBlockEvidence[];
}

export interface BacklinkFilterTarget {
  page: string;
  kind: PageKind;
  block_id: string;
}

export interface BacklinkFilterEntry extends BacklinkFilterTarget {
  text: string;
  facets: string[];
  truncated?: boolean;
}

export interface BacklinkFilterContext {
  entries: BacklinkFilterEntry[];
  truncated?: boolean;
}

export type ReferenceKind = "explicit" | "plain";

export interface ReferenceOccurrence {
  matched_name: string;
  canonical: string;
  kind: ReferenceKind;
  /** UTF-16 offsets into the matching BlockDto.raw. */
  span: MatchSpan;
  rule: string;
}

export interface ReferenceBlockEvidence {
  block_id: string;
  occurrences: ReferenceOccurrence[];
  /** Total matches in the block before the bounded jump-target list is capped. */
  total?: number;
  truncated?: boolean;
}

export interface MatchSpan {
  /** UTF-16 code-unit offsets into QueryHit.display_text; end is exclusive. */
  start: number;
  end: number;
}

export interface MatchEvidence {
  clause_id: number;
  field: "page_name" | "visible_content";
  mode: "contains" | "phrase" | "regex" | "fuzzy" | "fragments" | "words";
  spans: MatchSpan[];
  score?: number;
}

export type ObjectiveMatchClass = "exact" | "prefix" | "substring" | "fuzzy" | "transliteration" | "body_evidence";

export interface QueryDiagnostic {
  code: string;
  message: string;
  span?: MatchSpan;
}

export interface QueryExplainNode {
  clause_id?: number;
  description: string;
  children: QueryExplainNode[];
}

export type QueryHit =
  | {
      entity: "page";
      page: PageEntry;
      /** Native-hydrated authored page facts for display columns; absent for references. */
      row?: import("./query").PageRow;
      /** The matched content excerpt belongs to a margin-comment thread. */
      is_comment?: boolean;
      display_text: string;
      evidence: MatchEvidence[];
      score: number;
      match_class?: ObjectiveMatchClass;
      matched_alias?: string;
    }
  | {
      entity: "block";
      page: string;
      kind: PageKind;
      /** Exact graph-root-relative file that physically owns this block hit. */
      path?: string;
      block: BlockDto;
      /** Rust-owned thread membership, including replies. */
      is_comment?: boolean;
      display_text: string;
      evidence: MatchEvidence[];
      score?: number;
      match_class?: ObjectiveMatchClass;
    };

export interface QueryExecution {
  hits: QueryHit[];
  diagnostics: QueryDiagnostic[];
  explanation: { branches: QueryExplainNode[] };
  /** Absent only when talking to an older backend or using an older test fixture. */
  has_more?: { pages: boolean; blocks: boolean };
  /** A query-engine (dsl) answer names the result families its query asked for, so the workspace shows
   *  only those (GH #619 c6). Absent for a friendly search, which always answers both. */
  families?: ("page" | "block")[];
  cancelled: boolean;
}

/** A single routed page used to scope block search. When present, `path` is the
 * authoritative file identity; otherwise kind plus canonical page name is used. */
export interface QueryPageScope {
  name: string;
  pageKind: PageKind;
  path?: string;
}

export interface GraphMeta {
  default_journal_queries?: { title: string | null; body: string; error: string | null; seed?: string | null }[];
  disable_scheduled_and_deadline_query?: boolean;
  scheduled_future_days?: number | null;
  journal_config_diagnostics?: string[];
  journal_title_format_refusal?: "missing-year" | "short-year" | "missing-month-or-day" | "ambiguous-day" | null;
  root: string;
  /** Presentation only; root remains the canonical graph identity. */
  display_root?: string;
  journals_dir: string;
  pages_dir: string;
  preferred_workflow: string; // "now" | "todo"
  shortcuts: Record<string, import("./shortcutBindings").ShortcutBinding>;
  start_of_week: number; // Logseq :start-of-week, 0=Monday … 6=Sunday (default 6)
  block_hidden_properties: string[];
  /** `:property-pages/enabled?`; absent means enabled, as in OG. */
  property_pages_enabled?: boolean;
  /** config.edn `:ref/linked-references-collapsed-threshold` (OG default 100; 0 = always collapsed). */
  linked_references_collapsed_threshold: number;
  /** config.edn `:ref/default-open-blocks-level` (OG default 2, any integer): references and
   *  query results fold a block at this level or deeper that has children; level 1 is the hit. */
  ref_default_open_blocks_level: number;
  default_journal_template: string | null;
  /** `:feature/enable-journals?`; absent means enabled, as in OG. False swaps the
   *  sidebar's Journals entry for the configured home page. */
  enable_journals?: boolean;
  /** Normalized property keys whose comma items render as page links (OG
   *  `separated-by-commas?`); absent = the built-ins alias/aliases/tags. */
  linkable_property_keys?: string[];
  /** config.edn `:default-home {:page "..."}`; absent/null = no home page. */
  default_home?: string | null;
  favorites: string[];
  /** `:tine/favorites-page`: the page holding the Favorites arrangement. */
  favorites_page?: string | null;
  /** OG `:mobile {:gestures/disabled-in-block-with-tags [..]}`: tags that turn the
   *  block swipe gestures off inside a block carrying them. */
  mobile_gestures_disabled_in_block_with_tags: string[];
  /** OG `:quick-capture-templates {:text "…"}`; null = OG default (shareShape.ts). */
  quick_capture_template_text: string | null;
  /** OG `:quick-capture-templates {:media "…"}`; null = OG default (shareShape.ts). */
  quick_capture_template_media: string | null;
  /** OG `:quick-capture-options {:default-page "…"}`: where a Quick Capture without a title goes. */
  quick_capture_default_page: string | null;
  /** OG `:quick-capture-options {:insert-today? true}`: untitled captures go to today's journal, ahead of the default page. */
  quick_capture_insert_today: boolean;
  /** OG `:quick-capture-options {:redirect-page? true}`: open the page a capture landed on. */
  quick_capture_redirect_page: boolean;
  journal_page_title_format: string; // :journal/page-title-format (default "MMM do, yyyy")
  journal_file_name_format: string; // :journal/file-name-format (default "yyyy_MM_dd")
  /** Effective :file/name-format, resolved by Rust. */
  file_name_format: "legacy" | "triple-lowbar";
  preferred_format: Format; // :preferred-format — new pages/journals ("md" | "org")
  macros: Record<string, string>; // :macros — user text-substitution macros ($1..$N)
  enable_timetracking: boolean; // :feature/enable-timetracking?, default true
  enable_search_remove_accents: boolean; // :feature/enable-search-remove-accents?, default true
  show_brackets: boolean; // :ui/show-brackets?, default true
  /** Effective :ui/enable-tooltip? (page, tag and block-reference previews), resolved by Rust. */
  enable_tooltip: boolean;
  /** Effective :shortcut/doc-mode-enter-for-new-block?, resolved by Rust. */
  doc_mode_enter_for_new_block: boolean;
  /** Effective :editor/logical-outdenting?, resolved by Rust. */
  logical_outdenting: boolean;
  logbook_with_second_support: boolean; // :logbook/settings :with-second-support?, default true
  logbook_enabled_in_timestamped_blocks: boolean;
  logbook_enabled_in_all_blocks: boolean;
  guide_announced: boolean; // :tine/guide-announced?, default false
}

export type JournalTitleSetting = Required<Pick<GraphMeta, "journal_page_title_format" | "journal_title_format_refusal" | "journal_config_diagnostics">>;

export interface Rect {
  top: number;
  left: number;
  width: number;
  height: number;
  /** Coordinate-space dimensions from a current Logseq PDF sidecar. Absent on
   * rectangles written by older Tine versions, which already use page space. */
  source_width?: number;
  source_height?: number;
}

export interface Highlight {
  id: string;
  page: number;
  position: { page: number; bounding: Rect; rects: Rect[] };
  color: string;
  text: string | null;
  image: number | null;
}

export interface PdfState {
  highlights: Highlight[];
  page: number | null;
  scale: number | null;
}

/** Options for the print-to-PDF export (chosen in the pre-export dialog). Field
 *  names are snake_case to match the Rust `PrintOpts` serde deserialization. */
export interface PrintOpts {
  include_comments?: boolean;
  /** Expand `collapsed:: true` blocks (true = print the whole page). */
  expand_collapsed: boolean;
  /** Base body font size, px. */
  font_px: number;
  /** Page margin, mm (all four sides). */
  margin_mm: number;
}
/** A title-named journal file and the date name it would get (proposed only). */
export type JournalFilenameMigration = { from: string; to: string };

export type JournalMigrationResult = {
  migrated: number;
  skipped: { file: string; reason: string }[];
};
