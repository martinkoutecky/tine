/** The cell selection: which grid cells are selected, and which grid the block selection last landed on.
 * The value's shape (`SheetSel`) and the grid geometry stay in src/sheet; installing a cell selection, with the
 * block selection and the edit yielding, is `selectCells` in ./selection. An edit that starts under an owner without
 * the `sheet:` prefix of `cellOwner` clears it; a graph switch resets it with the block selection (./selection). */
import { batch, createComputed, createRoot, createSignal, untrack } from "solid-js";
import { ChangeKeyRegistry } from "../changeKeyRegistry";
import { blockIsGridView } from "../document";
import type { SheetCellCtx, CellSel, RangeSel, SheetSel } from "../sheet";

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
let outlinedGridId: string | null = null;

/** The grid block the block selection last started on, or null. */
export function outlinedGridSelectionId(): string | null {
  return outlinedGridId;
}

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

/** Graph switch and test isolation: no cell selection and no outlined grid. */
export function resetCellSelection(): void {
  outlinedGridId = null;
  writeCellSel(null);
}

/** The block selection starts on `id`: the cell selection yields. Called by ./selection only. */
export function blockSelectionStarted(id: string): void {
  outlinedGridId = blockIsGridView(id) ? id : null;
  writeCellSel(null);
}

export function sheetSurfaceKey(gridId: string, surfaceId?: string): string {
  return `sheet:${surfaceId ?? ""}:${gridId}`;
}

export function enclosingSheetSurface(nestedSurfaceId: string | undefined, outerGridId: string): string | undefined {
  const suffix = `:${outerGridId}`;
  return nestedSurfaceId?.startsWith("sheet:") && nestedSurfaceId.endsWith(suffix)
    ? nestedSurfaceId.slice("sheet:".length, -suffix.length) : nestedSurfaceId;
}

export function editingInSheet(owner: string | null, gridId: string, surfaceId?: string): boolean {
  return owner?.startsWith(`${sheetSurfaceKey(gridId, String(surfaceId))}:`) ?? false;
}

/** The edit owner key of one cell. Legacy unscoped owners omit the surface slot. */
export function cellOwner(sel: SheetCellCtx): string {
  const key = sel.surfaceId ? sheetSurfaceKey(sel.gridId, sel.surfaceId) : `sheet:${sel.gridId}`;
  return `${key}:${sel.rowId ?? sel.row}:${sel.columnId ?? sel.col}`;
}

function isSheetCellOwner(owner: string | null): boolean {
  return owner?.startsWith("sheet:") ?? false;
}

/** An edit starts under `owner`: the cell selection yields unless the owner starts with `sheet:`. Called by
 * ./selection only, before the block selection yields. */
export function editingStarted(owner: string | null): void {
  if (!isSheetCellOwner(owner)) clearCellSelection();
}

/** Focus highlight for legacy selections with no surface id. O(1). */
export function cellIsSelected(gridId: string, row: number, col: number, surfaceId: string): boolean {
  const sel = cellSel(gridId);
  if (!sel || sel.gridId !== gridId || (sel.surfaceId && sel.surfaceId !== surfaceId)) return false;
  const point = sel.kind === "cell" ? sel : sel.kind === "range" ? sel.focus : null;
  return !!point && point.row === row && point.col === col;
}

/** Grid highlights ranges only and accepts legacy unscoped selections. O(1). */
export function cellIsInLegacyRange(gridId: string, row: number, col: number, surfaceId: string): boolean {
  const sel = cellSel(gridId);
  if (!sel || sel.kind !== "range" || sel.gridId !== gridId || (sel.surfaceId && sel.surfaceId !== surfaceId)) return false;
  return pointInSelection(row, col, sel);
}

// Containment asks for a boolean, so it must not allocate a rectangle per cell.
function pointInSelection(row: number, col: number, sel: CellSel | RangeSel): boolean {
  const anchor = sel.kind === "cell" ? sel : sel.anchor;
  const focus = sel.kind === "cell" ? sel : sel.focus;
  return row >= Math.min(anchor.row, focus.row) && row <= Math.max(anchor.row, focus.row)
    && col >= Math.min(anchor.col, focus.col) && col <= Math.max(anchor.col, focus.col);
}

export function cellIsInRange(gridId: string, row: number, col: number, surfaceId?: string): boolean {
  const sel = cellSel(gridId);
  if (!sel || sel.gridId !== gridId || sel.surfaceId !== surfaceId || sel.kind === "row-seam" || sel.kind === "col-seam") return false;
  return pointInSelection(row, col, sel);
}
