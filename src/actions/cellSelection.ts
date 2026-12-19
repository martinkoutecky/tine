/** The cell selection: which grid cells are selected.
 * Installing a cell selection, with the block selection and the edit yielding, is `selectCells` in ./selection.
 * An edit that starts under an owner without the `sheet:` prefix of `cellOwner` clears it;
 * a graph switch resets it with the block selection (./selection). */
import { batch, createComputed, createRoot, createSignal, untrack } from "solid-js";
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

const [activeCellSel, writeCellSel] = createRoot(() => createSignal<SheetSel | null>(null));
const selectionOwners = new ChangeKeyRegistry();
createRoot(() => {
  let previous: string | undefined;
  createComputed(() => {
    const next = activeCellSel()?.gridId;
    batch(() => {
      if (previous !== undefined && previous !== next) selectionOwners.advance(previous);
      if (next !== undefined) selectionOwners.advance(next);
    });
    previous = next;
  });
});

export function cellSel(gridId?: string): SheetSel | null {
  if (gridId === undefined) return activeCellSel();
  selectionOwners.read(gridId);
  const current = untrack(activeCellSel);
  return current?.gridId === gridId ? current : null;
}

/** Replaces the value with no transition (a new selection goes through `selectCells`). */
export function replaceCellSelection(sel: SheetSel): void {
  writeCellSel(sel);
}

export function clearCellSelection(): void {
  writeCellSel(null);
}

/** Graph switch and test isolation: no cell selection. */
export function resetCellSelection(): void {
  writeCellSel(null);
}

export function sheetSurfaceKey(gridId: string, surfaceId: string): string {
  return `sheet:${surfaceId}:${gridId}`;
}

export function enclosingSheetSurface(nestedSurfaceId: string, outerGridId: string): string {
  const suffix = `:${outerGridId}`;
  return nestedSurfaceId.startsWith("sheet:") && nestedSurfaceId.endsWith(suffix)
    ? nestedSurfaceId.slice("sheet:".length, -suffix.length) : nestedSurfaceId;
}

export function editingInSheet(owner: string | null, gridId: string, surfaceId: string): boolean {
  return owner?.startsWith(`${sheetSurfaceKey(gridId, surfaceId)}:`) ?? false;
}

/** The edit owner key of one cell. */
export function cellOwner(sel: SheetCellCtx): string {
  return `${sheetSurfaceKey(sel.gridId, sel.surfaceId)}:${sel.rowId ?? sel.row}:${sel.columnId ?? sel.col}`;
}

function isSheetCellOwner(owner: string | null): boolean {
  return owner?.startsWith("sheet:") ?? false;
}

/** An edit starts under `owner`: the cell selection yields unless the owner starts with `sheet:`. Called by
 * ./selection only, before the block selection yields. */
export function editingStarted(owner: string | null): void {
  if (!isSheetCellOwner(owner)) clearCellSelection();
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
