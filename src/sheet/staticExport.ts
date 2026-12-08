import { t } from "../i18n";
import { isCommentBlock } from "../comments";
// Static-export sheets (family 7). The Rust publisher hands the app one
// `SheetInput` per `tine.view` block; this module answers it with a pure DATA
// fragment (`SheetExport`) computed by the SAME functions the live views call
// (sheetConfig, filterFormulaRows, computeFormulaResults, buildBoardColumns,
// cellView, aggregate). Rust only lays the data out and escapes every string; it
// never re-derives grouping, formulas or aggregates (I-12). A sheet that throws
// exports as `{view: "error"}` and Rust falls back to the plain outline plus a note.
import { appNow } from "../journal";
import { facetsFromDto } from "../render/facets";
import { authoredBlockExcerpt, authoredBlockLine } from "../render/block";
import { formatForPage } from "../document";
import { blockBackgroundColor } from "../blockColors";
import type { BlockDto, QueryPublicationRequest } from "../types";
import { aggregate, AGGREGATE_LABELS, collectAggregateColumns } from "./aggregate";
import { boardCardChips, boardGroupField, buildBoardColumns } from "./boardColumns";
import { cellView, displayFieldValue, type CellView } from "./cellPresentation";
import { childrenSheetConfig } from "./childrenSheet";
import { schemaByIdentity, sheetConfig } from "./config";
import { fieldLabel, isFormulaField, type FieldId } from "./fields";
import {
  computeFormulaResults,
  filterFormulaRows,
  formulaResultKey,
  formulaValueToFieldValue,
  readFormulaRowField,
  type FormulaEvalRow,
} from "./formulaEval";
import { formulaFieldId, formulaNameFromField, formulasOf, mergeFormulas } from "./formulaFields";
import { fieldIdsForRecords, rowRaw, selectedTableFields, tableFieldOrder, tableRowTitle } from "./tableFields";
import { queryColumnFieldId } from "./tablePresentation";
import type { ViewSettings } from "../query";

/** What the Rust publisher sends per candidate sheet block. */
/** Which pages the export consuming a sheet's inputs publishes; a query sheet's
 * rows on any other page never reach the evaluator. No scope (print) = no boundary. */
export type SheetScope =
  | { kind: "live"; allPages: boolean; includeComments?: boolean }
  | { kind: "print"; includeComments?: boolean }
  | { kind: "query"; request: QueryPublicationRequest };

export interface SheetInput {
  page: string;
  /** Child-index path from the page root to the owner block. */
  path: number[];
  /** Fingerprint of the owner's subtree; echoed back so Rust can refuse stale data. */
  fp: string;
  owner: BlockDto;
  /** The owner's children, each with shallow-DTO children (their count is the grid width). */
  rows: BlockDto[];
  /** Children Rust left out to bound the export. */
  omitted: number;
  /** Present when the block's whole body is one `{{query}}`: its result rows are the sheet's rows. */
  query?: QuerySource;
}

/** The rows a query-backed sheet presents, as the live query block hands them to its sheet. */
export interface QuerySource {
  /** Echoed back so Rust can refuse a result that changed since. */
  fp: string;
  /** The query's own `as table|board`, which beats the block's `tine.view`. */
  presentation: "list" | "table" | "board" | "search" | null;
  view: ViewSettings;
  /** The page of each row, parallel to `rows`. */
  pages: string[];
  rows: BlockDto[];
}

export interface Aggregated { label: string; text: string }
export interface TableRowExport { ix: number; title: string; bg: string | null; cells: CellView[] }
export interface BoardCardExport {
  ix: number;
  title: string;
  bg: string | null;
  chips: { priority: string; scheduled: string; deadline: string; tags: string[] };
}
export type SheetBody =
  | {
      view: "table";
      columns: { label: string; formula: boolean }[];
      rows: TableRowExport[];
      footer: (Aggregated | null)[] | null;
      filterError: string | null;
      omitted: number;
    }
  | {
      view: "board";
      columns: { label: string; cards: BoardCardExport[] }[];
      filterError: string | null;
      omitted: number;
    }
  | { view: "grid"; cols: number; header: boolean; footer: (Aggregated | null)[] | null; omitted: number }
  | { view: "error"; message: string };

export type SheetExport = { page: string; path: number[]; fp: string; query?: boolean } & SheetBody;

export interface ExportEnv {
  now: Date;
  /** The user's task workflow, which orders the "state" board columns. */
  workflow: "todo" | "now";
}

const detach = (page: string, dto: BlockDto, ix: number): FormulaEvalRow => ({ id: String(ix), page, dto, detached: true });
const bgOf = (dto: BlockDto): string | null => blockBackgroundColor(facetsFromDto(dto).properties) ?? null;

function tableBody(input: SheetInput, cfg: ReturnType<typeof sheetConfig>, rows: FormulaEvalRow[], env: ExportEnv): SheetBody {
  const formulas = mergeFormulas(new Map(), formulasOf(facetsFromDto(input.owner).properties));
  const filtered = filterFormulaRows(rows, cfg.filter, formulas, env.now);
  const kept = filtered.rows;
  const { results } = computeFormulaResults(kept, formulas, env.now);
  const types = schemaByIdentity(cfg.fields);
  // A query sheet shows the query's own `columns` when it names any; otherwise
  // the observed fields, with the page column (the live SheetTable's `fields`).
  const selected = input.query?.view.columns;
  const explicitColumns = !!selected?.length || facetsFromDto(input.owner).properties.some(([key]) => ["tine.columns", "tine.block-columns"].includes(key.trim().toLowerCase()));
  const fields = tableFieldOrder(fieldIdsForRecords(kept, !!input.query), [], cfg.fields.map((s) => s.field), [...formulas.keys()].map(formulaFieldId));
  const requested = explicitColumns ? tableFieldOrder([], [], (selected ?? []).map(queryColumnFieldId), []) : null;
  const columns = [...(requested ? selectedTableFields(fields, requested) : fields)];
  const formulaValue = (row: FormulaEvalRow, field: FieldId) => {
    const name = formulaNameFromField(field);
    return name ? results.get(formulaResultKey(row, name)) ?? null : null;
  };
  const fieldValue = (row: FormulaEvalRow, field: FieldId, identity: FieldId) =>
    isFormulaField(field) ? formulaValueToFieldValue(formulaValue(row, field)) : readFormulaRowField(row, field, identity);
  return {
    view: "table",
    columns: [{ label: t("sheet-sheet-table-block"), formula: false }, ...columns.map(([, f]) => ({ label: fieldLabel(f), formula: isFormulaField(f) }))],
    rows: kept.map((row) => ({
      ix: Number(row.id),
      title: tableRowTitle(row, formatForPage(row.page)),
      bg: bgOf(row.dto!),
      cells: columns.map(([identity, f]) => {
        const type = types.get(identity)?.type;
        return cellView(f, type, displayFieldValue(f, type, fieldValue(row, f, identity)), formulaValue(row, f));
      }),
    })),
    footer: cfg.colAggregates.size === 0
      ? null
      : columns.map(([identity, f]) => {
          const fn = cfg.colAggregates.get(requested?.get(identity) ?? f);
          return fn ? { label: AGGREGATE_LABELS[fn], text: aggregate(fn, kept.map((r) => fieldValue(r, f, identity))) } : null;
        }),
    filterError: filtered.error,
    omitted: input.omitted,
  };
}

function boardBody(input: SheetInput, cfg: ReturnType<typeof sheetConfig>, rows: FormulaEvalRow[], env: ExportEnv): SheetBody {
  const formulas = mergeFormulas(new Map(), formulasOf(facetsFromDto(input.owner).properties));
  const filtered = filterFormulaRows(rows, cfg.filter, formulas, env.now);
  const groupBy = boardGroupField(cfg.groupBy);
  const columns = buildBoardColumns(filtered.rows, groupBy, cfg.fields, { formulas, now: env.now, workflow: env.workflow });
  return {
    view: "board",
    columns: columns.map((col) => ({
      label: col.label,
      cards: col.rows.map((row) => ({
        ix: Number(row.id),
        title: authoredBlockLine(rowRaw(row), formatForPage(row.page)),
        bg: bgOf(row.dto!),
        chips: boardCardChips(row, groupBy),
      })),
    })),
    filterError: filtered.error,
    omitted: input.omitted,
  };
}

function gridBody(input: SheetInput, cfg: ReturnType<typeof sheetConfig>): SheetBody {
  const rows = input.rows.filter((row) => !isCommentBlock(facetsFromDto(row).properties, true));
  const cells = rows.map((row) => row.children.filter((cell) => !isCommentBlock(facetsFromDto(cell).properties, true)));
  const cols = Math.max(1, ...cells.map((row) => row.length));
  const raws = new Map<string, string>();
  const body = cells.map((row, r) => ({
    cellIds: row.map((cell, c) => {
      const id = `${r}.${c}`;
      raws.set(id, authoredBlockExcerpt(cell.raw, formatForPage(input.page)));
      return id;
    }),
  }));
  const configured = Array.from({ length: cols }, (_, c) => c).filter((c) => cfg.colAggregates.has(`${c}`));
  const columns = collectAggregateColumns(cfg.header ? body.slice(1) : body, configured, (id) => (id ? raws.get(id) ?? "" : ""));
  return {
    view: "grid",
    cols,
    header: cfg.header,
    footer: cfg.colAggregates.size === 0
      ? null
      : Array.from({ length: cols }, (_, c) => {
          const fn = cfg.colAggregates.get(`${c}`);
          return fn ? { label: AGGREGATE_LABELS[fn], text: aggregate(fn, columns.get(c) ?? []) } : null;
        }),
    omitted: input.omitted,
  };
}

/** One sheet's export, or null when the block's `tine.view` is not a sheet view.
 *  Never throws: a failing sheet exports as `{view: "error"}`. */
export function computeSheetExport(input: SheetInput, env: ExportEnv): SheetExport | null {
  try {
    const query = input.query;
    const cfg = query
      ? sheetConfig(facetsFromDto(input.owner).properties)
      : childrenSheetConfig(facetsFromDto(input.owner).properties, input.owner.raw);
    // A query block's face is the query's own presentation, else its `tine.view`
    // (Macro.tsx `blockFace`); only tables and boards present query rows.
    const view = query ? (query.presentation ?? cfg.view) : cfg.view;
    if (query && view !== "table" && view !== "board") return null;
    if (!view) return null;
    const rows = query
      ? query.rows.map((dto, ix) => detach(query.pages[ix] ?? input.page, dto, ix))
      : input.rows.map((dto, ix) => detach(input.page, dto, ix))
        .filter((row) => !isCommentBlock(facetsFromDto(row.dto!).properties, true));
    const body = view === "table"
      ? tableBody(input, cfg, rows, env)
      : view === "board"
        ? boardBody(input, cfg, rows, env)
        : gridBody(input, cfg);
    return { page: input.page, path: input.path, fp: query ? query.fp : input.fp, ...(query ? { query: true } : {}), ...body };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { page: input.page, path: input.path, fp: input.query ? input.query.fp : input.fp, ...(input.query ? { query: true } : {}), view: "error", message: message.slice(0, 300) };
  }
}

/** Every sheet answer for a batch of inputs, at the current app clock. */
export function computeSheetExports(inputs: readonly SheetInput[], workflow: "todo" | "now", now: Date = appNow()): SheetExport[] {
  const out: SheetExport[] = [];
  for (const input of inputs) {
    const exported = computeSheetExport(input, { now, workflow });
    if (exported) out.push(exported);
  }
  return out;
}
