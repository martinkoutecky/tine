import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { editingId, startEditing, endEdit } from "../editorController";
import { resetStore } from "../document";
import { cellSel, cellIsSelected, cellIsInRange, cellIsInLegacyRange, hasSelection, isSelected, selectBlock, topSelected } from "../actions";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { initParser } from "../render/parse";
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
    guide: false,
  };
}

function node(id: string, raw: string, parent: string | null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: "Sheet", children };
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

describe("cell selection state", () => {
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

  it("navigates ragged column bounds without ghost cells while keeping rectangular ranges", ({ onTestFinished }) => {
    setDoc({
      byId: { board: node("board", "Board\ntine.view:: board", null) },
      pages: [page(["board"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const heights = [3, 1, 0, 2];
    const ids = [["t1", "t2", "t3"], ["d1"], [], ["n1", "n2"]];
    onTestFinished(registerSheetViewAdapter("board", {
      bounds: () => ({ cols: heights.length, columnRows: (col) => heights[col] ?? 0 }),
      rowIdAt: (row, col = 0) => ids[col]?.[row] ?? null,
    }, "main"));

    // Down on bottom of shorter column exits
    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 1, rowId: "d1" });
    press("ArrowDown");
    expect(cellSel()).toBeNull();

    // Right from tall column clamps into shorter column, skips empty column, stays at right edge
    setCellSel({ gridId: "board", surfaceId: "main", row: 2, col: 0, rowId: "t3" });
    press("ArrowRight");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board", row: 0, col: 1 });
    press("ArrowRight");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board", row: 0, col: 3 });
    press("ArrowRight");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board", row: 0, col: 3 });

    // Left skips empty column, clamps, then exits past col 0
    setCellSel({ gridId: "board", surfaceId: "main", row: 1, col: 3, rowId: "n2" });
    press("ArrowLeft");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board", row: 0, col: 1 });
    press("ArrowLeft");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board", row: 0, col: 0 });
    press("ArrowLeft");
    expect(cellSel()).toBeNull();

    // Row-major Tab / Shift+Tab skip empty slots and columns
    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0, rowId: "t1" });
    const tabWalk = Array.from({ length: 7 }, () => {
      press("Tab", { code: "Tab" });
      const s = cellSel();
      return s?.kind === "cell" ? s.rowId : null;
    });
    expect(tabWalk).toEqual(["d1", "n1", "t2", "n2", "t3", "t3", "t3"]);

    setCellSel({ gridId: "board", surfaceId: "main", row: 1, col: 3, rowId: "n2" });
    const shiftTabWalk = Array.from({ length: 6 }, () => {
      press("Tab", { code: "Tab", shiftKey: true });
      const s = cellSel();
      return s?.kind === "cell" ? s.rowId : null;
    });
    expect(shiftTabWalk).toEqual(["t2", "n1", "d1", "t1", "t1", "t1"]);

    // Ranges keep rowSpan x cols rectangle (Ctrl+A, Shift+Right, Shift+Space, Ctrl+Space)
    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0, rowId: "t1" });
    press("a", { ctrlKey: true });
    expect(cellSel()).toEqual({ kind: "range", gridId: "board", anchor: { row: 0, col: 0 }, focus: { row: 2, col: 3 } });

    setCellSel({ gridId: "board", surfaceId: "main", row: 2, col: 0, rowId: "t3" });
    press("ArrowRight", { shiftKey: true });
    expect(cellSel()).toEqual({ kind: "range", gridId: "board", anchor: { row: 2, col: 0 }, focus: { row: 2, col: 1 } });
    press("ArrowRight", { shiftKey: true });
    expect(cellSel()).toEqual({ kind: "range", gridId: "board", anchor: { row: 2, col: 0 }, focus: { row: 2, col: 2 } });

    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0, rowId: "t1" });
    press(" ", { code: "Space", shiftKey: true });
    expect(cellSel()).toEqual({ kind: "range", gridId: "board", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 3 } });
    setCellSel({ gridId: "board", surfaceId: "main", row: 0, col: 0, rowId: "t1" });
    press(" ", { code: "Space", ctrlKey: true });
    expect(cellSel()).toEqual({ kind: "range", gridId: "board", anchor: { row: 0, col: 0 }, focus: { row: 2, col: 0 } });
  });

  it("handles plain arrows from a range focus on a ghost slot in short or empty columns", ({ onTestFinished }) => {
    setDoc({
      byId: { board: node("board", "Board\ntine.view:: board", null) },
      pages: [page(["board"])],
      feed: ["Sheet"],
      loaded: true,
    });
    const heights = [3, 1, 0, 2];
    const ids = [["t1", "t2", "t3"], ["d1"], [], ["n1", "n2"]];
    onTestFinished(registerSheetViewAdapter("board", {
      bounds: () => ({ cols: heights.length, columnRows: (col) => heights[col] ?? 0 }),
      rowIdAt: (row, col = 0) => ids[col]?.[row] ?? null,
    }, "main"));

    const stepFromGhostFocus = (shiftRights: number, key: string) => {
      setCellSel({ gridId: "board", surfaceId: "main", row: 2, col: 0, rowId: "t3" });
      for (let i = 0; i < shiftRights; i++) press("ArrowRight", { shiftKey: true });
      press(key);
      return cellSel();
    };

    // Focus at (2, 1) in short DOING column (height 1) -> step from last card (0, 1) d1
    expect(stepFromGhostFocus(1, "ArrowUp")).toBeNull();
    expect(stepFromGhostFocus(1, "ArrowDown")).toBeNull();
    expect(stepFromGhostFocus(1, "ArrowLeft")).toEqual({ kind: "cell", gridId: "board", row: 0, col: 0 });
    expect(stepFromGhostFocus(1, "ArrowRight")).toEqual({ kind: "cell", gridId: "board", row: 0, col: 3 });

    // Focus at (2, 2) in empty DONE column (height 0) -> nearest populated left is DOING (0, 1) d1
    expect(stepFromGhostFocus(2, "ArrowUp")).toBeNull();
    expect(stepFromGhostFocus(2, "ArrowDown")).toBeNull();
    expect(stepFromGhostFocus(2, "ArrowLeft")).toEqual({ kind: "cell", gridId: "board", row: 0, col: 0 });
    expect(stepFromGhostFocus(2, "ArrowRight")).toEqual({ kind: "cell", gridId: "board", row: 0, col: 3 });

    // Focus at (2, 3) in 2-card (none) column -> step from last card (1, 3) n2
    expect(stepFromGhostFocus(3, "ArrowUp")).toEqual({ kind: "cell", gridId: "board", row: 0, col: 3 });
    expect(stepFromGhostFocus(3, "ArrowRight")).toEqual({ kind: "cell", gridId: "board", row: 1, col: 3 });

    // Empty leading column falls back to nearest populated column on the right
    const rightHeights = [0, 2];
    const rightIds = [[], ["a1", "a2"]];
    onTestFinished(registerSheetViewAdapter("board2", {
      bounds: () => ({ cols: rightHeights.length, columnRows: (col) => rightHeights[col] ?? 0 }),
      rowIdAt: (row, col = 0) => rightIds[col]?.[row] ?? null,
    }, "main"));
    setCellSel({ kind: "range", gridId: "board2", surfaceId: "main", anchor: { row: 1, col: 1 }, focus: { row: 1, col: 0 } });
    press("ArrowUp");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "board2", row: 0, col: 1 });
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
