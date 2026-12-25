import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { maybeEditorIn, editorsIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { initCm6EditorSetting, setCm6EditorEnabled } from "../editor/cm6Setting";
import { preloadCm6Editor } from "../editor/EditorGate";
import { Block } from "../render/BlockView";
import { resetStore, undo } from "../document";
import { doc, setDoc } from "../document/model";
import { endEdit } from "../document/editorController";
import { installKeybindings } from "../actions/keybindings";
import { cellSel } from "../actions";
import { initParser } from "../text/parse";
import { deleteRow } from "./mutations";
import { cellForBlockId, colSeamSel, resetCellSelectionForTests, rowSeamSel, setCellSel } from "./selection";

beforeAll(async () => {
  await initParser();
  await preloadCm6Editor();
});

let dispose: (() => void)[] = [];
afterEach(async () => {
  for (const done of dispose.splice(0).reverse()) done();
  endEdit("blur");
  resetCellSelectionForTests();
  resetStore();
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  setCm6EditorEnabled(true);
  await Promise.resolve();
});

const node = (id: string, raw: string, parent: string | null, children: string[] = []) =>
  ({ id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() });

function show(view: "grid" | "table"): HTMLElement {
  setDoc({
    byId: view === "grid" ? {
      sheet: node("sheet", "Grid\ntine.view:: grid", null, ["r1"]),
      r1: node("r1", "", "sheet", ["c1", "c2"]),
      c1: node("c1", "Alpha", "r1"),
      c2: node("c2", "Beta", "r1"),
    } : {
      sheet: node("sheet", "Table\ntine.view:: table", null, ["c1"]),
      c1: node("c1", "Alpha", "sheet"),
    },
    pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["sheet"], format: "md", readOnly: false, guide: false, ...pageNow() }],
    feed: ["Sheet"],
    loaded: true,
  });
  const root = document.body.appendChild(document.createElement("div"));
  dispose.push(installKeybindings(), render(() => <Block id="sheet" />, root));
  return root;
}

/** The first cell as the view itself names it (a table's cells are named by row and column, not by place). */
const select = () => setCellSel(cellForBlockId("c1", "main"));
/** A key as the window gets it: on the focused element, or the page when nothing has focus. */
const press = (key: string) => (document.activeElement ?? document.body)
  .dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
const tick = () => new Promise(resolve => setTimeout(resolve, 0));

/** Holds back the stored editor choice, as a slow start does; the returned call lets it land. */
function holdEditorChoice(cm6: boolean): () => Promise<void> {
  let answer!: (value: boolean) => void;
  vi.spyOn(backend(), "getAppBool").mockReturnValue(new Promise<boolean>(resolve => { answer = resolve; }));
  setCm6EditorEnabled(cm6);
  const landed = initCm6EditorSetting();
  return async () => {
    answer(cm6);
    await landed;
    await tick();
  };
}

describe.each([["textarea", false], ["cm6", true]] as const)("typing over a selected cell, %s editor arriving late", (kind, cm6) => {
  async function typeLate(root: HTMLElement, target: () => void, ...keys: string[]) {
    const arrive = holdEditorChoice(cm6);
    await tick();
    target();
    for (const key of keys) {
      press(key);
      await new Promise(resolve => setTimeout(resolve, 40)); // long past any one frame
    }
    expect(maybeEditorIn(root)).toBeNull();
    await arrive();
  }
  function expectCell(root: HTMLElement, id: string, text: string) {
    expect(editorsIn(root).map(editor => [editor.kind, editor.value(), editor.selection()]))
      .toEqual([[kind, text, [text.length, text.length]]]);
    expect(doc.byId[id].raw).toBe(text);
  }

  it.each(["grid", "table"] as const)("keeps every letter typed over a %s cell, and one Undo restores it", async view => {
    const root = show(view);
    await typeLate(root, select, "a", "b", "c");
    expectCell(root, "c1", "abc");
    expect(undo()).toBe(true);
    expect(doc.byId.c1.raw).toBe("Alpha");
  });

  it("keeps the letters when Enter comes before the editor", async () => {
    const root = show("grid");
    await typeLate(root, select, "a", "b", "Enter");
    expectCell(root, "c1", "ab");
  });

  it.each([
    ["row", () => setCellSel(rowSeamSel("sheet", 1, 0, "main"))],
    ["column", () => setCellSel(colSeamSel("sheet", 2, 0, "main"))],
  ] as const)("keeps every letter typed on a %s seam", async (_seam, target) => {
    const root = show("grid");
    const before = new Set(["sheet", "r1", "c1", "c2"]);
    await typeLate(root, target, "a", "b", "c");
    const written = Object.values(doc.byId).filter(n => !before.has(n.id) && n.raw === "abc");
    expect(written).toHaveLength(1);
    expectCell(root, written[0].id, "abc");
  });

  it("does not take a key an input method is composing as typing over the cell", async () => {
    const root = show("grid");
    select();
    for (const init of [{ key: "a", isComposing: true }, { key: "Process" }, { key: "a", keyCode: 229 }])
      document.body.dispatchEvent(new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true }));
    await tick();
    expect(maybeEditorIn(root)).toBeNull();
    expect(doc.byId.c1.raw).toBe("Alpha");
  });

  it("writes nothing when Escape leaves the cell first", async () => {
    const root = show("grid");
    await typeLate(root, select, "a", "b", "Escape");
    expect(cellSel()).toBeNull();
    expect(maybeEditorIn(root)).toBeNull();
    expect([doc.byId.c1.raw, doc.byId.c2.raw]).toEqual(["Alpha", "Beta"]);
  });

  it("writes into no other block when the edit moves on first", async () => {
    const root = show("grid");
    const arrive = holdEditorChoice(cm6);
    await tick();
    select();
    press("a");
    press("Tab");
    press("Enter");
    await arrive();
    expectCell(root, "c2", "Beta");
    expect(doc.byId.c1.raw).toBe("Alpha");
  });

  it("writes nothing when the row is deleted first", async () => {
    const root = show("grid");
    const arrive = holdEditorChoice(cm6);
    await tick();
    select();
    press("a");
    expect(deleteRow("sheet", 0)).toBe(true);
    await arrive();
    expect(maybeEditorIn(root)).toBeNull();
    expect(Object.values(doc.byId).map(n => n.raw)).toEqual(["Grid\ntine.view:: grid"]);
  });

  it("does not hand the letters to an editor opened later", async () => {
    const root = show("grid");
    const arrive = holdEditorChoice(cm6);
    await tick();
    select();
    press("a");
    endEdit("graph-switch");
    await arrive();
    select();
    press("Enter");
    await tick();
    expectCell(root, "c1", "Alpha");
  });
});
