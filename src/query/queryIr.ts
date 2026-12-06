// **The TypeScript mirror of the Rust query IR** (SPEC §3.1, §7.1).
// I-12: structural classification lives here; golden Rust wire fixtures pin the
// vocabulary. Evaluators retain their row/context and Off policies, and omission
// and normalization remain distinct transforms, not generic Boolean folds.

import type { PageKind, RefGroup } from "../types";
import { formFamilyForMacroName } from "../text";
/** The validated, non-presentation half of a workspace display. */
export type QueryDisplayDraft = Omit<ViewSettings, "view">;
export type FriendlyPageMatchScope = "names" | "content" | "both";

// Scalars

/** A source span, in UTF-16 code units into the original source text. */
export interface Span {
  start: number;
  end: number;
}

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

/** Why a query is (partly) not understood. */
export type DiagnosticKind =
  | "unknown_head" | "syntax" | "unknown_ident" | "not_applicable" | "depth" | "size";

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

export interface Diagnostic {
  span?: Span;
  message: string;
  suggestions?: string[];
  /** Set for a diagnostic inside an `off` subtree: the row renders greyed with
  *  its message but does NOT invalidate the query (§3.5). */
  disabled?: boolean;
  kind: DiagnosticKind;
}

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

// View settings, bounds, the query

export type SortDir = "asc" | "desc";
/** `search` is the existing fourth view (`Macro.tsx`), and it stays. */
export type ViewKind = (typeof VIEW_KINDS)[number];
/** The one list of presentations; `QueryPresentation`, `QueryView`, the router normalizer and every picker derive from it. */
export const VIEW_KINDS = ["search", "list", "table", "board"] as const;
export type AggFn = "count" | "sum" | "avg";

/** A sort/group/column/aggregate target: a property key or an OG-sortable field name, kept as the user wrote it. */
export type Field = string;

/** Presentation. */
export interface ViewSettings {
  view?: ViewKind;
  sort?: [Field, SortDir][];
  group_by?: Field;
  columns?: Field[];
  aggregates?: [Field, AggFn][];
  sample?: number;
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

/** Page/block presentation state read from a saved query's scoped `tine.*` properties. */
export interface ScopedDisplaySettings {
  page_presentation?: ViewKind;
  page_display?: QueryDisplayDraft;
  block_presentation?: ViewKind;
  block_display?: QueryDisplayDraft;
  page_match_scope?: FriendlyPageMatchScope;
  unreadable_settings?: string[];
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

/** One `@page` result row. Needs no document load (K16). */
export interface PageRow {
  path: string;
  name: string;
  kind: PageKind;
  journal_day?: number;
  properties: [string, string][];
}

/** The ONE answerer for "what does this page column show": a Table cell, a Board
 * group key and the friendly-search page rows all call it. `fallbackDay` is the
 * catalog's `date_key` for a page whose hydrated row is absent. Cost O(properties
 * on the row); never throws. */
export function pageRowFieldValue(
  page: { name: string; kind: PageKind },
  row: PageRow | undefined,
  field: string,
  fallbackDay?: number | null,
): string {
  const name = field.startsWith("prop:") ? field.slice(5) : field;
  if (name === "name") return page.name;
  if (name === "kind") return page.kind === "journal" ? "Journal" : "Page";
  if (name === "day" || name === "journal-day" || name === "journal_day")
    return String(row?.journal_day ?? fallbackDay ?? "");
  const key = name.trim().toLowerCase();
  return row?.properties.find(([property]) => property.trim().toLowerCase() === key)?.[1] ?? "";
}

/** The advanced-query report (M5): OG/TQL sources report an empty `ignored` and `supported: true`. */
export interface QueryReport {
  ran?: string[];
  ignored?: string[];
  supported: boolean;
}

/** The anchor-specific result rows (§7.1, K16), flattened onto the result. */
export type QueryStatisticsMarker = "non_finite" | "division_by_zero" | "empty_group" | "non_numeric";
export type QueryStatisticsCell =
  | { kind: "number"; value: number; skipped: number }
  | { kind: "marker"; reason: QueryStatisticsMarker; skipped: number };
export type QueryStatisticsGroup = { key: string | null; count: number; cells: QueryStatisticsCell[] };
export type QueryStatistics = {
  count: number; aggregates: [Field, AggFn][]; group_by: Field | null;
  overall: QueryStatisticsCell[]; groups: QueryStatisticsGroup[] | null;
  grouping_status: "none" | "exact" | "unsupported_formula";
};

export type QueryResult = {
  statistics?: QueryStatistics;
  diagnostics?: Diagnostic[];
  report: QueryReport;
  total: number;
  /** Exact complete count when the backend proved one for this row kind. */
  matched_total?: number;
  exceeded: boolean;
  /** The local day (yyyymmdd) a day-relative query was resolved for; absent
   *  when the answer does not depend on the date (card hB3Lv8). */
  as_of_day?: number;
} & (
  | { anchor: "block"; groups: RefGroup[] }
  | { anchor: "page"; pages: PageRow[] }
);

/** The runtime inputs an execution binds against (§4.4, §7.1, R5). */
export interface ExecutionContext {
  current_page?: string;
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

export type ObservedType = "text" | "number" | "date" | "checkbox" | "ref";
export type Cardinality = "one" | "many";

export interface RegistryRow {
  normalized_name: string;
  cardinality: Cardinality;
  observed_type: ObservedType;
  count_blocks: number;
  count_pages: number;
  /** Atom counts per class. */
  histogram?: [ObservedType, number][];
  mismatch_count: number;
  declared?: [ObservedType, Cardinality];
  /** At most eight, by count. */
  top_values?: [string, number][];
}

export interface RegistrySnapshot {
  rows: RegistryRow[];
  generation: number;
}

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

/** What `query_parse` is being handed. */
export type QueryTextDialect = "og" | "tql" | "advanced" | "macro_query" | "macro_tql";

/** The printed form a `query_print` caller wants (§4.3). */
export type QueryPrintDialect = "og" | "tql" | "tql_macro" | "advanced_macro";

/** The parse dialect for a macro of this name (§7.1): `{{query …}}` carries OG
*  or advanced text, `{{tine-query …}}` carries TQL. The ONE mapping, so a
*  caller cannot pick a dialect that contradicts the name it is about to write. */
export function macroTextDialect(macroName: string): QueryTextDialect {
  return formFamilyForMacroName(macroName) === "tql" ? "macro_tql" : "macro_query";
}

/** The print dialect that re-emits a macro of this name. */
export function macroPrintDialect(macroName: string): QueryPrintDialect {
  return formFamilyForMacroName(macroName) === "tql" ? "tql_macro" : "og";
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
