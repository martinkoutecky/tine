import { t } from "../i18n";
import { MARKERS, WORKFLOW_CHAIN } from "../markers";
import { tagMemberKey } from "../names";
import { fieldIdentity, schemaByIdentity, type FieldSpec } from "./config";
import type { FormulaClock } from "./formula";
import { groupKeysForBlock, isFieldId, isFormulaField, type FieldId } from "./fields";
import { liveFormulaRowNode, readFormulaRowField, type FormulaEvalRow } from "./formulaEval";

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
  // Spellings of one tag are one column, named by the first one seen; each spelling is asked about once.
  const columnOfSpelling = new Map<string, string>();
  const columnOfTag = new Map<string, string>();
  const tagColumn = (spelling: string): string => {
    let column = columnOfSpelling.get(spelling);
    if (column === undefined) {
      const tag = tagMemberKey(spelling);
      columnOfTag.set(tag, (column = columnOfTag.get(tag) ?? spelling));
      columnOfSpelling.set(spelling, column);
    }
    return column;
  };
  for (const row of rows) {
    opts.onRow?.(row.id);
    const own = opts.rowKeys?.(row) ?? groupKeysForBlock(row, groupBy, opts, identity);
    const rowKeys = groupBy === "tags" ? own.map((key) => (key === null ? null : tagColumn(key))) : own;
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
    const standard = WORKFLOW_CHAIN[opts.workflow === "todo" ? "todo" : "now"];
    order = [
      ...standard,
      ...MARKERS.all.filter((m) => !standard.includes(m) && keys.includes(m)),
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

/** The chips under a card's title; the field the board groups by is never repeated. */
export function boardCardChips(row: FormulaEvalRow, groupBy: FieldId): { priority: string; scheduled: string; deadline: string; tags: string[] } {
  const value = (field: FieldId) => {
    if (groupBy === field) return "";
    const current = readFormulaRowField(row, field);
    return (field === "priority" && liveFormulaRowNode(row) ? current?.text : current?.raw) ?? "";
  };
  return {
    priority: value("priority"),
    scheduled: value("scheduled"),
    deadline: value("deadline"),
    // Members come from the field reader, so a multi-word tag stays one chip.
    tags: groupBy === "tags" ? [] : (readFormulaRowField(row, "tags")?.items ?? []).map((t) => (t.startsWith("#") ? t : `#${t}`)),
  };
}
