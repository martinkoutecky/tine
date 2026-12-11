// TS mirrors of the Rust DTOs (crates/logseq-core/src/model.rs).

import type { CompletionPageEntry, DiffRow, GraphMeta as NativeGraphMeta, JournalTitleSetting, MatchSpan, PageDto as NativePageDto, PageInventoryEntryWire, PageKind, RenameBlocked, RenameOffer, RenameReport } from "./ipc.gen";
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

/** Editable page input, where serde fills the omitted revision and defaults. */
type PageInputDefaults = "rev" | "format" | "read_only" | "guide";
export type PageDto = Omit<NativePageDto, PageInputDefaults> & Partial<Pick<NativePageDto, PageInputDefaults>>;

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

/** Row choices the conflict resolver offers for manual confirmation. */
export type MergeDecision = NonNullable<DiffRow["suggestion"]> | "both";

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

export type { MatchEvidence, MatchSpan, QueryDiagnostic, QueryPageScope } from "./ipc.gen";

export type { ExplainNode as QueryExplainNode } from "./ipc.gen";

type SearchHitFields<T> = "is_comment" | "match_class" | (T extends { entity: "block" } ? "score" | "path" : never);
type WorkspaceHit<T> = T extends unknown
  ? Omit<T, SearchHitFields<T>> & Partial<Pick<T, Extract<SearchHitFields<T>, keyof T>>>
  : never;
/** A native search hit or a row built by the query workspace from a query answer. */
export type QueryHit = WorkspaceHit<import("./ipc.gen").QueryHit>;
/** What the results views show: a native search answer, or a query answer adapted to its shape. */
export type QueryExecution = Omit<import("./ipc.gen").QueryExecution, "hits" | "has_more">
  & { hits: QueryHit[]; has_more?: import("./ipc.gen").QueryHasMore; families?: QueryHit["entity"][] };

/** Local metadata also holds the nullable refusal returned by the journal setting write. */
export type GraphMeta = Omit<NativeGraphMeta, "journal_title_format_refusal">
  & Partial<Pick<JournalTitleSetting, "journal_title_format_refusal">>;

/** The graph's config settings in `GraphMeta`, without its identity. Before a graph's meta arrives, `graphConfig()`
 *  answers with `tine-config`'s defaults (`graphConfigDefaults.gen.ts`, rendered from Rust). */
export type GraphConfig = Omit<GraphMeta, "root" | "display_root">;

export type { PrintOpts } from "./ipc.gen";
