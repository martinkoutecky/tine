import { formatForBlock, sourceFormatForPage } from "../document";
import { facetsFromDto, facetsOf, type Facets } from "../render/facets";
import { authoredBlockExcerpt } from "../render/block";
import { liveFormulaRowNode, type FormulaEvalRow } from "./formulaEval";
import { mergeObservedFields, observedFieldsInBlock, type FieldId } from "./fields";
import { firstFieldsByIdentity } from "./config";
import { createMemo, mapArray, type Accessor } from "solid-js";

export function sameItems<T>(a: readonly T[], b: readonly T[]): boolean {
  return a.length === b.length && a.every((item, i) => item === b[i]);
}

/** Observe field presence per row. Editing a value or title cannot invalidate
 * the union over the entire answer. Removed rows dispose their subscriptions. */
export function createRecordFieldsMemo(rows: Accessor<readonly FormulaEvalRow[]>, includePage: Accessor<boolean>): Accessor<FieldId[]> {
  const fields = mapArray(rows, row => createMemo(() => observedFieldsInBlock(recordFacets(row)), undefined, {
    equals: (a, b) => a.size === b.size && sameItems([...a.values()], [...b.values()]),
  }));
  return createMemo(() => mergeObservedFields(fields().map((row) => row()), includePage()), undefined, { equals: sameItems });
}

/** Facets for one live or DTO query row; cost is O(one block). */
export function recordFacets(row: FormulaEvalRow): Facets | null {
  const n = liveFormulaRowNode(row, "mount");
  if (n) return facetsOf(n.raw, formatForBlock(row.id));
  return row.dto ? facetsFromDto(row.dto) : null;
}

/** Union observed fields over the supplied rows; cost is O(rows and their properties). */
export function fieldIdsForRecords(rows: readonly FormulaEvalRow[], includePage: boolean): FieldId[] {
  return mergeObservedFields(rows.map((row) => observedFieldsInBlock(recordFacets(row))), includePage);
}


/** Table columns after the title: declared fields, then formulas, then inferred
 *  (observed plus user-added) ones not already named. O(fields). */
export function tableFieldOrder(
  observed: readonly FieldId[],
  extra: readonly FieldId[],
  declared: readonly FieldId[],
  formulas: readonly FieldId[]
): ReadonlyMap<FieldId, FieldId> {
  return firstFieldsByIdentity([...declared, ...formulas, ...observed, ...extra], (field) => field);
}

/** Use the available labels for explicitly selected fields, in selection order. */
export function selectedTableFields(available: ReadonlyMap<FieldId, FieldId>, selected: ReadonlyMap<FieldId, FieldId>): ReadonlyMap<FieldId, FieldId> {
  return new Map([...selected].map(([identity, field]) => [identity, available.get(identity) ?? field]));
}

/** A row's raw text, live or from its DTO. O(1). */
export function rowRaw(row: FormulaEvalRow): string {
  return liveFormulaRowNode(row, "mount")?.raw ?? row.dto?.raw ?? "";
}

/** A table row's title cell text; an empty title over children reads as an em dash. */
export function tableRowTitle(row: FormulaEvalRow, format = sourceFormatForPage(row.page, row.kind, row.path, row.format) ?? null): string {
  const title = authoredBlockExcerpt(rowRaw(row), format);
  return title.trim() === "" && (liveFormulaRowNode(row, "mount")?.children.length ?? row.dto?.children.length ?? 0) > 0 ? "—" : title;
}
