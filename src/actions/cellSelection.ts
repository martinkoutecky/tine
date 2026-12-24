/** The cell selection: which grid cells are selected.
 * Installing a cell selection, with the block selection and the edit yielding, is `selectCells` in ./selection.
 * An edit that starts under an owner without the `sheet:` prefix of `cellOwner` clears it;
 * a graph switch resets it with the block selection (./selection). */
import { createComputed, createRoot, createSignal, untrack } from "solid-js";
import { ChangeKeyRegistry } from "../changeKeyRegistry";

export interface SheetPoint {
  row: number;
  col: number;
}

export interface SheetCellCtx {
  gridId: string;
  /** Render-surface identity (pane / containing sheet). */
  surfaceId: string;
  /** Stable row identity for sorted/query-backed tables. */
  rowId?: string;
  /** Stable column/group identity for boards where one row can appear in multiple columns. */
  columnId?: string;
  row: number;
  col: number;
}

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

const [activeCellSel, writeCellSel] = createSignal<SheetSel | null>(null);
const selectionOwners = new ChangeKeyRegistry();
createRoot(() => createComputed<string | undefined>(previous => {
  const next = activeCellSel()?.gridId;
  if (previous !== undefined && previous !== next) selectionOwners.advance(previous);
  if (next !== undefined) selectionOwners.advance(next);
  return next;
}));
export { writeCellSel };

export function cellSel(gridId?: string): SheetSel | null {
  if (gridId === undefined) return activeCellSel();
  selectionOwners.read(gridId);
  const current = untrack(activeCellSel);
  return current?.gridId === gridId ? current : null;
}

/** Replaces the value with no transition (a new selection goes through `selectCells`). */
export const replaceCellSelection: (sel: SheetSel) => void = writeCellSel;

export function sheetSurfaceKey(gridId: string, surfaceId: string): string {
  return `sheet:${surfaceId}:${gridId}`;
}

/** The surface of the table or board one query draws: the block's own sheet and its other queries' are other sheets. */
export function querySurfaceKey(hostSurface: string, query: string): string {
  return `query:${JSON.stringify([hostSurface, query])}`;
}

/** The surface a sheet stands on, outside its own query and one matching outer grid. */
export function enclosingSheetSurface(nestedSurfaceId: string, outerGridId: string | null): string {
  const surface: string = nestedSurfaceId.startsWith("query:") ? JSON.parse(nestedSurfaceId.slice("query:".length))[0] : nestedSurfaceId;
  const suffix = `:${outerGridId}`;
  return outerGridId !== null && surface.startsWith("sheet:") && surface.endsWith(suffix)
    ? surface.slice("sheet:".length, -suffix.length) : surface;
}

export function editingInSheet(owner: string | null, gridId: string, surfaceId: string): boolean {
  return owner?.startsWith(`${sheetSurfaceKey(gridId, surfaceId)}:`) ?? false;
}

/** The edit owner key of one cell. */
export function cellOwner(sel: SheetCellCtx): string {
  return `${sheetSurfaceKey(sel.gridId, sel.surfaceId)}:${sel.rowId ?? sel.row}:${sel.columnId ?? sel.col}`;
}

/** Focus highlight for one cell on a surface. O(1). */
export function cellIsSelected(gridId: string, row: number, col: number, surfaceId: string): boolean {
  const sel = cellSel(gridId);
  if (!sel || sel.gridId !== gridId || sel.surfaceId !== surfaceId) return false;
  const point = sel.kind === "cell" ? sel : sel.kind === "range" ? sel.focus : null;
  return !!point && point.row === row && point.col === col;
}

/** Grid highlights ranges only. O(1). */
export function cellIsInLegacyRange(gridId: string, row: number, col: number, surfaceId: string): boolean {
  const sel = cellSel(gridId);
  if (!sel || sel.kind !== "range" || sel.gridId !== gridId || sel.surfaceId !== surfaceId) return false;
  return pointInSelection(row, col, sel);
}

// Containment asks for a boolean, so it must not allocate a rectangle per cell.
function pointInSelection(row: number, col: number, sel: CellSel | RangeSel): boolean {
  const anchor = sel.kind === "cell" ? sel : sel.anchor;
  const focus = sel.kind === "cell" ? sel : sel.focus;
  return row >= Math.min(anchor.row, focus.row) && row <= Math.max(anchor.row, focus.row)
    && col >= Math.min(anchor.col, focus.col) && col <= Math.max(anchor.col, focus.col);
}

export function cellIsInRange(gridId: string, row: number, col: number, surfaceId: string): boolean {
  const sel = cellSel(gridId);
  if (!sel || sel.gridId !== gridId || sel.surfaceId !== surfaceId || sel.kind === "row-seam" || sel.kind === "col-seam") return false;
  return pointInSelection(row, col, sel);
}
