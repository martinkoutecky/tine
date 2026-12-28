import { readNow } from "../tests/shownNow.test.support";
import { expect, it, vi } from "vitest";
import { fold_property_keys, is_render_hidden_property_identity } from "../interface/wasm/lsdoc_wasm.js";
import { propertyKeyCanCreate, propertyKeyIdentities } from "../text";
import { buildBoardColumns } from "./boardColumns";
import { parseAuthoredFields, parseFields, serializeFields } from "./config";
import { filterFormulaRows, readFormulaRowField, type FormulaEvalRow } from "./formulaEval";
import { fieldIdsForRecords, tableFieldOrder } from "./tableFields";
import type { FieldId } from "./fields";

vi.mock("../interface/wasm/lsdoc_wasm.js", async (original) => {
  const wasm = await original<typeof import("../interface/wasm/lsdoc_wasm.js")>();
  return {
    ...wasm,
    fold_property_keys: vi.fn(wasm.fold_property_keys),
    is_render_hidden_property_identity: vi.fn(wasm.is_render_hidden_property_identity),
  };
});

it.each([
  ["status", "status", true], ["Status", "status", true], ["due_date", "due-date", true],
  [" status ", "status", true], ["due date", "due-date", true],
  ["TAGS", "tags", true], ["ALIAS", "alias", true], ["COLLAPSED", "collapsed", true], ["ID", "id", true],
  ["İ", "i̇", false], ["ẞ", "ß", false], ["ǅ", "ǆ", false], ["ΟΣ", "Ος", false], ["ς", "σ", false],
])("prepares %s and %s as the same field: %s", (first, second, equal) => {
  const [a, b] = propertyKeyIdentities([first, second]);
  expect(a === b).toBe(equal);
});

function record(id: string, properties: [string, string][]): FormulaEvalRow {
  return { id, page: "Sheet", dto: { id, raw: "row", collapsed: false, children: [], properties }, ...readNow() };
}

it("declared labels win, observed fields use first document order and a repeated field reads its last line", () => {
  const rows = [record("1", [["Status", "open"], ["status", "shadow"], ["due_date", "soon"], ["Tags", "own"], ["ID", "hidden"]]),
    record("2", [["status", "done"], ["due-date", "late"]])];
  rows[0].dto!.tags = ["tag"];
  const declared = parseFields("status=enum:open,done;due_date=text;due-date=number");
  const observed = fieldIdsForRecords(rows, false);
  expect(observed).toEqual(["tags", "prop:status", "prop:due_date", "prop:Tags"]);
  expect([...tableFieldOrder(observed, [], declared.map(spec => spec.field), []).values()])
    .toEqual(["prop:status", "prop:due_date", "tags", "prop:Tags"]);
  expect(rows.map(row => readFormulaRowField(row, "prop:status")?.raw)).toEqual(["shadow", "done"]);
  const filter = filterFormulaRows(rows, 'Status == "done"', new Map(), new Date("2026-07-08T12:00:00Z"));
  expect(filter.rows.map(row => row.id)).toEqual(["2"]);
  expect(buildBoardColumns(rows, "prop:Status", declared, { workflow: "todo" })
    .map(col => [col.key, col.rows.map(row => row.id)])).toEqual([["open", []], ["done", ["2"]], ["shadow", ["1"]], [null, []]]);
});

it("preserves authored schema aliases during an unrelated type change", () => {
  const source = "Status=text;status=enum:open,done;count=text";
  const authored = parseAuthoredFields(source);
  expect(parseFields(source).map(spec => spec.field)).toEqual(["prop:Status", "prop:count"]);
  const edited = authored.map(spec => spec.field === "prop:count" ? { ...spec, type: "number" as const } : spec);
  expect(serializeFields(edited, source)).toBe("Status=text;status=enum:open,done;count=number");
  expect(serializeFields(authored)).toBe("Status=text;count=text");
});

it("gets the declared spelling's write formats on the identity crossing", () => {
  const fold = vi.mocked(fold_property_keys);
  fold.mockClear();
  expect(parseFields("Review Date=text;END=text").map(spec => spec.field)).toEqual(["prop:Review Date", "prop:END"]);
  expect(fold.mock.calls.flat(2)).toEqual(["Review Date", "END"]);
  fold.mockClear();
  expect(propertyKeyCanCreate("Review Date", "md")).toBe(false);
  expect(propertyKeyCanCreate("Review Date", "md", true)).toBe(true);
  expect(propertyKeyCanCreate("Review Date", "org", true)).toBe(true);
  expect(propertyKeyCanCreate("END", "md")).toBe(true);
  expect(propertyKeyCanCreate("END", "org")).toBe(false);
  expect(propertyKeyCanCreate("END", "org", true)).toBe(false);
  expect(fold).not.toHaveBeenCalled();
});

it("folds the distinct spellings once for a 1,000-row, 10-column read", () => {
  const keys = Array.from({ length: 10 }, (_, index) => `Column_${index}`);
  const rows = Array.from({ length: 1000 }, (_, index) => record(String(index), keys.map((key) => [key, String(index)])));
  const folds = vi.mocked(fold_property_keys);
  const visibility = vi.mocked(is_render_hidden_property_identity);
  folds.mockClear();
  visibility.mockClear();
  const columns = tableFieldOrder(fieldIdsForRecords(rows, false), [], [], []);
  expect(folds.mock.calls).toEqual([[keys]]);
  expect(visibility).toHaveBeenCalledTimes(10);
  folds.mockClear();
  visibility.mockClear();
  for (const [index, row] of rows.entries()) for (const [identity, column] of columns) {
    expect(readFormulaRowField(row, column, identity)?.raw).toBe(String(index));
  }
  expect(fieldIdsForRecords(rows, false)).toEqual([...columns.values()]);
  expect(folds).not.toHaveBeenCalled();
  expect(visibility).not.toHaveBeenCalled();
  const [identity, column] = columns.entries().next().value as [FieldId, FieldId];
  rows[0].dto!.properties = [[keys[0], "known spelling"]];
  expect(readFormulaRowField(rows[0], column, identity)?.raw).toBe("known spelling");
  expect(folds).not.toHaveBeenCalled();
  rows[0].dto!.properties = [["column-0", "new"], ["unseen_extra", "extra"], ["column-0", "last"]];
  expect(readFormulaRowField(rows[0], column, identity)?.raw).toBe("last");
  expect(folds.mock.calls).toEqual([[["column-0", "unseen_extra"]]]);
});
