// TS mirrors of the Rust DTOs (crates/logseq-core/src/model.rs).

import type { CompletionPageEntry, GraphMeta as NativeGraphMeta, JournalTitleSetting, ObjectiveMatchClass, PageInventoryEntryWire, PageKind, RenameBlocked, RenameOffer, RenameReport } from "./ipc.gen";
export type { PageKind, Served } from "./ipc.gen";

export interface BlockDto {
  id: string;
  /** Parser-owned identity presence; older/unprojected DTOs leave it unknown. */
  has_id?: boolean;
  /** Derived own numbered-list facet, emitted when true. */
  own_numbered?: boolean;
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

export type {
  QueryExportBatch, QueryExportResult, QueryExportSpec,
  QueryExportRequest as QueryPublicationRequest,
  QueryExportPlan as QueryPublicationPlan,
  ExportReceipt as PublicationReceipt,
} from "./ipc.gen";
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

/** An owner-side rename uses the same refresh as the window's own rename. */
export interface OwnerPageRename {
  old: string;
  name: string;
  /** Null for a reference-only source or fileless namespace parent. */
  path: string | null;
  kind: PageKind;
  report: RenameReport;
  binding_generation: number;
}

/** Rewrite refusals read by the window's recovery and notice handlers. */
export type RenameRefusal =
  | RenameBlocked
  | { kind: "pageWriteBusy"; scope?: "graph" }
  | { kind: "pageWriteUnsaved"; page: string; mention?: string }
  | { kind: "checkRefused"; guarantee: "P2" | "P3"; file: string }
  | { kind: "headerChildren" | "hiddenOccurrence" | "survivorIdentity" | "titleIdentity" | "bodyLayout" | "indentedBody" | "directiveEscape"; file: string }
  | { kind: "aliasSpelling"; file: string; alias: string }
  | { kind: "staleMerge" | "unindexed" | "readOnlyOrg" | "mergeConflictMarkers" | "sameFile" | "staleSource"; file: string }
  | { kind: "duplicateFiles"; files: string[] }
  | { kind: "differentFormats"; source: string; target: string };

export type AliasDialogOffer = Extract<RenameOffer, { kind: "alias" }>;
export type DayMoveOffer = Extract<RenameOffer, { kind: "dayMove" }>;
export type ContestedOffer = Extract<RenameOffer, { kind: "contested" }>;

/** What one publication changed in the `page_inventory` answer when no page
 *  file claimed or released a name (cost-model audit 2026-11-02, row 1): drop
 *  the alias and reference-only entries of `keys`, then add `entries` (only
 *  alias and reference-only entries; `existing` ones never travel here). */
export interface PageInventoryDelta {
  keys: string[];
  entries: PageInventoryEntryWire[];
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


export interface TemplateDto {
  name: string;
  blocks: BlockDto[];
  /** Page the template's defining block lives on (to jump to it for editing). */
  page: string;
  kind: PageKind;
}

export type PageEntry = Omit<CompletionPageEntry, "match_class"> & Partial<Pick<CompletionPageEntry, "match_class">>;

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


/** Local metadata also holds the nullable refusal returned by the journal setting write. */
export type GraphMeta = Omit<NativeGraphMeta, "journal_title_format_refusal">
  & Partial<Pick<JournalTitleSetting, "journal_title_format_refusal">>;

/** The graph's config settings in `GraphMeta`, without its identity. Before a graph's meta arrives, `graphConfig()`
 *  answers with `tine-config`'s defaults (`graphConfigDefaults.gen.ts`, rendered from Rust). */
export type GraphConfig = Omit<GraphMeta, "root" | "display_root">;


export type { PrintOpts } from "./ipc.gen";
