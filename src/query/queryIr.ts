// **The TypeScript mirror of the Rust query IR** (SPEC §3.1, §7.1).
// I-12: structural classification lives here; golden Rust wire fixtures pin the
// vocabulary. Evaluators retain their row/context and Off policies, and omission
// and normalization remain distinct transforms, not generic Boolean folds.

import type { Diagnostic as WireDiagnostic, DiagnosticKind, QueryReport as WireQueryReport, QueryResult as WireQueryResult, QueryTextDialect, RegistryRow as WireRegistryRow, RegistrySnapshot as WireRegistrySnapshot, Span } from "../ipc.gen";
import { formFamilyForMacroName } from "../text";
import type { ScopedDisplaySettings, ViewSettings } from "./queryView";

// Scalars

export type { Span } from "../ipc.gen";

/** The row type a query selects. Required in the IR and enforced by Tine (Q4). */
export type Anchor = "block" | "page";

/** The attributes of a block row, of a page row, and the three attributes of the elements relations yield. */
export type Attr =
  // block row
  | "content" | "task" | "priority" | "scheduled" | "deadline" | "created_at" | "last_modified_at"
  // page row
  | "name" | "journal" | "day" | "namespace" | "used_as_tag"
  // property element
  | "key" | "value" | "atom_count";

/** One relation of the anchor row. */
export type Rel = "refs" | "direct_refs" | "tags" | "props" | "children" | "parent" | "ancestors" | "descendants" | "blocks" | "page" | "links" | "linked_by";

/** `near`'s direction (docs/contracts/tql-links-near.md); `both` is the default. */
export type NearDir = "out" | "in" | "both";

/** OData §5.1.1.13 quantifiers: `any` is false and `every` true on an empty collection (Q5). */
export type Quant = "any" | "none" | "every";

/** The complete comparison vocabulary (§3.3, M19). */
export type CmpOp =
  | "eq" | "not_eq" | "lt" | "le" | "gt" | "ge"
  | "between" | "in" | "not_in"
  | "like" | "starts_with"
  /** Full-text match on `content` — what today's `(search "…")` head means. */
  | "match"
  /** A Rust regex over `content` — Tine's `(content-regex "…")`. Never OG-expressible. */
  | "regex"
  | "is_set" | "is_not_set" | "is_blank";

export type { DiagnosticKind } from "../ipc.gen";

// Values, leaves, the boolean tree

/** A comparison operand. */
export type Value =
  | { kind: "text"; text: string }
  | { kind: "number"; number: number }
  | { kind: "date"; literal: string }
  | { kind: "bool"; bool: boolean }
  | { kind: "list"; items: Value[] }
  /** The operand of `is_set` / `is_not_set` / `is_blank` and of nothing else. */
  | { kind: "none" };

/** A self-contained test on the current row. */
export type Leaf =
  /** A comparison on one of the current row's own attributes. */
  | { kind: "attr"; attr: Attr; op: CmpOp; value: Value }
  /** A quantifier over ONE relation of the current row. */
  | { kind: "rel"; rel: Rel; quant: Quant; pred: Filter }
  /** The seed pages and every page within `k` link steps (page rows only). */
  | { kind: "near"; seeds: Filter; k: number; dir?: NearDir };

/** The boolean tree. */
export type Filter =
  | { kind: "and"; items: Filter[] }
  | { kind: "or"; items: Filter[] }
  | { kind: "not"; inner: Filter }
  | { kind: "leaf"; leaf: Leaf }
  /** Q12: present, round-trips, structurally omitted at evaluation (§3.5). */
  | { kind: "off"; inner: Filter }
  /** An unparsed or unknown span. */
  | { kind: "raw"; text: string; diagnostic_kind: DiagnosticKind; span?: Span }
  | { kind: "true" }
  | { kind: "false" };

type DiagnosticDefaults = "suggestions" | "disabled";
export type Diagnostic = Omit<WireDiagnostic, DiagnosticDefaults> & Partial<Pick<WireDiagnostic, DiagnosticDefaults>>;

/** Where the query's text came from, and the bytes to preserve. */
export type Source =
  | { kind: "og"; original: string; og_options?: string }
  | { kind: "tql"; original: string; og_options?: string }
  /** Datalog. */
  | { kind: "advanced"; original: string; og_options?: string }
  /** Built in the UI: no authored text to preserve. */
  | { kind: "builder" };

/** The opaque trailing options map, or `""`. */
export function sourceOptions(source: Source): string {
  return source.kind === "builder" ? "" : source.og_options ?? "";
}

/** The exact authored form slice, without the trailing options map, or null for a builder-authored query. */
export function sourceOriginal(source: Source): string | null {
  return source.kind === "builder" ? null : source.original;
}

/** The two construction limits the result bridge already enforces, and nothing else. */
export interface Bounds {
  max_rows: number;
  max_bytes: number;
}

/** One query: an anchored filter plus the diagnostics and the authored source. */
export interface Query {
  anchor: Anchor;
  filter: Filter;
  diagnostics?: Diagnostic[];
  source: Source;
}

/** `query_parse`'s answer. */
export interface ParsedQuery extends ScopedDisplaySettings {
  current_page_tokens?: [number, number][];
  current_page_input?: boolean;
  /** Rust reads Logseq options, query-table and the trailing table marker. */
  legacy_table?: boolean;
  query: Query;
  view: ViewSettings;
  /** The D-18 on-query cue (`wire_parse.rs` `OgQueryHint`), present only for a
   *  valid Logseq query with a bare `(task)` / `(priority)` or no condition. */
  og_hint?: OgQueryHint;
}

/** A Logseq form that adds no condition, and its explicit rewrites. Rust owns
 *  both the detection and the rewritten queries (D-18, GH #422); the marker
 *  lists come from its one marker source. */
export interface OgQueryHint {
  date_windows?: boolean;
  bare: ("task" | "priority")[];
  /** The query keeps no condition, so — as in Logseq — it shows nothing. */
  no_conditions: boolean;
  rewrites: { rewrite: "open_tasks" | "any_task" | "priorities" | "convert"; query: Query }[];
}

// Results

export type { PageRow, QueryStatistics, QueryStatisticsCell, QueryStatisticsGroup, QueryStatisticsMarker } from "../ipc.gen";

export type QueryReport = Pick<WireQueryReport, "supported"> & Partial<Omit<WireQueryReport, "supported">>;

type QueryAnswer<T extends WireQueryResult = WireQueryResult> = T extends WireQueryResult
  ? Omit<T, "diagnostics" | "report"> & { diagnostics?: Diagnostic[]; report: QueryReport; as_of_day?: number }
  : never;
export type QueryResult = QueryAnswer;

/** The runtime inputs an execution binds against (§4.4, §7.1, R5). */
export interface ExecutionContext {
  current_page?: string;
  day?: number;
}

/** One row of `query_explain_empty` (Q14, N19): a top-level conjunct, the anchor
*  rows matching it ALONE, and the rows matching all the OTHERS without it. */
export interface EmptyExplanation {
  conjunct: string;
  alone: number;
  without?: number;
}

/** `query_explain_empty`'s complete answer. */
export interface ExplainEmptyResult {
  rows: EmptyExplanation[];
  diagnostics?: Diagnostic[];
  report: QueryReport;
}

// The property registry (§6.1)

export type { Cardinality, ObservedType } from "../ipc.gen";

type RegistryDefaults = "histogram" | "top_values";
export type RegistryRow = Omit<WireRegistryRow, RegistryDefaults> & Partial<Pick<WireRegistryRow, RegistryDefaults>>;
export type RegistrySnapshot = Omit<WireRegistrySnapshot, "rows"> & { rows: RegistryRow[] };

/** Whether a node is a single condition rather than a group — the unit that
*  renders as ONE row, and the unit a `not`/`off` wrapper can decorate without
*  costing a level of indentation. */
export function isLeafLike(filter: Filter): boolean {
  return (
    filter.kind === "leaf" ||
    filter.kind === "raw" ||
    filter.kind === "true" ||
    filter.kind === "false"
  );
}

// Command dialects (SPEC §7.1, §4.3)

export type { QueryTextDialect } from "../ipc.gen";

/** The printed form a `query_print` caller wants (§4.3). */
export type QueryPrintDialect = "og" | "tql" | "tql_macro" | "advanced_macro";

/** The parse dialect for a macro of this name (§7.1): `{{query …}}` carries OG
*  or advanced text, `{{tine-query …}}` carries TQL. The ONE mapping, so a
*  caller cannot pick a dialect that contradicts the name it is about to write. */
export function macroTextDialect(macroName: string): QueryTextDialect {
  return formFamilyForMacroName(macroName) === "tql" ? "macro_tql" : "macro_query";
}

/** The print dialect that re-emits the query the way it was AUTHORED. */
export function sourcePrintDialect(source: Source): QueryPrintDialect {
  switch (source.kind) {
    case "advanced":
      return "advanced_macro";
    case "tql":
      return "tql_macro";
    case "og":
    case "builder":
      return "og";
  }
}
