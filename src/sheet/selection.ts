import { shortcutKey } from "../shortcutKey";
import { msg } from "../i18n";
import { batch, createRoot } from "solid-js";
import { createStore } from "solid-js/store";
import { pushToast } from "../toasts";
import { prevVisible, nextVisible, blockIsGridView, withUndoUnit, blockPageReadOnly, formatForBlock, node as docNode } from "../document";
import { cellOwner, cellSel, clearCellSelection, enclosingSheetSurface, replaceCellSelection, resetCellSelection, selectBlock, selectCells } from "../actions";
import { editingId, endEdit, prepareEditEntry, startEditing } from "../editorController";
import { focusedEditorCommandBridge } from "../editorCommandBridge";
import { graphOwner } from "../owned";
import { SHEET_CELL_HIDE, splitProps } from "../text";
import { clearOnBindingInvalidated } from "../binding";
import { decodeNavIntent, navDirectionForKey, type NavDirection } from "../navigation";
import { buildMatrix, type MatrixCell, type SheetMatrix } from "./matrix";
import { containingGridCell } from "./gridNeighbour";
import type { SheetCellCtx } from "./context";
import {
  clearSheetSelection,
  copySheetSelection,
  cutSheetSelection,
  deleteColumn,
  deleteColumns,
  deleteRow,
  deleteRows,
  fillSheetSelection,
  insertColumn,
  insertRow,
  materializeCell,
  moveSheetSelection,
  pasteTextIntoSheetSelection,
  rectForSheetSelection,
  splatStructuralSheetSelection,
  type SheetMoveDirection,
  type SheetPoint,
  type SheetRect,
} from "./mutations";
import { queryAllWindows, requestFrame } from "../windowRealm";

export interface CellSel extends SheetCellCtx {
  kind: "cell";
}

export interface RangeSel {
  kind: "range";
  gridId: string;
  surfaceId: string;
  anchor: SheetPoint;
  focus: SheetPoint;
  anchorRowId?: string;
  focusRowId?: string;
  anchorColumnId?: string;
  focusColumnId?: string;
}

export interface RowSeamSel {
  kind: "row-seam";
  gridId: string;
  surfaceId: string;
  anchor: SheetPoint;
  col: number;
  at: number;
}

export interface ColSeamSel {
  kind: "col-seam";
  gridId: string;
  surfaceId: string;
  anchor: SheetPoint;
  row: number;
  at: number;
}

export type SheetSel = CellSel | RangeSel | RowSeamSel | ColSeamSel;
type CellSelInput = SheetCellCtx | CellSel;
type SheetSelInput = SheetSel | CellSelInput;

function withCellMeta<T extends object>(value: T, surfaceId: string, rowId?: string, columnId?: string): T & { surfaceId: string; rowId?: string; columnId?: string } {
  const tagged = value as T & { surfaceId?: string; rowId?: string; columnId?: string };
  delete tagged.surfaceId;
  delete tagged.rowId;
  delete tagged.columnId;
  Object.defineProperty(tagged, "surfaceId", { value: surfaceId, enumerable: false, configurable: true });
  if (rowId !== undefined) Object.defineProperty(tagged, "rowId", { value: rowId, enumerable: false, configurable: true });
  if (columnId !== undefined) Object.defineProperty(tagged, "columnId", { value: columnId, enumerable: false, configurable: true });
  return tagged as T & { surfaceId: string; rowId?: string; columnId?: string };
}

function withRangeRows(
  value: RangeSel,
  anchorRowId?: string,
  focusRowId?: string,
  anchorColumnId?: string,
  focusColumnId?: string,
): RangeSel {
  delete value.anchorRowId;
  delete value.focusRowId;
  delete value.anchorColumnId;
  delete value.focusColumnId;
  if (anchorRowId !== undefined) Object.defineProperty(value, "anchorRowId", { value: anchorRowId, enumerable: false, configurable: true });
  if (focusRowId !== undefined) Object.defineProperty(value, "focusRowId", { value: focusRowId, enumerable: false, configurable: true });
  if (anchorColumnId !== undefined) Object.defineProperty(value, "anchorColumnId", { value: anchorColumnId, enumerable: false, configurable: true });
  if (focusColumnId !== undefined) Object.defineProperty(value, "focusColumnId", { value: focusColumnId, enumerable: false, configurable: true });
  return value;
}

export type { SheetPoint, SheetRect };

export type SheetBounds = { rows: number; cols: number } | { cols: number; columnRows: (col: number) => number };

export interface SheetViewAdapter {
  reveal?: (sel: SheetSel) => void;
  bounds: () => SheetBounds;
  blockIdAt?: (row: number, col: number, rowId?: string, columnId?: string) => string | null;
  rowIdAt?: (row: number, col?: number) => string | null;
  columnIdAt?: (row: number, col: number) => string | null;
  cellForBlock?: (blockId: string) => CellSel | null;
  startEditing?: (sel: CellSelInput, offset?: number) => boolean;
  activate?: (sel: CellSel) => boolean;
  overtype?: (sel: CellSel, text: string) => boolean;
  moveWithMod?: (sel: CellSel, dir: CellDirection) => boolean;
}

const [aggregateFooterPins, writeAggregateFooterPins] = createRoot(() => createStore<Record<string, boolean | undefined>>(Object.create(null)));
const [emptyTagColumns, writeEmptyTagColumns] = createRoot(() => createStore<Record<string, readonly string[] | undefined>>(Object.create(null)));
const lastByGrid = new Map<string, { row: number; col: number }>();
const adapters = new Map<string, SheetViewAdapter>();
const instanceKey = (gridId: string, surfaceId: string) => `${surfaceId}\0${gridId}`;

export function registerSheetViewAdapter(gridId: string, adapter: SheetViewAdapter, surfaceId: string): () => void {
  const key = instanceKey(gridId, surfaceId);
  adapters.set(key, adapter);
  return () => {
    if (adapters.get(key) === adapter) adapters.delete(key);
  };
}

function adapterFor(gridId: string, surfaceId: string): SheetViewAdapter | null {
  return adapters.get(instanceKey(gridId, surfaceId)) ?? null;
}

/** The remembered cells, footer pins and empty tag columns end with the graph. */
function forgetGridMemory(): void {
  lastByGrid.clear();
  batch(() => {
    for (const key of Object.keys(aggregateFooterPins)) writeAggregateFooterPins(key, undefined);
    clearEmptyTagColumns();
  });
}
clearOnBindingInvalidated(forgetGridMemory);

export function resetCellSelectionForTests(): void {
  resetCellSelection();
  forgetGridMemory();
}

export function aggregateFooterPinned(ownerId: string): boolean {
  return aggregateFooterPins[ownerId] ?? false;
}

export function setAggregateFooterPinned(ownerId: string, pinned: boolean): void {
  writeAggregateFooterPins(ownerId, pinned ? true : undefined);
}

export function toggleAggregateFooterPinned(ownerId: string): void {
  setAggregateFooterPinned(ownerId, !aggregateFooterPinned(ownerId));
}

export function emptyTagColumnsForBoard(ownerId: string): readonly string[] {
  return [...(emptyTagColumns[ownerId] ?? [])];
}

export function addEmptyTagColumn(ownerId: string, tag: string): void {
  const clean = tag.trim();
  if (!clean) return;
  const tags = new Set(emptyTagColumns[ownerId] ?? []);
  tags.add(clean);
  writeEmptyTagColumns(ownerId, [...tags]);
}

export function pruneEmptyTagColumns(ownerId: string, persisted: ReadonlySet<string>): void {
  const current = emptyTagColumns[ownerId];
  if (!current) return;
  const nextTags = current.filter((tag) => !persisted.has(tag));
  if (nextTags.length === current.length) return;
  writeEmptyTagColumns(ownerId, nextTags.length ? nextTags : undefined);
}

export function clearEmptyTagColumns(ownerId?: string): void {
  if (!ownerId) {
    batch(() => { for (const key of Object.keys(emptyTagColumns)) writeEmptyTagColumns(key, undefined); });
    return;
  }
  writeEmptyTagColumns(ownerId, undefined);
}

function isRangeSel(sel: SheetSel | null): sel is RangeSel {
  return sel?.kind === "range";
}

function isSeamSel(sel: SheetSel | null): sel is RowSeamSel | ColSeamSel {
  return sel?.kind === "row-seam" || sel?.kind === "col-seam";
}

export function rowSeamSel(gridId: string, at: number, col: number, surfaceId: string): RowSeamSel {
  return withCellMeta({ kind: "row-seam", gridId, at, col, anchor: { row: at, col } } as RowSeamSel, surfaceId);
}

export function colSeamSel(gridId: string, at: number, row: number, surfaceId: string): ColSeamSel {
  return withCellMeta({ kind: "col-seam", gridId, at, row, anchor: { row, col: at } } as ColSeamSel, surfaceId);
}

function normalizeSel(sel: SheetSelInput): SheetSel {
  if ("kind" in sel && sel.kind) {
    if (sel.kind === "row-seam") {
      const s = sel as RowSeamSel & { anchor?: SheetPoint };
      return rowSeamSel(s.gridId, s.at, s.anchor?.col ?? s.col, s.surfaceId);
    }
    if (sel.kind === "col-seam") {
      const s = sel as ColSeamSel & { anchor?: SheetPoint };
      return colSeamSel(s.gridId, s.at, s.anchor?.row ?? s.row, s.surfaceId);
    }
    const normalized = withCellMeta(
      { ...sel } as SheetSel,
      sel.surfaceId,
      "rowId" in sel ? sel.rowId : undefined,
      "columnId" in sel ? sel.columnId : undefined
    );
    return sel.kind === "range"
      ? withRangeRows(normalized as RangeSel, sel.anchorRowId, sel.focusRowId, sel.anchorColumnId, sel.focusColumnId)
      : normalized;
  }
  return withCellMeta(
    { kind: "cell", gridId: sel.gridId, row: sel.row, col: sel.col },
    sel.surfaceId,
    sel.rowId,
    sel.columnId
  );
}

function rememberSelection(sel: SheetSel): void {
  const key = instanceKey(sel.gridId, sel.surfaceId);
  if (sel.kind === "cell") lastByGrid.set(key, { row: sel.row, col: sel.col });
  else if (sel.kind === "range") lastByGrid.set(key, { ...sel.focus });
}

export function setCellSel(sel: SheetSelInput | null): void {
  if (sel) {
    const normalized = normalizeSel(sel);
    adapters.get(instanceKey(normalized.gridId, normalized.surfaceId))?.reveal?.(normalized);
    rememberSelection(normalized);
    selectCells(normalized);
    return;
  }
  clearCellSelection();
}

/** Re-anchor one selected table cell after reactive sorting without ending its edit. */
export function rebaseSelectedCell(
  gridId: string,
  surfaceId: string,
  rowId: string,
  point: SheetPoint,
  columnId?: string,
): void {
  const sel = cellSel();
  if (sel?.kind !== "cell" || sel.gridId !== gridId || sel.surfaceId !== surfaceId || sel.rowId !== rowId ||
      (sel.row === point.row && sel.col === point.col)) return;
  replaceCellSelection(withCellMeta(
    { ...sel, ...point },
    surfaceId,
    rowId,
    columnId ?? sel.columnId
  ));
}

export function rebaseSelectedRange(
  gridId: string,
  surfaceId: string,
  anchorRowId: string,
  anchor: SheetPoint,
  focusRowId: string,
  focus: SheetPoint,
  anchorColumnId?: string,
  focusColumnId?: string,
): void {
  const sel = cellSel();
  if (sel?.kind !== "range" || sel.gridId !== gridId || sel.surfaceId !== surfaceId ||
      sel.anchorRowId !== anchorRowId || sel.focusRowId !== focusRowId ||
      (sel.anchor.row === anchor.row && sel.anchor.col === anchor.col &&
       sel.focus.row === focus.row && sel.focus.col === focus.col)) return;
  replaceCellSelection(withCellMeta(withRangeRows({
    ...sel,
    anchor,
    focus,
  }, anchorRowId, focusRowId, anchorColumnId ?? sel.anchorColumnId, focusColumnId ?? sel.focusColumnId), surfaceId));
}

export function clearSelectedSheetInstance(gridId: string, surfaceId: string): void {
  const sel = cellSel();
  if (sel?.gridId === gridId && sel.surfaceId === surfaceId) clearCellSelection();
}

export function lastCellFor(gridId: string, surfaceId: string): { row: number; col: number } | null {
  const last = lastByGrid.get(instanceKey(gridId, surfaceId));
  return last ? { ...last } : null;
}

function rowsForGrid(gridId: string): { id: string; cellIds: readonly string[] }[] {
  return (docNode(gridId)?.children ?? []).map((id) => ({
    id,
    cellIds: docNode(id)?.children ?? [],
  }));
}

export function matrixForGrid(gridId: string): SheetMatrix {
  return buildMatrix(rowsForGrid(gridId), { visibleRows: 0, visibleCols: 0 });
}

function boundsForGrid(gridId: string, surfaceId: string): SheetBounds {
  const adapter = adapterFor(gridId, surfaceId);
  if (adapter) return adapter.bounds();
  const matrix = matrixForGrid(gridId);
  return { rows: matrix.rows, cols: matrix.rows === 0 ? 0 : matrix.cols };
}

function columnHeight(bounds: SheetBounds, col: number): number {
  return col < 0 || col >= bounds.cols ? 0 : "rows" in bounds ? bounds.rows : bounds.columnRows(col);
}

function rowSpan(bounds: SheetBounds): number {
  if ("rows" in bounds) return bounds.rows;
  let max = 0;
  for (let c = 0; c < bounds.cols; c++) max = Math.max(max, bounds.columnRows(c));
  return max;
}

function adjacentPopulatedCol(bounds: SheetBounds, col: number, step: -1 | 1): number {
  for (let c = col + step; c >= 0 && c < bounds.cols; c += step) if (columnHeight(bounds, c) > 0) return c;
  return -1;
}

function nearestPopulatedCol(bounds: SheetBounds, col: number): number {
  for (let d = 1; d < bounds.cols; d++) {
    if (col - d >= 0 && columnHeight(bounds, col - d) > 0) return col - d;
    if (col + d < bounds.cols && columnHeight(bounds, col + d) > 0) return col + d;
  }
  return -1;
}

export function cellAt(sel: CellSelInput): MatrixCell | null {
  const rows = docNode(sel.gridId)?.children ?? [];
  if (sel.row < 0 || sel.row >= rows.length || sel.col < 0) return null;
  let cols = 1;
  for (const rowId of rows) cols = Math.max(cols, docNode(rowId)?.children.length ?? 0);
  if (sel.col >= cols) return null;
  const blockId = docNode(rows[sel.row])?.children[sel.col] ?? null;
  return { blockId, row: sel.row, col: sel.col, rowSpan: 1, colSpan: 1 };
}

export function cellBlockId(sel: CellSelInput): string | null {
  const adapter = adapterFor(sel.gridId, sel.surfaceId);
  if (adapter?.blockIdAt) return adapter.blockIdAt(sel.row, sel.col, sel.rowId, sel.columnId);
  return cellAt(sel)?.blockId ?? null;
}

export function cellForBlockId(blockId: string, surfaceId: string): CellSel | null {
  if (!surfaceId) return null;
  const cell = containingGridCell(blockId, surfaceId);
  if (cell && cellAt(cell)?.blockId === blockId) {
    return withCellMeta({ kind: "cell", gridId: cell.gridId, row: cell.row, col: cell.col } as CellSel, surfaceId);
  }
  for (const [key, adapter] of adapters) {
    if (!key.startsWith(`${surfaceId}\0`)) continue;
    const match = adapter.cellForBlock?.(blockId);
    if (match) return match;
  }
  return null;
}

export function focusCell(sel: CellSel | RangeSel): CellSel {
  if (sel.kind === "cell") return sel;
  return withCellMeta(
    { kind: "cell", gridId: sel.gridId, row: sel.focus.row, col: sel.focus.col } as CellSel,
    sel.surfaceId,
    sel.focusRowId,
    sel.focusColumnId
  );
}

function cellSelAt(gridId: string, row: number, col: number, surfaceId: string): CellSel {
  const adapter = adapterFor(gridId, surfaceId);
  return withCellMeta({ kind: "cell", gridId, row, col } as CellSel, surfaceId, adapter?.rowIdAt?.(row, col) ?? undefined, adapter?.columnIdAt?.(row, col) ?? undefined);
}

function clampCell(gridId: string, wanted: { row: number; col: number }, surfaceId: string, bounds = boundsForGrid(gridId, surfaceId)): CellSel | null {
  if (bounds.cols <= 0) return null;
  const col = Math.max(0, Math.min(wanted.col, bounds.cols - 1));
  const rows = columnHeight(bounds, col);
  if (rows <= 0) return null;
  return cellSelAt(gridId, Math.max(0, Math.min(wanted.row, rows - 1)), col, surfaceId);
}

function hasAdapter(gridId: string, surfaceId: string): boolean {
  return adapterFor(gridId, surfaceId) !== null;
}

function clampPoint(gridId: string, wanted: SheetPoint, surfaceId: string): SheetPoint | null {
  const bounds = boundsForGrid(gridId, surfaceId);
  const rows = rowSpan(bounds);
  if (rows <= 0 || bounds.cols <= 0) return null;
  return { row: Math.max(0, Math.min(wanted.row, rows - 1)), col: Math.max(0, Math.min(wanted.col, bounds.cols - 1)) };
}

function setRangeOrCell(gridId: string, anchor: SheetPoint, focus: SheetPoint, surfaceId: string): boolean {
  const a = clampPoint(gridId, anchor, surfaceId);
  const f = clampPoint(gridId, focus, surfaceId);
  if (!a || !f) return false;
  if (a.row === f.row && a.col === f.col) {
    setCellSel(cellSelAt(gridId, f.row, f.col, surfaceId));
  }
  else {
    const adapter = adapterFor(gridId, surfaceId);
    setCellSel(withCellMeta(withRangeRows(
      { kind: "range", gridId, surfaceId, anchor: a, focus: f },
      adapter?.rowIdAt?.(a.row, a.col) ?? undefined,
      adapter?.rowIdAt?.(f.row, f.col) ?? undefined,
      adapter?.columnIdAt?.(a.row, a.col) ?? undefined,
      adapter?.columnIdAt?.(f.row, f.col) ?? undefined,
    ), surfaceId));
  }
  return true;
}

export function setCellRangeSelection(gridId: string, anchor: SheetPoint, focus: SheetPoint, surfaceId: string): boolean {
  return setRangeOrCell(gridId, anchor, focus, surfaceId);
}

export function extendCellSelectionTo(gridId: string, focus: SheetPoint, surfaceId: string): boolean {
  const sel = cellSel();
  const anchor =
    sel && sel.gridId === gridId && sel.surfaceId === surfaceId && !isSeamSel(sel)
      ? sel.kind === "range"
        ? sel.anchor
        : { row: sel.row, col: sel.col }
      : focus;
  return setRangeOrCell(gridId, anchor, focus, surfaceId);
}

export function selectTopRowSeam(gridId: string, col: number, surfaceId: string): boolean {
  const bounds = boundsForGrid(gridId, surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return false;
  setCellSel(rowSeamSel(gridId, 0, Math.max(0, Math.min(col, bounds.cols - 1)), surfaceId));
  return true;
}

export function selectTopRowSeamAfterEdit(gridId: string, col: number, surfaceId: string): boolean {
  endEdit("select-block");
  return selectTopRowSeam(gridId, col, surfaceId);
}

export function enterGridSelection(gridId: string, surfaceId: string): boolean {
  if (!blockIsGridView(gridId)) return false;
  const target = clampCell(gridId, lastCellFor(gridId, surfaceId) ?? { row: 0, col: 0 }, surfaceId);
  if (!target) return false;
  setCellSel(target);
  return true;
}

export function startCellEditing(sel: CellSelInput, offset?: number): boolean {
  const adapter = adapterFor(sel.gridId, sel.surfaceId);
  if (adapter?.startEditing) return adapter.startEditing(sel, offset);
  const blockId = cellBlockId(sel);
  if (!blockId) return false;
  if (blockPageReadOnly(blockId)) return false; // org round-trip gate (review finding)
  const node = docNode(blockId);
  if (!node) return false;
  const visibleLen = splitProps(node.raw, SHEET_CELL_HIDE, formatForBlock(blockId)).visible.length;
  if (!prepareEditEntry()) return false;
  setCellSel(sel);
  startEditing(blockId, offset ?? visibleLen, cellOwner(sel));
  return true;
}

export function selectCellAfterEdit(sel: SheetCellCtx): void {
  endEdit("select-block");
  setCellSel(sel);
}

// The direction vocabulary IS the shared nav protocol's (ADR 0034).
type CellDirection = NavDirection;

function exitSheet(sel: SheetSel, neighbour?: (id: string) => string | null): boolean {
  clearCellSelection();
  selectBlock(neighbour?.(sel.gridId) ?? sel.gridId, null, sel.surfaceId);
  return true;
}

function setClampedCell(gridId: string, row: number, col: number, surfaceId: string, bounds?: SheetBounds): boolean {
  const next = clampCell(gridId, { row, col }, surfaceId, bounds);
  if (!next) return false;
  setCellSel(next);
  return true;
}

function moveFromRowSeam(sel: RowSeamSel, dir: CellDirection): boolean {
  const bounds = boundsForGrid(sel.gridId, sel.surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return false;

  if (dir === "up") {
    if (sel.at <= 0) return true;
    return setClampedCell(sel.gridId, sel.at - 1, sel.anchor.col, sel.surfaceId);
  }
  if (dir === "down") {
    if (sel.at >= rowSpan(bounds)) return true;
    return setClampedCell(sel.gridId, sel.at, sel.anchor.col, sel.surfaceId);
  }
  if (dir === "left") {
    setCellSel(rowSeamSel(sel.gridId, sel.at, Math.max(0, sel.anchor.col - 1), sel.surfaceId));
    return true;
  }
  setCellSel(rowSeamSel(sel.gridId, sel.at, Math.min(bounds.cols - 1, sel.anchor.col + 1), sel.surfaceId));
  return true;
}

function moveFromColSeam(sel: ColSeamSel, dir: CellDirection): boolean {
  const bounds = boundsForGrid(sel.gridId, sel.surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return false;

  if (dir === "left") {
    if (sel.at <= 0) return true;
    return setClampedCell(sel.gridId, sel.anchor.row, sel.at - 1, sel.surfaceId);
  }
  if (dir === "right") {
    if (sel.at >= bounds.cols) return true;
    return setClampedCell(sel.gridId, sel.anchor.row, sel.at, sel.surfaceId);
  }
  if (dir === "up") {
    setCellSel(colSeamSel(sel.gridId, sel.at, Math.max(0, sel.anchor.row - 1), sel.surfaceId));
    return true;
  }
  setCellSel(colSeamSel(sel.gridId, sel.at, Math.min(rowSpan(bounds) - 1, sel.anchor.row + 1), sel.surfaceId));
  return true;
}

export function moveCellSelectionFrom(sel: SheetSel, dir: CellDirection): boolean {
  if (sel.kind === "row-seam") return moveFromRowSeam(sel, dir);
  if (sel.kind === "col-seam") return moveFromColSeam(sel, dir);

  const fromRange = sel.kind === "range";
  let cur: CellSel = fromRange ? focusCell(sel) : sel;
  let bounds = boundsForGrid(cur.gridId, cur.surfaceId);
  if (bounds.cols <= 0) return false;
  if (hasAdapter(cur.gridId, cur.surfaceId) && !blockIsGridView(cur.gridId)) {
    if ("rows" in bounds && bounds.rows <= 0) return false;
    if (fromRange && !("rows" in bounds)) {
      const colRows = bounds.columnRows, heights = Array.from({ length: bounds.cols }, (_, c) => colRows(c));
      bounds = { cols: bounds.cols, columnRows: (c) => heights[c] ?? 0 };
      let col = Math.max(0, Math.min(cur.col, bounds.cols - 1));
      if (heights[col] <= 0 && (col = nearestPopulatedCol(bounds, col)) < 0) return false;
      cur = cellSelAt(cur.gridId, Math.max(0, Math.min(cur.row, heights[col] - 1)), col, cur.surfaceId);
    }
    if (dir === "up") {
      if (cur.row <= 0) return exitSheet(cur, prevVisible);
      return setClampedCell(cur.gridId, cur.row - 1, cur.col, cur.surfaceId, bounds);
    }
    if (dir === "down") {
      if (cur.row >= columnHeight(bounds, cur.col) - 1) return exitSheet(cur, nextVisible);
      setCellSel(cellSelAt(cur.gridId, Math.max(0, cur.row + 1), cur.col, cur.surfaceId));
      return true;
    }
    const col = adjacentPopulatedCol(bounds, cur.col, dir === "left" ? -1 : 1);
    if (col < 0) {
      if (dir === "left") return exitSheet(cur);
      if (fromRange && !("rows" in bounds)) setCellSel(cur);
      return true;
    }
    return setClampedCell(cur.gridId, cur.row, col, cur.surfaceId, bounds);
  }
  if (rowSpan(bounds) <= 0) return false;

  setCellSel(
    dir === "up" || dir === "down"
      ? rowSeamSel(cur.gridId, cur.row + (dir === "down" ? 1 : 0), cur.col, cur.surfaceId)
      : colSeamSel(cur.gridId, cur.col + (dir === "right" ? 1 : 0), cur.row, cur.surfaceId)
  );
  return true;
}

function moveCellTab(sel: SheetSel, dir: 1 | -1): boolean {
  if (isSeamSel(sel)) return true;
  const cell = focusCell(sel), bounds = boundsForGrid(cell.gridId, cell.surfaceId);
  const heights = "rows" in bounds ? null : Array.from({ length: bounds.cols }, (_, c) => bounds.columnRows(c));
  const rows = heights ? heights.reduce((m, h) => (h > m ? h : m), 0) : (bounds as { rows: number }).rows;
  if (rows <= 0 || bounds.cols <= 0) return false;
  for (let next = cell.row * bounds.cols + cell.col + dir; next >= 0 && next < rows * bounds.cols; next += dir) {
    const row = Math.floor(next / bounds.cols), col = next % bounds.cols;
    if (row < (heights ? heights[col] : rows)) { setCellSel(cellSelAt(cell.gridId, row, col, cell.surfaceId)); return true; }
  }
  return true;
}

// Shift+arrow while a seam is selected starts a range from the boundary (the
// nit "shift-select works from cells but not edges"). A perpendicular arrow
// grabs the two cells the seam straddles, anchored on the far side (mirroring a
// cell's shift-extend); an arrow along the seam resolves it to the cell on the
// line and extends from there. setRangeOrCell clamps and collapses at edges.
function extendFromSeam(sel: RowSeamSel | ColSeamSel, dir: CellDirection): boolean {
  if (sel.kind === "row-seam") {
    const col = sel.anchor.col;
    if (dir === "up" || dir === "down") {
      const above = { row: sel.at - 1, col };
      const below = { row: sel.at, col };
      return dir === "up"
        ? setRangeOrCell(sel.gridId, below, above, sel.surfaceId)
        : setRangeOrCell(sel.gridId, above, below, sel.surfaceId);
    }
    const row = sel.at;
    return setRangeOrCell(sel.gridId, { row, col }, { row, col: col + (dir === "right" ? 1 : -1) }, sel.surfaceId);
  }
  const row = sel.anchor.row;
  if (dir === "left" || dir === "right") {
    const left = { row, col: sel.at - 1 };
    const right = { row, col: sel.at };
    return dir === "left"
      ? setRangeOrCell(sel.gridId, right, left, sel.surfaceId)
      : setRangeOrCell(sel.gridId, left, right, sel.surfaceId);
  }
  const col = sel.at;
  return setRangeOrCell(sel.gridId, { row, col }, { row: row + (dir === "down" ? 1 : -1), col }, sel.surfaceId);
}

function extendCellRange(sel: SheetSel, dir: CellDirection): boolean {
  if (isSeamSel(sel)) return extendFromSeam(sel, dir);
  const anchor = sel.kind === "range" ? sel.anchor : { row: sel.row, col: sel.col };
  const cur = sel.kind === "range" ? sel.focus : { row: sel.row, col: sel.col };
  const wanted =
    dir === "up" ? { row: cur.row - 1, col: cur.col }
    : dir === "down" ? { row: cur.row + 1, col: cur.col }
    : dir === "left" ? { row: cur.row, col: cur.col - 1 }
    : { row: cur.row, col: cur.col + 1 };
  return setRangeOrCell(sel.gridId, anchor, wanted, sel.surfaceId);
}

function selectRows(sel: SheetSel): boolean {
  if (isSeamSel(sel)) return true;
  const bounds = boundsForGrid(sel.gridId, sel.surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return false;
  const rect = rectForSheetSelection(sel);
  return setRangeOrCell(
    sel.gridId,
    { row: rect.top, col: 0 },
    { row: rect.bottom, col: bounds.cols - 1 },
    sel.surfaceId
  );
}

function selectColumns(sel: SheetSel): boolean {
  if (isSeamSel(sel)) return true;
  const bounds = boundsForGrid(sel.gridId, sel.surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return false;
  const rect = rectForSheetSelection(sel);
  return setRangeOrCell(
    sel.gridId,
    { row: 0, col: rect.left },
    { row: rowSpan(bounds) - 1, col: rect.right },
    sel.surfaceId
  );
}

function selectAllGrid(gridId: string, surfaceId: string): boolean {
  const bounds = boundsForGrid(gridId, surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return false;
  return setRangeOrCell(gridId, { row: 0, col: 0 }, { row: rowSpan(bounds) - 1, col: bounds.cols - 1 }, surfaceId);
}

export function moveCellAfterEdit(sel: SheetCellCtx, dir: CellDirection | "tab-forward" | "tab-back"): void {
  endEdit("select-block");
  const cell: CellSel = { kind: "cell", ...sel };
  if (dir === "tab-forward") moveCellTab(cell, 1);
  else if (dir === "tab-back") moveCellTab(cell, -1);
  else moveCellSelectionFrom(cell, dir);
}

function cellElement(sel: CellSelInput): HTMLElement | null {
  if (typeof document === "undefined") return null;
  const esc = (value: string) =>
    typeof CSS !== "undefined" && CSS.escape ? CSS.escape(value) : value.replace(/["\\]/g, "\\$&");
  const surface = sel.surfaceId ? `[data-sheet-surface-id="${esc(sel.surfaceId)}"]` : "";
  return queryAllWindows<HTMLElement>(
    `.sheet-cell[data-sheet-grid-id="${esc(sel.gridId)}"]${surface}[data-row="${sel.row}"][data-col="${sel.col}"]`
  );
}

function replaceThroughMountedEditor(sel: CellSelInput, text: string): void {
  // The editor mounts a tick later and is found by grid coordinates, which are
  // the same in every graph and for every editor. The typed text belongs to the
  // editor the keystroke started, in the graph it started in (I-20).
  const started = editingId();
  const owner = graphOwner();
  const apply = () => {
    if (!owner() || editingId() !== started) return true;
    const container = cellElement(sel);
    const bridge = focusedEditorCommandBridge();
    if (container && bridge?.blockId === started && bridge.replaceText?.(text, container)) return true;
    const textarea = container?.querySelector("textarea.block-editor") as HTMLTextAreaElement | null;
    if (!textarea) return false;
    textarea.value = text;
    textarea.setSelectionRange(text.length, text.length);
    let ev: Event;
    try {
      ev = new InputEvent("input", { bubbles: true, inputType: "insertText", data: text });
    } catch {
      ev = new Event("input", { bubbles: true });
    }
    textarea.dispatchEvent(ev);
    return true;
  };
  queueMicrotask(() => {
    if (apply()) return;
    if (typeof requestAnimationFrame === "function") requestFrame(cellElement(sel), () => apply());
    else setTimeout(() => apply(), 0);
  });
}

function overtypeCell(sel: CellSel, text: string): boolean {
  const adapter = adapterFor(sel.gridId, sel.surfaceId);
  if (adapter?.overtype) return adapter.overtype(sel, text);
  if (!cellBlockId(sel)) {
    const made = materializeCell(sel.gridId, sel.row, sel.col);
    if (!made) return true;
  }
  if (!startCellEditing(sel, 0)) return true;
  replaceThroughMountedEditor(sel, text);
  return true;
}

function overtypeCellSelection(sel: CellSel | RangeSel, text: string): boolean {
  return overtypeCell(focusCell(sel), text);
}

function pageForGrid(gridId: string): string | null {
  return docNode(gridId)?.page ?? null;
}

function seamInsertTarget(sel: RowSeamSel | ColSeamSel): CellSel | null {
  const page = pageForGrid(sel.gridId);
  if (!page) return null;
  let target: CellSel | null = null;
  withUndoUnit("sheet:seam-insert", [page], () => {
    if (sel.kind === "row-seam") {
      const rowId = insertRow(sel.gridId, sel.at);
      if (!rowId) return;
      const col = Math.max(0, sel.anchor.col);
      if (!materializeCell(sel.gridId, sel.at, col)) return;
      target = withCellMeta({ kind: "cell", gridId: sel.gridId, row: sel.at, col } as CellSel, sel.surfaceId);
      return;
    }
    insertColumn(sel.gridId, sel.at);
    const row = Math.max(0, sel.anchor.row);
    if (!materializeCell(sel.gridId, row, sel.at)) return;
    target = withCellMeta({ kind: "cell", gridId: sel.gridId, row, col: sel.at } as CellSel, sel.surfaceId);
  });
  return target;
}

export function growSheetEdge(gridId: string, edge: "row" | "col", surfaceId: string): CellSel | null {
  const b = boundsForGrid(gridId, surfaceId);
  const target =
    edge === "col"
      ? seamInsertTarget(colSeamSel(gridId, b.cols, 0, surfaceId))
      : seamInsertTarget(rowSeamSel(gridId, rowSpan(b), 0, surfaceId));
  if (!target) return null;
  setCellSel(target);
  return target;
}

function editInsertedFromSeam(sel: RowSeamSel | ColSeamSel, text: string | null): boolean {
  const target = seamInsertTarget(sel);
  if (!target) return true;
  if (!startCellEditing(target, 0)) return true;
  if (text !== null) replaceThroughMountedEditor(target, text);
  return true;
}

function nearestAfterRowDelete(gridId: string, deletedRow: number, col: number, surfaceId: string): CellSel | null {
  const bounds = boundsForGrid(gridId, surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return null;
  return withCellMeta({
    kind: "cell",
    gridId,
    row: Math.max(0, Math.min(deletedRow, rowSpan(bounds) - 1)),
    col: Math.max(0, Math.min(col, bounds.cols - 1)),
  } as CellSel, surfaceId);
}

function nearestAfterColumnDelete(gridId: string, row: number, deletedCol: number, surfaceId: string): CellSel | null {
  const bounds = boundsForGrid(gridId, surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return null;
  return withCellMeta({
    kind: "cell",
    gridId,
    row: Math.max(0, Math.min(row, rowSpan(bounds) - 1)),
    col: Math.max(0, Math.min(deletedCol, bounds.cols - 1)),
  } as CellSel, surfaceId);
}

function reselectAfterRemoval(sel: SheetSel, next: CellSel | null): boolean {
  if (!next) return exitSheet(sel);
  setCellSel(next);
  return true;
}

// Backspace/Delete on a cell selection. An explicit range that spans a full
// axis (whole row(s) or column(s)) REMOVES that structure; anything else — a
// lone cell (even in a 1×N grid, hence the range-only gate), or a partial
// block — clears contents. Martin's rule: selection shape disambiguates, so
// there's no separate "delete row" command to reach for.
function removeCellsOrClear(sel: CellSel | RangeSel): boolean {
  const bounds = boundsForGrid(sel.gridId, sel.surfaceId);
  if (rowSpan(bounds) <= 0 || bounds.cols <= 0) return false;
  if (sel.kind === "range") {
    const rect = rectForSheetSelection(sel);
    const fullRows = rect.left === 0 && rect.right === bounds.cols - 1;
    const fullCols = rect.top === 0 && rect.bottom === rowSpan(bounds) - 1;
    if (fullRows) {
      deleteRows(sel.gridId, rect.top, rect.bottom);
      return reselectAfterRemoval(sel, clampCell(sel.gridId, { row: rect.top, col: 0 }, sel.surfaceId));
    }
    if (fullCols) {
      deleteColumns(sel.gridId, rect.left, rect.right);
      return reselectAfterRemoval(sel, clampCell(sel.gridId, { row: 0, col: rect.left }, sel.surfaceId));
    }
  }
  return clearSheetSelection(sel);
}

function deleteFromSeam(sel: RowSeamSel | ColSeamSel, side: "before" | "after"): boolean {
  if (sel.kind === "row-seam") {
    const row = side === "before" ? sel.at - 1 : sel.at;
    if (row < 0 || row >= rowsForGrid(sel.gridId).length) return true;
    deleteRow(sel.gridId, row);
    const next = nearestAfterRowDelete(sel.gridId, row, sel.anchor.col, sel.surfaceId);
    return reselectAfterRemoval(sel, next);
  }

  const col = side === "before" ? sel.at - 1 : sel.at;
  const bounds = boundsForGrid(sel.gridId, sel.surfaceId);
  if (col < 0 || col >= bounds.cols) return true;
  deleteColumn(sel.gridId, col);
  const next = nearestAfterColumnDelete(sel.gridId, sel.anchor.row, col, sel.surfaceId);
  return reselectAfterRemoval(sel, next);
}

export function handleSheetPasteEvent(e: ClipboardEvent): boolean {
  const sel = cellSel();
  if (!sel || isSeamSel(sel)) return false;
  const text = e.clipboardData?.getData("text/plain") ?? "";
  if (text === "") return false;
  const structural = splatStructuralSheetSelection(sel, text);
  if (structural !== undefined) {
    if (structural) setCellSel(withCellMeta(structural, sel.surfaceId));
    return !!structural;
  }
  const next = pasteTextIntoSheetSelection(sel, text);
  if (next) setCellSel(withCellMeta(next, sel.surfaceId));
  return !!next;
}

export function handleCellSelectionKey(e: KeyboardEvent): boolean {
  const sel = cellSel();
  if (!sel) return false;
  const mod = e.ctrlKey || e.metaKey;
  const key = shortcutKey(e);
  const arrowDir = navDirectionForKey(e.key);

  // Sheet-specific chords first — mod/alt combos and Tab are surface commands,
  // not navigation (the shared decoder declines them; ADR 0034).
  if (!mod && !e.altKey && e.shiftKey && (e.key === " " || e.code === "Space")) return selectRows(sel);
  if (mod && !e.altKey && !e.shiftKey && (e.key === " " || e.code === "Space")) return selectColumns(sel);
  if (mod && !e.altKey && !e.shiftKey && key === "a") return selectAllGrid(sel.gridId, sel.surfaceId);
  if (mod && !e.altKey && !e.shiftKey && arrowDir && !isSeamSel(sel)) {
    const cell = focusCell(sel);
    const adapter = adapterFor(cell.gridId, cell.surfaceId);
    if (adapter?.moveWithMod) return adapter.moveWithMod(cell, arrowDir);
    const next = moveSheetSelection(sel, arrowDir as SheetMoveDirection);
    if (next) {
      const rowId = next.kind === "cell"
        ? adapterFor(next.gridId, sel.surfaceId)?.rowIdAt?.(next.row) ?? undefined
        : undefined;
      setCellSel(withCellMeta(next, sel.surfaceId, rowId));
    }
    return true;
  }
  if (mod && !e.altKey && !e.shiftKey && key === "d" && !isSeamSel(sel)) return fillSheetSelection(sel, "down");
  if (mod && !e.altKey && !e.shiftKey && key === "r" && !isSeamSel(sel)) return fillSheetSelection(sel, "right");
  if (mod && !e.altKey && !e.shiftKey && key === "c" && !isSeamSel(sel)) {
    void copySheetSelection(sel)
      .catch(() => pushToast(msg("sheet-couldn-t-copy-cells-clipboard-write-failed"), "error"));
    return true;
  }
  if (mod && !e.altKey && !e.shiftKey && key === "x" && !isSeamSel(sel)) {
    void cutSheetSelection(sel);
    return true;
  }
  if (!e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "Tab" || e.code === "Tab")) {
    return moveCellTab(sel, e.shiftKey ? -1 : 1);
  }

  const intent = decodeNavIntent(e, { acceptF2: true });
  if (!intent) return false;
  switch (intent.kind) {
    case "dismiss": {
      // Down one rung: range → its anchor cell → the enclosing cell (hosted
      // subgrid ascent) → the grid's outline block.
      if (isRangeSel(sel)) {
        setCellSel(withCellMeta(
          { kind: "cell", gridId: sel.gridId, row: sel.anchor.row, col: sel.anchor.col } as CellSel,
          sel.surfaceId,
          sel.anchorRowId
        ));
        return true;
      }
      const rowId = docNode(sel.gridId)?.parent ?? null;
      const outerGridId = rowId ? docNode(rowId)?.parent ?? null : null;
      const outer = cellForBlockId(sel.gridId, outerGridId ? enclosingSheetSurface(sel.surfaceId, outerGridId) : sel.surfaceId);
      if (outer) {
        setCellSel(outer);
        return true;
      }
      return exitSheet(sel);
    }
    case "extend":
      return extendCellRange(sel, intent.dir);
    case "step":
      return moveCellSelectionFrom(sel, intent.dir);
    case "remove":
      return isSeamSel(sel) ? deleteFromSeam(sel, intent.side) : removeCellsOrClear(sel);
    case "activate":
      if (!isSeamSel(sel)) {
        const cell = focusCell(sel);
        const adapter = adapterFor(cell.gridId, cell.surfaceId);
        if (!adapter?.activate?.(cell)) startCellEditing(cell);
      } else editInsertedFromSeam(sel, null);
      return true;
    case "overtype":
      return isSeamSel(sel) ? editInsertedFromSeam(sel, intent.char) : overtypeCellSelection(sel, intent.char);
  }
}
