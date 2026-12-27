// Generated grids: another device changes one, then one command runs at what was chosen before. What was written stands
// where the user chose, or nothing was written and the user was told. Which row and cell is which is known here from the
// change that was made, never asked of Tine.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { cellSel } from "../actions";
import { editingId, endEdit, loadRoutedPage, loadedPage, redo, resetStore, undo } from "../document";
import { corePage, type CorePage } from "../document/coreKeys.test.support";
import { pageToDto } from "../document/convert";
import { doc } from "../document/model";
import { reloadPage } from "../document/workingSet";
import { t } from "../i18n";
import { Block, SurfaceContext } from "../render/BlockView";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import { colSeamSel, handleCellSelectionKey, handleSheetPasteEvent, resetCellSelectionForTests, rowSeamSel, setCellSel } from "./selection";

beforeAll(initParser);
let core: CorePage | undefined, other: CorePage | undefined, dispose = () => {};
const close = () => {
  endEdit("blur"); dispose(); dispose = () => {}; resetCellSelectionForTests(); resetStore(); setToasts([]);
  document.body.replaceChildren(); core?.graph.free(); other?.graph.free(); core = other = undefined;
};
afterEach(() => { vi.restoreAllMocks(); close(); });

interface Cell { text: string }
interface Row { own: string; cells: Cell[] }
type Grid = Row[];
/** The grid stands under a heading; both have a text of their own. */
interface Above { heading: string; title: string; width: number }
const file = (grid: Grid, { heading, title, width }: Above) => `- ${heading}\n\t- ${title}\n\t  tine.view:: grid\n${width ? `\t  tine.col-widths:: 0=${width}\n` : ""}`
  + grid.map(row => `\t\t- ${row.own}\n` + row.cells.map(cell => `\t\t\t- ${cell.text}\n`).join("")).join("");
const g = () => doc.byId[loadedPage("P")!.roots[0]].children[0];
const shown = (): { own: string; cells: string[] }[] => doc.byId[g()].children.map(id => ({ own: doc.byId[id].raw, cells: doc.byId[id].children.map(cell => doc.byId[cell].raw) }));
const textOf = (row: Row) => JSON.stringify([row.own, row.cells.map(cell => cell.text)]);
const press = (key: string, more: KeyboardEventInit = {}) => handleCellSelectionKey(new KeyboardEvent("keydown", { key, ...more }));
const paste = (text: string) => handleSheetPasteEvent({ clipboardData: { getData: () => text } } as never);

/** A row of numbers that looks random and is the same in every run. */
const numbers = (seed: number) => () => { seed = seed + 0x6d2b79f5 | 0; let n = Math.imul(seed ^ seed >>> 15, 1 | seed); n = n + Math.imul(n ^ n >>> 7, 61 | n) ^ n; return ((n ^ n >>> 14) >>> 0) / 4294967296; };

async function play(seed: number, changes: number): Promise<void> {
  const next = numbers(seed), below = (n: number) => Math.floor(next() * n), pick = <T,>(all: readonly T[]): T => all[below(all.length)];
  let made = 0;
  // In half of the grids all rows hold the same few values, whole rows change, and a cell or a range is chosen: only what stands beside a cell tells it from others.
  const repeated = next() < 0.5;
  const cell = (): Cell => ({ text: pick([`c${++made}`, `c${made}`, `c${made}`, "yes", ""]) });
  const row = (): Row => repeated ? { own: pick(["", "", "", "same", "mid"]), cells: [{ text: pick(["red", "", "", "blue"]) }, { text: pick(["yes", "no", ""]) }] }
    : { own: pick(["", "", `r${++made}`, "same"]), cells: Array.from({ length: below(4) }, cell) };
  const grid: Grid = Array.from({ length: repeated ? 3 + below(4) : 2 + below(3) }, row), above: Above = { heading: "H", title: "T", width: 0 };
  const touched = new Set<Cell | Row>(), log: string[] = [];
  const copy = () => grid.map(each => ({ row: each, text: textOf(each), own: each.own, cells: [...each.cells] }));
  const back = (to: ReturnType<typeof copy>) => { grid.splice(0, grid.length, ...to.map(each => { each.row.cells = [...each.cells]; return each.row; })); };
  const reads = (to: ReturnType<typeof copy>) => JSON.stringify(shown()) === JSON.stringify(to.map(each => ({ own: each.own, cells: each.cells.map(cell => cell.text) })));

  core = await corePage("pages/P.md", file(grid, above)); loadRoutedPage(core.read() as never);
  other = await corePage("pages/Q.md", "- q\n"); loadRoutedPage(other.read() as never);
  dispose = render((() => <SurfaceContext.Provider value="main"><Block id={g()} /></SurfaceContext.Provider>) as never, document.body.appendChild(document.createElement("div")));
  await Promise.resolve();

  // Now and then the user removed a row or a column first, and takes that back, or does it again, after the choice.
  const own = !repeated && next() < 0.35 && grid.length > 2 ? pick(["undo", "redo"] as const) : null, full = copy();
  if (own) {
    const wide = Math.max(1, ...grid.map(each => each.cells.length)), row = wide < 2 || next() < 0.5, i = below(row ? grid.length : wide);
    setCellSel(row ? rowSeamSel(g(), i, 0, "main") : colSeamSel(g(), i, 0, "main"));
    press("Delete");
    if (row) grid.splice(i, 1); else grid.forEach(each => each.cells.splice(i, 1));
    if (!reads(copy())) throw new Error(`${seed}/${changes}: the user's own removal`);
    log.push(`the user removed ${row ? "row" : "column"} ${i}, to ${own}`);
  }
  const less = copy();
  if (own === "redo") { undo(); back(full); }
  if (own) core.save({ ...core.read(), blocks: pageToDto("P")!.blocks });
  setToasts([]);
  let before = copy();
  const cols = Math.max(1, ...grid.map(each => each.cells.length)), first = file(grid, above);
  log.push(first);

  const point = () => ({ row: below(grid.length), col: below(cols) });
  const kind = pick(repeated ? ["cell", "range"] as const : ["cell", "cell", "range", "row-seam", "col-seam"] as const), from = point(), to = point(), at = below((kind === "row-seam" ? grid.length : cols) + 1);
  if (kind === "cell") setCellSel({ gridId: g(), surfaceId: "main", ...from });
  else if (kind === "range") setCellSel({ kind, gridId: g(), surfaceId: "main", anchor: from, focus: to } as never);
  else setCellSel(kind === "row-seam" ? rowSeamSel(g(), at, from.col, "main") : colSeamSel(g(), at, from.row, "main"));

  const elsewhere = !!own && next() < 0.7;
  let text = first, came = elsewhere && changes > 0;
  for (let i = 0; i < changes; i++) {
    if (elsewhere) { reloadPage(other.outside(`- q${i}\n`) as never); log.push("another page changed"); continue; }
    const on = pick(grid), full = grid.filter(each => each.cells.length), lose = full.length ? pick(full) : null;
    const change = pick(([
      ["row added", () => grid.splice(below(grid.length + 1), 0, row())], ["row removed", () => { if (grid.length > 1) grid.splice(grid.indexOf(on), 1); }],
      ["row moved", () => { grid.splice(grid.indexOf(on), 1); grid.splice(below(grid.length + 1), 0, on); }], ["rows swapped", () => { const a = below(grid.length), b = below(grid.length); [grid[a], grid[b]] = [grid[b], grid[a]]; }], ["row rewritten", () => { on.own = pick([`r${++made}`, ""]); touched.add(on); }],
      ["cell added", () => on.cells.splice(below(on.cells.length + 1), 0, cell())], ["cell removed", () => lose?.cells.splice(below(lose.cells.length), 1)],
      ["cell moved", () => { if (lose) { const [moved] = lose.cells.splice(below(lose.cells.length), 1); on.cells.splice(below(on.cells.length + 1), 0, moved); } }],
      ["cell rewritten", () => { if (lose) { const which = pick(lose.cells); which.text = repeated ? pick(["red", "blue", "yes", "no"]) : `c${++made}`; touched.add(which); } }],
      ["column added", () => { const at = below(cols + 1); for (const each of grid) if (each.cells.length >= at) each.cells.splice(at, 0, cell()); }],
      ["column removed", () => { const at = below(cols); for (const each of grid) each.cells.splice(at, 1); }],
      ["grid's own text", () => { if (next() < 0.5) above.title = `t${++made}`; else above.width = 50 + ++made; }], ["heading above", () => { above.heading = `h${++made}`; }],
      ["all cells replaced", () => { on.cells = on.cells.map(cell); }],
      ["another row in its place", () => { grid[grid.indexOf(on)] = { own: on.own && `r${++made}`, cells: on.cells.map(() => ({ text: `c${++made}` })) }; }],
    ] as const).filter(([name]) => !repeated || ["row added", "row removed", "row moved", "rows swapped", "cell rewritten", "grid's own text"].includes(name)));
    change[1](); log.push(change[0]);
    if (next() < 0.5 || i === changes - 1) { came ||= text !== file(grid, above); reloadPage(core.outside(text = file(grid, above)) as never); log.push(text); }
  }
  if (own) {
    (own === "undo" ? undo : redo)();
    const to = own === "undo" ? full : less;
    if (!reads(copy())) { back(to); if (!reads(copy())) throw new Error(`${seed}/${changes}: the user's own ${own}`); }
    log.push(own, file(grid, above));
    // With no change from outside the selection is where it is drawn.
    if (!came) before = copy();
    setToasts([]);
  }
  const was = shown(), line = kind === "row-seam" || kind === "col-seam";
  const command = pick(line ? ["Enter", "x", "Delete", "Backspace"] : ["Enter", "x", "paste", "Delete", "Backspace", "fill down", "fill right", "move"]);
  const sel = cellSel(), wide = Math.max(1, ...grid.map(each => each.cells.length)), edge = line ? 1 : 0;
  const drawn = !!sel && (sel.kind === "cell" ? [sel] : sel.kind === "range" ? [sel.anchor, sel.focus] : [sel.anchor]).every(({ row, col }) => row < grid.length + edge && col < wide + edge);
  if (command === "paste") paste("x"); else if (command.startsWith("fill")) press(command === "fill down" ? "d" : "r", { ctrlKey: true });
  else if (command === "move") press("ArrowDown", { ctrlKey: true }); else press(command);
  const now = shown(), told = toasts().some(toast => toast.message === t("document-block-changed")), same = JSON.stringify(now) === JSON.stringify(was);
  const say = `${seed}/${changes}: ${log.join("\n")}\n${command} at ${kind} ${JSON.stringify(line ? { at, from } : { from, to })}\n${JSON.stringify(now)}`;

  if (!changes) expect(told, say).toBe(false);
  // The user's own step can take the place selected out of the grid: the selection just ends, as ever.
  // So can it take the row of a line between columns: the new column is made, and no cell opened.
  if (own && !came && kind === "col-seam" && from.row >= grid.length) return;
  if (own && !drawn) { expect(same, say).toBe(true); return; }
  if (told) { expect(same, say).toBe(true); expect(editingId(), say).toBeNull(); return; }
  const once = (text: string, all: string) => all.split("\n").filter(line => line.trim() === `- ${text}`).length === 1;
  /** Whether what stands as row `i` is the row that was number `n`: that very one with its own text, or one that reads the same,
   * or a new one for one that is gone, with its own text and a cell whose text stands once: the file reads as if another cell had changed. */
  const isRow = (i: number, n: number) => !!grid[i] && !!before[n] && (grid[i] === before[n].row && grid[i].own === before[n].own || textOf(grid[i]) === before[n].text
    || !grid.includes(before[n].row) && !before.some(each => each.row === grid[i]) && grid[i].own === before[n].own
      && grid[i].cells.some(({ text }) => !!text && (JSON.parse(before[n].text)[1] as string[]).includes(text) && once(text, first) && once(text, file(grid, above))));
  // A text that stands once before and once now is that cell: the file reads as if it had moved.
  const isCell = (i: number, col: number, n: number, m: number) => {
    const here = grid[i]?.cells[col], chosen = before[n]?.cells[m];
    const text = chosen && JSON.parse(before[n].text)[1][m] as string;
    return !!here && !!chosen && (here === chosen && !touched.has(here) || !!text && here.text === text && once(text, first) && once(text, file(grid, above)) || isRow(i, n) && here.text === text);
  };
  /** Whether column `col` is the one that was number `m`: all of its cells that are surely still there stand in it. */
  const isColumn = (col: number, m: number) => before.every((each, n) => !each.cells[m] || grid.every((row, i) => row.cells.every((_, k) => k === col || !(grid[i] === each.row && row.cells[k] === each.cells[m] && !touched.has(row.cells[k]) && once(row.cells[k].text, first) && once(row.cells[k].text, file(grid, above))))));
  const changed = was.length === now.length ? was.flatMap((each, i) => JSON.stringify(each) === JSON.stringify(now[i]) ? [] : [i]) : null;
  const focus = kind === "range" && command !== "paste" ? to : kind === "range" ? { row: Math.min(from.row, to.row), col: Math.min(from.col, to.col) } : from;
  if (!line && (command === "x" || command === "paste")) {
    // One text written, at the cell or the empty position chosen.
    expect(changed, say).toHaveLength(1);
    const i = changed![0], col = now[i].cells.findIndex((text, col) => text === "x" && was[i].cells[col] !== "x");
    if (before[focus.row].cells[focus.col]) expect(isCell(i, col, focus.row, focus.col), say).toBe(true);
    else {
      expect(isRow(i, focus.row), say).toBe(true);
      expect(col, say).toBeGreaterThanOrEqual(was[i].cells.length);
      expect(isColumn(col, focus.col), say).toBe(true);
    }
    expect(now[i].cells.filter((text, at) => at !== col && text !== ""), say).toEqual(was[i].cells.filter((text, at) => at !== col && text !== ""));
  } else if (!line && command === "Enter") {
    expect(same, say).toBe(true);
    const id = editingId();
    if (id) { const i = doc.byId[g()].children.indexOf(doc.byId[id].parent!); expect(isCell(i, doc.byId[doc.byId[id].parent!].children.indexOf(id), focus.row, focus.col), say).toBe(true); }
    else expect(before[focus.row].cells[focus.col], say).toBeUndefined();
  } else if (!line) {
    const [top, bottom] = [Math.min(from.row, kind === "cell" ? from.row : to.row), Math.max(from.row, kind === "cell" ? from.row : to.row)];
    const rows = Array.from({ length: bottom - top + 1 }, (_, i) => top + i), mine = (i: number) => rows.some(n => isRow(i, n) || grid[i].cells.some((_, col) => before[n].cells.some((_, m) => isCell(i, col, n, m))));
    // Rows or columns removed whole, or cells written in the rows chosen alone (a move also writes in the row below).
    if (changed) for (const i of changed) expect(mine(i) || command === "move" && i > 0 && mine(i - 1), say).toBe(true);
    else {
      // Of rows that read the same, any may be the one that is gone.
      const left = now.map(each => JSON.stringify(each)), gone = was.flatMap((each, i) => left[0] === JSON.stringify(each) ? (left.shift(), []) : [i]);
      expect(left, say).toEqual([]);
      expect(gone.every(i => mine(i)), say).toBe(true);
      expect(gone.length, say).toBeLessThanOrEqual(rows.length);
    }
  } else if (kind === "row-seam" && (command === "Enter" || command === "x")) {
    const i = now.findIndex((each, i) => JSON.stringify(each) !== JSON.stringify(was[i]));
    expect([...now.slice(0, i), ...now.slice(i + 1)], say).toEqual(was);
    // Among blank rows the new one may be any of the equal ones beside it.
    expect(Array.from({ length: now.length }, (_, i) => i).some(i => JSON.stringify([...now.slice(0, i), ...now.slice(i + 1)]) === JSON.stringify(was) && (at === 0 || isRow(i - 1, at - 1)) && (at === before.length || isRow(i, at))), say).toBe(true);
  } else if (kind === "row-seam") {
    const gone = command === "Delete" ? at : at - 1;
    if (!same) expect(was.some((_, i) => isRow(i, gone) && JSON.stringify(was.filter((_, each) => each !== i)) === JSON.stringify(now)), say).toBe(true);
    else expect(before[gone], say).toBeUndefined();
  } else if (command === "Enter" || command === "x") {
    expect(now.map(each => each.cells.filter(text => text && text !== "x")), say).toEqual(was.map(each => each.cells.filter(Boolean)));
    const id = editingId()!;
    if (!id) throw new Error(`no editor: ${say}`);
    const i = doc.byId[g()].children.indexOf(doc.byId[id].parent!), col = doc.byId[doc.byId[id].parent!].children.indexOf(id);
    expect(isRow(i, from.row), say).toBe(true);
    // As it was before the new column: what stood before the line still does, and what stood behind it.
    if (at > 0) expect(isColumn(col - 1, at - 1), say).toBe(true);
    expect(isColumn(col, at), say).toBe(true);
  } else {
    // Of every row at most the one cell that stood in that column.
    const gone = command === "Delete" ? at : at - 1;
    was.forEach((each, i) => {
      if (JSON.stringify(each) === JSON.stringify(now[i])) return;
      expect(each.cells.some((_, col) => before.some((_, n) => isCell(i, col, n, gone)) && JSON.stringify(each.cells.filter((_, at) => at !== col)) === JSON.stringify(now[i].cells)), say).toBe(true);
    });
  }
}

const many = Number(process.env.TINE_GENERATED ?? 100), start = Number(process.env.TINE_GENERATED_FROM ?? 0);
it.each([0, 1, 2])("%s outside changes, then one command", async changes => {
  const wrong: string[] = [];
  for (let seed = start; seed < start + many; seed++) {
    try { await play(seed, changes); } catch (error) { wrong.push(String((error as Error).message)); }
    close();
    // The test runner answers its own messages between two of them.
    await new Promise(done => setImmediate(done));
  }
  expect(wrong.slice(0, 6).join("\n=====\n"), `${wrong.length} of ${many}`).toBe("");
}, 600_000);
