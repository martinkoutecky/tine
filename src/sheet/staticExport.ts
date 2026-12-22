import { t } from "../i18n";
import { isCommentBlock, facetsFromDto, propertiesByIdentity } from "../text";
// Static-export sheets (family 7). The Rust publisher hands the app one
// `SheetInput` per `tine.view` block; this module answers it with a pure DATA
// fragment (`SheetExport`) computed by the SAME functions the live views call
// (sheetConfig, filterFormulaRows, computeFormulaResults, buildBoardColumns,
// cellView, aggregate). Rust only lays the data out and escapes every string; it
// never re-derives grouping, formulas or aggregates (I-12). A sheet that throws
// exports as `{view: "error"}` and Rust falls back to the plain outline plus a note.
import { journalClock } from "../journal";
import { isQuerySheetFace, queryBlockFace } from "../query";
import { authoredBlockExcerpt, authoredBlockLine } from "../render/block";
import { formatForPage } from "../document";
import { blockBackgroundColor } from "../blockColors";
import type { BlockDto } from "../types";
import { aggregate, AGGREGATE_LABELS, collectAggregateColumns } from "./aggregate";
import { boardCardChips, boardGroupField, buildBoardColumns } from "./boardColumns";
import { cellView, displayFieldValue } from "./cellPresentation";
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
import type { SheetExport, SheetInput } from "../interface/ipc.gen";
export type { SheetExport, SheetInput, SheetScope } from "../interface/ipc.gen";

type SheetBody<T extends SheetExport = SheetExport> =
  T extends SheetExport ? Omit<T, "page" | "path" | "fp" | "query"> : never;

export interface ExportEnv {
  now: Date;
  /** The user's task workflow, which orders the "state" board columns. */
  workflow: "todo" | "now";
}

const detach = (page: string, dto: BlockDto, ix: number): FormulaEvalRow => ({ id: String(ix), page, stamp: undefined, dto, detached: true });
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
  const explicitColumns = !!selected?.length || ["tine.columns", "tine.block-columns"].some((key) => propertiesByIdentity(facetsFromDto(input.owner).properties).has(key));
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
    const view = query ? queryBlockFace(query.presentation, cfg.view) : cfg.view;
    if (!view || (query && !isQuerySheetFace(view))) return null;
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
export function computeSheetExports(inputs: readonly SheetInput[], workflow: "todo" | "now", now: Date = journalClock.now()): SheetExport[] {
  const out: SheetExport[] = [];
  for (const input of inputs) {
    const exported = computeSheetExport(input, { now, workflow });
    if (exported) out.push(exported);
  }
  return out;
}
