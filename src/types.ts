// Window models and shared wire type exports.

import type { BlockDto as NativeBlockDto, BlockPreview as NativeBlockPreview, Commands, CompletionPageEntry, DiffRow, GraphMeta as NativeGraphMeta, JournalTitleSetting, PageDto as NativePageDto, PageInventoryEntryWire, PageKind, PageWire, RefGroup as NativeRefGroup, RenameBlocked, RenameOffer, RenameReport, TemplateDto as NativeTemplateDto } from "./ipc.gen";
export type {
  BacklinkFilterContext, BacklinkFilterEntry, BacklinkFilterTarget, Format, PageKind,
  PageReadSource, ReferenceBlockEvidence, ReferenceKind, ReferenceOccurrence, Served,
} from "./ipc.gen";

/** Blocks authored in the window can omit the breadcrumb that serde defaults. */
export type BlockDto = Omit<NativeBlockDto, "children" | "breadcrumb"> & {
  children: BlockDto[];
  breadcrumb?: NativeBlockDto["breadcrumb"];
};

export type {
  QueryExportBatch, QueryExportResult, QueryExportSpec,
  QueryExportRequest as QueryPublicationRequest,
  QueryExportPlan as QueryPublicationPlan,
  ExportReceipt as PublicationReceipt,
} from "./ipc.gen";
/** Editable page input, where serde fills the omitted revision and defaults. */
type PageInputDefaults = "rev" | "format" | "read_only" | "guide";
export type PageDto = Omit<NativePageDto, PageInputDefaults | "blocks"> & Partial<Pick<NativePageDto, PageInputDefaults>> & { blocks: BlockDto[] };
/** A physical identity attached to loaded or locally authored page content. */
export type PageRead = Omit<PageWire, keyof NativePageDto | "proposed"> & PageDto & { proposed?: boolean };
export type JournalDayAnswer = WindowRead<Commands["journal_day"]["result"]>;
export type JournalFeedPage = WindowRead<Commands["journal_feed_page"]["result"]>;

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

export type PageEntry = Omit<CompletionPageEntry, "match_class"> & Partial<Pick<CompletionPageEntry, "match_class">>;

/** Row choices the conflict resolver offers for manual confirmation. */
export type MergeDecision = NonNullable<DiffRow["suggestion"]> | "both";

/** A window result group can carry the exact owner from a path-bearing search hit. */
export type RefGroup = Omit<NativeRefGroup, "blocks"> & {
  path?: string;
  blocks: BlockDto[];
};
export type BlockPreview = WindowRead<NativeBlockPreview>;
export type TemplateDto = WindowRead<NativeTemplateDto>;

/** Use the window's page, block and reference models inside the generated reply envelopes. */
export type WindowRead<T> = T extends PageWire ? PageRead
  : T extends NativeBlockDto ? BlockDto
  : T extends NativeTemplateDto ? { [K in keyof T]: WindowRead<T[K]> }
  : T extends NativeRefGroup ? Omit<T, keyof NativeRefGroup> & RefGroup
  : T extends object ? { [K in keyof T]: WindowRead<T[K]> }
  : T;

export type { MatchEvidence, MatchSpan, QueryDiagnostic, QueryPageScope } from "./ipc.gen";

export type { ExplainNode as QueryExplainNode } from "./ipc.gen";

type SearchHitFields<T> = "is_comment" | "match_class" | (T extends { entity: "block" } ? "score" | "path" : never);
type WorkspaceHit<T> = T extends unknown
  ? Omit<T, SearchHitFields<T> | "block"> & Partial<Pick<T, Extract<SearchHitFields<T>, keyof T>>>
    & (T extends { entity: "block" } ? { block: BlockDto } : unknown)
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
