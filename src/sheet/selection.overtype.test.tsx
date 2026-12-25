import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { maybeEditorIn, editorsIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { initCm6EditorSetting, setCm6EditorEnabled } from "../editor/cm6Setting";
import { preloadCm6Editor } from "../editor/EditorGate";
import { Block } from "../render/BlockView";
import { resetStore, setRaw, undo } from "../document";
import { doc, setDoc } from "../document/model";
import { endEdit } from "../document/editorController";
import { installKeybindings } from "../actions/keybindings";
import { current as currentRouter } from "../navigation";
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

function show(nested = false): HTMLElement {
  setDoc({
    byId: {
      sheet: node("sheet", "Grid\ntine.view:: grid", null, ["r1"]),
      r1: node("r1", "", "sheet", ["c1", "c2"]),
      c1: node("c1", "Alpha", "r1", nested ? ["n1"] : []),
      c2: node("c2", "Beta", "r1"),
      ...(nested ? { n1: node("n1", "Child", "c1") } : {}),
    },
    pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["sheet"], format: "md", readOnly: false, guide: false, ...pageNow() }],
    feed: ["Sheet"],
    loaded: true,
  });
  const root = document.body.appendChild(document.createElement("div"));
  dispose.push(installKeybindings(), render(() => <Block id="sheet" />, root));
  return root;
}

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

  it("keeps every letter typed over a cell, and one Undo restores it", async () => {
    const root = show();
    await typeLate(root, select, "a", "b", "c");
    expectCell(root, "c1", "abc");
    expect(undo()).toBe(true);
    expect(doc.byId.c1.raw).toBe("Alpha");
  });

  it("keeps the letters when Enter comes before the editor", async () => {
    const root = show();
    await typeLate(root, select, "a", "b", "Enter");
    expectCell(root, "c1", "ab");
  });

  it("adds to the cell's text what is typed after Enter and before the editor", async () => {
    const root = show();
    await typeLate(root, select, "Enter", "x");
    expectCell(root, "c1", "Alphax");
  });

  it("gives Backspace to the waiting letters and leaves the other keys without effect", async () => {
    const root = show();
    await typeLate(root, select, "a", "b", "x", "Backspace", "Delete", "Tab", "ArrowDown", "c");
    expectCell(root, "c1", "abc");
    expect(undo()).toBe(true);
    expect(doc.byId.c1.raw).toBe("Alpha");
  });

  it("empties the cell when the letter typed over it is taken back", async () => {
    const root = show();
    await typeLate(root, select, "a", "Backspace");
    expectCell(root, "c1", "");
  });

  it("runs neither Undo nor Back while the editor is on its way", async () => {
    const root = show();
    setRaw("c2", "Changed");
    const back = vi.spyOn(currentRouter(), "goBack");
    const arrive = holdEditorChoice(cm6);
    await tick();
    select();
    press("a");
    for (const init of [{ key: "z", code: "KeyZ", ctrlKey: true }, { key: "ArrowLeft", code: "ArrowLeft", altKey: true }])
      document.body.dispatchEvent(new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true }));
    await arrive();
    expect(back).not.toHaveBeenCalled();
    expectCell(root, "c1", "a");
    expect(doc.byId.c2.raw).toBe("Changed");
  });

  it("gives the waiting letters to no later request for the same block", async () => {
    const root = show();
    const arrive = holdEditorChoice(cm6);
    await tick();
    const other = document.body.appendChild(document.createElement("div"));
    dispose.push(render(() => <Block id="c1" />, other));
    select();
    press("a");
    const text = [...other.querySelectorAll<HTMLElement>("*")].find(el => !el.children.length && el.textContent === "Alpha")!;
    for (const type of ["mousedown", "mouseup", "click"])
      text.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0 }));
    await arrive();
    expectCell(other, "c1", "Alpha");
    expect(maybeEditorIn(root)).toBeNull();
  });

  it("types into the nested block that was pressed, not over its cell", async () => {
    const root = show(true);
    const arrive = holdEditorChoice(cm6);
    await tick();
    const text = [...root.querySelectorAll<HTMLElement>("*")].find(el => !el.children.length && el.textContent === "Child")!;
    for (const type of ["mousedown", "mouseup", "click"])
      text.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0 }));
    press("x");
    await arrive();
    expect(doc.byId.c1.raw).toBe("Alpha");
    expectCell(root, "n1", "Childx");
  });

  it.each([
    ["row", () => setCellSel(rowSeamSel("sheet", 1, 0, "main"))],
    ["column", () => setCellSel(colSeamSel("sheet", 2, 0, "main"))],
  ] as const)("keeps every letter typed on a %s seam", async (_seam, target) => {
    const root = show();
    const before = new Set(["sheet", "r1", "c1", "c2"]);
    await typeLate(root, target, "a", "b", "c");
    const written = Object.values(doc.byId).filter(n => !before.has(n.id) && n.raw === "abc");
    expect(written).toHaveLength(1);
    expectCell(root, written[0].id, "abc");
  });

  it("does not take a key an input method is composing as typing over the cell", async () => {
    const root = show();
    select();
    for (const init of [{ key: "a", isComposing: true }, { key: "Process" }, { key: "a", keyCode: 229 }])
      document.body.dispatchEvent(new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true }));
    await tick();
    expect(maybeEditorIn(root)).toBeNull();
    expect(doc.byId.c1.raw).toBe("Alpha");
  });

  it("writes nothing when Escape leaves the cell first", async () => {
    const root = show();
    await typeLate(root, select, "a", "b", "Escape");
    expect(cellSel()).toMatchObject({ kind: "cell", row: 0, col: 0 });
    expect(maybeEditorIn(root)).toBeNull();
    expect([doc.byId.c1.raw, doc.byId.c2.raw]).toEqual(["Alpha", "Beta"]);
  });

  it("writes into no other block when the edit moves on first", async () => {
    const root = show();
    const arrive = holdEditorChoice(cm6);
    await tick();
    select();
    press("a");
    setCellSel(cellForBlockId("c2", "main"));
    press("Enter");
    await arrive();
    expectCell(root, "c2", "Beta");
    expect(doc.byId.c1.raw).toBe("Alpha");
  });

  it("writes nothing when the row is deleted first", async () => {
    const root = show();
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
    const root = show();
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
