// @vitest-environment jsdom
import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "../text/parse";
import { blockProperty, blockIsGridView, blockSubtreeMarkdown, editingId, endEdit, isDirty, noteSurfaceFocused, redo, registerEditEntryGuard, registerEditExitGuard, resetStore, setRaw, splitBlock, startEditing, undo, undoTopTag } from "../document";
import { loadSingle } from "../document/workingSet";
import { pageToDto } from "../document/convert";
import { doc, setDoc } from "../document/model";
import { SHEET_CELL_HIDE } from "../text";
import { cellSel } from "../actions";
import { gridEditKey } from "./gridEditMove";
import { handleCellSelectionKey, registerSheetViewAdapter, setCellSel } from "./selection";
import { convertGridToPipeTable } from "./conversions";
import type { BlockDto, PageDto } from "../types";
import {
  deleteColumn,
  deleteRow,
  copySheetSelection,
  appendSheetCellChild,
  clearSheetSelection,
  cutSheetSelection,
  fillSheetSelection,
  insertColumn,
  insertRow,
  materializeCell,
  moveSheetSelection,
  pasteTextIntoSheetSelection,
  sheetSelectionText,
  splatStructuralSheetSelection,
  structuralSheetPasteNode,
  deleteRows,
  deleteColumns,
} from "./mutations";
import { parseDelimitedText } from "./tsv";
import { setToasts, toasts } from "../toasts";
import { observeMatrixDimensions } from "./matrix";
import { backend } from "../interface/backend";
import { writeClipboardText } from "../actions/clipboard";
import { outlineMaxDepth, outlineDepth } from "../text/outlineDepth.test.support";

let counter = 0;
function blk(raw: string, children: BlockDto[] = []): BlockDto {
  return { id: `m${counter++}`, raw, collapsed: false, children };
}

function loadGrid(raw = "Grid\ntine.view:: grid"): string {
  const grid = blk(raw, [
    blk("", [blk("A"), blk("B"), blk("C")]),
    blk("", [blk("D")]),
    blk("", []),
  ]);
  grid.properties = [["tine.view", "grid"]];
  const widths = /(?:^|\n)tine\.col-widths:: ?([^\n]*)/.exec(raw)?.[1];
  if (widths != null) grid.properties.push(["tine.col-widths", widths]);
  const aggregates = /(?:^|\n)tine\.col-aggregates:: ?([^\n]*)/.exec(raw)?.[1];
  if (aggregates != null) grid.properties.push(["tine.col-aggregates", aggregates]);
  const dto: PageDto = { name: "Sheet", kind: "page", title: "Sheet", pre_block: null, blocks: [grid] };
  loadSingle(dto);
  return grid.id;
}

function rows(gridId: string): string[] {
  return [...doc.byId[gridId].children];
}

function rowCells(rowId: string): string[] {
  return doc.byId[rowId].children.map((id) => doc.byId[id].raw);
}

function gridShape(gridId: string): string[][] {
  return rows(gridId).map((rowId) => rowCells(rowId));
}

function cellId(gridId: string, row: number, col: number): string | null {
  const rowId = rows(gridId)[row];
  return rowId ? (doc.byId[rowId].children[col] ?? null) : null;
}

function loadStructuralPasteDoc() {
  setDoc({
    byId: {
      src: { id: "src", raw: "Source\ntine.view:: grid", collapsed: false, parent: null, page: "Sheet", children: ["sr1", "sr2"], ...blockNow() },
      sr1: { id: "sr1", raw: "", collapsed: false, parent: "src", page: "Sheet", children: ["s11", "s12"], ...blockNow() },
      s11: { id: "s11", raw: "A\nprop:: one", collapsed: false, parent: "sr1", page: "Sheet", children: ["s11c"], ...blockNow() },
      s11c: { id: "s11c", raw: "A child", collapsed: false, parent: "s11", page: "Sheet", children: [], ...blockNow() },
      s12: { id: "s12", raw: "B", collapsed: false, parent: "sr1", page: "Sheet", children: [], ...blockNow() },
      sr2: { id: "sr2", raw: "", collapsed: false, parent: "src", page: "Sheet", children: ["s21"], ...blockNow() },
      s21: { id: "s21", raw: "C", collapsed: false, parent: "sr2", page: "Sheet", children: [], ...blockNow() },
      dst: { id: "dst", raw: "Target grid\ntine.view:: grid", collapsed: false, parent: null, page: "Sheet", children: ["dr1"], ...blockNow() },
      dr1: { id: "dr1", raw: "", collapsed: false, parent: "dst", page: "Sheet", children: ["target"], ...blockNow() },
      target: {
        id: "target",
        raw: "Target\ntine.view:: grid\ntine.header:: true\ntine.col-widths:: 0=100\ntine.col-aggregates:: 0=sum",
        collapsed: false,
        parent: "dr1",
        page: "Sheet",
        children: ["er1"], ...blockNow(),
      },
      er1: { id: "er1", raw: "", collapsed: false, parent: "target", page: "Sheet", children: ["ec1"], ...blockNow() },
      ec1: { id: "ec1", raw: "Existing", collapsed: false, parent: "er1", page: "Sheet", children: [], ...blockNow() },
    },
    pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["src", "dst"], format: "md", readOnly: false, guide: false, ...pageNow() }],
    feed: ["Sheet"],
    loaded: true,
  });
}

beforeAll(() => initParser());

beforeEach(() => {
  counter = 0;
  resetStore();
  setToasts([]);
});
afterEach(() => vi.restoreAllMocks());

describe("sheet structural mutations", () => {
  it("keeps a cell when another copy takes the clipboard during Cut", async () => {
    const gridId = loadGrid();
    let finish!: () => void;
    vi.spyOn(backend(), "writeRich").mockImplementationOnce(() => new Promise<void>((resolve) => { finish = resolve; }));
    vi.spyOn(backend(), "writeText").mockResolvedValue();
    const pending = cutSheetSelection({ kind: "cell", gridId, row: 0, col: 0 });
    await writeClipboardText("other copy");
    finish();
    await pending;
    expect(rowCells(rows(gridId)[0])[0]).toBe("A");
  });
  it("inserts an empty row and one undo fully reverts it", () => {
    const gridId = loadGrid();
    const inserted = insertRow(gridId, 1);

    expect(inserted).toBeTruthy();
    expect(rows(gridId)).toHaveLength(4);
    expect(doc.byId[inserted!].raw).toBe("");
    expect(doc.byId[inserted!].children).toEqual([]);
    expect(blockSubtreeMarkdown(gridId, 0, true)).toContain("\t-");

    undo();
    expect(gridShape(gridId)).toEqual([["A", "B", "C"], ["D"], []]);
  });

  it("deletes a row subtree and one undo restores it", () => {
    const gridId = loadGrid();
    const deletedRow = rows(gridId)[0];
    const deletedCell = doc.byId[deletedRow].children[1];

    deleteRow(gridId, 0);

    expect(doc.byId[deletedRow]).toBeUndefined();
    expect(doc.byId[deletedCell]).toBeUndefined();
    expect(gridShape(gridId)).toEqual([["D"], []]);

    undo();
    expect(gridShape(gridId)).toEqual([["A", "B", "C"], ["D"], []]);
  });

  it("inserts a column across ragged rows and shifts col-width keys in the same undo unit", () => {
    const gridId = loadGrid("Grid\ntine.view:: grid\ntine.col-widths:: 0=120;2=88\ntine.col-aggregates:: 0=sum;2=average");

    insertColumn(gridId, 1);

    expect(gridShape(gridId)).toEqual([["A", "", "B", "C"], ["D", ""], []]);
    expect(blockProperty(gridId, "tine.col-widths")).toBe("0=120;3=88");
    expect(blockProperty(gridId, "tine.col-aggregates")).toBe("0=sum;3=average");

    undo();
    expect(gridShape(gridId)).toEqual([["A", "B", "C"], ["D"], []]);
    expect(blockProperty(gridId, "tine.col-widths")).toBe("0=120;2=88");
    expect(blockProperty(gridId, "tine.col-aggregates")).toBe("0=sum;2=average");
  });

  it("deletes a column across ragged rows and rewrites col-width keys in the same undo unit", () => {
    const gridId = loadGrid("Grid\ntine.view:: grid\ntine.col-widths:: 0=120;1=77;2=88\ntine.col-aggregates:: 0=sum;1=max;2=average");

    deleteColumn(gridId, 1);

    expect(gridShape(gridId)).toEqual([["A", "C"], ["D"], []]);
    expect(blockProperty(gridId, "tine.col-widths")).toBe("0=120;1=88");
    expect(blockProperty(gridId, "tine.col-aggregates")).toBe("0=sum;1=average");

    undo();
    expect(gridShape(gridId)).toEqual([["A", "B", "C"], ["D"], []]);
    expect(blockProperty(gridId, "tine.col-widths")).toBe("0=120;1=77;2=88");
    expect(blockProperty(gridId, "tine.col-aggregates")).toBe("0=sum;1=max;2=average");
  });

  it("invalidates off-window dimensions across insert, delete, and undo", () => {
    vi.useFakeTimers();
    try {
      const tall = blk("Tall\ntine.view:: grid", Array.from({ length: 201 }, (_, row) =>
        blk("", row === 200 ? [blk("A"), blk("B")] : [])
      ));
      tall.properties = [["tine.view", "grid"]];
      loadSingle({ name: "Sheet", kind: "page", title: "Sheet", pre_block: null, blocks: [tall] });
      let cols = 0;
      const stop = observeMatrixDimensions(
        tall.id,
        doc.byId[tall.id].children,
        (rowId) => doc.byId[rowId]?.children.length ?? 0,
        (next) => { cols = next; },
      );
      vi.runAllTimers();
      expect(cols).toBe(2);

      insertColumn(tall.id, 1);
      vi.runAllTimers();
      expect(cols).toBe(3);

      undo();
      vi.runAllTimers();
      expect(cols).toBe(2);

      deleteColumn(tall.id, 1);
      vi.runAllTimers();
      expect(cols).toBe(1);
      stop();
    } finally {
      vi.useRealTimers();
    }
  });

  it("materializes a hole by appending exactly the missing cells", () => {
    const gridId = loadGrid();
    const rowId = rows(gridId)[1];

    const cellId = materializeCell(gridId, 1, 3);

    expect(cellId).toBe(doc.byId[rowId].children[3]);
    expect(rowCells(rowId)).toEqual(["D", "", "", ""]);
    expect(blockSubtreeMarkdown(gridId, 0, true)).toContain("\t\t- D");

    undo();
    expect(rowCells(rowId)).toEqual(["D"]);
  });

  it("no-ops cleanly on invalid coordinates", () => {
    const gridId = loadGrid();
    const before = pageToDto("Sheet");

    expect(insertRow(gridId, -1)).toBeNull();
    deleteRow(gridId, 99);
    insertColumn(gridId, 99);
    deleteColumn(gridId, -1);
    expect(materializeCell(gridId, 99, 0)).toBeNull();

    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("moves a cell down into a trailing hole and one undo removes the materialized target", () => {
    const gridId = loadGrid();
    const before = pageToDto("Sheet");

    const next = moveSheetSelection({ kind: "cell", gridId, row: 0, col: 1 }, "down");

    expect(next).toEqual({ kind: "cell", gridId, row: 1, col: 1 });
    expect(gridShape(gridId)).toEqual([["A", "", "C"], ["D", "B"], []]);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("fills down from the top row raw, strips id::, and one undo removes target holes", () => {
    const gridId = loadGrid();
    const source = cellId(gridId, 0, 1)!;
    setDoc("byId", source, "raw", "B\nid:: hidden");
    const before = pageToDto("Sheet");

    fillSheetSelection(
      { kind: "range", gridId, anchor: { row: 0, col: 1 }, focus: { row: 1, col: 1 } },
      "down"
    );

    const target = cellId(gridId, 1, 1)!;
    expect(doc.byId[target].raw).toBe("B");
    expect(rowCells(rows(gridId)[1])).toEqual(["D", "B"]);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("fills and clears cells without dropping newly hidden metadata", () => {
    const gridId = loadGrid();
    const source = cellId(gridId, 0, 1)!;
    setDoc("byId", source, "raw", "B\nheading:: true  \ncard-last-score:: 5");
    fillSheetSelection({ kind: "range", gridId, anchor: { row: 0, col: 1 }, focus: { row: 1, col: 1 } }, "down");
    const target = cellId(gridId, 1, 1)!;
    expect(doc.byId[target].raw).toContain("heading:: true  ");
    expect(doc.byId[target].raw).toContain("card-last-score:: 5");
    clearSheetSelection({ kind: "cell", gridId, row: 1, col: 1 });
    expect(doc.byId[target].raw).toContain("heading:: true  ");
    expect(doc.byId[target].raw).toContain("card-last-score:: 5");
  });

  it("pastes TSV from the anchor, grows rows/trailing cells, round-trips, and undoes fully", () => {
    const gridId = loadGrid();
    const before = pageToDto("Sheet");

    const next = pasteTextIntoSheetSelection({ kind: "cell", gridId, row: 2, col: 0 }, "X\tY\nZ\tW");

    expect(next).toEqual({
      kind: "range",
      gridId,
      anchor: { row: 2, col: 0 },
      focus: { row: 3, col: 1 },
    });
    expect(gridShape(gridId)).toEqual([["A", "B", "C"], ["D"], ["X", "Y"], ["Z", "W"]]);
    expect(pageToDto("Sheet")?.blocks[0].children[3].children.map((c) => c.raw)).toEqual(["Z", "W"]);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("pastes indented text as nested blocks under the anchor cell", () => {
    const gridId = loadGrid();
    const before = pageToDto("Sheet");

    const next = pasteTextIntoSheetSelection({ kind: "cell", gridId, row: 0, col: 0 }, "parent\n  child");

    expect(next).toEqual({ kind: "cell", gridId, row: 0, col: 0 });
    const anchor = cellId(gridId, 0, 0)!;
    const child = doc.byId[anchor].children[0];
    expect(doc.byId[child].raw).toBe("parent");
    expect(doc.byId[doc.byId[child].children[0]].raw).toBe("child");
    expect(blockSubtreeMarkdown(anchor, 0, true)).toContain("\t- child");

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("copies a grid structurally and splats it into the selected target grid", async () => {
    loadStructuralPasteDoc();
    const before = pageToDto("Sheet");
    const copied = {
      kind: "range",
      gridId: "src",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    } as const;
    const { text } = sheetSelectionText(copied);

    await copySheetSelection(copied);
    const next = splatStructuralSheetSelection({ kind: "cell", gridId: "dst", row: 0, col: 0 }, text);

    expect(next).toEqual({
      kind: "range",
      gridId: "dst",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    });
    expect(doc.byId.dst.children).toHaveLength(2);
    const [row0, row1] = doc.byId.dst.children;
    expect(doc.byId[row0].children).toHaveLength(2);
    expect(doc.byId[row1].children).toHaveLength(2);
    const [a, b] = doc.byId[row0].children;
    const [c, d] = doc.byId[row1].children;
    expect(a).toBe("target");
    expect(doc.byId[a].raw.split("\n").slice(0, 2).join("\n")).toBe("A\nprop:: one");
    expect(doc.byId[b].raw).toBe("B");
    expect(doc.byId[c].raw).toBe("C");
    expect(doc.byId[d].raw).toBe("");
    expect(doc.byId[a].children.map((id) => doc.byId[id].raw)).toEqual(["A child"]);
    expect(doc.byId[a].children.some((id) => blockIsGridView(id))).toBe(false);
    expect(Object.values(doc.byId).filter((n) => n.parent === "target" && blockIsGridView(n.id))).toEqual([]);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("keeps a heading line inside the cell it was copied from", async () => {
    loadStructuralPasteDoc();
    const copied = { kind: "range", gridId: "src", anchor: { row: 0, col: 0 }, focus: { row: 1, col: 1 } } as const;
    const source = doc.byId[doc.byId.src.children[0]].children[1];
    setRaw(source, "B\n## Heading\n\n    deep");
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);
    splatStructuralSheetSelection({ kind: "cell", gridId: "dst", row: 0, col: 0 }, text);
    const [row0] = doc.byId.dst.children;
    expect(doc.byId[row0].children).toHaveLength(2);
    expect(doc.byId[doc.byId[row0].children[1]].raw).toBe("B\n## Heading\n\n    deep");
  });

  it("refuses a structural paste that fits the source but exceeds the populated target depth", async () => {
    loadStructuralPasteDoc();
    const byId = { ...doc.byId };
    let parent = "s11c";
    for (let i = 0; i < outlineMaxDepth() - 5; i++) {
      const id = `deep-${i}`;
      byId[parent] = { ...byId[parent], children: [id] };
      byId[id] = { id, raw: `level ${i}`, collapsed: false, parent, page: "Sheet", children: [], ...blockNow() };
      parent = id;
    }
    setDoc({ ...doc, byId });
    const copied = { kind: "range", gridId: "src", anchor: { row: 0, col: 0 }, focus: { row: 1, col: 1 } } as const;
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);
    const copiedOutline = structuralSheetPasteNode(text);
    expect(copiedOutline).not.toBeNull();
    expect(outlineDepth([copiedOutline!])).toBeGreaterThan(outlineMaxDepth() - 4);
    const before = pageToDto("Sheet");
    expect(splatStructuralSheetSelection({ kind: "cell", gridId: "target", row: 0, col: 0 }, text)).toBeNull();
    expect(pageToDto("Sheet")).toEqual(before);
    expect(toasts().some((toast) => toast.message.includes("too deep"))).toBe(true);
  });

  it("splat appends exactly the missing rows when the footprint extends past the grid", async () => {
    const gridId = loadGrid();
    const copied = {
      kind: "range",
      gridId,
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    } as const;
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);

    const next = splatStructuralSheetSelection({ kind: "cell", gridId, row: 2, col: 0 }, text);

    expect(next).toEqual({
      kind: "range",
      gridId,
      anchor: { row: 2, col: 0 },
      focus: { row: 3, col: 1 },
    });
    expect(rows(gridId)).toHaveLength(4);
    expect(gridShape(gridId)).toEqual([["A", "B", "C"], ["D"], ["A", "B"], ["D", ""]]);
  });

  it("splat pads a ragged short row up to the anchor column before placing cells", async () => {
    const gridId = loadGrid();
    const copied = {
      kind: "range",
      gridId,
      anchor: { row: 0, col: 0 },
      focus: { row: 0, col: 1 },
    } as const;
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);

    splatStructuralSheetSelection({ kind: "cell", gridId, row: 1, col: 2 }, text);

    expect(rowCells(rows(gridId)[1])).toEqual(["D", "", "A", "B"]);
  });

  it("splat overwrites footprint text and subtrees and returns the pasted range", async () => {
    loadStructuralPasteDoc();
    const copied = {
      kind: "range",
      gridId: "src",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    } as const;
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);

    const next = splatStructuralSheetSelection({ kind: "cell", gridId: "dst", row: 0, col: 0 }, text);

    expect(next).toEqual({
      kind: "range",
      gridId: "dst",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    });
    expect(doc.byId.target.raw.split("\n").slice(0, 2).join("\n")).toBe("A\nprop:: one");
    expect(doc.byId.er1).toBeUndefined();
    expect(doc.byId.ec1).toBeUndefined();
    expect(doc.byId[doc.byId.target.children[0]].raw).toBe("A child");
    const pastedB = doc.byId[doc.byId.dr1.children[1]];
    expect(pastedB.raw).toBe("B");
    expect(pastedB.children).toEqual([]);
  });

  it("splat undo restores rows, padded cells, text, and subtrees in one undo", async () => {
    const gridId = loadGrid();
    const before = pageToDto("Sheet");
    const copied = {
      kind: "range",
      gridId,
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    } as const;
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);

    splatStructuralSheetSelection({ kind: "cell", gridId, row: 2, col: 1 }, text);
    expect(pageToDto("Sheet")).not.toEqual(before);

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("splat shows an undo toast only when overwriting non-empty cells", async () => {
    loadStructuralPasteDoc();
    const copied = {
      kind: "range",
      gridId: "src",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    } as const;
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);

    splatStructuralSheetSelection({ kind: "cell", gridId: "dst", row: 0, col: 0 }, text);

    expect(toasts()).toHaveLength(1);
    expect(toasts()[0].message).toBe("Pasted over existing cells.");
    expect(toasts()[0].kind).toBe("info");
    expect(toasts()[0].action?.label).toBe("Undo");

    resetStore();
    setToasts([]);
    const gridId = loadGrid();
    const emptyCopy = {
      kind: "range",
      gridId,
      anchor: { row: 0, col: 0 },
      focus: { row: 0, col: 1 },
    } as const;
    const { text: emptyText } = sheetSelectionText(emptyCopy);
    await copySheetSelection(emptyCopy);

    splatStructuralSheetSelection({ kind: "cell", gridId, row: 2, col: 0 }, emptyText);

    expect(toasts()).toEqual([]);
  });

  it("TSV matrix paste shows the same undo toast only when overwriting non-empty cells", () => {
    const gridId = loadGrid();

    pasteTextIntoSheetSelection({ kind: "cell", gridId, row: 0, col: 0 }, "X\tY");

    expect(toasts()).toHaveLength(1);
    expect(toasts()[0].message).toBe("Pasted over existing cells.");
    expect(toasts()[0].action?.label).toBe("Undo");

    setToasts([]);
    pasteTextIntoSheetSelection({ kind: "cell", gridId, row: 2, col: 0 }, "P\tQ");

    expect(toasts()).toEqual([]);
  });

  it("single copied cell returns undefined so the caller falls through to text paste", async () => {
    loadStructuralPasteDoc();
    const one = { kind: "cell", gridId: "src", row: 0, col: 0 } as const;
    const { text } = sheetSelectionText(one);
    await copySheetSelection(one);

    expect(splatStructuralSheetSelection({ kind: "cell", gridId: "dst", row: 0, col: 0 }, text)).toBeUndefined();
  });

  it("cut clears the source and one undo restores it", async () => {
    const gridId = loadGrid();
    const before = pageToDto("Sheet");

    await cutSheetSelection({ kind: "range", gridId, anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } });

    expect(rowCells(rows(gridId)[0])).toEqual(["", "", "C"]);
    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("keeps sheet cells until the clipboard succeeds and preserves edits made while pending", async () => {
    const gridId = loadGrid();
    let finish!: () => void;
    const write = vi.spyOn(backend(), "writeRich").mockReturnValue(new Promise<void>((resolve) => { finish = resolve; }));
    const sel = { kind: "cell", gridId, row: 0, col: 0 } as const;
    cutSheetSelection(sel);
    expect(doc.byId[cellId(gridId, 0, 0)!].raw).toBe("A");
    setDoc("byId", cellId(gridId, 0, 0)!, "raw", "Edited");
    finish();
    await Promise.resolve();
    expect(write).toHaveBeenCalledOnce();
    expect(doc.byId[cellId(gridId, 0, 0)!].raw).toBe("Edited");
    write.mockRestore();
  });

  it("keeps sheet cells when the clipboard rejects Cut", async () => {
    const gridId = loadGrid();
    vi.spyOn(backend(), "writeRich").mockRejectedValue(new Error("clipboard denied"));
    cutSheetSelection({ kind: "cell", gridId, row: 0, col: 0 });
    await vi.waitFor(() => expect(doc.byId[cellId(gridId, 0, 0)!].raw).toBe("A"));
  });

  it.each(["table", "board"])(
    "refuses positional clear/cut/fill on a %s owner with nested blocks",
    (view) => {
      setDoc({
        byId: {
          owner: {
            id: "owner",
            raw: `View\ntine.view:: ${view}`,
            collapsed: false,
            parent: null,
            page: "Sheet",
            children: ["row"], ...blockNow(),
          },
          row: {
            id: "row",
            raw: "Visible row",
            collapsed: false,
            parent: "owner",
            page: "Sheet",
            children: ["nested"], ...blockNow(),
          },
          nested: {
            id: "nested",
            raw: "must survive",
            collapsed: false,
            parent: "row",
            page: "Sheet",
            children: [], ...blockNow(),
          },
        },
        pages: [{
          name: "Sheet",
          kind: "page",
          title: "Sheet",
          preBlock: null,
          roots: ["owner"],
          format: "md",
          readOnly: false,
          guide: false, ...pageNow(),
        }],
        feed: ["Sheet"],
        loaded: true,
      });
      const cell = { kind: "cell", gridId: "owner", row: 0, col: 0 } as const;
      const range = {
        kind: "range",
        gridId: "owner",
        anchor: { row: 0, col: 0 },
        focus: { row: 0, col: 1 },
      } as const;

      expect(clearSheetSelection(cell)).toBe(false);
      cutSheetSelection(cell);
      expect(fillSheetSelection(range, "right")).toBe(false);

      expect(doc.byId.row.raw).toBe("Visible row");
      expect(doc.byId.nested.raw).toBe("must survive");
      expect(doc.byId.row.children).toEqual(["nested"]);
    },
  );

  it("hands back a subgrid node for its own multi-cell copy, but not for other text or a single cell", async () => {
    loadStructuralPasteDoc();
    const sel = { kind: "range", gridId: "src", anchor: { row: 0, col: 0 }, focus: { row: 1, col: 1 } } as const;
    const { text } = sheetSelectionText(sel);
    await copySheetSelection(sel);

    const node = structuralSheetPasteNode(text);
    expect(node).not.toBeNull();
    expect(node!.raw).toBe("tine.view:: grid");
    expect(node!.children).toHaveLength(2); // one node per copied row
    expect(node!.children[0].children.map((c) => c.raw.split("\n")[0])).toEqual(["A", "B"]);

    // Not our clipboard → caller falls through to normal text paste.
    expect(structuralSheetPasteNode("unrelated\ttext")).toBeNull();

    // A single copied cell pastes as plain text, never a 1×1 "subgrid".
    const one = { kind: "cell", gridId: "src", row: 0, col: 0 } as const;
    const { text: oneText } = sheetSelectionText(one);
    await copySheetSelection(one);
    expect(structuralSheetPasteNode(oneText)).toBeNull();
  });

  it("deleteRows / deleteColumns remove full lines in one undo unit", () => {
    const gridId = loadGrid(); // rows: [A,B,C], [D], []
    const before = pageToDto("Sheet");
    deleteRows(gridId, 0, 0);
    expect(doc.byId[gridId].children).toHaveLength(2);
    undo();
    expect(pageToDto("Sheet")).toEqual(before);

    deleteColumns(gridId, 0, 0);
    // first row loses its first cell; row that had one cell is now empty
    expect(doc.byId[doc.byId[gridId].children[0]].children.map((id) => doc.byId[id].raw)).toEqual(["B", "C"]);
    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });

  it("leaves non-matching clipboard text on the TSV/plain paste path", async () => {
    loadStructuralPasteDoc();
    await copySheetSelection({ kind: "cell", gridId: "src", row: 0, col: 0 });

    expect(splatStructuralSheetSelection({ kind: "cell", gridId: "dst", row: 0, col: 0 }, "X\tY")).toBeUndefined();
    const next = pasteTextIntoSheetSelection({ kind: "cell", gridId: "dst", row: 0, col: 0 }, "X\tY");

    expect(next).toEqual({ kind: "range", gridId: "dst", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } });
    // TSV paste replaces cell TEXT only: the target keeps its sheet config (and
    // thus its subgrid children stay a grid) instead of being half-destroyed.
    const [first, second] = doc.byId.dr1.children.map((id) => doc.byId[id].raw);
    expect(first.split("\n")[0]).toBe("X");
    expect(first).toContain("tine.view:: grid");
    expect(second).toBe("Y");
  });

  it("escapes tabbed and multiline cell bodies into one parseable TSV scalar", () => {
    const gridId = loadGrid();
    const id = cellId(gridId, 0, 0)!;
    setDoc("byId", id, "raw", "A\tB\nsecond line");

    const { text } = sheetSelectionText({ kind: "cell", gridId, row: 0, col: 0 });

    expect(text).toBe("A B second line");
    expect(parseDelimitedText(text, "tsv")).toEqual([["A B second line"]]);
  });

  it("adds a child bullet after wrapping a compact cell grid", () => {
    loadStructuralPasteDoc();
    const before = pageToDto("Sheet");

    const child = appendSheetCellChild("target");

    expect(child).toBeTruthy();
    expect(doc.byId.target.raw).toBe("Target");
    expect(doc.byId.target.children).toHaveLength(2);
    expect(doc.byId[doc.byId.target.children[0]].raw).toContain("tine.view:: grid");
    expect(doc.byId[doc.byId.target.children[1]].raw).toBe("");

    undo();
    expect(pageToDto("Sheet")).toEqual(before);
  });
});

describe("org-format sheet writes", () => {
  function orgNode(id: string, raw: string, parent: string | null, children: string[]) {
    return { id, raw, collapsed: false, parent, page: "Org", children, ...blockNow() };
  }

  function loadOrgDoc(byId: Record<string, ReturnType<typeof orgNode>>, roots: string[]) {
    setDoc({
      byId,
      pages: [{ name: "Org", kind: "page", title: "Org", preBlock: null, roots, format: "org", readOnly: false, guide: false, ...pageNow() }],
      feed: ["Org"],
      loaded: true,
    });
  }

  it("clearing a cell keeps its :PROPERTIES: drawer (id survives, refs not orphaned)", () => {
    loadOrgDoc(
      {
        grid: orgNode("grid", "Grid\n:PROPERTIES:\n:tine.view: grid\n:END:", null, ["r1"]),
        r1: orgNode("r1", "", "grid", ["c1", "c2"]),
        c1: orgNode("c1", "Old\n:PROPERTIES:\n:id: keep-me\n:END:", "r1", []),
        c2: orgNode("c2", "B", "r1", []),
      },
      ["grid"]
    );

    expect(clearSheetSelection({ kind: "cell", gridId: "grid", row: 0, col: 0 })).toBe(true);

    expect(doc.byId.c1.raw).toBe(":PROPERTIES:\n:id: keep-me\n:END:");
  });

  it("pasting into a cell rebuilds the drawer at org's canonical spot", () => {
    loadOrgDoc(
      {
        grid: orgNode("grid", "Grid\n:PROPERTIES:\n:tine.view: grid\n:END:", null, ["r1"]),
        r1: orgNode("r1", "", "grid", ["c1"]),
        c1: orgNode("c1", "Old\n:PROPERTIES:\n:id: keep-me\n:END:", "r1", []),
      },
      ["grid"]
    );

    pasteTextIntoSheetSelection({ kind: "cell", gridId: "grid", row: 0, col: 0 }, "New");

    expect(doc.byId.c1.raw).toBe("New\n:PROPERTIES:\n:id: keep-me\n:END:");
  });

  it("wrapping a compact org cell grid moves the drawer config onto the host", () => {
    loadOrgDoc(
      {
        grid: orgNode("grid", "Grid\n:PROPERTIES:\n:tine.view: grid\n:END:", null, ["r1"]),
        r1: orgNode("r1", "", "grid", ["cell"]),
        cell: orgNode("cell", "Cell\n:PROPERTIES:\n:tine.view: grid\n:END:", "r1", ["ir1"]),
        ir1: orgNode("ir1", "", "cell", ["ic1"]),
        ic1: orgNode("ic1", "X", "ir1", []),
      },
      ["grid"]
    );

    const child = appendSheetCellChild("cell");

    expect(child).toBeTruthy();
    expect(doc.byId.cell.raw).toBe("Cell");
    expect(doc.byId.cell.children).toHaveLength(2);
    const host = doc.byId.cell.children[0];
    expect(doc.byId[host].raw).toBe(":PROPERTIES:\n:tine.view: grid\n:END:");
    expect(doc.byId[host].children).toEqual(["ir1"]);
  });
});

describe("fill preserves target hidden properties", () => {
  it("fill-right merges the source into the target's visible text, keeping the target id::", () => {
    setDoc({
      byId: {
        grid: { id: "grid", raw: "Grid\ntine.view:: grid", collapsed: false, parent: null, page: "Sheet", children: ["r1"], ...blockNow() },
        r1: { id: "r1", raw: "", collapsed: false, parent: "grid", page: "Sheet", children: ["a", "b"], ...blockNow() },
        a: { id: "a", raw: "A\ncollapsed:: true\ntine.view:: grid\ntine.plugin-config:: source\nuser:: kept", collapsed: false, parent: "r1", page: "Sheet", children: [], ...blockNow() },
        b: { id: "b", raw: "B\nid:: keep\ncollapsed:: false\ntine.plugin-config:: target", collapsed: false, parent: "r1", page: "Sheet", children: [], ...blockNow() },
      },
      pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["grid"], format: "md", readOnly: false, guide: false, ...pageNow() }],
      feed: ["Sheet"],
      loaded: true,
    });

    const ok = fillSheetSelection(
      { kind: "range", gridId: "grid", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } },
      "right"
    );

    expect(ok).toBe(true);
    expect(doc.byId.b.raw).toBe("A\nuser:: kept\nid:: keep\ncollapsed:: false\ntine.plugin-config:: target");
  });
});

describe("sheet hidden metadata transfer class", () => {
  it.each(["md", "org"] as const)("fill replaces colliding authored hidden keys once and keeps destination identity (%s)", format => {
    const raw = (title: string, value: string) => format === "md"
      ? `${title}\nheading:: ${value}\ncard-repeats:: ${value}\nid:: ${value}`
      : `${title}\n:PROPERTIES:\n:heading: ${value}\n:card-repeats: ${value}\n:id: ${value}\n:END:`;
    const grid = blk("Grid", [blk("", [blk(raw("A", "source"))]), blk("", [blk(raw("B", "target"))])]);
    grid.properties = [["tine.view", "grid"]];
    loadSingle({ name: "Sheet", kind: "page", title: "Sheet", pre_block: null, blocks: [grid], format });
    const id = cellId(grid.id, 1, 0)!;
    expect(fillSheetSelection({ kind: "range", gridId: grid.id, anchor: { row: 0, col: 0 }, focus: { row: 1, col: 0 } }, "down")).toBe(true);
    expect(blockProperty(id, "heading")).toBe("source");
    expect(blockProperty(id, "card-repeats")).toBe("source");
    expect(blockProperty(id, "id")).toBe("target");
    expect(doc.byId[id].raw.split(format === "md" ? "heading::" : ":heading:")).toHaveLength(2);
    expect(doc.byId[id].raw.split(format === "md" ? "card-repeats::" : ":card-repeats:")).toHaveLength(2);
    undo();
    expect(doc.byId[id].raw).toBe(raw("B", "target"));
  });

  it.each(["md", "org"] as const)("review fill and structural paste carry source history (%s)", async format => {
    const drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]  \nopaque row\n:END:";
    const grid = blk(format === "md" ? "Grid\ntine.view:: grid" : "Grid\n:PROPERTIES:\n:tine.view: grid\n:END:",
      [blk("", [blk(`A\n${drawer}`), blk("B")]), blk("", [blk("target"), blk("other")])]);
    grid.properties = [["tine.view", "grid"]];
    loadSingle({ name: "Sheet", kind: "page", title: "Sheet", pre_block: null, blocks: [grid], format });
    const target = cellId(grid.id, 1, 0)!;
    expect(fillSheetSelection({ kind: "range", gridId: grid.id, anchor: { row: 0, col: 0 }, focus: { row: 1, col: 0 } }, "down")).toBe(true);
    expect(doc.byId[target].raw).toContain(drawer);
    // Plain replacement retains the destination history.
    pasteTextIntoSheetSelection({ kind: "cell", gridId: grid.id, row: 1, col: 0 }, "changed");
    expect(doc.byId[target].raw).toContain(drawer);
    const copied = { kind: "range", gridId: grid.id, anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } } as const;
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);
    expect(splatStructuralSheetSelection({ kind: "cell", gridId: grid.id, row: 1, col: 0 }, text)).toBeTruthy();
    expect(doc.byId[target].raw).toContain(drawer);
  });
  it.each(["md", "org"] as const)("fill-down copies user properties but keeps target configuration (%s)", (format) => {
    const source = format === "md"
      ? "A\ncollapsed:: true\ntine.view:: grid\nuser:: kept"
      : "A\n:PROPERTIES:\n:collapsed: true\n:tine.view: grid\n:user: kept\n:END:";
    const target = format === "md"
      ? "B\nid:: target\ncollapsed:: false\ntine.plugin:: target"
      : "B\n:PROPERTIES:\n:id: target\n:collapsed: false\n:tine.plugin: target\n:END:";
    const grid = blk(format === "md" ? "Grid\ntine.view:: grid" : "Grid\n:PROPERTIES:\n:tine.view: grid\n:END:",
      [blk("", [blk(source)]), blk("", [blk(target)])]);
    grid.properties = [["tine.view", "grid"]];
    loadSingle({ name: "Sheet", kind: "page", title: "Sheet", pre_block: null, blocks: [grid], format });
    const id = cellId(grid.id, 1, 0)!;
    expect(fillSheetSelection({ kind: "range", gridId: grid.id, anchor: { row: 0, col: 0 }, focus: { row: 1, col: 0 } }, "down")).toBe(true);
    expect(blockProperty(id, "id")).toBe("target");
    expect(blockProperty(id, "collapsed")).toBe("false");
    expect(blockProperty(id, "tine.plugin")).toBe("target");
    expect(blockProperty(id, "tine.view")).toBeNull();
    expect(blockProperty(id, "user")).toBe("kept");
    undo();
    expect(doc.byId[id].raw).toBe(target);
  });

  it("structural paste strips source hidden keys through the same visible-cell writer", async () => {
    loadStructuralPasteDoc();
    setDoc("byId", "s11", "raw", "Source\ncollapsed:: true\ntine.view:: grid\ntine.plugin:: source\nuser:: kept");
    setDoc("byId", "target", "raw", "Target\nid:: target\ncollapsed:: false\ntine.plugin:: target");
    const copied = { kind: "range", gridId: "src", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } } as const;
    const { text } = sheetSelectionText(copied);
    await copySheetSelection(copied);
    expect(splatStructuralSheetSelection({ kind: "cell", gridId: "dst", row: 0, col: 0 }, text)).toBeTruthy();
    expect(doc.byId.target.raw).toBe("Source\nuser:: kept\nid:: target\ncollapsed:: false\ntine.plugin:: target");
  });

  it("refused grid Enter leaves compact nested grid, ordinary cell, pending selection, and redo intact", () => {
    const nestedRow = blk("", [blk("Inner")]);
    const compactCell = blk("Nested grid\ntine.view:: grid", [nestedRow]);
    compactCell.properties = [["tine.view", "grid"]];
    const plainCell = blk("Plain cell");
    const grid = blk("Grid\ntine.view:: grid", [
      blk("", [plainCell, compactCell]),
    ]);
    grid.properties = [["tine.view", "grid"]];
    loadSingle({ name: "Sheet", kind: "page", title: "Sheet", pre_block: null, blocks: [grid] });

    // Seed a redo entry that must survive refused Enter.
    setRaw(plainCell.id, "Edited plain");
    expect(undo()).toBe(true);
    expect(doc.byId[plainCell.id].raw).toBe("Plain cell");

    const fireEnter = (id: string, col: number, raw: string, start: number, end: number, altKey: boolean) => {
      let pendingWrites = 0;
      const nextVisible = raw.slice(0, start) + raw.slice(end);
      const pendingRaw = id === compactCell.id ? `${nextVisible}\ntine.view:: grid` : nextVisible;
      const e = new KeyboardEvent("keydown", { key: "Enter", altKey, bubbles: true, cancelable: true });
      gridEditKey(e, {
        id,
        cell: { gridId: grid.id, surfaceId: "main", row: 0, col },
        command: null,
        raw,
        start,
        end,
        commit: () => {},
        softNewline: () => {},
        edge: null,
        col: 0,
        literal: () => false,
        splitTail: (afterApply?: () => boolean) => splitBlock(
          id,
          start,
          false,
          false,
          null,
          SHEET_CELL_HIDE,
          { raw: pendingRaw, editorText: nextVisible, write: () => { pendingWrites++; setRaw(id, pendingRaw, { timetracking: false }); } },
          undefined,
          "tail_to_first_child",
          undefined,
          afterApply,
        ),
      });
      return pendingWrites;
    };

    noteSurfaceFocused("main");
    startEditing(compactCell.id, 6, "cell", "main");
    const denyEntry = registerEditEntryGuard(() => false);
    try {
      expect(fireEnter(compactCell.id, 1, "Nested grid", 3, 7, false)).toBe(0);
      expect(fireEnter(compactCell.id, 1, "Nested grid", 3, 7, true)).toBe(0);
      expect(doc.byId[compactCell.id].raw).toBe("Nested grid\ntine.view:: grid");
      expect(doc.byId[compactCell.id].children).toEqual([nestedRow.id]);
      expect(blockIsGridView(compactCell.id)).toBe(true);
      expect(editingId()).toBe(compactCell.id);
      expect(undoTopTag()).toBeNull();

      expect(fireEnter(plainCell.id, 0, "Plain cell", 2, 5, false)).toBe(0);
      expect(doc.byId[plainCell.id].raw).toBe("Plain cell");
      expect(doc.byId[plainCell.id].children).toEqual([]);
      expect(undoTopTag()).toBeNull();
    } finally {
      denyEntry();
    }

    // Prior redo must still be intact after refused grid Enter.
    redo();
    expect(doc.byId[plainCell.id].raw).toBe("Edited plain");
    expect(undo()).toBe(true);

    // Once admitted, Enter on the compact nested grid wraps and splits in one undo step.
    noteSurfaceFocused("main");
    startEditing(compactCell.id, 6, "cell", "main");
    expect(fireEnter(compactCell.id, 1, "Nested grid", 3, 7, false)).toBe(1);
    expect(doc.byId[compactCell.id].raw).toBe("Nes");
    expect(doc.byId[compactCell.id].children).toHaveLength(2);
    const [bullet, host] = doc.byId[compactCell.id].children;
    expect(doc.byId[bullet].raw).toBe("grid");
    expect(doc.byId[host].raw).toBe("tine.view:: grid");
    expect(doc.byId[host].children).toEqual([nestedRow.id]);
    expect(editingId()).toBe(bullet);

    expect(undo()).toBe(true);
    expect(doc.byId[compactCell.id].raw).toBe("Nested grid\ntine.view:: grid");
    expect(doc.byId[compactCell.id].children).toEqual([nestedRow.id]);
    endEdit("page-navigation");
  });

  it("refuses compound sheet deletions and structural paste atomically when a target holds a refused editor", async () => {
    const r0c0 = blk("R0C0", [blk("OldChild0")]);
    const r0c1 = blk("R0C1");
    const r0c2 = blk("R0C2");
    const heldChild = blk("HeldChild");
    const r1c0 = blk("R1C0");
    const r1c1 = blk("R1C1", [heldChild]);
    const r1c2 = blk("R1C2");
    const r2c0 = blk("R2C0");
    const r2c1 = blk("R2C1");
    const r2c2 = blk("R2C2");
    const row0 = blk("", [r0c0, r0c1, r0c2]);
    const row1 = blk("", [r1c0, r1c1, r1c2]);
    const row2 = blk("", [r2c0, r2c1, r2c2]);
    const grid = blk("Grid\ntine.view:: grid\ntine.col-widths:: 0=120,1=150,2=180\ntine.col-aggregates:: 0=count,1=sum,2=avg", [row0, row1, row2]);
    grid.properties = [["tine.view", "grid"], ["tine.col-widths", "0=120,1=150,2=180"], ["tine.col-aggregates", "0=count,1=sum,2=avg"]];
    const srcGrid = blk("Src\ntine.view:: grid", [
      blk("", [blk("P00"), blk("P01")]),
      blk("", [blk("P10"), blk("P11")]),
    ]);
    srcGrid.properties = [["tine.view", "grid"]];
    loadSingle({ name: "Sheet", kind: "page", title: "Sheet", pre_block: null, blocks: [grid, srcGrid] });

    const copied = { kind: "range", gridId: srcGrid.id, anchor: { row: 0, col: 0 }, focus: { row: 1, col: 1 } } as const;
    const { text: copiedText } = sheetSelectionText(copied);
    await copySheetSelection(copied);

    const snapshot = () => JSON.stringify(pageToDto("Sheet"));
    const before = snapshot();
    expect(isDirty("Sheet")).toBe(false);

    noteSurfaceFocused("main");
    startEditing(heldChild.id, 0, "cell", "main");
    const denyExit = registerEditExitGuard(() => false);
    const undraw = registerSheetViewAdapter(grid.id, { bounds: () => ({ rows: 3, cols: 3 }) }, "main");
    try {
      // Single row, multi-row, single column, multi-column deletions must all refuse with zero writes.
      expect(deleteRow(grid.id, 1)).toBe(false);
      expect(deleteRows(grid.id, 0, 2)).toBe(false);
      expect(deleteColumn(grid.id, 1)).toBe(false);
      expect(deleteColumns(grid.id, 0, 2)).toBe(false);
      expect(snapshot()).toBe(before);
      expect(blockProperty(grid.id, "tine.col-widths")).toBe("0=120,1=150,2=180");
      expect(blockProperty(grid.id, "tine.col-aggregates")).toBe("0=count,1=sum,2=avg");
      expect(isDirty("Sheet")).toBe(false);
      expect(undoTopTag()).toBeNull();

      // Structural paste over cells including a held child must delete nothing and write nothing.
      expect(splatStructuralSheetSelection({ kind: "cell", gridId: grid.id, row: 0, col: 0 }, copiedText)).toBeNull();
      expect(snapshot()).toBe(before);
      expect(isDirty("Sheet")).toBe(false);
      expect(undoTopTag()).toBeNull();

      // Grid-to-pipe-table conversion must refuse cleanly without mutating or throwing.
      expect(convertGridToPipeTable(grid.id)).toBe(false);
      expect(snapshot()).toBe(before);
      expect(isDirty("Sheet")).toBe(false);

      // Selection deletion via seam and full-axis ranges must not advance selection on refusal.
      setCellSel({ kind: "row-seam", gridId: grid.id, surfaceId: "main", at: 1, col: 0, anchor: { row: 1, col: 0 } });
      const rowSeamBefore = cellSel();
      expect(handleCellSelectionKey(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }))).toBe(false);
      expect(cellSel()).toEqual(rowSeamBefore);

      setCellSel({ kind: "col-seam", gridId: grid.id, surfaceId: "main", at: 1, row: 0, anchor: { row: 0, col: 1 } });
      const colSeamBefore = cellSel();
      expect(handleCellSelectionKey(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }))).toBe(false);
      expect(cellSel()).toEqual(colSeamBefore);

      setCellSel({ kind: "range", gridId: grid.id, surfaceId: "main", anchor: { row: 0, col: 0 }, focus: { row: 2, col: 2 } });
      const rangeBefore = cellSel();
      expect(handleCellSelectionKey(new KeyboardEvent("keydown", { key: "Backspace", bubbles: true, cancelable: true }))).toBe(false);
      expect(cellSel()).toEqual(rangeBefore);
      expect(snapshot()).toBe(before);
    } finally {
      undraw();
      denyExit();
      endEdit("page-navigation");
    }
  });
});
