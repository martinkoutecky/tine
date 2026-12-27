// A command on selected cells, rows or columns acts on those that were chosen, wherever another device's change put them,
// or does nothing and says so. Keys and texts come from the core itself (`corePage`).
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { cellSel, clearCellSelection } from "../actions";
import { ContextMenu } from "../actions/ContextMenu";
import { answerRead, endEdit, editingId, loadRoutedPage, loadedPage, redo, resetStore, setRaw, undo } from "../document";
import { corePage, type CorePage } from "../document/coreKeys.test.support";
import { pageToDto } from "../document/convert";
import { doc } from "../document/model";
import { reloadPage } from "../document/workingSet";
import { t } from "../i18n";
import { Block, SurfaceContext } from "../render/BlockView";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import { closeContextMenu, openSheetCellContextMenu } from "../ui";
import { chosenColumn } from "./chosenCells";
import { formulaRowKey } from "./formulaEval";
import { colSeamSel, extendCellSelectionTo, growSheetEdge, handleCellSelectionKey, handleSheetPasteEvent, resetCellSelectionForTests, rowSeamSel, setCellSel } from "./selection";
import { SheetBoard } from "./SheetBoard";
import { SheetTable } from "./SheetTable";

beforeAll(initParser);
let core: CorePage | undefined, dispose = () => {};
afterEach(() => {
  endEdit("blur"); vi.restoreAllMocks(); closeContextMenu(); dispose(); dispose = () => {}; resetCellSelectionForTests(); resetStore(); setToasts([]);
  document.body.replaceChildren(); core?.graph.free(); core = undefined;
});

/** A grid made in Tine has rows without a text of their own. */
let blankRows = false;
const grid = (rows: readonly (readonly string[])[], config = "", tail = "") => `- g\n  tine.view:: grid\n${config}` + rows.map(([row, ...cells]) =>
  `\t- ${blankRows ? "" : row}\n` + cells.map(cell => `\t\t- ${cell}\n`).join("")).join("") + tail;
/** The grid is the page's first block, or the one under a heading. */
let heading = "";
const g = () => { const first = loadedPage("P")!.roots[0]; return heading ? doc.byId[first].children[0] : first; };
const rows = (): string[][] => doc.byId[g()].children.map(row => doc.byId[row].children.map(id => doc.byId[id].raw));
const at = (raw: string) => { for (const [row, cells] of rows().entries()) if (cells.includes(raw)) return { row, col: cells.indexOf(raw) }; throw new Error(raw); };
const mount = (view: () => unknown) => { const before = dispose, end = render(view as never, document.body.appendChild(document.createElement("div"))); dispose = () => { end(); before(); dispose = () => {}; }; };
let surface = "main";
const open = async (text: string, on = "main") => {
  surface = on; core = await corePage("pages/P.md", text); loadRoutedPage(core.read() as never);
  mount(() => <SurfaceContext.Provider value={on}><Block id={g()} /></SurfaceContext.Provider>);
  await Promise.resolve();
};
const outside = (text: string) => { reloadPage(core!.outside(text) as never); };
const messages = () => toasts().map(toast => toast.message);
const refused = [t("document-block-changed")];
const cell = (raw: string) => setCellSel({ gridId: g(), surfaceId: surface, ...at(raw) });
const range = (from: string, to: string) => { cell(from); extendCellSelectionTo(g(), at(to), surface); };
const press = (key: string, more: KeyboardEventInit = {}) => handleCellSelectionKey(new KeyboardEvent("keydown", { key, ...more }));
const paste = (text: string) => handleSheetPasteEvent({ clipboardData: { getData: () => text } } as never);

const three = [["r1", "a1", "b1", "c1"], ["r2", "a2", "b2", "c2"], ["r3", "a3", "b3", "c3"]];
const with0 = [["r0", "a0", "b0", "c0"], ...three];
const wider = three.map(([row, ...rest], i) => [row, `n${i}`, ...rest]);
const swap = (all: readonly (readonly string[])[], from: string, to: string) => all.map(row => row.map(text => text === from ? to : text));

/** Commands on the one cell b2: what the grid's cells read after, given what they read before. */
const onCell: Record<string, { run: () => unknown; to: string }> = {
  Delete: { run: () => press("Delete"), to: "" },
  Backspace: { run: () => press("Backspace"), to: "" },
  "typing over": { run: () => press("x"), to: "x" },
  Enter: { run: () => press("Enter"), to: "b2" },
  paste: { run: () => paste("pasted"), to: "pasted" },
};
const elsewhere: Record<string, readonly (readonly string[])[]> = {
  "a row comes above": with0,
  "a row above goes": three.slice(1),
  "a column comes before": wider,
  "a column before goes": three.map(([row, , ...rest]) => [row, ...rest]),
  "its row moves": [three[1], three[0], three[2]],
  "its column moves": three.map(([row, a, b, c]) => [row, b, a, c]),
  "another cell is rewritten": swap(three, "a2", "a2 phone"),
};
describe.each([false, true])("rows without a text of their own: %s", blank => {
beforeEach(() => { blankRows = blank; });
afterEach(() => { blankRows = false; });
describe.each(["main", "sidebar:card", "embed:x"])("on %s, one cell selected", on => {
  describe.each(Object.entries(elsewhere))("%s", (_, after) => {
    it.each(Object.entries(onCell))("%s acts on that cell", async (name, { run, to }) => {
      await open(grid(three), on);
      cell("b2");
      outside(grid(after));
      const id = doc.byId[doc.byId[g()].children[at("b2").row]].children[at("b2").col], expected = swap(rows(), "b2", to);
      expect(cellSel()).toMatchObject(at("b2"));
      expect(run()).toBe(true);
      expect(rows()).toEqual(expected);
      if (name === "typing over" || name === "Enter") expect(editingId()).toBe(id);
      expect(messages().filter(text => text === refused[0])).toEqual([]);
    });
  });
  it.each(Object.entries(onCell).flatMap(([name, { run }]) => [
    [name, "rewritten", run, swap(three, "b2", "b2 phone")], [name, "gone", run, three.map(row => row.filter(text => text !== "b2"))],
    [name, "gone with its row", run, [three[0], three[2]]], [name, "gone with the last rows", run, [three[0]]]] as const))("%s, the cell %s: nothing changes, the user is told, the selection ends", async (_, __, run, after) => {
    await open(grid(three), on);
    cell("b2");
    outside(grid(after));
    const before = rows();
    run();
    expect(rows()).toEqual(before);
    expect(editingId()).toBeNull();
    expect(messages()).toEqual(refused);
    expect(cellSel()).toBeNull();
  });
});

describe("a position with no cell selected", () => {
  const short = [["r1", "a1"], ...three.slice(1), ["r4"]];
  const into: [string, () => unknown, string][] = [["typing", () => press("x"), "x"], ["Enter", () => press("Enter"), ""], ["paste", () => paste("pasted"), "pasted"]]; // Enter opens a cell that is there, and makes none.
  const point = (row: number, col: number) => setCellSel({ gridId: g(), surfaceId: surface, row, col });
  it.each(into.flatMap(each => ([
    ["another cell of its row is rewritten", 0, 2, swap(short, "a1", "a1 phone"), 0, 2], ["its row had no cell and gets one", 3, 2, [...short.slice(0, 3), ["r4", "a4"]], 3, 2],
    ["a row comes above", 0, 2, [with0[0], ...short], 1, 2], ["a column comes before", 0, 2, short.map(([row, ...rest], i) => i === 3 ? [row] : [row, `n${i}`, ...rest]), 0, 3],
  ] as const).map(([change, ...more]) => [each[0], change, each[1], each[2], ...more] as const)))("%s, %s: it acts there; in a row with no text and no cell left that says it is the one, it is refused", async (_, change, run, text, row, col, after, toRow, toCol) => {
    await open(grid(short));
    point(row, col);
    outside(grid(after));
    const expected = rows();
    if (blank && change !== "a column comes before") {
      run();
      expect(rows()).toEqual(expected);
      expect(messages()).toEqual(refused);
      return;
    }
    if (text) { while (expected[toRow].length < toCol) expected[toRow].push(""); expected[toRow].push(text); }
    run();
    expect(rows()).toEqual(expected);
    if (!text) expect(cellSel()).toMatchObject({ row: toRow, col: toCol });
    expect(messages()).not.toContain(refused[0]);
  });
  it.each(into.flatMap(([name, run]) => [
    [name, "filled by the other device", run, [["r1", "a1", "b1", "c1"], ...short.slice(1)]], [name, "gone with its row", run, short.slice(1)],
    [name, "whose row's cell went to another row", run, [["r2", "a2", "b2", "c2", "a1"], ...short.slice(2)]]] as const))("%s, the position %s: nothing changes and the user is told", async (_, __, run, after) => {
    await open(grid(short));
    point(0, 2);
    outside(grid(after));
    const before = rows();
    run();
    expect(rows()).toEqual(before);
    expect(messages()).toEqual(refused);
  });
  const wide = [["r1", "a1", "k1"], ["r2", "a2", "b2", "c2", "d2"], ["r3", "a3"]];
  it.each(into.flatMap(([name, run, text]) => [
    ["rewritten", swap(wide, "a1", "a1 phone")], ["added", [["r1", "a1", "n1", "k1"], ...wide.slice(1)]], ["removed", [["r1", "k1"], ...wide.slice(1)]]].map(([change, after]) => [name, change, run, text, after] as [string, string, () => unknown, string, string[][]])))(
    "%s, another cell of its row %s and one still there: it acts there", async (_, __, run, text, after) => {
      await open(grid(wide));
      point(0, 3);
      outside(grid(after));
      const expected = rows();
      if (text) { while (expected[0].length < 3) expected[0].push(""); expected[0].push(text); }
      run();
      expect(rows()).toEqual(expected);
      expect(messages()).toEqual([]);
    });
  it("inside a range: fill acts after a cell elsewhere in its row is rewritten", async () => {
    await open(grid(wide));
    setCellSel({ kind: "range", gridId: g(), surfaceId: surface, anchor: { row: 0, col: 2 }, focus: { row: 1, col: 3 } } as never);
    outside(grid(swap(wide, "a1", "a1 phone")));
    press("r", { ctrlKey: true });
    expect(rows().slice(0, 2)).toEqual([["a1 phone", "k1", "", ""], ["a2", "b2", "c2", "c2"]]);
    expect(messages()).toEqual([]);
  });
  it.each([["Delete", () => press("Delete"), true], ["fill", () => press("d", { ctrlKey: true }), false]] as const)("inside a range, %s, its row not the one any more: only a command that writes there is refused", async (_, run, acts) => {
    await open(grid(short));
    setCellSel({ kind: "range", gridId: g(), surfaceId: surface, anchor: { row: 0, col: 1 }, focus: { row: 1, col: 2 } } as never);
    outside(grid([["r1 phone", "a1 phone"], ...short.slice(1)]));
    const before = rows();
    run();
    expect(rows()).toEqual(acts ? [before[0], ["a2", "", ""], ...before.slice(2)] : before);
    expect(messages()).toEqual(acts ? [] : refused);
  });
  it.each(into.flatMap(([name, run]) => [
    [name, "rewritten, with its text", run, [["Bob", "99"], ...three.slice(1)]], [name, "gone and another one in its place", run, [["Bob", "99", "98"], ...three.slice(1)]]] as const))(
    "%s, its row %s: nothing changes and the user is told", async (_, __, run, after) => {
      await open(grid([["Alice", "10"], ...three.slice(1)]));
      point(0, 2);
      outside(grid(after));
      const before = rows();
      run();
      expect(rows()).toEqual(before);
      expect(editingId()).toBeNull();
      expect(messages()).toEqual(refused);
    });
  it.each(into)("%s, its row gone and its cell now in a row that had none: nothing changes and the user is told", async (_, run) => {
    await open(grid([["R", "a1"], ["S"], three[2]]));
    point(0, 2);
    outside(grid([["S", "a1"], three[2]]));
    const before = rows();
    run();
    expect(rows()).toEqual(before);
    expect(messages()).toEqual(refused);
  });
  it.each([["typing", "x"], ["Enter", "Enter"]])("%s at a line between columns whose row is gone, its cells in another row: nothing changes and the user is told", async (_, key) => {
    await open(grid([["R", "a1", "b1"], ["S", "a2", "b2"], ["T", "a3", "b3"]]));
    setCellSel(colSeamSel(g(), 1, 0, surface));
    outside(grid([["S", "a2", "b2"], ["T", "a1", "b1", "a3", "b3"]]));
    const before = rows();
    press(key);
    expect(rows()).toEqual(before);
    expect(messages()).toEqual(refused);
  });
  it("a range that reaches a column that is gone: the user is told", async () => {
    await open(grid([["r1"], ["r2", "a2", "b2", "c2"]]));
    setCellSel({ kind: "range", gridId: g(), surfaceId: surface, anchor: { row: 0, col: 1 }, focus: { row: 0, col: 2 } } as never);
    outside(grid([["r1"], ["r2", "a2", "b2"]]));
    paste("x");
    expect(rows()).toEqual([[], ["a2", "b2"]]);
    expect(messages()).toEqual(refused);
  });
  it("typing, Copy and Delete on a range or column across a row with no cell, after a row comes", async () => {
    const copied: string[] = [], { backend } = await import("../interface/backend");
    vi.spyOn(backend(), "writeRich").mockImplementation(async text => { copied.push(text); });
    const sparse = [["r1", "a1", "b1"], ["r2"], ["r3", "a3", "b3"]], column = () => setCellSel({ kind: "range", gridId: g(), surfaceId: surface, anchor: { row: 0, col: 1 }, focus: { row: 2, col: 1 } } as never);
    for (const [after, by] of [[[["r0", "a0"], ...sparse], 1], [[...sparse, ["r4"]], 0]] as const) for (const command of ["x", "Copy", "Delete"]) {
      dispose(); resetStore(); setToasts([]); core?.graph.free(); await open(grid(sparse));
      column();
      outside(grid(after));
      const expected = rows();
      if (command === "x") { press("x"); expected[2 + by][1] = "x"; }
      else if (command === "Copy") { press("c", { ctrlKey: true }); await vi.waitFor(() => expect(copied.splice(0)).toEqual(["b1\n\nb3"])); }
      else { press("Delete"); expected.forEach(row => row.splice(1, 1)); }
      expect(rows(), command).toEqual(expected);
      expect(messages().filter(text => text === refused[0]), command).toEqual([]);
      endEdit("blur"); clearCellSelection();
    }
  });
});

/** Commands on the range a1 to b2. */
const onRange: [string, () => unknown, string[]][] = [
  ["Delete", () => press("Delete"), ["", "", "", ""]],
  ["fill down", () => press("d", { ctrlKey: true }), ["a1", "b1", "a1", "b1"]],
  ["fill right", () => press("r", { ctrlKey: true }), ["a1", "a1", "a2", "a2"]],
  ["paste", () => paste("1\t2\n3\t4"), ["1", "2", "3", "4"]],
];
describe("a range selected", () => {
  it.each(onRange.flatMap(command => [["a row comes above", with0], ["a column comes before", wider], ["another cell is rewritten", swap(three, "c1", "c1 phone")]].map(change => [...command, ...change] as const)) as [string, () => unknown, string[], string, string[][]][])(
    "%s acts on those cells: %s", async (_, run, to, __, after) => {
      await open(grid(three));
      range("a1", "b2");
      outside(grid(after));
      const expected = ["a1", "b1", "a2", "b2"].map(at), all = rows();
      expected.forEach(({ row, col }, i) => { all[row][col] = to[i]; });
      run();
      expect(rows()).toEqual(all);
      expect(messages()).not.toContain(refused[0]);
    });
  it.each(onRange.flatMap(([name, run]) => [
    [name, "a row came inside it", run, [three[0], ["r9", "a9", "b9", "c9"], ...three.slice(1)]], [name, "one of them was rewritten", run, swap(three, "a2", "a2 phone")],
    [name, "one of them is gone", run, three.map(row => row.filter(text => text !== "a2"))]] as const))("%s, %s: nothing changes and the user is told", async (_, __, run, after) => {
    await open(grid(three));
    range("a1", "b2");
    outside(grid(after));
    const before = rows();
    run();
    expect(rows()).toEqual(before);
    expect(messages()).toEqual(refused);
    expect(cellSel()).toBeNull();
  });
  it("moves with its cells: Ctrl+Down after a row came above", async () => {
    await open(grid(three));
    range("a1", "b1");
    outside(grid(with0));
    press("ArrowDown", { ctrlKey: true });
    expect(rows()).toEqual([["a0", "b0", "c0"], ["a2", "b2", "c1"], ["a1", "b1", "c2"], ["a3", "b3", "c3"]]);
  });
  it("two changes, one after the other", async () => {
    await open(grid(three));
    range("a2", "b3");
    outside(grid(with0)); outside(grid([["r00", "a00", "b00", "c00"], ...with0]));
    press("Delete");
    expect(rows().slice(3)).toEqual([["", "", "c2"], ["", "", "c3"]]);
  });
  it("extended after another device's change was on screen: counts from then, if what was chosen before still stands", async () => {
    await open(grid(three));
    cell("a1");
    outside(grid(swap(three, "b1", "b1 phone")));
    press("ArrowRight", { shiftKey: true });
    press("Delete");
    expect(rows()[0]).toEqual(["", "", "c1"]);
    expect(messages()).toEqual([]);
    undo();
    cell("a1");
    outside(grid(swap(three, "a1", "a1 phone")));
    press("ArrowRight", { shiftKey: true });
    press("Delete");
    expect(rows()[0]).toEqual(["a1 phone", "b1", "c1"]);
    expect(messages()).toEqual(refused);
  });
  it("Copy takes the chosen cells or nothing, and a rewritten one as it reads now", async () => {
    const copied: string[] = [], copy = async () => { press("c", { ctrlKey: true }); await vi.waitFor(() => expect(copied.length + messages().length).toBe(1)); };
    const { backend } = await import("../interface/backend");
    vi.spyOn(backend(), "writeRich").mockImplementation(async text => { copied.push(text); });
    await open(grid(three));
    cell("b2");
    outside(grid(swap(three, "b2", "b2 phone")));
    await copy();
    expect(copied.splice(0)).toEqual(["b2 phone"]);
    cell("b1");
    outside(grid(three.slice(1)));
    await copy();
    expect([copied, messages()]).toEqual([[], refused]);
  });
});

describe("rows and columns selected", () => {
  it.each(["Delete", "Backspace"])("%s at the line before the last row, which is gone: the user is told", async key => {
    await open(grid(three));
    setCellSel(rowSeamSel(g(), 2, 0, surface));
    outside(grid(three.slice(0, 2)));
    press(key);
    expect(rows()).toEqual(three.slice(0, 2).map(row => row.slice(1)));
    expect(messages()).toEqual(refused);
  });
  const whole: [string, () => void, string, string[][]][] = [
    ["row 2", () => range("a2", "c2"), "a row comes above", with0], ["row 2", () => range("a2", "c2"), "another row is rewritten", swap(three, "a1", "a1 phone")],
    ["column b", () => range("b1", "b3"), "a column comes before", wider], ["column b", () => range("b1", "b3"), "another column is rewritten", swap(three, "a2", "a2 phone")]];
  it.each(whole)("%s, %3$s: Delete removes it", async (line, choose, _, after) => {
    await open(grid(three));
    choose();
    outside(grid(after));
    const expected = line === "row 2" ? rows().filter(row => !row.includes("b2")) : rows().map(row => row.filter(text => !text.startsWith("b")));
    press("Delete");
    expect(rows()).toEqual(expected);
    expect(messages()).not.toContain(refused[0]);
  });
  it.each([
    ["row 2, a cell came into it", "a2", "c2", [three[0], [...three[1], "d2"], three[2]]],
    ["row 2, a block came under one of its cells", "a2", "c2", three.map(row => row.map(text => text === "b2" ? "b2\n\t\t\t- theirs" : text))],
    ["column b, a row came with a cell in it", "b1", "b3", with0],
    ["column b, a block of the page became a row", "b1", "b3", [...three, ["m", "m1", "m2", "m3"]]],
    ["column b, one of its cells was rewritten", "b1", "b3", swap(three, "b2", "b2 phone")],
  ])("%s: Delete changes nothing and says so", async (_, from, to, after) => {
    await open(grid(three, "", "- m\n\t- m1\n\t- m2\n\t- m3\n"));
    range(from, to);
    outside(grid(after, "", after.length > 3 && after[3][0] === "m" ? "" : "- m\n\t- m1\n\t- m2\n\t- m3\n"));
    const before = JSON.stringify(doc.byId);
    press("Delete");
    expect(JSON.stringify(doc.byId)).toBe(before);
    expect(messages()).toEqual(refused);
  });
  it("a part of a column that became the whole of it: Delete clears the cells, the column stays", async () => {
    await open(grid(three));
    range("b1", "b2");
    outside(grid(three.slice(0, 2)));
    press("Delete");
    expect(rows()).toEqual([["a1", "", "c1"], ["a2", "", "c2"]]);
  });
  const child = (text: string) => three.map(row => row.map(each => each === text ? `${text}\n\t\t\t- theirs` : each));
  it.each([
    ["rows", "a1", "c2", "a cell in the part left out is rewritten", swap(three, "c2", "c2 phone"), "b1", ["a1", "b1"]],
    ["rows", "a1", "c2", "a block comes under one in the part left out", child("a2"), "b1", ["a1", "b1"]],
    ["columns", "a1", "b3", "a cell in the part left out is rewritten", swap(three, "b3", "b3 phone"), "a2", ["a1", "a2"]],
  ])("whole %s from %s to %s, %s, made smaller: Delete clears the cells left", async (_, from, to, __, after, end, left) => {
    await open(grid(three));
    range(from, to);
    outside(grid(after));
    extendCellSelectionTo(g(), at(end), surface);
    const expected = rows().map(row => row.map(text => left.includes(text) ? "" : text));
    press("Delete");
    expect(rows()).toEqual(expected);
    expect(messages()).toEqual([]);
  });
  it("a part made a whole row: Delete removes it, or, with a block that came under what was chosen first, refuses", async () => {
    for (const [after, removed] of [[swap(three, "c2", "c2 phone"), true], [child("b1"), false]] as const) {
      dispose(); resetStore(); setToasts([]); core?.graph.free(); await open(grid(three));
      range("a1", "b1");
      outside(grid(after));
      const before = rows();
      extendCellSelectionTo(g(), at("c1"), surface);
      press("Delete");
      expect(rows()).toEqual(removed ? before.slice(1) : before);
      expect(messages().filter(text => text === refused[0])).toEqual(removed ? [] : refused);
    }
  });
  it("column c, a cell of another column came into it in a new row: Delete changes nothing and says so", async () => {
    await open(grid(three.slice(0, 2)));
    range("c1", "c2");
    outside(grid([["r1", "a1", "c1"], ["r2", "a2", "c2"], ["r3", "n", "b1"]]));
    const before = rows();
    press("Delete");
    expect(rows()).toEqual(before);
    expect(messages()).toEqual(refused);
  });
  it.each([
    ["columns", "Delete", () => colSeamSel(g(), 2, 1, surface), [["r1", "c1", "b1"], ["r2", "b2", "c2"], ["r3", "b3", "c3"]]],
    ["columns", "Backspace", () => colSeamSel(g(), 2, 1, surface), [["r1", "c1", "b1"], ["r2", "b2", "c2"], ["r3", "b3", "c3"]]],
    ["rows", "Delete", () => rowSeamSel(g(), 1, 0, surface), [["r1", "a1", "c1"], ["r2", "a2", "b2", "c2", "b1"], three[2]]],
    ["rows", "Backspace", () => rowSeamSel(g(), 2, 0, surface), [["r1", "a1", "b1", "c1"], ["r2", "a2", "b2", "c2", "c3"], ["r3", "a3", "b3"]]],
  ] as const)("a line between %s that a cell crossed, %s: nothing changes and the user is told", async (_, key, line, after) => {
    await open(grid(three));
    setCellSel(line());
    outside(grid(after));
    const before = rows();
    press(key);
    expect(rows()).toEqual(before);
    expect(messages()).toEqual(refused);
  });
  const seams: [string, () => void, string[][]][] = [
    ["row", () => setCellSel(rowSeamSel(g(), 2, 0, surface)), with0], ["column", () => setCellSel(colSeamSel(g(), 2, 0, surface)), wider]];
  it.each(seams)("the line after %s 2: Backspace, Delete and Enter there; between rows with no text, whose keys a new row changes, refused", async (line, choose, after) => {
    for (const [key, gone] of [["Backspace", "2b"], ["Delete", "3c"], ["Enter", ""]]) {
      dispose(); resetStore(); setToasts([]); core?.graph.free(); await open(grid(three));
      choose();
      outside(grid(after));
      const expected = line === "row" ? rows().filter(row => key === "Enter" || !row[0].endsWith(gone[0])) : rows().map(row => row.filter(text => key === "Enter" || text[0] !== gone[1]));
      const before = rows();
      press(key);
      if (blank && line === "row") {
        expect(rows(), key).toEqual(before);
        expect(messages(), key).toEqual(refused);
        continue;
      }
      if (key === "Enter") { if (line === "row") expected.splice(3, 0, [""]); else expected.forEach(row => row.splice(3, 0, "")); }
      expect(rows(), key).toEqual(expected);
      expect(messages(), key).not.toContain(refused[0]);
      endEdit("blur"); clearCellSelection();
    }
  });
  it.each([["Backspace", with0, "col"], ["Enter", [three[0], three[1], ["r9", "a9", "b9", "c9"], three[2]], "row"], ["Delete", swap(three, "a3", "a3 phone"), "row"]] as const)(
    "a line, %s after a change at it: nothing changes and the user is told", async (key, after, kind) => {
      await open(grid(three));
      setCellSel(kind === "row" ? rowSeamSel(g(), 2, 0, surface) : colSeamSel(g(), 2, 0, surface));
      outside(grid(after));
      const before = rows();
      press(key);
      expect(rows()).toEqual(before);
      expect(messages()).toEqual(refused);
      expect(cellSel()).toBeNull();
    });
});
});

describe("a column's width and total", () => {
  it("go to the column chosen, also when one of its cells was rewritten; gone: nothing, and the user is told", async () => {
    await open(grid(three));
    const column = chosenColumn(g(), 1);
    outside(grid(swap(wider, "b1", "b1 phone")));
    expect(column.take()).toBe(2);
    outside(grid(three.map(([row, a, , c]) => [row, a, c])));
    expect(messages()).toEqual([]);
    expect(column.take()).toBeNull();
    expect(messages()).toEqual(refused);
  });
  it("the width a drag of the column's line set, after a column came before", async () => {
    await open(grid(three));
    // Each cell is drawn 100 wide and 20 high.
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const row = Number(this.getAttribute("data-row") ?? 0), col = Number(this.getAttribute("data-col") ?? 0);
      return this.hasAttribute("data-row") ? new DOMRect(col * 100, row * 20, 100, 20) : new DOMRect(0, 0, 1000, 1000);
    });
    const pointer = (type: string, clientX: number, on: EventTarget) => on.dispatchEvent(Object.assign(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX, clientY: 10 }), { pointerId: 1 }));
    pointer("pointerdown", 200, document.querySelector(".sheet-grid")!);
    pointer("pointermove", 230, window);
    outside(grid(wider));
    pointer("pointermove", 240, window); pointer("pointerup", 240, window);
    expect(doc.byId[g()].raw).toMatch(/tine\.col-widths:: 2=140$/);
  });
  it("the total picked in the footer's menu after a column came before", async () => {
    await open(grid(three, "  tine.col-aggregates:: 1=count\n"));
    mount(() => <ContextMenu />);
    [...document.querySelectorAll<HTMLElement>(".sheet-aggregate-value")][0].click();
    outside(grid(wider, "  tine.col-aggregates:: 2=count\n"));
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent === "Sum")!.click();
    expect(doc.byId[g()].raw).toContain("tine.col-aggregates:: 2=sum");
  });
  it("the edge grows after the last column there is", async () => {
    await open(grid(three));
    outside(grid(wider));
    expect(growSheetEdge(g(), "col", surface)).toMatchObject({ row: 0, col: 4 });
    expect(rows()[0]).toEqual(["n0", "a1", "b1", "c1", ""]);
  });
});

describe("the menu of a sheet, open while another device changes it", () => {
  const boxes = ["context-menu-ui-convert-to-pipe-table", "context-menu-ui-flatten"] as const;
  const choose = (label: typeof boxes[number]) => [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent === t(label))!.click();
  beforeEach(() => { blankRows = true; });
  afterEach(() => { blankRows = false; });
  const openMenu = async () => {
    await open(grid(three, "", "- m\n"));
    mount(() => <ContextMenu />);
    document.querySelector(".sheet-grid")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  };
  it.each(boxes.flatMap(label => [[label, "rewritten", swap(three, "b2", "b2 phone")], [label, "that came", with0]] as const))("%s, a cell %s: nothing changes and the user is told", async (label, _, after) => {
    await openMenu();
    outside(grid(after, "", "- m\n"));
    const before = JSON.stringify(doc.byId);
    choose(label);
    expect(JSON.stringify(doc.byId)).toBe(before);
    expect(messages()).toEqual(refused);
  });
  it.each(boxes)("%s after a change beside the sheet: it acts", async label => {
    await openMenu();
    outside(grid(three, "", "- m phone\n"));
    const before = JSON.stringify(doc.byId);
    choose(label);
    expect(JSON.stringify(doc.byId)).not.toBe(before);
    expect(messages()).not.toContain(refused[0]);
  });
  it.each([["a card rewritten", "- a phone\n\t  owner:: X\n", 0], ["a card that came", "- a\n\t  owner:: X\n\t- new\n", 0], ["a change beside the board", "- a\n\t  owner:: X\n", 1]] as const)("group by on a board, %s", async (_, cards, acts) => {
    const board = (cards: string, beside: string) => `- g\n  tine.view:: board\n\t${cards}- ${beside}\n`;
    await open(board("- a\n\t  owner:: X\n", "m"));
    mount(() => <ContextMenu />);
    document.querySelector(".sheet-board")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    outside(board(cards, acts ? "m phone" : "m"));
    const before = doc.byId[g()].raw;
    [...document.querySelectorAll<HTMLElement>(".ctx-submenu-menu .ctx-item")].find(item => item.textContent === "owner")!.click();
    expect(doc.byId[g()].raw !== before).toBe(!!acts);
    expect(messages()).toEqual(acts ? [] : refused);
  });
});

describe("blank and equal cells nobody touched", () => {
  const blank = [["", "a1", "", "x"], ["", "a2", "", "x"]], more = [["", "a0", "", "x"], ...blank];
  const deleteColumn = async (before: string[][], after: string[][], tail = "") => {
    await open(grid(before));
    mount(() => <ContextMenu />);
    const row = doc.byId[g()].children[0];
    openSheetCellContextMenu(1, 1, doc.byId[row].children[1], { rowId: row, column: true }, "main");
    outside(grid(after, "", tail));
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent === t("context-menu-ui-delete-column"))!.click();
  };
  it("Delete column after a line came elsewhere on the page", async () => {
    await deleteColumn(blank, blank, "- synced\n-\n");
    expect(rows()).toEqual([["a1", "x"], ["a2", "x"]]);
    expect(messages()).not.toContain(refused[0]);
  });
  const [blankRow, equalRow] = blank;
  it("in a row without a text, when another such row came above: the core cannot tell the rows apart, so it is refused", async () => {
    await open(grid(blank));
    setCellSel({ gridId: g(), surfaceId: surface, row: 1, col: 2 });
    outside(grid(more));
    press("Delete");
    expect(rows()).toEqual(more.map(row => row.slice(1)));
    expect(messages()).toEqual(refused);
  });
  it("typing in a blank cell, and clearing an equal one, after a row came above", async () => {
    const [blank, more] = [[["r1", ...blankRow.slice(1)], ["r2", ...equalRow.slice(1)]], [["r0", "a0", "", "x"], ["r1", ...blankRow.slice(1)], ["r2", ...equalRow.slice(1)]]];
    await open(grid(blank));
    setCellSel({ gridId: g(), surfaceId: surface, row: 1, col: 2 });
    outside(grid(more));
    press("Delete");
    expect(rows()).toEqual([["a0", "", "x"], ["a1", "", "x"], ["a2", "", ""]]);
    core!.save({ ...core!.read(), blocks: pageToDto("P")!.blocks });
    setCellSel({ gridId: g(), surfaceId: surface, row: 1, col: 1 });
    outside(grid([["r00", "a00", "", "x"], ...more.slice(0, 2), ["r2", "a2", "", ""]]));
    press("Enter");
    expect(editingId()).toBe(doc.byId[doc.byId[g()].children[2]].children[1]);
  });
  const twins = [["", "yes", ""], ["", "no", ""], ["", "yes", ""], ["", "no", ""]];
  it.each([["an equal text", 0, "x"], ["a blank", 1, "x"]])("typing over %s in a row without a text, after another such row was edited", async (_, col, typed) => {
    await open(grid(twins));
    setCellSel({ gridId: g(), surfaceId: surface, row: 3, col });
    outside(grid([["", "maybe", ""], ...twins.slice(1)]));
    press(typed);
    expect(rows()[3][col]).toBe("x");
    expect(rows()[0]).toEqual(["maybe", ""]);
    expect(messages()).toEqual([]);
  });
  it("and one in the edited row itself: refused", async () => {
    await open(grid(twins));
    setCellSel({ gridId: g(), surfaceId: surface, row: 0, col: 1 });
    outside(grid([["", "maybe", ""], ...twins.slice(1)]));
    press("x");
    expect(rows()[0]).toEqual(["maybe", ""]);
    expect(messages()).toEqual(refused);
  });
  it("typing over a blank after a column came, in rows known by another cell", async () => {
    await open(grid(blank));
    setCellSel({ gridId: g(), surfaceId: surface, row: 1, col: 1 });
    outside(grid(blank.map(([row, ...cells], i) => [row, `n${i}`, ...cells])));
    press("x");
    expect(rows()).toEqual([["n0", "a1", "", "x"], ["n1", "a2", "x", "x"]]);
    expect(messages()).toEqual([]);
  });
  it("Delete column after an edit in another column of a row whose twins it also crosses", async () => {
    const all = [["", "a1", "v", "yes"], ["", "p", "v", "yes"], ["", "p", "v", "yes"]];
    await deleteColumn(all, [["", "a1", "v", "no"], ...all.slice(1)]);
    expect(rows()).toEqual([["a1", "no"], ["p", "yes"], ["p", "yes"]]);
    expect(messages()).not.toContain(refused[0]);
  });
  it("a blank came into the row, or the row changed: refused", async () => {
    for (const row of [["", "a1", "", "", "x"], ["", "a1 phone", "", "x"]]) {
      dispose(); resetStore(); setToasts([]); core?.graph.free(); await deleteColumn(blank, [row, blank[1]]);
      expect(rows()[0]).toEqual(row.slice(1));
      expect(messages()).toEqual(refused);
    }
  });
  const four = [["", "red", "yes"], ["", "blue", "yes"], ["", "red", "no"], ["", "blue", "no"]];
  it.each<[string, () => unknown]>([["typing", () => press("x")], ["Enter", () => press("Enter")], ["paste", () => paste("pasted")], ["Delete", () => press("Delete")]])(
    "%s on a repeated cell, its row swapped with one that has the same cell beside another: refused", async (_, run) => {
      await open(grid(four));
      setCellSel({ gridId: g(), surfaceId: surface, row: 0, col: 1 });
      outside(grid([four[1], four[0], four[2], four[3]]));
      const before = JSON.stringify(doc.byId);
      run();
      expect(JSON.stringify(doc.byId)).toBe(before);
      expect(messages()).toEqual(refused);
      expect(editingId()).toBeNull();
    });
  it("Delete on a whole row of equal cells, the grid renamed and made wider by another row: refused", async () => {
    await open(grid([["", "yes", "yes"], ["r2", "a2", "b2"]]));
    setCellSel({ kind: "range", gridId: g(), surfaceId: surface, anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } } as never);
    outside(grid([["", "yes", "yes"], ["r2", "a2", "b2", "c2"]]).replace("- g", "- g phone"));
    press("Delete");
    expect(rows()).toEqual([["yes", "yes"], ["a2", "b2", "c2"]]);
    expect(messages()).toEqual(refused);
  });
});

describe("with no outside change, or only the user's own", () => {
  it("what the user did between the choice and the command never refuses", async () => {
    await open(grid([["r1", "a1", "b1"], ["r2", "a2"]]));
    outside(grid([["r0", "a0", "b0"], ["r1", "a1", "b1"], ["r2", "a2"]]));
    range("a1", "a2");
    extendCellSelectionTo(g(), { row: 2, col: 1 }, surface);
    outside(grid([["r1", "a1", "b1"], ["r2", "a2"]]));
    setRaw(doc.byId[doc.byId[g()].children[0]].children[0], "typed");
    press("r", { ctrlKey: true });
    expect(rows()).toEqual([["typed", "typed"], ["a2", "a2"]]);
    press("d", { ctrlKey: true });
    expect(rows()).toEqual([["typed", "typed"], ["typed", "typed"]]);
    expect(messages()).toEqual([]);
  });
});

describe("a change of the text above the cells, or in another page", () => {
  afterEach(() => { heading = ""; blankRows = false; });
  const under = (name: string, text: string) => { heading = name; return `- ${name}\n${text.replace(/^(?=.)/gm, "\t")}`; };
  const equal = [["r1", "yes", "", "yes"], ["r2", "yes", "", "yes"], ["r3", "yes"]];
  const texts: [string, () => string, () => string][] = [
    ["the heading is renamed", () => under("H", grid(equal)), () => under("H phone", grid(equal))],
    ["the grid's title is renamed", () => grid(equal), () => grid(equal).replace("- g", "- g phone")],
    ["a column width is changed", () => grid(equal, "  tine.col-widths:: 0=90\n"), () => grid(equal, "  tine.col-widths:: 0=140\n")],
    ["a total is changed", () => grid(equal, "  tine.col-aggregates:: 1=count\n"), () => grid(equal, "  tine.col-aggregates:: 1=sum\n")]];
  const commands: [string, () => unknown, string | null][] = [["Delete", () => press("Delete"), ""], ["typing", () => press("x"), "x"], ["Enter", () => press("Enter"), null], ["paste", () => paste("pasted"), "pasted"]];
  describe.each([false, true])("rows without a text: %s", blank => {
    beforeEach(() => { blankRows = blank; });
    // Under a grid whose own text changed, nothing tells such rows of equal cells from others.
    const refuses = (change: string) => blank && change !== "the heading is renamed";
    it.each(texts.flatMap(text => commands.flatMap(command => ([["an equal cell", 1, 0], ["a blank cell", 1, 1], ["an empty position", 2, 2]] as const).map(place => [text[0], command[0], place[0], text[1], text[2], command[1], command[2], place[1], place[2]] as const))))(
      `%s: %s on %s acts${blank ? ", or is refused when the grid's own text changed" : ""}`, async (change, name, place, before, after, run, text, row, col) => {
        await open(before());
        setCellSel({ gridId: g(), surfaceId: surface, row, col });
        outside(after());
        const expected = rows(), nothing = name === "Delete" && place === "an empty position", told = refuses(change) && !nothing;
        if (text !== null && !nothing && !told) { while (expected[row].length <= col) expected[row].push(""); expected[row][col] = text; }
        run();
        expect(rows(), place).toEqual(expected);
        if (told) expect(editingId()).toBeNull();
        else if (name === "Enter" && place !== "an empty position") expect(editingId()).toBe(doc.byId[doc.byId[g()].children[row]].children[col]);
        expect(messages()).toEqual(told ? refused : []);
      });
    it.each(texts)(`%s: Delete column acts${blank ? ", or is refused when the grid's own text changed" : ""}`, async (change, before, after) => {
      await open(before());
      mount(() => <ContextMenu />);
      const row = doc.byId[g()].children[0];
      openSheetCellContextMenu(1, 1, doc.byId[row].children[1], { rowId: row, column: true }, "main");
      outside(after());
      [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent === t("context-menu-ui-delete-column"))!.click();
      expect(rows()).toEqual(refuses(change) ? equal.map(([, ...cells]) => cells) : [["yes", "yes"], ["yes", "yes"], ["yes"]]);
      expect(messages().filter(text => text === refused[0])).toEqual(refuses(change) ? refused : []);
    });
    it.each<[string, [string, string], "undo" | "redo", [string, string], string]>([
      ["whole row 1", ["c1", "c3"], "undo", ["a1", "b1"], "refused"], ["whole rows 1 and 2", ["c1", "c3"], "undo", ["a1", "b2"], "refused"],
      ["whole column a", ["a3", "c3"], "undo", ["a1", "a2"], "refused"], ["whole column a, a row back above it", ["a1", "c1"], "undo", ["a2", "a3"], "refused"],
      ["a part of row 1 that is made whole", ["c1", "c3"], "redo", ["a1", "b1"], "cleared"], ["a part of column a that is made whole", ["a3", "c3"], "redo", ["a1", "a2"], "cleared"],
    ])("%s, then the user's own undo or redo after another page changed: Delete takes nothing outside the selection", async (_, gone, step, chosen, result) => {
      await open(grid(three));
      const other = await corePage("pages/Q.md", "- q\n");
      try {
        loadRoutedPage(other.read() as never);
        range(...gone); press("Delete");
        if (step === "redo") undo();
        range(...chosen);
        reloadPage(other.outside("- q phone\n") as never);
        (step === "undo" ? undo : redo)();
        setToasts([]);
        const before = rows(), selected = cellSel();
        expect(selected).not.toBeNull();
        press("Delete");
        expect(rows()).toEqual(result === "refused" ? before : before.map(row => row.map(text => chosen[0] <= text && text <= chosen[1] && (chosen[0][1] === chosen[1][1] ? text[1] === "1" : text[0] === "a") ? "" : text)));
        expect(messages()).toEqual(result === "refused" ? refused : []);
      } finally { other.graph.free(); }
    });
  });
});

it.each<[string, () => void, [string, string], string]>([
  ["a line between rows", () => setCellSel(rowSeamSel(g(), 1, 0, surface)), ["a1", "c1"], "Enter"],
  ["a line between columns", () => setCellSel(colSeamSel(g(), 1, 0, surface)), ["a1", "a4"], "x"],
  ["an empty position", () => setCellSel({ gridId: g(), surfaceId: surface, row: 1, col: 1 }), ["a1", "a4"], "x"],
])("%s, moved by the user's own undo after another page changed: nothing changes and the user is told", async (_, choose, gone, key) => {
  await open(grid([["r1", "a1", "b1", "c1"], ["r2", "a2", "b2", "c2"], ["r3", "a3"], ["r4", "a4", "b4", "c4"]]));
  const other = await corePage("pages/Q.md", "- q\n");
  try {
    loadRoutedPage(other.read() as never);
    range(...gone); press("Delete");
    choose();
    reloadPage(other.outside("- q phone\n") as never);
    undo(); setToasts([]);
    const before = JSON.stringify(rows());
    press(key);
    expect(JSON.stringify(rows())).toBe(before);
    expect(messages()).toEqual(refused);
  } finally { other.graph.free(); }
});

describe("a column is its cells", () => {
  const four = [["r1", "a1", "b1", "c1", "d1"], ["r2"], ["r3", "a3", "b3", "c3", "d3"]], two = [four[0], four[2]];
  const swapped = [["r1", "a1", "c1", "b1", "d1"], four[1], four[2]], pushed = [["r1", "n", "a1", "b1", "c1", "d1"], two[1]];
  const commands: [string, () => unknown, string][] = [["typing", () => press("x"), "x"], ["Enter", () => press("Enter"), ""], ["paste", () => paste("pasted"), "pasted"]];
  const nothing = (run: () => unknown) => {
    const before = JSON.stringify(doc.byId);
    run();
    expect(JSON.stringify(doc.byId)).toBe(before);
    expect(messages()).toEqual(refused);
    expect(cellSel()).toBeNull();
  };
  it.each(commands)("%s at an empty position, two cells of its column no more in one column: nothing changes and the user is told", async (_, run) => {
    await open(grid(four));
    setCellSel({ gridId: g(), surfaceId: surface, row: 1, col: 1 });
    outside(grid(swapped));
    nothing(run);
  });
  it.each([["typing", "x"], ["Enter", "Enter"], ["Delete", "Delete"]])("%s at a line between columns, a cell put before them in another row only: nothing changes and the user is told", async (_, key) => {
    await open(grid(two));
    setCellSel(colSeamSel(g(), 2, 1, surface));
    outside(grid(pushed));
    nothing(() => press(key));
  });
  it("fill over an empty position inside a range, its column no more one: nothing changes and the user is told", async () => {
    await open(grid([["r1", "a1", "b1", "c1", "d1"], ["r2", "a2"], ["r3", "a3", "b3", "c3", "d3"]]));
    setCellSel({ kind: "range", gridId: g(), surfaceId: surface, anchor: { row: 1, col: 0 }, focus: { row: 1, col: 3 } } as never);
    outside(grid([["r1", "a1", "c1", "b1", "d1"], ["r2", "a2"], ["r3", "a3", "b3", "c3", "d3"]]));
    nothing(() => press("r", { ctrlKey: true }));
  });
  it("its width and total, too", async () => {
    await open(grid(four));
    const column = chosenColumn(g(), 1);
    outside(grid(swapped));
    expect(column.at()).toBeNull();
    expect(column.take()).toBeNull();
    expect(messages()).toEqual(refused);
  });
  const insert = four.map(([row, ...cells]) => cells.length ? [row, "n", ...cells] : [row]), remove = four.map(([row, , ...cells]) => [row, ...cells]);
  it.each([["put in", insert, 2], ["taken out", remove, 0]] as const)("the same column %s in every row: typing, Enter, paste, width and total act in the chosen column", async (_, after, to) => {
    for (const [name, run, text] of commands) {
      dispose(); resetStore(); setToasts([]); core?.graph.free(); await open(grid(four));
      setCellSel({ gridId: g(), surfaceId: surface, row: 1, col: 1 });
      const column = chosenColumn(g(), 1);
      outside(grid(after));
      expect(column.take(), name).toBe(to);
      const expected = rows();
      if (text) expected[1] = [...Array<string>(to).fill(""), text];
      expect(cellSel(), name).toMatchObject({ row: 1, col: to });
      run();
      expect(rows(), name).toEqual(expected);
      expect(messages(), name).toEqual([]);
      endEdit("blur"); clearCellSelection();
    }
  });
});

describe("the rows of a table", () => {
  const table = (...all: string[]) => `- g\n  tine.view:: table\n` + all.map(row => `\t- ${row}\n\t  owner:: ${row} owner\n`).join("");
  const shown = async () => {
    core = await corePage("pages/P.md", table("one", "two")); loadRoutedPage(core.read() as never); surface = "main";
    mount(() => <SurfaceContext.Provider value="main"><SheetTable ownerId={g()} rowSource="children" /></SurfaceContext.Provider>);
    await Promise.resolve();
    const body = [...document.querySelectorAll<HTMLElement>(".sheet-cell[data-row='1']")].find(each => each.dataset.sheetColumnId?.startsWith("prop:"))!;
    setCellSel({ gridId: g(), surfaceId: "main", rowId: body.dataset.sheetRowId, columnId: body.dataset.sheetColumnId, row: 1, col: Number(body.dataset.col) });
  };
  it("typing over a property acts on the row chosen, after a row came above", async () => {
    await shown();
    outside(table("zero", "one", "two"));
    press("x");
    const input = document.querySelector<HTMLInputElement>(".sheet-cell input");
    expect(input?.closest<HTMLElement>(".sheet-cell")?.dataset.row).toBe("2");
    expect(messages()).toEqual([]);
  });
  it("and of a query's answer: a rewritten row is refused, one that only moved is typed in", async () => {
    for (const [after, taken] of [["- new\n- TODO x\n  owner:: me\n", true], ["- TODO x\n  owner:: phone\n", false]] as const) {
      dispose(); resetStore(); setToasts([]); core?.graph.free();
      core = await corePage("pages/P.md", "- TODO x\n  owner:: me\n"); loadRoutedPage(core.read() as never);
      const groups = await answerRead(async () => [{ page: "P", kind: "page" as const, path: "pages/P.md", blocks: core!.read().blocks }]);
      mount(() => <SurfaceContext.Provider value="main"><SheetTable ownerId={g()} rowSource="query" groups={groups} /></SurfaceContext.Provider>);
      await Promise.resolve();
      const body = [...document.querySelectorAll<HTMLElement>(".sheet-cell[data-row='0']")].find(each => each.dataset.sheetColumnId === "prop:owner")!;
      setCellSel({ gridId: g(), surfaceId: "main", rowId: body.dataset.sheetRowId, columnId: "prop:owner", row: 0, col: Number(body.dataset.col) });
      outside(after);
      press("x");
      expect(!!document.querySelector(".sheet-cell input"), after).toBe(taken);
      expect(messages()).toEqual(taken ? [] : refused);
    }
  });
  it.each([["unchanged", "- TODO x\n  owner:: me\n", true], ["rewritten", "- TODO x\n  owner:: phone\n", false]] as const)("of a query's answer, chosen before its page was loaded, which then comes %s", async (_, text, taken) => {
    const sheet = await corePage("pages/Q.md", "- q\n");
    core = await corePage("pages/P.md", "- TODO x\n  owner:: me\n");
    try {
      loadRoutedPage(sheet.read() as never);
      const owner = loadedPage("Q")!.roots[0], groups = await answerRead(async () => [{ page: "P", kind: "page" as const, path: "pages/P.md", blocks: core!.read().blocks }]);
      mount(() => <SurfaceContext.Provider value="main"><SheetTable ownerId={owner} rowSource="query" groups={groups} /></SurfaceContext.Provider>);
      await Promise.resolve();
      const body = [...document.querySelectorAll<HTMLElement>(".sheet-cell[data-row='0']")].find(each => each.dataset.sheetColumnId === "prop:owner")!;
      setCellSel({ gridId: owner, surfaceId: "main", rowId: body.dataset.sheetRowId, columnId: "prop:owner", row: 0, col: Number(body.dataset.col) });
      loadRoutedPage((taken ? core.read() : core.outside(text)) as never);
      expect(loadedPage("P")).toBeTruthy();
      press("x");
      expect(!!document.querySelector(".sheet-cell input")).toBe(taken);
      expect(messages()).toEqual(taken ? [] : refused);
    } finally { sheet.graph.free(); }
  });
  it.each([["unchanged", "you"], ["rewritten", "phone"]])("a card of a query's board, chosen before its page was loaded, which then comes %s: moved with the keyboard, or refused", async (_, comes) => {
    const text = (owner: string) => `- TODO x\n  owner:: ${owner}\n- TODO y\n  owner:: zoe\n`, sheet = await corePage("pages/Q.md", "- q\n  tine.view:: board\n  tine.group-by:: prop:owner\n");
    core = await corePage("pages/P.md", text("you"));
    try {
      loadRoutedPage(sheet.read() as never);
      const owner = loadedPage("Q")!.roots[0], groups = await answerRead(async () => [{ page: "P", kind: "page" as const, path: "pages/P.md", blocks: core!.read().blocks }]);
      mount(() => <SurfaceContext.Provider value="main"><SheetBoard ownerId={owner} rowSource="query" groups={groups} groupBy="prop:owner" /></SurfaceContext.Provider>);
      await Promise.resolve();
      const column = [...document.querySelectorAll<HTMLElement>("[data-board-column-id]")].find(each => each.querySelector(".sheet-board-card")?.textContent!.includes("x"))!;
      const rowId = formulaRowKey({ id: core.read().blocks[0].id, page: "P", kind: "page" }), columnId = column.dataset.boardColumnId, col = Number(column.dataset.boardCol);
      setCellSel({ gridId: owner, surfaceId: "main", rowId, columnId, row: 0, col });
      loadRoutedPage((comes === "you" ? core.read() : core.outside(text(comes))) as never);
      press("ArrowRight", { ctrlKey: true });
      expect(doc.byId[loadedPage("P")!.roots[0]].raw).toBe(`TODO x\nowner:: ${comes === "you" ? "zoe" : comes}`);
      expect(messages()).toEqual(comes === "you" ? [] : refused);
    } finally { sheet.graph.free(); }
  });
  it.each([["rewritten", table("one", "two").replace("two owner", "phone")], ["gone", table("one")]])("the row %s: nothing changes, the user is told", async (_, after) => {
    await shown();
    outside(after);
    press("x");
    expect(document.querySelector(".sheet-cell input")).toBeNull();
    expect(messages()).toEqual(refused);
    expect(cellSel()).toBeNull();
  });
});

it("a drag begun before a row came above takes the cells under it", async () => {
  await open(grid(three));
  cell("a1");
  outside(grid(with0));
  extendCellSelectionTo(g(), at("b2"), surface);
  expect(cellSel()).toMatchObject({ kind: "range", anchor: at("a1"), focus: at("b2") });
});
