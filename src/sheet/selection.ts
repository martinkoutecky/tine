import { msg } from "../i18n";
import { batch, createRoot } from "solid-js";
import { createStore } from "solid-js/store";
import { pushToast } from "../toasts";
import { heldBlocks, onTextReplaced, prevVisible, nextVisible, blockIsGridView, withUndoUnit, blockPageReadOnly, node as docNode, endEdit, prepareEditEntry, startEditing, type AsChosen, type Held, type ResultRow } from "../document";
import { cellOwner, cellSel, clearCellSelection, enclosingSheetSurface, replaceCellSelection, selectBlock, selectCells, type CellSel, type ColSeamSel, type RangeSel, type RowSeamSel, type SheetCellCtx, type SheetPoint, type SheetSel } from "../actions";
import { shortcutKey } from "../base/shortcutKey";
import { hasTagMember } from "../names";
import { clearOnBindingInvalidated } from "../binding";
import { decodeNavIntent, navDirectionForKey, type NavDirection } from "../navigation";
import { cellsIn, columnCells, rowBlocks, rowsOfEmpty, standsBy, type Lines } from "./chosenCells";
import { formulaRowBlock } from "./formulaEval";
import { blockAt, containingGridCell } from "./gridNeighbour";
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
  type SheetRect,
} from "./mutations";
import { queryAllWindows } from "../windowRealm";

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

export type { SheetRect };

export type SheetBounds = { rows: number; cols: number } | { cols: number; columnRows: (col: number) => number };
type BoundsSnapshot = { bounds: SheetBounds; rows: number };

export interface SheetViewAdapter {
  reveal?: (sel: SheetSel) => void;
  bounds: () => SheetBounds;
  blockIdAt?: (row: number, col: number, rowId?: string, columnId?: string) => string | null;
  rowIdAt?: (row: number, col?: number) => string | null;
  columnIdAt?: (row: number, col: number) => string | null;
  /** The record a row id names, as it is shown. */
  record?: (rowId: string) => ResultRow | undefined;
  cellForBlock?: (blockId: string) => CellSel | null;
  startEditing?: (sel: CellSelInput, offset?: Parameters<typeof startEditing>[1]) => boolean;
  activate?: (sel: CellSel) => boolean;
  overtype?: (sel: CellSel, text: string) => boolean;
  moveWithMod?: (sel: CellSel, dir: CellDirection) => boolean;
}

const [aggregateFooterPins, writeAggregateFooterPins] = createRoot(() => createStore<Record<string, boolean | undefined>>(Object.create(null)));
const [emptyTagColumns, writeEmptyTagColumns] = createRoot(() => createStore<Record<string, readonly string[] | undefined>>(Object.create(null)));
const lastByGrid = new Map<string, { row: number; col: number }>();
/** The drawn views of each sheet, newest last: one page can draw a sheet twice on one surface. */
const adapters = new Map<string, readonly SheetViewAdapter[]>();
const instanceKey = (gridId: string, surfaceId: string) => `${surfaceId}\0${gridId}`;

export function registerSheetViewAdapter(gridId: string, adapter: SheetViewAdapter, surfaceId: string): () => void {
  const key = instanceKey(gridId, surfaceId);
  adapters.set(key, [...adapters.get(key) ?? [], adapter]);
  return () => {
    const left = adapters.get(key)!.filter((view) => view !== adapter);
    if (left.length) adapters.set(key, left);
    else adapters.delete(key);
  };
}

function adapterFor(gridId: string, surfaceId: string): SheetViewAdapter | null {
  return adapters.get(instanceKey(gridId, surfaceId))?.at(-1) ?? null;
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
  clearCellSelection();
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

/** The board's added tags that none of `columns` (the tags already standing) covers. */
export function emptyTagColumnsForBoard(ownerId: string, columns: readonly string[] = []): readonly string[] {
  return (emptyTagColumns[ownerId] ?? []).filter((tag) => !hasTagMember(columns, tag));
}

export function addEmptyTagColumn(ownerId: string, tag: string): void {
  const clean = tag.trim();
  if (!clean) return;
  const tags = new Set(emptyTagColumns[ownerId] ?? []);
  tags.add(clean);
  writeEmptyTagColumns(ownerId, [...tags]);
}

export function pruneEmptyTagColumns(ownerId: string, persisted: readonly string[]): void {
  const current = emptyTagColumns[ownerId];
  if (!current) return;
  const nextTags = emptyTagColumnsForBoard(ownerId, persisted);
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

/** The selected cells as chosen: asked by every command on them (`take`). `after`: the same for what is behind a selected
 * line, `held` being what is before it. `rows`: for the rows of a line, and of positions without a cell. `lines`: which
 * whole rows or columns this selection was when another text first came in, and `find` where it stands since; one of another
 * shape is asked anew. */
let chosen: { held: Held; rows: Held; after?: Held; lines?: Lines; find?: () => SheetSel | null } | undefined;

/** The blocks a command on the selected cells changes: a record's own, a grid's cells, or for a line none. */
function selectedBlocks(sel: SheetSel): string[] {
  if (isSeamSel(sel)) return [];
  if (!listsRecords(sel)) return cellsIn(sel.gridId, rectForSheetSelection(sel));
  const { rowId } = focusCell(sel), id = rowId && formulaRowBlock(rowId);
  return id && docNode(id) ? [id] : [];
}

/** The rows of the selected positions that have no cell. */
const emptyRows = (sel: SheetSel): string[] => isSeamSel(sel) || listsRecords(sel) ? [] : rowsOfEmpty(sel.gridId, rectForSheetSelection(sel));

/** Whether the selection is where its cells, rows and columns stand: the user's own undo moves them, too. O(rows). */
const inPlace = (): boolean => !chosen!.find || JSON.stringify(chosen!.find()) === JSON.stringify(cellSel());

/** `what` for a command that changes `ids` of the selection; null, after the notice, when they are not the ones the user
 * chose: the selection ends. */
function take<T>(what: T, ids: readonly string[], reach: Parameters<Held>[1], held = chosen!.held): AsChosen<T> | null {
  const taken = held.take(inPlace() ? what : null, ids, reach);
  if (taken === null) clearCellSelection();
  return taken;
}
const takeCells = <T extends CellSel | RangeSel>(sel: T, reach: Parameters<Held>[1]): AsChosen<T> | null => take(sel, selectedBlocks(sel), reach);
/** The same for a command that also writes where there is no cell: a position without one is its row's. */
const takePlaces = <T extends CellSel | RangeSel>(sel: T, reach: Parameters<Held>[1]): AsChosen<T> | null =>
  takeCells(sel, reach) && take(sel, emptyRows(sel), "block", chosen!.rows);

// The selection is kept by row and column: around another text it follows its blocks, or its place is gone. A record's place
// is its row's (`rebaseSelectedCell`).
onTextReplaced(() => {
  const sel = cellSel(), choice = chosen;
  if (!sel || !choice) return;
  if (listsRecords(sel)) {
    const ids = selectedBlocks(sel);
    return () => { if (!ids.every(id => docNode(id))) choice.held.chose(null); };
  }
  if (!choice.find) {
    choice.lines = isRangeSel(sel) ? wholeLines(sel) : null;
    const { blocks, after, rows, find } = standsBy(sel, choice.lines);
    choice.held.chose(blocks);
    choice.rows.chose(rows);
    choice.after?.chose(after!);
    // A line has its place at its rows: with one that is not the one any more, it is gone.
    choice.find = () => !isSeamSel(sel) || choice.rows.standing(() => rows, "block") ? find() : null;
  }
  return () => {
    const now = choice.find!();
    if (!now) { choice.held.chose(null); choice.after?.chose(null); }
    // One that did not move is left alone: showing it anew would scroll the sheet back to it.
    else if (!inPlace()) replaceCellSelection(normalizeSel({ ...now, surfaceId: sel.surfaceId }));
  };
});

/** `further`: the same selection, chosen further: it counts from now if all that was chosen until now still stands. A
 * record is chosen by itself: a command acts on one alone. */
export function setCellSel(sel: SheetSelInput | null, further = false): void {
  if (sel) {
    const normalized = normalizeSel(sel), was = cellSel();
    const same = further && was?.gridId === normalized.gridId && was.surfaceId === normalized.surfaceId;
    const line = isSeamSel(normalized), record = !line && listsRecords(normalized) ? focusCell(normalized).rowId : undefined;
    if (same && chosen && (!record || !isSeamSel(was) && focusCell(was).rowId === record) && !(chosen.held.standing(() => selectedBlocks(was), "tree") && chosen.rows.standing(() => emptyRows(was), "block"))) {
      const { held, rows } = chosen;
      held.further(); rows.further();
      chosen = { held, rows };
    } else chosen = { held: heldBlocks(undefined, record ? adapterFor(normalized.gridId, normalized.surfaceId)?.record?.(record) : null), rows: heldBlocks(), ...line && { after: heldBlocks() } };
    adapterFor(normalized.gridId, normalized.surfaceId)?.reveal?.(normalized);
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
  if (sel?.gridId !== gridId || sel.surfaceId !== surfaceId) return;
  // Its record went: another device's change is told, the user's own is not.
  if (isSeamSel(sel) || takeCells(sel, "block")) clearCellSelection();
}

export function lastCellFor(gridId: string, surfaceId: string): { row: number; col: number } | null {
  const last = lastByGrid.get(instanceKey(gridId, surfaceId));
  return last ? { ...last } : null;
}

/** Positional grids use the same coordinates before and after mount. */
export function sheetView(gridId: string, surfaceId: string) {
  const view = adapterFor(gridId, surfaceId);
  return {
    bounds: view?.bounds ?? (() => {
      const rows = docNode(gridId)?.children ?? [];
      let cols = rows.length ? 1 : 0;
      for (const id of rows) cols = Math.max(cols, docNode(id)?.children.length ?? 0);
      return { rows: rows.length, cols };
    }),
    blockIdAt: view?.blockIdAt ?? ((row: number, col: number) => blockAt(gridId, row, col)),
  };
}

function columnHeight(bounds: SheetBounds, col: number): number {
  if (col < 0 || col >= bounds.cols) return 0;
  return "rows" in bounds ? bounds.rows : bounds.columnRows(col);
}

function snapshotBounds(bounds: SheetBounds): BoundsSnapshot {
  if ("rows" in bounds) return { bounds, rows: bounds.rows };
  const heights: number[] = [];
  let rows = 0;
  for (let col = 0; col < bounds.cols; col++) {
    const h = bounds.columnRows(col);
    heights.push(h);
    if (h > rows) rows = h;
  }
  return { bounds: { cols: bounds.cols, columnRows: (col) => heights[col] ?? 0 }, rows };
}

function rowSpan(bounds: SheetBounds): number {
  return snapshotBounds(bounds).rows;
}

function adjacentPopulatedCol(bounds: SheetBounds, col: number, step: -1 | 1): { col: number; rows: number } | null {
  for (let next = col + step; next >= 0 && next < bounds.cols; next += step) {
    const rows = columnHeight(bounds, next);
    if (rows > 0) return { col: next, rows };
  }
  return null;
}

export function cellBlockId(sel: CellSelInput): string | null {
  return sheetView(sel.gridId, sel.surfaceId).blockIdAt(sel.row, sel.col, sel.rowId, sel.columnId);
}

export function cellForBlockId(blockId: string, surfaceId: string): CellSel | null {
  if (!surfaceId) return null;
  const cell = containingGridCell(blockId, surfaceId);
  if (cell && cellBlockId(cell) === blockId) {
    return withCellMeta({ kind: "cell", gridId: cell.gridId, row: cell.row, col: cell.col } as CellSel, surfaceId);
  }
  for (const [key, views] of adapters) {
    if (!key.startsWith(`${surfaceId}\0`)) continue;
    const match = views.at(-1)!.cellForBlock?.(blockId);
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

function clampCell(gridId: string, wanted: SheetPoint, surfaceId: string, bounds: SheetBounds = sheetView(gridId, surfaceId).bounds(), knownRows?: number): CellSel | null {
  if (bounds.cols <= 0 || ("rows" in bounds && bounds.rows <= 0)) return null;
  let col = Math.max(0, Math.min(wanted.col, bounds.cols - 1));
  let rows = knownRows ?? columnHeight(bounds, col);
  if (rows <= 0) {
    for (let dist = 1; dist < bounds.cols; dist++) {
      if (col - dist >= 0 && (rows = columnHeight(bounds, col - dist)) > 0) { col -= dist; break; }
      if (col + dist < bounds.cols && (rows = columnHeight(bounds, col + dist)) > 0) { col += dist; break; }
    }
    if (rows <= 0) return null;
  }
  const row = Math.max(0, Math.min(wanted.row, rows - 1));
  const adapter = adapterFor(gridId, surfaceId);
  return withCellMeta(
    { kind: "cell", gridId, row, col } as CellSel,
    surfaceId,
    adapter?.rowIdAt?.(row, col) ?? undefined,
    adapter?.columnIdAt?.(row, col) ?? undefined,
  );
}

/** A table or board lists records; a grid's cells are blocks at their position. The sheet drawn says which,
 * not its block: a grid's block can also draw a query's board. */
function listsRecords(sel: SheetSel): boolean {
  return !!adapterFor(sel.gridId, sel.surfaceId)?.rowIdAt;
}

/** The selection as the grid verbs take it: records are no cells of any grid. */
const gridCells = <T extends SheetSel>(sel: T): T => listsRecords(sel) ? { ...sel, gridId: "" } : sel;

/** The selection a key or paste may act on: its sheet is drawn, not hidden (focus mode hides the sidebars by
 * style alone) and still has the cell. Otherwise it ends. */
function drawnSelection(): SheetSel | null {
  const sel = cellSel();
  if (!sel) return null;
  const view = adapterFor(sel.gridId, sel.surfaceId);
  const inside = ({ row, col }: SheetPoint, edge: number) => {
    const bounds = view!.bounds();
    return row < rowSpan(bounds) + edge && col < bounds.cols + edge;
  };
  const hidden = () => sheetElement(sel)?.checkVisibility?.() === false;
  if (view && !hidden() && (view.rowIdAt || (sel.kind === "range" ? inside(sel.anchor, 0) && inside(sel.focus, 0)
    : sel.kind === "cell" ? inside(sel, 0) : inside(sel.anchor, 1)))) return sel;
  if (take(sel, [], "place")) clearCellSelection();
  return null;
}

/** The current selection, chosen further to `anchor` and `focus`. */
function setRangeOrCell(gridId: string, anchor: SheetPoint, focus: SheetPoint, surfaceId: string, snap: BoundsSnapshot = snapshotBounds(sheetView(gridId, surfaceId).bounds())): boolean {
  if (snap.rows <= 0 || snap.bounds.cols <= 0) return false;
  const maxRow = snap.rows - 1;
  const maxCol = snap.bounds.cols - 1;
  const a = { row: Math.max(0, Math.min(anchor.row, maxRow)), col: Math.max(0, Math.min(anchor.col, maxCol)) };
  const f = { row: Math.max(0, Math.min(focus.row, maxRow)), col: Math.max(0, Math.min(focus.col, maxCol)) };
  if (a.row === f.row && a.col === f.col) return setClampedCell(gridId, f.row, f.col, surfaceId, snap.bounds, undefined, true);
  const adapter = adapterFor(gridId, surfaceId);
  setCellSel(withCellMeta(withRangeRows(
    { kind: "range", gridId, surfaceId, anchor: a, focus: f },
    adapter?.rowIdAt?.(a.row, a.col) ?? undefined,
    adapter?.rowIdAt?.(f.row, f.col) ?? undefined,
    adapter?.columnIdAt?.(a.row, a.col) ?? undefined,
    adapter?.columnIdAt?.(f.row, f.col) ?? undefined,
  ), surfaceId), true);
  return true;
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
  const bounds = adapterFor(gridId, surfaceId)?.bounds();
  if (!bounds || rowSpan(bounds) <= 0 || bounds.cols <= 0) return false;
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

export function startCellEditing(sel: CellSelInput, offset?: Parameters<typeof startEditing>[1]): boolean {
  const adapter = adapterFor(sel.gridId, sel.surfaceId);
  if (adapter?.startEditing) return adapter.startEditing(sel, offset);
  const blockId = cellBlockId(sel);
  if (!blockId) return false;
  if (blockPageReadOnly(blockId)) return false; // org round-trip gate (review finding)
  const node = docNode(blockId);
  if (!node) return false;
  if (!prepareEditEntry()) return false;
  setCellSel(sel);
  startEditing(blockId, offset ?? null, cellOwner(sel));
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
  selectBlock(neighbour?.(sel.gridId) ?? sel.gridId, null, enclosingSheetSurface(sel.surfaceId, null));
  return true;
}

function setClampedCell(gridId: string, row: number, col: number, surfaceId: string, bounds?: SheetBounds, knownRows?: number, further = false): boolean {
  const next = clampCell(gridId, { row, col }, surfaceId, bounds, knownRows);
  if (!next) return false;
  setCellSel(next, further);
  return true;
}

function moveFromRowSeam(sel: RowSeamSel, dir: CellDirection): boolean {
  const bounds = sheetView(sel.gridId, sel.surfaceId).bounds();
  const rows = rowSpan(bounds);
  if (rows <= 0 || bounds.cols <= 0) return false;

  if (dir === "up") {
    if (sel.at <= 0) return true;
    return setClampedCell(sel.gridId, sel.at - 1, sel.anchor.col, sel.surfaceId);
  }
  if (dir === "down") {
    if (sel.at >= rows) return true;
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
  const bounds = sheetView(sel.gridId, sel.surfaceId).bounds();
  const rows = rowSpan(bounds);
  if (rows <= 0 || bounds.cols <= 0) return false;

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
  setCellSel(colSeamSel(sel.gridId, sel.at, Math.min(rows - 1, sel.anchor.row + 1), sel.surfaceId));
  return true;
}

export function moveCellSelectionFrom(sel: SheetSel, dir: CellDirection): boolean {
  if (sel.kind === "row-seam") return moveFromRowSeam(sel, dir);
  if (sel.kind === "col-seam") return moveFromColSeam(sel, dir);
  if (sel.kind === "range") return moveCellSelectionFrom(focusCell(sel), dir);

  const bounds = sheetView(sel.gridId, sel.surfaceId).bounds();
  if (bounds.cols <= 0 || ("rows" in bounds && bounds.rows <= 0)) return false;
  if (listsRecords(sel)) {
    if (dir === "up") {
      if (sel.row <= 0) return exitSheet(sel, prevVisible);
      return setClampedCell(sel.gridId, sel.row - 1, sel.col, sel.surfaceId, bounds) || exitSheet(sel, prevVisible);
    }
    if (dir === "down") {
      const rows = columnHeight(bounds, sel.col);
      if (sel.row >= rows - 1) return exitSheet(sel, nextVisible);
      return setClampedCell(sel.gridId, sel.row + 1, sel.col, sel.surfaceId, bounds, rows);
    }
    const next = adjacentPopulatedCol(bounds, sel.col, dir === "left" ? -1 : 1);
    if (!next) return dir === "left" ? exitSheet(sel) : true;
    return setClampedCell(sel.gridId, sel.row, next.col, sel.surfaceId, bounds, next.rows);
  }

  if (dir === "up") {
    setCellSel(rowSeamSel(sel.gridId, sel.row, sel.col, sel.surfaceId));
    return true;
  }
  if (dir === "down") {
    setCellSel(rowSeamSel(sel.gridId, sel.row + 1, sel.col, sel.surfaceId));
    return true;
  }
  if (dir === "left") {
    setCellSel(colSeamSel(sel.gridId, sel.col, sel.row, sel.surfaceId));
    return true;
  }
  setCellSel(colSeamSel(sel.gridId, sel.col + 1, sel.row, sel.surfaceId));
  return true;
}

function moveCellTab(sel: SheetSel, dir: 1 | -1): boolean {
  if (isSeamSel(sel)) return true;
  const cell = focusCell(sel);
  const snap = snapshotBounds(sheetView(cell.gridId, cell.surfaceId).bounds());
  const cols = snap.bounds.cols;
  if (snap.rows <= 0 || cols <= 0) return false;
  for (let next = cell.row * cols + cell.col + dir; next >= 0 && next < snap.rows * cols; next += dir) {
    const row = Math.floor(next / cols);
    const col = next % cols;
    const rows = columnHeight(snap.bounds, col);
    if (row < rows) return setClampedCell(cell.gridId, row, col, cell.surfaceId, snap.bounds, rows);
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
  const snap = snapshotBounds(sheetView(sel.gridId, sel.surfaceId).bounds());
  const rect = rectForSheetSelection(sel);
  return setRangeOrCell(sel.gridId, { row: rect.top, col: 0 }, { row: rect.bottom, col: snap.bounds.cols - 1 }, sel.surfaceId, snap);
}

function selectColumns(sel: SheetSel): boolean {
  if (isSeamSel(sel)) return true;
  const snap = snapshotBounds(sheetView(sel.gridId, sel.surfaceId).bounds());
  const rect = rectForSheetSelection(sel);
  return setRangeOrCell(sel.gridId, { row: 0, col: rect.left }, { row: snap.rows - 1, col: rect.right }, sel.surfaceId, snap);
}

function selectAllGrid(gridId: string, surfaceId: string): boolean {
  const snap = snapshotBounds(sheetView(gridId, surfaceId).bounds());
  return setRangeOrCell(gridId, { row: 0, col: 0 }, { row: snap.rows - 1, col: snap.bounds.cols - 1 }, surfaceId, snap);
}

export function moveCellAfterEdit(sel: SheetCellCtx, dir: CellDirection | "tab-forward" | "tab-back"): void {
  endEdit("select-block");
  const cell: CellSel = { kind: "cell", ...sel };
  if (dir === "tab-forward") moveCellTab(cell, 1);
  else if (dir === "tab-back") moveCellTab(cell, -1);
  else moveCellSelectionFrom(cell, dir);
}

function sheetElement(sel: { gridId: string; surfaceId: string }): HTMLElement | null {
  if (typeof document === "undefined") return null;
  const esc = (value: string) =>
    typeof CSS !== "undefined" && CSS.escape ? CSS.escape(value) : value.replace(/["\\]/g, "\\$&");
  const surface = sel.surfaceId ? `[data-sheet-surface-id="${esc(sel.surfaceId)}"]` : "";
  return queryAllWindows<HTMLElement>(`[data-sheet-grid-id="${esc(sel.gridId)}"]${surface}`);
}

function overtypeCell(sel: CellSel, text: string): boolean {
  const adapter = adapterFor(sel.gridId, sel.surfaceId);
  if (adapter?.overtype) return adapter.overtype(sel, text);
  if (!cellBlockId(sel) && !materializeCell(sel.gridId, sel.row, sel.col)) return true;
  startCellEditing(sel, { typed: text });
  return true;
}

function overtypeCellSelection(sel: CellSel | RangeSel, text: string): boolean {
  const cell = takePlaces(focusCell(sel), "block");
  return !cell || overtypeCell(cell, text);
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
  const b = sheetView(gridId, surfaceId).bounds();
  const target =
    edge === "col"
      ? seamInsertTarget(colSeamSel(gridId, b.cols, 0, surfaceId))
      : seamInsertTarget(rowSeamSel(gridId, rowSpan(b), 0, surfaceId));
  if (!target) return null;
  setCellSel(target);
  return target;
}

function editInsertedFromSeam(sel: RowSeamSel | ColSeamSel, text: string | null): boolean {
  const target = take(sel, [], "place") && seamInsertTarget(sel);
  if (!target) return true;
  startCellEditing(target, text === null ? 0 : { typed: text });
  return true;
}

function reselectAfterRemoval(sel: SheetSel, next: CellSel | null): boolean {
  if (!next) return exitSheet(sel);
  setCellSel(next);
  return true;
}

/** Whether a range covers whole rows or whole columns of its grid; rows when it covers both. */
function wholeLines(sel: RangeSel): Lines {
  const bounds = sheetView(sel.gridId, sel.surfaceId).bounds(), rect = rectForSheetSelection(sel);
  return rect.left === 0 && rect.right === bounds.cols - 1 ? "rows" : rect.top === 0 && rect.bottom === rowSpan(bounds) - 1 ? "columns" : null;
}

// Backspace/Delete on a cell selection. An explicit range that spans a full
// axis (whole row(s) or column(s)) REMOVES that structure; anything else — a
// lone cell (even in a 1×N grid, hence the range-only gate), or a partial
// block — clears contents. Martin's rule: selection shape disambiguates, so
// there's no separate "delete row" command to reach for.
function removeCellsOrClear(sel: CellSel | RangeSel): boolean {
  if (listsRecords(sel)) return false;
  const bounds = sheetView(sel.gridId, sel.surfaceId).bounds();
  const rows = rowSpan(bounds);
  if (rows <= 0 || bounds.cols <= 0) return false;
  // Rows and columns chosen whole are removed while they are whole: `take` refuses with any block in them that was not chosen.
  const lines = sel.kind === "cell" ? null : chosen!.lines === undefined ? wholeLines(sel) : chosen!.lines;
  const rect = rectForSheetSelection(sel);
  if (lines === "rows") {
    const grid = take(sel.gridId, rowBlocks(sel.gridId, rect.top, rect.bottom), "tree");
    if (!grid) return true;
    if (!deleteRows(grid, rect.top, rect.bottom)) return false;
    return reselectAfterRemoval(sel, clampCell(sel.gridId, { row: rect.top, col: 0 }, sel.surfaceId));
  }
  if (lines === "columns") {
    const grid = take(sel.gridId, columnCells(sel.gridId, rect.left, rect.right), "tree");
    if (!grid) return true;
    if (!deleteColumns(grid, rect.left, rect.right)) return false;
    return reselectAfterRemoval(sel, clampCell(sel.gridId, { row: 0, col: rect.left }, sel.surfaceId));
  }
  const cells = takeCells(sel, "block");
  return !cells || clearSheetSelection(cells);
}

function deleteFromSeam(sel: RowSeamSel | ColSeamSel, side: "before" | "after"): boolean {
  if (!take(sel, [], "place")) return true;
  if (sel.kind === "row-seam") {
    const row = side === "before" ? sel.at - 1 : sel.at;
    if (row < 0 || row >= (docNode(sel.gridId)?.children.length ?? 0)) return true;
    const grid = take(sel.gridId, rowBlocks(sel.gridId, row), "tree", side === "after" ? chosen!.after : chosen!.held);
    if (!grid) return true;
    if (!deleteRow(grid, row)) return false;
    return reselectAfterRemoval(sel, clampCell(sel.gridId, { row, col: sel.anchor.col }, sel.surfaceId));
  }

  const col = side === "before" ? sel.at - 1 : sel.at;
  const bounds = sheetView(sel.gridId, sel.surfaceId).bounds();
  if (col < 0 || col >= bounds.cols) return true;
  const grid = take(sel.gridId, columnCells(sel.gridId, col), "tree", side === "after" ? chosen!.after : chosen!.held);
  if (!grid) return true;
  if (!deleteColumn(grid, col)) return false;
  return reselectAfterRemoval(sel, clampCell(sel.gridId, { row: sel.anchor.row, col }, sel.surfaceId));
}

function fillSelection(sel: CellSel | RangeSel, dir: "down" | "right"): boolean {
  const cells = takePlaces(gridCells(sel), "block");
  if (!cells) return true;
  const filled = fillSheetSelection(cells, dir);
  // The cells it made are chosen too.
  if (filled) chosen = { held: heldBlocks(), rows: heldBlocks() };
  return filled;
}

export function handleSheetPasteEvent(e: ClipboardEvent): boolean {
  const sel = drawnSelection();
  if (!sel || isSeamSel(sel) || listsRecords(sel)) return false;
  const text = e.clipboardData?.getData("text/plain") ?? "";
  if (text === "") return false;
  const cells = takePlaces(sel, "tree");
  if (!cells) return true;
  const structural = splatStructuralSheetSelection(cells, text);
  if (structural !== undefined) {
    if (structural) setCellSel(withCellMeta(structural, sel.surfaceId));
    return !!structural;
  }
  const next = pasteTextIntoSheetSelection(cells, text);
  if (next) setCellSel(withCellMeta(next, sel.surfaceId));
  return !!next;
}

export function handleCellSelectionKey(e: KeyboardEvent): boolean {
  const sel = drawnSelection();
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
    const cells = takePlaces(sel, "block");
    if (!cells) return true;
    if (adapter?.moveWithMod) return adapter.moveWithMod(cell, arrowDir);
    const next = moveSheetSelection(gridCells(cells), arrowDir as SheetMoveDirection);
    if (next) setCellSel(withCellMeta(next, sel.surfaceId));
    return true;
  }
  if (mod && !e.altKey && !e.shiftKey && key === "d" && !isSeamSel(sel)) return fillSelection(sel, "down");
  if (mod && !e.altKey && !e.shiftKey && key === "r" && !isSeamSel(sel)) return fillSelection(sel, "right");
  if (mod && !e.altKey && !e.shiftKey && key === "c" && !isSeamSel(sel)) {
    const cells = takeCells(gridCells(sel), "place");
    if (cells) void copySheetSelection(cells)
      .catch(() => pushToast(msg("sheet-couldn-t-copy-cells-clipboard-write-failed"), "error"));
    return true;
  }
  if (mod && !e.altKey && !e.shiftKey && key === "x" && !isSeamSel(sel)) {
    const cells = takeCells(gridCells(sel), "block");
    if (cells) void cutSheetSelection(cells);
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
        if (!sel.anchorRowId) return setClampedCell(sel.gridId, sel.anchor.row, sel.anchor.col, sel.surfaceId) || exitSheet(sel);
        setCellSel(withCellMeta({ kind: "cell", gridId: sel.gridId, row: sel.anchor.row, col: sel.anchor.col } as CellSel, sel.surfaceId, sel.anchorRowId, sel.anchorColumnId));
        return true;
      }
      const rowId = docNode(sel.gridId)?.parent ?? null;
      const outerGridId = rowId ? docNode(rowId)?.parent ?? null : null;
      const outer = cellForBlockId(sel.gridId, enclosingSheetSurface(sel.surfaceId, outerGridId));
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
        const cell = takePlaces(focusCell(sel), "block");
        if (!cell) return true;
        const adapter = adapterFor(cell.gridId, cell.surfaceId);
        if (!adapter?.activate?.(cell)) startCellEditing(cell);
      } else editInsertedFromSeam(sel, null);
      return true;
    case "overtype":
      return isSeamSel(sel) ? editInsertedFromSeam(sel, intent.char) : overtypeCellSelection(sel, intent.char);
  }
}
