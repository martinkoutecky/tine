// The window's query IR is the generated wire declaration (`src/interface/ipc.gen.ts`, from the Rust types).
// This module keeps the functions that read it.

import type { Filter, PrintDialect, QueryTextDialect, Source } from "../interface/ipc.gen";
import { formFamilyForMacroName } from "../text";

export type {
  Anchor, Attr, Cardinality, CmpOp, Diagnostic, DiagnosticKind, EmptyExplanation, ExecutionContext, ExplainEmptyResult,
  Filter, Leaf, NearDir, ObservedType, OgQueryHint, PageRow, ParsedQuery, PrintDialect as QueryPrintDialect, Quant, Query,
  QueryReport, QueryRunAnswer as QueryResult, QueryStatistics, QueryStatisticsCell, QueryStatisticsGroup,
  QueryStatisticsMarker, QueryTextDialect, RegistryRow, RegistrySnapshot, Rel, Source, Span, Value,
} from "../interface/ipc.gen";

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

/** The parse dialect for a macro of this name (§7.1): `{{query …}}` carries OG
*  or advanced text, `{{tine-query …}}` carries TQL. The ONE mapping, so a
*  caller cannot pick a dialect that contradicts the name it is about to write. */
export function macroTextDialect(macroName: string): QueryTextDialect {
  return formFamilyForMacroName(macroName) === "tql" ? "macro_tql" : "macro_query";
}

/** The print dialect that re-emits the query the way it was AUTHORED. */
export function sourcePrintDialect(source: Source): PrintDialect {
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
