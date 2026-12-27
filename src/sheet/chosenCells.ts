// Where the cells, rows and columns the user chose stand now. A selection of cells and a column are kept by their number;
// `standsBy` finds them again when another text takes the page's place. Whether a command may act on them is asked of
// `heldBlocks` alone.
import type { SheetPoint, SheetSel } from "../actions";
import { heldBlocks, node } from "../document";
import { rectForSheetSelection, type SheetRect } from "./mutations";

const childrenOf = (id: string | null | undefined): readonly string[] => (id && node(id)?.children) || [];

/** The cells of columns `left` to `right`. O(rows). */
export const columnCells = (gridId: string, left: number, right = left): string[] =>
  childrenOf(gridId).flatMap(row => childrenOf(row).slice(Math.max(0, left), right + 1));

/** The column all of `cells` that are still in the grid stand in; null when there is none such, `none` when there were no
 * cells. O(cells + their rows). */
function columnOf<T>(gridId: string, cells: readonly string[], none: T): number | null | T {
  if (!cells.length) return none;
  const at = new Set(cells.flatMap(id => {
    const row = node(id)?.parent;
    return row && node(row)?.parent === gridId ? [childrenOf(row).indexOf(id)] : [];
  }));
  return at.size === 1 ? [...at][0] : null;
}

/** The column chosen now, for its width or total: `at` says where it stands later, `take` also tells the user when it is
 * gone. It never refuses for a change in its cells, whose text it leaves alone. O(rows) each. */
export function chosenColumn(gridId: string, col: number): { at: () => number | null; take: () => number | null } {
  const cells = columnCells(gridId, col), held = heldBlocks();
  const at = () => columnOf(gridId, cells, col);
  return { at, take: () => held.take(at(), [], "place") };
}

/** The cells of a rectangle by row, `""` for none. O(area). */
const cellsOf = (gridId: string, { top, left, bottom, right }: SheetRect): string[][] => childrenOf(gridId).slice(top, bottom + 1).map(row =>
  Array.from({ length: right - left + 1 }, (_, i) => childrenOf(row)[left + i] ?? ""));

/** The cells there are in `rect`. O(area). */
export const cellsIn = (gridId: string, rect: SheetRect): string[] => cellsOf(gridId, rect).flat().filter(Boolean);

/** The rows in which `rect` has a position without a cell. O(area). */
export const rowsOfEmpty = (gridId: string, rect: SheetRect): string[] =>
  cellsOf(gridId, rect).flatMap((cells, i) => cells.includes("") ? [childrenOf(gridId)[rect.top + i]] : []);

/** What goes with rows `top` to `bottom`: their cells, and each row with a text of its own or no cell. O(their cells). */
export const rowBlocks = (gridId: string, top: number, bottom = top): string[] => childrenOf(gridId).slice(Math.max(0, top), bottom + 1).flatMap(row =>
  !node(row).raw.trim() && childrenOf(row).length ? childrenOf(row) : [row, ...childrenOf(row)]);

/** Whether a selection was whole rows or columns, which its removal takes with all in them. */
export type Lines = "rows" | "columns" | null;

/** The blocks a removal of grid selection `sel` takes, `after` those behind a line; the `rows` of a line, or of
 * positions without a cell; and where the selection is once they may have moved: null when they do not stand together any
 * more as they did. Only its key finds a cell or a row. O(area) for cells, O(rows) for a line or a column with none. */
export function standsBy(sel: SheetSel, lines: Lines): { blocks: readonly string[]; after?: readonly string[]; rows: readonly string[]; find: () => SheetSel | null } {
  const { gridId } = sel, had = childrenOf(gridId);
  const rowNow = (at: number) => { const now = childrenOf(gridId).indexOf(had[at]); return had[at] === undefined ? undefined : now < 0 ? null : now; };
  /** Where a line at `was` is, by its sides now: null when one is gone or they are apart; undefined: it had none there. */
  const between = (was: number, before?: number | null, after?: number | null): number | null => {
    const at = [before == null ? before : before + 1, after].filter(side => side !== undefined);
    return at.every(side => side === at[0]) ? at.length ? at[0] : was : null;
  };
  if (sel.kind === "row-seam") {
    const cells = columnCells(gridId, sel.anchor.col);
    return { blocks: rowBlocks(gridId, sel.at - 1), after: rowBlocks(gridId, sel.at), rows: had.slice(Math.max(0, sel.at - 1), sel.at + 1), find: () => {
      const at = between(sel.at, rowNow(sel.at - 1), rowNow(sel.at)), col = columnOf(gridId, cells, sel.anchor.col);
      return at === null || col === null ? null : { ...sel, at, col, anchor: { row: at, col } };
    } };
  }
  if (sel.kind === "col-seam") {
    const left = columnCells(gridId, sel.at - 1), right = columnCells(gridId, sel.at);
    return { blocks: left, after: right, rows: had.slice(sel.anchor.row, sel.anchor.row + 1), find: () => {
      const at = between(sel.at, columnOf(gridId, left, undefined), columnOf(gridId, right, undefined)), row = rowNow(sel.anchor.row) ?? null;
      return at === null || row === null ? null : { ...sel, at, row, anchor: { row, col: at } };
    } };
  }
  const rect = rectForSheetSelection(sel), was = cellsOf(gridId, rect), down = was.findIndex(cells => cells.some(Boolean));
  // The first cell there is says where the others went, or, with none, the first row and column; a column with an empty
  // position in it stands by all its cells.
  const first = down < 0 ? null : was[down].find(Boolean)!, across = first ? was[down].indexOf(first) : 0;
  const columns = was[0]?.map((_, i) => was.every(cells => cells[i]) ? [] : columnCells(gridId, rect.left + i)) ?? [];
  return { blocks: [...cellsIn(gridId, rect), ...lines === "rows" ? rowBlocks(gridId, rect.top, rect.bottom) : []], rows: rowsOfEmpty(gridId, rect), find: () => {
    const rows = childrenOf(gridId), top = first ? rows.indexOf(node(first)?.parent ?? "") - down : rows.indexOf(had[rect.top]);
    const left = first ? (columnOf(gridId, [first], null) ?? -1) - across : columnOf(gridId, columns[0] ?? [], rect.left) ?? -1, right = left + rect.right - rect.left;
    if (top < 0 || left < 0 || columns.some((cells, i) => columnOf(gridId, cells, left + i) !== left + i)) return null;
    // A row with none of the cells is where it was among them, or gone: a command that writes there asks.
    if (was.some((cells, i) => !cells.some(Boolean) && rows[top + i] !== had[rect.top + i] && !(first && !node(had[rect.top + i])))) return null;
    const by = { row: top - rect.top, col: left - rect.left };
    const moved = (at: SheetPoint): SheetPoint => ({ row: at.row + by.row, col: at.col + by.col });
    if (JSON.stringify(cellsOf(gridId, { top, left, bottom: rect.bottom + by.row, right })) !== JSON.stringify(was)) return null;
    return sel.kind === "cell" ? { ...sel, ...moved(sel) } : { ...sel, anchor: moved(sel.anchor), focus: moved(sel.focus) };
  } };
}
