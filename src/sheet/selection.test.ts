import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { editingId, startEditing, endEdit } from "../document/editorController";
import { resetStore } from "../document";
import { cellSel, cellIsSelected, cellIsInRange, cellIsInLegacyRange, hasSelection, isSelected, selectBlock, topSelected } from "../actions";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { initParser } from "../text/parse";
import { createRoot, createComputed } from "solid-js";
import {
  colSeamSel,
  extendCellSelectionTo,
  handleCellSelectionKey,
  lastCellFor,
  registerSheetViewAdapter,
  resetCellSelectionForTests,
  rowSeamSel,
  setCellSel,
  cellBlockId,
  sheetView,
  aggregateFooterPinned, setAggregateFooterPinned, emptyTagColumnsForBoard, addEmptyTagColumn,
} from "./selection";

beforeAll(() => initParser());

beforeEach(() => {
  resetCellSelectionForTests();
});

afterEach(() => {
  resetCellSelectionForTests();
  resetStore();
  endEdit("blur");
});

function page(roots: string[]): FeedPage {
  return {
    name: "Sheet",
    kind: "page",
    title: "Sheet",
    preBlock: null,
    roots,
    format: "md",
    readOnly: false,
    guide: false, ...pageNow(),
  };
}

function node(id: string, raw: string, parent: string | null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

function loadGrid() {
  setDoc({
    byId: {
      grid: node("grid", "Grid\ntine.view:: grid", null, ["r1", "r2"]),
      r1: node("r1", "", "grid", ["c1", "c2"]),
      c1: node("c1", "A", "r1"),
      c2: node("c2", "B", "r1"),
      r2: node("r2", "", "grid", ["c3", "c4"]),
      c3: node("c3", "C", "r2"),
      c4: node("c4", "D", "r2"),
    },
    pages: [page(["grid"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

function loadNestedGrid() {
  setDoc({
    byId: {
      outer: node("outer", "Outer\ntine.view:: grid", null, ["outer-row"]),
      "outer-row": node("outer-row", "", "outer", ["host"]),
      host: node("host", "Host\ntine.view:: grid", "outer-row", ["inner-row"]),
      "inner-row": node("inner-row", "", "host", ["inner-cell"]),
      "inner-cell": node("inner-cell", "Inner", "inner-row"),
    },
    pages: [page(["outer"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

function press(key: string, init: Partial<KeyboardEvent> = {}) {
  const event = {
    key,
    code: init.code ?? (key === " " ? "Space" : key.startsWith("Arrow") ? key : ""),
    shiftKey: init.shiftKey ?? false,
    ctrlKey: init.ctrlKey ?? false,
    metaKey: init.metaKey ?? false,
    altKey: init.altKey ?? false,
    isComposing: false,
  } as KeyboardEvent;
  expect(handleCellSelectionKey(event)).toBe(true);
}

/** Keys act on a drawn sheet only, so the grids of a key test have a view on "main". */
const drawGrid = (gridId: string) => registerSheetViewAdapter(gridId, { bounds: () => sheetView(gridId, "not drawn").bounds() }, "main");

describe("cell selection state", () => {
  let undraw: (() => void)[] = [];
  beforeEach(() => { undraw = ["grid", "outer", "host"].map(drawGrid); });
  afterEach(() => { for (const stop of undraw) stop(); });

  it("a graph switch clears the cell selection, block selection and grid memory", () => {
    loadGrid();
    selectBlock("grid");
    expect(topSelected()).toEqual(["grid"]);
    setCellSel({ gridId: "grid", row: 0, col: 1, surfaceId: "S" });
    setAggregateFooterPinned("grid", true);
    addEmptyTagColumn("grid", "t");
    expect([hasSelection(), lastCellFor("grid", "S")]).toEqual([false, { row: 0, col: 1 }]);
    resetStore();
    expect(cellSel()).toBeNull();
    expect(hasSelection()).toBe(false);
    expect(lastCellFor("grid", "S")).toBeNull();
    expect(aggregateFooterPinned("grid")).toBe(false);
    expect(emptyTagColumnsForBoard("grid")).toEqual([]);
  });

  it.each([8, 32])("sheet operations leave %i unrelated owners asleep", size => {
    let selections = 0, footers = 0, columns = 0;
    const selected: (string | undefined)[] = [], pinned: boolean[] = [], tags: string[][] = [];
    const dispose = createRoot(dispose => {
      for (let i = 0; i < size; i++) {
        createComputed(() => { cellSel(`other${i}`); selections++; });
        createComputed(() => { aggregateFooterPinned(`other${i}`); footers++; });
        createComputed(() => { emptyTagColumnsForBoard(`other${i}`); columns++; });
      }
      createComputed(() => selected.push(cellSel("own")?.gridId));
      createComputed(() => pinned.push(aggregateFooterPinned("own")));
      createComputed(() => tags.push([...emptyTagColumnsForBoard("own")]));
      return dispose;
    });
    try {
      selections = footers = columns = 0;
      setCellSel({ gridId: "own", surfaceId: "main", row: 0, col: 0 });
      setAggregateFooterPinned("own", true);
      addEmptyTagColumn("own", "fresh");
      expect({ selections, footers, columns }).toEqual({ selections: 0, footers: 0, columns: 0 });
      expect(cellSel("own")?.gridId).toBe("own");
      expect(aggregateFooterPinned("own")).toBe(true);
      expect(emptyTagColumnsForBoard("own")).toEqual(["fresh"]);
      expect(selected).toEqual([undefined, "own"]);
      expect(pinned).toEqual([false, true]);
      expect(tags).toEqual([[], ["fresh"]]);
      setCellSel({ gridId: "other0", surfaceId: "main", row: 1, col: 0 });
      expect(selected.at(-1)).toBeUndefined();
      resetCellSelectionForTests();
      expect(pinned.at(-1)).toBe(false);
      expect(tags.at(-1)).toEqual([]);
    } finally { dispose(); }
  });
  it("sets and clears the active cell while remembering the last cell per grid", () => {
    setDoc({ byId: { "outline-block": node("outline-block", "Plain", null), grid: node("grid", "Grid\ntine.view:: grid", null) }, pages: [page(["outline-block", "grid"])], feed: ["Sheet"], loaded: true });
    selectBlock("outline-block");
    expect(isSelected("outline-block")).toBe(true);

    setCellSel({ gridId: "grid-a", surfaceId: "main", row: 1, col: 2 });

    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid-a", row: 1, col: 2 });
    expect(lastCellFor("grid-a", "main")).toEqual({ row: 1, col: 2 });
    expect(isSelected("outline-block")).toBe(false);
    expect(hasSelection()).toBe(false);

    startEditing("outline-block", 0, null);
    expect(editingId()).toBe("outline-block");
    setCellSel({ gridId: "grid-b", surfaceId: "main", row: 0, col: 0 });
    expect(editingId()).toBeNull();
    setCellSel(null);

    expect(cellSel()).toBeNull();
    expect(lastCellFor("grid-a", "main")).toEqual({ row: 1, col: 2 });
    expect(lastCellFor("grid-b", "main")).toEqual({ row: 0, col: 0 });
  });

  it("outline selection clears cell selection and selects the grid root", () => {
    setDoc({ byId: { "outline-block": node("outline-block", "Plain", null), grid: node("grid", "Grid\ntine.view:: grid", null) }, pages: [page(["outline-block", "grid"])], feed: ["Sheet"], loaded: true });
    setCellSel({ gridId: "grid-a", surfaceId: "main", row: 0, col: 1 });

    selectBlock("outline-block");

    expect(cellSel()).toBeNull();
    expect(topSelected()).toEqual(["outline-block"]);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
    selectBlock("grid");
    expect(cellSel()).toBeNull();
    expect(topSelected()).toEqual(["grid"]);
    setCellSel({ gridId: "grid-a", surfaceId: "main", row: 0, col: 1 });
    selectBlock("outline-block");
    expect(isSelected("outline-block")).toBe(true);
    expect(cellSel()).toBeNull();
    expect(topSelected()).toEqual(["outline-block"]);
  });

  it("non-cell editing clears cell selection, while sheet-cell editing keeps it", () => {
    setCellSel({ gridId: "grid-a", surfaceId: "main", row: 0, col: 1 });
    startEditing("cell-block", 0, "sheet:main:grid-a:0:1");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid-a", row: 0, col: 1 });

    startEditing("outline-block", 0, null);
    expect(cellSel()).toBeNull();
  });

  it("an edit that starts clears the block selection, under any owner", () => {
    loadGrid();
    for (const owner of [null, "sheet:grid:0:0", "query:q1"]) {
      selectBlock("grid");
      expect(hasSelection()).toBe(true);
      startEditing("c1", 0, owner);
      expect(hasSelection()).toBe(false);
      endEdit("blur");
    }
  });

  it("Shift+Arrow promotes a cell to a range and Escape collapses to the anchor", () => {
    loadGrid();
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });

    press("ArrowRight", { shiftKey: true });
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 0 },
      focus: { row: 0, col: 1 },
    });

    press("ArrowDown", { shiftKey: true });
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    });

    press("Escape");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
  });

  it("Shift+Arrow from a col-seam straddles the two cells it divides", () => {
    loadGrid();
    setCellSel(colSeamSel("grid", 1, 0, "main")); // seam between col 0 and col 1, row 0

    press("ArrowRight", { shiftKey: true });
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 0 },
      focus: { row: 0, col: 1 },
    });

    setCellSel(colSeamSel("grid", 1, 0, "main"));
    press("ArrowLeft", { shiftKey: true });
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 1 },
      focus: { row: 0, col: 0 },
    });
  });

  it("Shift+Arrow from a row-seam straddles perpendicular, extends along parallel", () => {
    loadGrid();
    setCellSel(rowSeamSel("grid", 1, 0, "main")); // seam between row 0 and row 1, col 0

    press("ArrowDown", { shiftKey: true });
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 0 },
    });

    setCellSel(rowSeamSel("grid", 1, 0, "main"));
    press("ArrowRight", { shiftKey: true }); // parallel: resolve to the cell on the seam, extend along
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 1, col: 0 },
      focus: { row: 1, col: 1 },
    });
  });

  it("Delete on full-row/full-col selection removes structure; on a partial selection clears contents", () => {
    loadGrid(); // 2×2: A,B / C,D
    // Full row (Shift+Space selects the whole row as a range) → Delete removes it.
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    press(" ", { shiftKey: true });
    press("Backspace");
    expect(doc.byId.grid.children).toHaveLength(1);
    expect(doc.byId[doc.byId.grid.children[0]].children.map((id) => doc.byId[id].raw)).toEqual(["C", "D"]);

    loadGrid();
    // Full column (Ctrl+Space) → Delete removes it.
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    press(" ", { ctrlKey: true });
    press("Delete");
    expect(doc.byId[doc.byId.grid.children[0]].children.map((id) => doc.byId[id].raw)).toEqual(["B"]);
    expect(doc.byId[doc.byId.grid.children[1]].children.map((id) => doc.byId[id].raw)).toEqual(["D"]);

    loadGrid();
    // A lone cell clears contents, never removes structure.
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    press("Backspace");
    expect(doc.byId.grid.children).toHaveLength(2);
    expect(doc.byId.c1.raw).toBe("");
    expect(doc.byId.c2.raw).toBe("B");
  });

  it("mouse range helpers use the same range anchor/focus model as Shift+Arrow", () => {
    loadGrid();
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });

    expect(extendCellSelectionTo("grid", { row: 1, col: 0 }, "main")).toBe(true);
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 1 },
      focus: { row: 1, col: 0 },
    });

    expect(extendCellSelectionTo("grid", { row: 1, col: 1 }, "main")).toBe(true);
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 1 },
      focus: { row: 1, col: 1 },
    });
  });

  it("seam selections carry the cell anchor used for movement and insertion", () => {
    loadGrid();
    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 0 });

    press("ArrowRight");
    expect(cellSel()).toEqual(colSeamSel("grid", 1, 1, "main"));

    press("ArrowUp");
    expect(cellSel()).toEqual(colSeamSel("grid", 1, 0, "main"));

    press("ArrowRight");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });

    press("ArrowDown");
    expect(cellSel()).toEqual(rowSeamSel("grid", 1, 1, "main"));
  });

  it("walks the grid seam ladder with visible boundary seams", () => {
    loadGrid();
    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 1 });

    press("ArrowLeft");
    expect(cellSel()).toEqual(colSeamSel("grid", 1, 1, "main"));

    press("ArrowLeft");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 1, col: 0 });

    press("ArrowLeft");
    expect(cellSel()).toEqual(colSeamSel("grid", 0, 1, "main"));

    press("ArrowLeft");
    expect(cellSel()).toEqual(colSeamSel("grid", 0, 1, "main"));

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
    press("ArrowRight");
    expect(cellSel()).toEqual(colSeamSel("grid", 2, 0, "main"));
    press("ArrowRight");
    expect(cellSel()).toEqual(colSeamSel("grid", 2, 0, "main"));

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    press("ArrowUp");
    expect(cellSel()).toEqual(rowSeamSel("grid", 0, 0, "main"));
    press("ArrowUp");
    expect(cellSel()).toEqual(rowSeamSel("grid", 0, 0, "main"));

    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 0 });
    press("ArrowDown");
    expect(cellSel()).toEqual(rowSeamSel("grid", 2, 0, "main"));
    press("ArrowDown");
    expect(cellSel()).toEqual(rowSeamSel("grid", 2, 0, "main"));
  });

  it("Escape from a nested grid cell walks up to the containing outer cell, then to outline selection", () => {
    loadNestedGrid();
    setCellSel({ gridId: "host", surfaceId: "main", row: 0, col: 0 });

    press("Escape");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "outer", row: 0, col: 0 });

    press("Escape");
    expect(cellSel()).toBeNull();
    expect(isSelected("outer")).toBe(true);
  });

  it("only the current adapter can reveal a column seam before removal", ({ onTestFinished }) => {
    loadNestedGrid();
    const seam = colSeamSel("host", 0, 0, "main");
    const bounds = () => doc.byId["inner-row"].children.length ? { rows: 1, cols: 1 } : { rows: 0, cols: 0 };
    const revealed: string[] = [];
    onTestFinished(registerSheetViewAdapter("host", {
      bounds,
      reveal: sel => revealed.push(sel.kind),
    }, "main"));
    setCellSel(seam);
    expect(revealed).toEqual(["col-seam"]);

    // C2723: a synthetic same-key adapter without reveal replaces the immediate callback too.
    onTestFinished(registerSheetViewAdapter("host", { bounds }, "main"));
    setCellSel(seam);
    expect(revealed).toEqual(["col-seam"]);
    press("Delete");
    expect(doc.byId["inner-row"].children).toEqual([]);
    expect(cellSel()).toBeNull();
    expect(topSelected()).toEqual(["host"]);
    expect(hasSelection()).toBe(true);
    expect(isSelected("host")).toBe(true);
  });

  it("Escape from nested grid seams walks up to the containing outer cell", () => {
    loadNestedGrid();

    setCellSel(colSeamSel("host", 0, 0, "main"));
    press("Escape");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "outer", row: 0, col: 0 });

    setCellSel(rowSeamSel("host", 0, 0, "main"));
    press("Escape");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "outer", row: 0, col: 0 });
  });

  it("selects full rows, columns, and the whole grid from cell mode", () => {
    loadGrid();
    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 0 });

    press(" ", { code: "Space", shiftKey: true });
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 1, col: 0 },
      focus: { row: 1, col: 1 },
    });

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
    press(" ", { code: "Space", ctrlKey: true });
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 1 },
      focus: { row: 1, col: 1 },
    });

    press("a", { ctrlKey: true });
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    });
  });
});

it("isolates cell focus and range highlights by surface", () => {
  setCellSel({ gridId: "g", surfaceId: "surface", row: 1, col: 2 });
  expect(cellIsSelected("g", 1, 2, "surface")).toBe(true);
  expect(cellIsSelected("g", 1, 2, "other")).toBe(false);
  expect(cellIsInLegacyRange("g", 1, 2, "surface")).toBe(false);
  expect(cellIsInRange("g", 1, 2, "surface")).toBe(true);
  expect(cellIsInRange("g", 1, 2, "other")).toBe(false);
  setCellSel({ kind: "range", gridId: "g", surfaceId: "surface", anchor: { row: 3, col: 4 }, focus: { row: 1, col: 2 } });
  expect(cellIsSelected("g", 1, 2, "surface")).toBe(true);
  expect(cellIsSelected("g", 3, 4, "surface")).toBe(false);
  expect(cellIsSelected("g", 1, 2, "other")).toBe(false);
  expect(cellIsInLegacyRange("g", 2, 3, "surface")).toBe(true);
  expect(cellIsInLegacyRange("g", 4, 3, "surface")).toBe(false);
  expect(cellIsInLegacyRange("g", 2, 3, "other")).toBe(false);
  expect(cellIsInRange("g", 2, 3, "surface")).toBe(true);
  expect(cellIsInRange("g", 2, 3, "other")).toBe(false);
});

describe("sheetView: bounds and cells of a selected occurrence", () => {
  it("reads an unmounted ragged grid by position, with holes and an empty row", () => {
    loadGrid();
    setDoc("byId", "r1", "children", ["c1", "c2", "c3"]);
    setDoc("byId", "r2", "children", []);
    const view = sheetView("grid", "main");
    expect(view.bounds()).toEqual({ rows: 2, cols: 3 });
    expect(view.blockIdAt(0, 2)).toBe("c3");
    for (const [row, col] of [[1, 0], [0, 3], [2, 0], [-1, 0], [0, -1]]) expect(view.blockIdAt(row, col)).toBeNull();
  });

  it("gives an empty grid no columns and a grid of empty rows one", () => {
    loadGrid();
    setDoc("byId", "r1", "children", []);
    setDoc("byId", "r2", "children", []);
    expect(sheetView("grid", "main").bounds()).toEqual({ rows: 2, cols: 1 });
    setDoc("byId", "grid", "children", []);
    expect(sheetView("grid", "main").bounds()).toEqual({ rows: 0, cols: 0 });
  });

  it("takes a mounted view's miss as final, on its own surface only", ({ onTestFinished }) => {
    loadGrid();
    onTestFinished(registerSheetViewAdapter("grid", {
      bounds: () => ({ rows: 1, cols: 1 }),
      blockIdAt: () => null,
    }, "main"));
    expect(sheetView("grid", "main").bounds()).toEqual({ rows: 1, cols: 1 });
    expect(cellBlockId({ gridId: "grid", surfaceId: "main", row: 0, col: 0 })).toBeNull();
    expect(cellBlockId({ gridId: "grid", surfaceId: "side", row: 0, col: 0 })).toBe("c1");
  });
});

describe("ragged board selection work counters and degenerate boards", () => {
  function mountRaggedAdapter(heights: number[]) {
    const cards = heights.map((h, c) => Array.from({ length: h }, (_, r) => `c${c}r${r}`));
    let columnRowsCalls = 0;
    let blockWrites = 0;
    setDoc({
      byId: {
        above: node("above", "Above", null),
        board: node("board", "Board\ntine.view:: board", null),
        below: node("below", "Below", null),
      },
      pages: [page(["above", "board", "below"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const dispose = registerSheetViewAdapter("board", {
      bounds: () => ({
        cols: cards.length,
        columnRows: (col: number) => {
          columnRowsCalls++;
          return cards[col]?.length ?? 0;
        },
      }),
      rowIdAt: (row, col = 0) => cards[col]?.[row] ?? null,
      columnIdAt: (_row, col) => (col >= 0 && col < cards.length ? `col-${col}` : null),
      activate: (sel) => {
        const id = sel.rowId ?? cards[sel.col]?.[sel.row];
        return !id;
      },
      moveWithMod: (sel, dir) => {
        const targetCol = dir === "left" ? sel.col - 1 : sel.col + 1;
        const id = sel.rowId ?? cards[sel.col]?.[sel.row];
        if (!id) {
          setCellSel(null);
          return true;
        }
        if (targetCol < 0 || targetCol >= cards.length) return true;
        const idx = cards[sel.col].indexOf(id);
        if (idx >= 0) {
          cards[sel.col].splice(idx, 1);
          cards[targetCol].push(id);
          blockWrites++;
          setCellSel({ gridId: "board", surfaceId: "main", row: cards[targetCol].length - 1, col: targetCol, rowId: id, columnId: `col-${targetCol}` });
        }
        return true;
      },
    }, "main");
    const resetCounters = () => { columnRowsCalls = 0; blockWrites = 0; };
    const counters = () => ({ columnRowsCalls, blockWrites });
    return { dispose, resetCounters, counters };
  }

  function fire(key: string, init: Partial<KeyboardEvent> = {}): boolean {
    return handleCellSelectionKey({
      key,
      code: init.code ?? (key === " " ? "Space" : key.startsWith("Arrow") ? key : key === "Tab" ? "Tab" : ""),
      shiftKey: init.shiftKey ?? false,
      ctrlKey: init.ctrlKey ?? false,
      metaKey: init.metaKey ?? false,
      altKey: init.altKey ?? false,
      isComposing: false,
    } as KeyboardEvent);
  }

  it.each(["forward", "reverse"] as const)("bounds columnRows and block writes per key (%s order)", (order) => {
    const cases: { name: string; heights: number[]; start: () => void; key: string; init?: Partial<KeyboardEvent>; maxColCalls: number; expectedWrites: number }[] = [
      { name: "Up at row 0", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0, rowId: "c0r0" }), key: "ArrowUp", maxColCalls: 0, expectedWrites: 0 },
      { name: "Populated Up (row > 0)", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 2, col: 0, rowId: "c0r2" }), key: "ArrowUp", maxColCalls: 1, expectedWrites: 0 },
      { name: "Short-col range Up", heights: [3, 1, 0, 2], start: () => setCellSel({ kind: "range", gridId: "board", surfaceId: "main", anchor: { row: 2, col: 0 }, focus: { row: 2, col: 1 } }), key: "ArrowUp", maxColCalls: 1, expectedWrites: 0 },
      { name: "Empty-col range Up", heights: [3, 1, 0, 2], start: () => setCellSel({ kind: "range", gridId: "board", surfaceId: "main", anchor: { row: 2, col: 0 }, focus: { row: 2, col: 2 } }), key: "ArrowUp", maxColCalls: 4, expectedWrites: 0 },
      { name: "Populated Down", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0, rowId: "c0r0" }), key: "ArrowDown", maxColCalls: 1, expectedWrites: 0 },
      { name: "Short-col Down exit", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 1, rowId: "c1r0" }), key: "ArrowDown", maxColCalls: 1, expectedWrites: 0 },
      { name: "1-column Down", heights: [2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0, rowId: "c0r0" }), key: "ArrowDown", maxColCalls: 1, expectedWrites: 0 },
      { name: "1-column Down exit", heights: [2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 1, col: 0, rowId: "c0r1" }), key: "ArrowDown", maxColCalls: 1, expectedWrites: 0 },
      { name: "Left skipping empty", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 1, col: 3, rowId: "c3r1" }), key: "ArrowLeft", maxColCalls: 4, expectedWrites: 0 },
      { name: "Right skipping empty", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 1, rowId: "c1r0" }), key: "ArrowRight", maxColCalls: 4, expectedWrites: 0 },
      { name: "Tab row-major", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 1, rowId: "c1r0" }), key: "Tab", maxColCalls: 4, expectedWrites: 0 },
      { name: "Shift+Tab row-major", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 1, col: 3, rowId: "c3r1" }), key: "Tab", init: { shiftKey: true }, maxColCalls: 4, expectedWrites: 0 },
      { name: "Shift+Arrow", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 2, col: 0, rowId: "c0r2" }), key: "ArrowRight", init: { shiftKey: true }, maxColCalls: 4, expectedWrites: 0 },
      { name: "Ctrl+A", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0, rowId: "c0r0" }), key: "a", init: { ctrlKey: true }, maxColCalls: 4, expectedWrites: 0 },
      { name: "Shift+Space", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 1, col: 3, rowId: "c3r1" }), key: " ", init: { code: "Space", shiftKey: true }, maxColCalls: 4, expectedWrites: 0 },
      { name: "Ctrl+Space", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 1, rowId: "c1r0" }), key: " ", init: { code: "Space", ctrlKey: true }, maxColCalls: 4, expectedWrites: 0 },
      { name: "Escape ghost anchor", heights: [0, 0, 1, 2], start: () => setCellSel({ kind: "range", gridId: "board", surfaceId: "main", anchor: { row: 0, col: 0 }, focus: { row: 1, col: 3 } }), key: "Escape", maxColCalls: 4, expectedWrites: 0 },
      { name: "Escape real anchor", heights: [3, 1, 0, 2], start: () => setCellSel({ kind: "range", gridId: "board", surfaceId: "main", anchor: { row: 1, col: 0 }, focus: { row: 1, col: 1 }, anchorRowId: "c0r1", anchorColumnId: "col-0" }), key: "Escape", maxColCalls: 0, expectedWrites: 0 },
      { name: "Ctrl+Right real card into empty col", heights: [3, 1, 0, 2], start: () => setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 1, rowId: "c1r0" }), key: "ArrowRight", init: { ctrlKey: true }, maxColCalls: 0, expectedWrites: 1 },
      { name: "Ctrl+Right on ghost focus writes nothing", heights: [3, 1, 0, 2], start: () => setCellSel({ kind: "range", gridId: "board", surfaceId: "main", anchor: { row: 2, col: 0 }, focus: { row: 2, col: 2 } }), key: "ArrowRight", init: { ctrlKey: true }, maxColCalls: 0, expectedWrites: 0 },
      { name: "Enter on ghost focus writes nothing", heights: [3, 1, 0, 2], start: () => setCellSel({ kind: "range", gridId: "board", surfaceId: "main", anchor: { row: 2, col: 0 }, focus: { row: 2, col: 2 } }), key: "Enter", maxColCalls: 0, expectedWrites: 0 },
    ];
    const ordered = order === "reverse" ? [...cases].reverse() : cases;
    for (const tc of ordered) {
      const { dispose, resetCounters, counters } = mountRaggedAdapter(tc.heights);
      try {
        tc.start();
        resetCounters();
        expect(fire(tc.key, tc.init), tc.name).toBe(true);
        const { columnRowsCalls, blockWrites } = counters();
        expect(columnRowsCalls, `${tc.name} columnRows <= ${tc.maxColCalls}`).toBeLessThanOrEqual(tc.maxColCalls);
        expect(columnRowsCalls, `${tc.name} columnRows <= cols`).toBeLessThanOrEqual(tc.heights.length);
        expect(blockWrites, `${tc.name} blockWrites`).toBe(tc.expectedWrites);
      } finally {
        dispose();
        resetCellSelectionForTests();
      }
    }
  });

  it("handles degenerate all-empty boards per the state model", () => {
    const { dispose } = mountRaggedAdapter([0, 0, 0]);
    try {
      const setStale = () => setCellSel({ kind: "range", gridId: "board", surfaceId: "main", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } });

      setStale();
      expect(fire("ArrowUp")).toBe(true);
      expect(cellSel()).toBeNull();
      expect(topSelected()).toEqual(["above"]);

      setStale();
      expect(fire("ArrowDown")).toBe(true);
      expect(cellSel()).toBeNull();
      expect(topSelected()).toEqual(["below"]);

      setStale();
      expect(fire("ArrowLeft")).toBe(true);
      expect(cellSel()).toBeNull();
      expect(topSelected()).toEqual(["board"]);

      setStale();
      expect(fire("ArrowRight")).toBe(true);
      expect(cellSel()).toEqual({ kind: "range", gridId: "board", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } });

      setStale();
      expect(fire("Escape")).toBe(true);
      expect(cellSel()).toBeNull();
      expect(topSelected()).toEqual(["board"]);

      setStale();
      expect(fire("Tab")).toBe(false);
      expect(fire("ArrowRight", { shiftKey: true })).toBe(false);
      expect(fire("a", { ctrlKey: true })).toBe(false);
    } finally {
      dispose();
    }
  });
});
