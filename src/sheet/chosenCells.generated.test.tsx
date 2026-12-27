// Generated grids: another device changes one, then one command runs at what was chosen before. What was written stands
// where the user chose, or nothing was written and the user was told. Which row and cell is which is known here from the
// change that was made, never asked of Tine.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { editingId, endEdit, loadRoutedPage, loadedPage, resetStore } from "../document";
import { corePage, type CorePage } from "../document/coreKeys.test.support";
import { doc } from "../document/model";
import { reloadPage } from "../document/workingSet";
import { t } from "../i18n";
import { Block, SurfaceContext } from "../render/BlockView";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import { colSeamSel, handleCellSelectionKey, handleSheetPasteEvent, resetCellSelectionForTests, rowSeamSel, setCellSel } from "./selection";

beforeAll(initParser);
let core: CorePage | undefined, dispose = () => {};
const close = () => {
  endEdit("blur"); dispose(); dispose = () => {}; resetCellSelectionForTests(); resetStore(); setToasts([]);
  document.body.replaceChildren(); core?.graph.free(); core = undefined;
};
afterEach(() => { vi.restoreAllMocks(); close(); });

interface Cell { text: string }
interface Row { own: string; cells: Cell[] }
type Grid = Row[];
const file = (grid: Grid) => "- g\n  tine.view:: grid\n" + grid.map(row => `\t- ${row.own}\n` + row.cells.map(cell => `\t\t- ${cell.text}\n`).join("")).join("");
const g = () => loadedPage("P")!.roots[0];
const shown = (): { own: string; cells: string[] }[] => doc.byId[g()].children.map(id => ({ own: doc.byId[id].raw, cells: doc.byId[id].children.map(cell => doc.byId[cell].raw) }));
const textOf = (row: Row) => JSON.stringify([row.own, row.cells.map(cell => cell.text)]);
const press = (key: string, more: KeyboardEventInit = {}) => handleCellSelectionKey(new KeyboardEvent("keydown", { key, ...more }));
const paste = (text: string) => handleSheetPasteEvent({ clipboardData: { getData: () => text } } as never);

/** A row of numbers that looks random and is the same in every run. */
const numbers = (seed: number) => () => { seed = seed + 0x6d2b79f5 | 0; let n = Math.imul(seed ^ seed >>> 15, 1 | seed); n = n + Math.imul(n ^ n >>> 7, 61 | n) ^ n; return ((n ^ n >>> 14) >>> 0) / 4294967296; };

async function play(seed: number, changes: number): Promise<void> {
  const next = numbers(seed), below = (n: number) => Math.floor(next() * n), pick = <T,>(all: readonly T[]): T => all[below(all.length)];
  let made = 0;
  const cell = (): Cell => ({ text: pick([`c${++made}`, `c${made}`, `c${made}`, "yes", ""]) });
  const row = (): Row => ({ own: pick(["", "", `r${++made}`, "same"]), cells: Array.from({ length: below(4) }, cell) });
  const grid: Grid = Array.from({ length: 2 + below(3) }, row), before = grid.map(each => ({ row: each, text: textOf(each), own: each.own, cells: [...each.cells] }));
  const cols = Math.max(1, ...grid.map(each => each.cells.length));
  const touched = new Set<Cell | Row>(), log: string[] = [file(grid)];

  core = await corePage("pages/P.md", file(grid)); loadRoutedPage(core.read() as never);
  dispose = render((() => <SurfaceContext.Provider value="main"><Block id={g()} /></SurfaceContext.Provider>) as never, document.body.appendChild(document.createElement("div")));
  await Promise.resolve();

  const point = () => ({ row: below(grid.length), col: below(cols) });
  const kind = pick(["cell", "cell", "range", "row-seam", "col-seam"] as const), from = point(), to = point(), at = below((kind === "row-seam" ? grid.length : cols) + 1);
  if (kind === "cell") setCellSel({ gridId: g(), surfaceId: "main", ...from });
  else if (kind === "range") setCellSel({ kind, gridId: g(), surfaceId: "main", anchor: from, focus: to } as never);
  else setCellSel(kind === "row-seam" ? rowSeamSel(g(), at, from.col, "main") : colSeamSel(g(), at, from.row, "main"));

  for (let i = 0; i < changes; i++) {
    const on = pick(grid), full = grid.filter(each => each.cells.length), lose = full.length ? pick(full) : null;
    const change = pick([
      ["row added", () => grid.splice(below(grid.length + 1), 0, row())], ["row removed", () => { if (grid.length > 1) grid.splice(grid.indexOf(on), 1); }],
      ["row moved", () => { grid.splice(grid.indexOf(on), 1); grid.splice(below(grid.length + 1), 0, on); }], ["row rewritten", () => { on.own = pick([`r${++made}`, ""]); touched.add(on); }],
      ["cell added", () => on.cells.splice(below(on.cells.length + 1), 0, cell())], ["cell removed", () => lose?.cells.splice(below(lose.cells.length), 1)],
      ["cell moved", () => { if (lose) { const [moved] = lose.cells.splice(below(lose.cells.length), 1); on.cells.splice(below(on.cells.length + 1), 0, moved); } }],
      ["cell rewritten", () => { if (lose) { const which = pick(lose.cells); which.text = `c${++made}`; touched.add(which); } }],
      ["all cells replaced", () => { on.cells = on.cells.map(cell); }],
      ["another row in its place", () => { grid[grid.indexOf(on)] = { own: on.own && `r${++made}`, cells: on.cells.map(() => ({ text: `c${++made}` })) }; }],
    ] as const);
    change[1](); log.push(change[0]);
    if (next() < 0.5 || i === changes - 1) { reloadPage(core.outside(file(grid)) as never); log.push(file(grid)); }
  }
  const was = shown(), line = kind === "row-seam" || kind === "col-seam";
  const command = pick(line ? ["Enter", "x", "Delete", "Backspace"] : ["Enter", "x", "paste", "Delete", "Backspace", "fill down", "fill right", "move"]);
  if (command === "paste") paste("x"); else if (command.startsWith("fill")) press(command === "fill down" ? "d" : "r", { ctrlKey: true });
  else if (command === "move") press("ArrowDown", { ctrlKey: true }); else press(command);
  const now = shown(), told = toasts().some(toast => toast.message === t("document-block-changed")), same = JSON.stringify(now) === JSON.stringify(was);
  const say = `${seed}/${changes}: ${log.join("\n")}\n${command} at ${kind} ${JSON.stringify(line ? { at, from } : { from, to })}\n${JSON.stringify(now)}`;

  if (!changes) expect(told, say).toBe(false);
  if (told) { expect(same, say).toBe(true); expect(editingId(), say).toBeNull(); return; }
  /** Whether what stands as row `i` is the row that was number `n`: that very one with its own text, or one that reads the same. */
  const isRow = (i: number, n: number) => !!grid[i] && !!before[n] && (grid[i] === before[n].row && grid[i].own === before[n].own || textOf(grid[i]) === before[n].text);
  const once = (text: string, all: string) => all.split("\n").filter(line => line.trim() === `- ${text}`).length === 1;
  // A text that stands once before and once now is that cell: the file reads as if it had moved.
  const isCell = (i: number, col: number, n: number, m: number) => {
    const here = grid[i]?.cells[col], chosen = before[n]?.cells[m];
    const text = chosen && JSON.parse(before[n].text)[1][m] as string;
    return !!here && !!chosen && (here === chosen && !touched.has(here) || !!text && here.text === text && once(text, log[0]) && once(text, file(grid)) || isRow(i, n) && here.text === text);
  };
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
    expect(isRow(doc.byId[g()].children.indexOf(doc.byId[id].parent!), from.row), say).toBe(true);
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
