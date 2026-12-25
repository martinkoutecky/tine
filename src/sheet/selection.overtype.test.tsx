import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { editorIn, type EditorDriver } from "../tests/editorDriver";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { endEdit } from "../document/editorController";
import { resetStore } from "../document";
import { setDoc } from "../document/model";
import { bumpGraphEpoch } from "../graphSession";
import { handleCellSelectionKey, registerSheetViewAdapter, resetCellSelectionForTests, setCellSel } from "./selection";

function node(id: string, raw: string, parent: string | null, children: string[] = []) {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

describe("typing over a selected sheet cell (I-20)", () => {
  let textarea: EditorDriver, undraw: () => void;
  beforeEach(() => {
    setDoc({
      byId: {
        grid: node("grid", "Grid\ntine.view:: grid", null, ["r1"]),
        r1: node("r1", "", "grid", ["c1"]),
        c1: node("c1", "A", "r1"),
      },
      pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["grid"], format: "md", readOnly: false, guide: false, ...pageNow() }],
      feed: ["Sheet"],
      loaded: true,
    });
    const cell = document.createElement("div");
    cell.className = "sheet-cell";
    cell.dataset.sheetGridId = "grid";
    cell.dataset.sheetSurfaceId = "main";
    cell.dataset.row = "0";
    cell.dataset.col = "0";
    // Old editor: overtype writes into a text box directly; CM6 takes the typed
    // text through its command bridge instead.
    const element = document.createElement("textarea");
    element.className = "block-editor";
    cell.append(element);
    document.body.append(cell);
    textarea = editorIn(cell);
    textarea.replaceText("A");
    undraw = registerSheetViewAdapter("grid", { bounds: () => ({ rows: 1, cols: 1 }) }, "main");
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
  });
  afterEach(() => {
    undraw();
    document.body.innerHTML = "";
    resetCellSelectionForTests();
    resetStore();
    endEdit("blur");
  });
  const type = (key: string) => handleCellSelectionKey({
    key, code: "", shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, isComposing: false,
    preventDefault() {}, stopPropagation() {},
  } as unknown as KeyboardEvent);
  const flush = () => new Promise((resolve) => setTimeout(resolve, 30));

  it("replaces the cell text through the editor it started", async () => {
    expect(type("x")).toBe(true);
    await flush();
    expect(textarea.value()).toBe("x");
  });
  it("does not type into a same-coordinate cell after another graph opened", async () => {
    expect(type("x")).toBe(true);
    bumpGraphEpoch();
    await flush();
    expect(textarea.value()).toBe("A");
  });
  it("does not type once the editor the keystroke started was closed", async () => {
    expect(type("x")).toBe(true);
    endEdit("blur");
    await flush();
    expect(textarea.value()).toBe("A");
  });
});
