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

/** The column most of `cells` stand in, the first of two; null when none stands in the grid. O(cells + their columns). */
function columnOf(gridId: string, cells: readonly string[]): number | null {
  const times = new Map<number, number>();
  for (const id of cells) {
    const row = node(id)?.parent;
    if (!row || node(row)?.parent !== gridId) continue;
    const col = childrenOf(row).indexOf(id);
    times.set(col, (times.get(col) ?? 0) + 1);
  }
  return [...times].reduce<[number, number] | null>((best, each) => best && best[1] >= each[1] ? best : each, null)?.[0] ?? null;
}

/** The column chosen now, for its width or total: `at` says where it stands later, `take` also tells the user when it is
 * gone. It never refuses for a change in its cells, whose text it leaves alone. O(rows) each. */
export function chosenColumn(gridId: string, col: number): { at: () => number | null; take: () => number | null } {
  const cells = columnCells(gridId, col), held = heldBlocks();
  const at = () => cells.length ? columnOf(gridId, cells) : col;
  return { at, take: () => held.take(at(), [], "place") };
}

/** The cells of a rectangle, row by row, `""` for one that is not there. O(area). */
const cellsOf = (gridId: string, { top, left, bottom, right }: SheetRect): string[][] => childrenOf(gridId).slice(top, bottom + 1).map(row =>
  Array.from({ length: right - left + 1 }, (_, i) => childrenOf(row)[left + i] ?? ""));

/** The cells a command on `rect` changes; for a cell that is not there yet, its row. O(area). */
export const cellsIn = (gridId: string, rect: SheetRect): string[] =>
  cellsOf(gridId, rect).flatMap((cells, i) => cells.map(id => id || childrenOf(gridId)[rect.top + i]));

/** What goes with rows `top` to `bottom`: a row with no text of its own is its cells. O(their cells). */
export const rowBlocks = (gridId: string, top: number, bottom = top): string[] => childrenOf(gridId).slice(Math.max(0, top), bottom + 1).flatMap(row =>
  !node(row).raw.trim() && childrenOf(row).length ? childrenOf(row) : [row]);

/** Where row `at` is later: by its own block, or, for one without a text, by the first of its cells still in the grid. */
function rowFrom(gridId: string, at: number): () => number | null {
  const row = childrenOf(gridId)[at], cells = childrenOf(row);
  return () => {
    const rows = childrenOf(gridId), own = rows.indexOf(row);
    return own >= 0 ? own : cells.map(id => rows.indexOf(node(id)?.parent ?? "")).find(at => at >= 0) ?? null;
  };
}

/** The blocks that stand for grid selection `sel` now, and where it is once they may have moved: null when they do not
 * stand together any more as they did. A line between rows or columns stands beside those it was chosen at. O(area), or
 * O(rows) for a line. */
export function standsBy(sel: SheetSel): { blocks: readonly string[]; find: () => SheetSel | null } {
  const { gridId } = sel;
  /** The place both sides still agree on. */
  const between = (before: number | null, after: number | null): number | null => {
    const sides = [before === null ? null : before + 1, after].filter(at => at !== null);
    return sides.length && sides.every(at => at === sides[0]) ? sides[0] : null;
  };
  if (sel.kind === "row-seam") {
    const above = rowFrom(gridId, sel.at - 1), below = rowFrom(gridId, sel.at), cells = columnCells(gridId, sel.anchor.col);
    return { blocks: [gridId, ...rowBlocks(gridId, sel.at - 1, sel.at)], find: () => {
      const at = between(above(), below()), col = columnOf(gridId, cells) ?? sel.anchor.col;
      return at === null ? null : { ...sel, at, col, anchor: { row: at, col } };
    } };
  }
  if (sel.kind === "col-seam") {
    const left = columnCells(gridId, sel.at - 1), right = columnCells(gridId, sel.at), beside = rowFrom(gridId, sel.anchor.row);
    return { blocks: [gridId, ...left, ...right], find: () => {
      const at = between(columnOf(gridId, left), columnOf(gridId, right)), row = beside() ?? sel.anchor.row;
      return at === null ? null : { ...sel, at, row, anchor: { row, col: at } };
    } };
  }
  const rect = rectForSheetSelection(sel), was = cellsOf(gridId, rect), down = was.findIndex(cells => cells.some(Boolean));
  // The first cell there is says where the others went; one that is not there goes with its row and the rest of its column.
  const first = down < 0 ? null : was[down].find(Boolean)!, across = first ? was[down].indexOf(first) : 0;
  const row = rowFrom(gridId, rect.top), column = first ? [] : columnCells(gridId, rect.left);
  return { blocks: [...cellsIn(gridId, rect), ...rowBlocks(gridId, rect.top, rect.bottom)], find: () => {
    const top = first ? childrenOf(gridId).indexOf(node(first)?.parent ?? "") - down : row();
    const left = first ? (columnOf(gridId, [first]) ?? -1) - across : columnOf(gridId, column) ?? rect.left;
    if (top === null || top < 0 || left < 0) return null;
    const by = { row: top - rect.top, col: left - rect.left };
    const moved = (at: SheetPoint): SheetPoint => ({ row: at.row + by.row, col: at.col + by.col });
    const there = cellsOf(gridId, { top, left, bottom: rect.bottom + by.row, right: rect.right + by.col });
    if (JSON.stringify(there) !== JSON.stringify(was)) return null;
    return sel.kind === "cell" ? { ...sel, ...moved(sel) } : { ...sel, anchor: moved(sel.anchor), focus: moved(sel.focus) };
  } };
}
