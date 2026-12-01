/** The cell selection: which grid cells are selected, and which grid the block selection last landed on.
 * The value's shape (`SheetSel`) and the grid geometry stay in src/sheet; installing a cell selection, with the
 * block selection and the edit yielding, is `selectCells` in ./selection. */
import { batch, createComputed, createRoot, createSignal, untrack } from "solid-js";
import { ChangeKeyRegistry } from "../changeKeyRegistry";
import { blockIsGridView } from "../document";
import type { SheetSel } from "../sheet/selection";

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
