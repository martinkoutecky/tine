import { visibleBlockLine } from "../render/block";
import { t } from "../i18n";
import { MARKERS } from "../markers";
import { fieldIdentity, schemaByIdentity, type FieldSpec } from "./config";
import type { Format } from "../types";
import type { FormulaClock } from "./formula";
import { groupKeysForBlock, isFieldId, isFormulaField, type FieldId } from "./fields";
import { liveFormulaRowNode, readFormulaRowField, type FormulaEvalRow } from "./formulaEval";
import { rowRaw } from "./tableFields";

/** One board column: its group key (null = "(none)"), label and member rows. */
export interface BoardColumn<R extends FormulaEvalRow = FormulaEvalRow> {
  key: string | null;
  label: string;
  rows: R[];
}

/** The field a board groups by, from its `tine.group-by` token; state when the
 *  token is absent or names no field. O(1). */
export function boardGroupField(token: string | null | undefined): FieldId {
  const raw = token || "state";
  const normalized = raw.startsWith("formula.") ? `formula:${raw.slice("formula.".length)}` : raw;
  return isFieldId(normalized) ? normalized : "state";
}

/** Formula-editor reference name for a non-formula field; formulas cannot
 * reference formula fields. O(token length), no row lookup or formula evaluation. */
export function formulaReferenceNames(fields: Iterable<FieldId>): string[] {
  return [...new Set([...fields].filter((field) => !isFormulaField(field)).map((field) => field.startsWith("prop:") ? field.slice(5) : field).filter(Boolean))];
}

/** The ONE answer to "which columns does a board show, in which order, holding
 *  which rows" for the live board and the static export. Cost O(rows x tags). */
export function buildBoardColumns<R extends FormulaEvalRow>(
  rows: readonly R[],
  groupBy: FieldId,
  schema: readonly FieldSpec[],
  opts: { formulas?: ReadonlyMap<string, string>; now?: FormulaClock; workflow: "todo" | "now"; onRow?: (rowId: string) => void;
    rowKeys?: (row: R) => (string | null)[] }
): BoardColumn<R>[] {
  const rowsByKey = new Map<string | null, R[]>();
  const keys: (string | null)[] = [];
  const allKeys: (string | null)[] = [];
  const seenAllKeys = new Set<string | null>();
  let hasNull = false;
  let hasFormulaError = false;
  const identity = fieldIdentity(groupBy);
  for (const row of rows) {
    opts.onRow?.(row.id);
    const rowKeys = opts.rowKeys?.(row) ?? groupKeysForBlock(row, groupBy, opts, identity);
    keys.push(rowKeys[0] ?? null);
    const seenForRow = new Set<string | null>();
    for (const key of rowKeys) {
      hasNull ||= key === null;
      hasFormulaError ||= key === "(error)";
      if (!seenAllKeys.has(key)) {
        seenAllKeys.add(key);
        allKeys.push(key);
      }
      if (seenForRow.has(key)) continue;
      seenForRow.add(key);
      const bucket = rowsByKey.get(key);
      if (bucket) bucket.push(row);
      else rowsByKey.set(key, [row]);
    }
  }
  let order: (string | null)[];
  // Order membership: `order.includes` per row would be rows x distinct values.
  const listed = new Set<string | null>();
  const type = schemaByIdentity(schema).get(identity)?.type;
  const enumValues = typeof type === "object" ? type.enum : null;
  if (isFormulaField(groupBy)) {
    const present = new Set(keys.filter((key): key is string => key !== null));
    const booleanish = present.has("true") || present.has("false");
    order = [];
    if (booleanish) {
      if (present.has("true")) order.push("true");
      if (present.has("false")) order.push("false");
    }
    for (const key of keys) {
      if (key === null || key === "(error)") continue;
      if (booleanish && (key === "true" || key === "false")) continue;
      if (!listed.has(key)) { listed.add(key); order.push(key); }
    }
  } else if (groupBy === "tags") {
    order = [];
    for (const key of allKeys) if (key !== null) order.push(key);
  } else if (enumValues) {
    order = [...enumValues];
    for (const value of enumValues) listed.add(value);
    for (const key of keys) if (key !== null && !listed.has(key)) { listed.add(key); order.push(key); }
    order.push(null);
  } else if (groupBy === "state") {
    const standard = opts.workflow === "todo" ? ["TODO", "DOING", "DONE"] : ["LATER", "NOW", "DONE"];
    order = [
      ...standard,
      ...MARKERS.filter((m) => !standard.includes(m) && keys.includes(m)),
    ];
  } else if (groupBy === "priority") {
    order = ["A", "B", "C"];
  } else {
    order = [];
    for (const key of keys) if (key !== null && !listed.has(key)) { listed.add(key); order.push(key); }
  }
  if (hasNull && !order.includes(null)) order.push(null);
  if (isFormulaField(groupBy) && hasFormulaError && !order.includes("(error)")) {
    order.push("(error)");
  }
  if (order.length === 0) order = [null];
  return order.map((key) => ({
    key,
    get label() { return key === null ? t("sheet-board-empty-column") : groupBy === "priority" ? `[#${key}]` : key; },
    rows: rowsByKey.get(key) ?? [],
  }));
}

/** A board card's first visible body line. */
export function boardRowTitle(row: FormulaEvalRow, format: Format | null): string {
  return visibleBlockLine(rowRaw(row), format);
}

/** The chips under a card's title; the field the board groups by is never repeated. */
export function boardCardChips(row: FormulaEvalRow, groupBy: FieldId): { priority: string; scheduled: string; deadline: string; tags: string[] } {
  const value = (field: FieldId) => {
    if (groupBy === field) return "";
    const current = readFormulaRowField(row, field);
    return (field === "priority" && liveFormulaRowNode(row, "mount") ? current?.text : current?.raw) ?? "";
  };
  return {
    priority: value("priority"),
    scheduled: value("scheduled"),
    deadline: value("deadline"),
    // Members come from the field reader, so a multi-word tag stays one chip.
    tags: groupBy === "tags" ? [] : (readFormulaRowField(row, "tags")?.items ?? []).map((t) => (t.startsWith("#") ? t : `#${t}`)),
  };
}
