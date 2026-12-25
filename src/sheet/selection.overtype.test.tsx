import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { maybeEditorIn, editorsIn, focusedEditor } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { initCm6EditorSetting, setCm6EditorEnabled } from "../editor/cm6Setting";
import { preloadCm6Editor } from "../editor/EditorGate";
import { Block } from "../render/BlockView";
import { resetStore, undo } from "../document";
import { doc, setDoc } from "../document/model";
import { endEdit, startEditing } from "../document/editorController";
import { installKeybindings } from "../actions/keybindings";
import { current as currentRouter } from "../navigation";
import { cellSel } from "../actions";
import { initParser } from "../text/parse";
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

function show(shortcuts: Record<string, string> = {}, view = "grid"): HTMLElement {
  const table = view === "table";
  setDoc({
    byId: {
      sheet: node("sheet", `Grid\ntine.view:: ${view}`, null, table ? ["r1", "r2"] : ["r1"]),
      r1: node("r1", table ? "One" : "", "sheet", table ? ["n1"] : ["c1", "c2"]),
      ...(table
        ? { n1: node("n1", "Child", "r1"), r2: node("r2", "Two", "sheet") }
        : { c1: node("c1", "Alpha", "r1"), c2: node("c2", "Beta", "r1") }),
    },
    pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["sheet"], format: "md", readOnly: false, guide: false, ...pageNow() }],
    feed: ["Sheet"],
    loaded: true,
  });
  const root = document.body.appendChild(document.createElement("div"));
  dispose.push(installKeybindings(shortcuts), render(() => <Block id="sheet" />, root));
  return root;
}

const select = () => setCellSel(cellForBlockId("c1", "main"));
/** A key as the window gets it: in the focused editor, which types what nobody else took, else on the page. */
function press(key: string, init: KeyboardEventInit = {}): void {
  const editor = focusedEditor();
  if (!editor) document.body.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }));
  else if (!editor.keydown({ key, ...init }).defaultPrevented && key.length === 1 && !init.ctrlKey) editor.type(key);
}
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

describe.each([["textarea", false], ["cm6", true]] as const)("typing over a selected cell, %s editor, choice still being read", (kind, cm6) => {
  async function typeEarly(target: () => void, ...keys: string[]) {
    const arrive = holdEditorChoice(cm6);
    await tick();
    target();
    for (const key of keys) {
      press(key);
      await new Promise(resolve => setTimeout(resolve, 40)); // long past any one frame
    }
    return arrive;
  }
  function expectCell(root: HTMLElement, id: string, text: string, caret = text.length) {
    expect(editorsIn(root).map(editor => [editor.kind, editor.value(), editor.selection()]))
      .toEqual([[kind, text, [caret, caret]]]);
    expect(doc.byId[id].raw).toBe(text);
  }

  it("keeps every letter typed over a cell, and one Undo restores it", async () => {
    const root = show();
    const arrive = await typeEarly(select, "a", "b", "c");
    expectCell(root, "c1", "abc");
    await arrive();
    expectCell(root, "c1", "abc");
    expect(undo()).toBe(true);
    expect(doc.byId.c1.raw).toBe("Alpha");
  });

  it.each([
    ["row", () => setCellSel(rowSeamSel("sheet", 1, 0, "main"))],
    ["column", () => setCellSel(colSeamSel("sheet", 2, 0, "main"))],
  ] as const)("keeps every letter typed on a %s seam", async (_seam, target) => {
    const root = show();
    const before = new Set(["sheet", "r1", "c1", "c2"]);
    const arrive = await typeEarly(target, "a", "b", "c");
    const written = Object.values(doc.byId).filter(n => !before.has(n.id) && n.raw === "abc");
    expect(written).toHaveLength(1);
    expectCell(root, written[0].id, "abc");
    await arrive();
  });

  it("writes a typed letter nowhere when another request starts before an editor takes it", async () => {
    const arrive = holdEditorChoice(cm6);
    await tick();
    show();
    const root = document.body.appendChild(document.createElement("div"));
    dispose.push(render(() => <Block id="c1" />, root));
    startEditing("c1", 0);
    await tick();
    // An editor already mounted takes a request a moment later; a newer request or the end comes first.
    startEditing("c1", { typed: "z" });
    startEditing("c1", 0);
    await tick();
    expectCell(root, "c1", "Alpha", 0);
    startEditing("c1", { typed: "z" });
    endEdit("graph-switch");
    await tick();
    startEditing("c1", 0);
    await tick();
    expectCell(root, "c1", "Alpha", 0);
    await arrive();
  });

  it("runs a Back shortcut saved as Backspace and leaves the cell alone", async () => {
    const root = show({ "go/backward": "backspace" });
    const back = vi.spyOn(currentRouter(), "goBack");
    select();
    press("Backspace");
    await tick();
    expect(back).toHaveBeenCalledTimes(1);
    expect(doc.byId.c1.raw).toBe("Alpha");
    expect(maybeEditorIn(root)).toBeNull();
  });

  it("keeps no keys for a grid folded away right after typing over its cell", async () => {
    const root = show();
    const arrive = await typeEarly(select, "a");
    const fold = () => root.querySelector<HTMLElement>(".collapse-toggle.has-children")!.click();
    fold();
    await tick();
    expect(maybeEditorIn(root)).toBeNull();
    const back = vi.spyOn(currentRouter(), "goBack");
    press("b");
    expect(cellSel()).toBeNull();
    press("ArrowLeft", { code: "ArrowLeft", altKey: true });
    expect(back).toHaveBeenCalledTimes(1);
    await arrive();
    fold();
    await tick();
    expect(doc.byId.c1.raw).toBe("a");
  });

  it("keeps cell keys working when an edit is on a child that has no editor in a table", async () => {
    const root = show({}, "table");
    const arrive = holdEditorChoice(cm6);
    await tick();
    setCellSel(cellForBlockId("r1", "main"));
    press("Enter");
    await tick();
    press("Enter", { altKey: true });
    await tick();
    expect(maybeEditorIn(root)).toBeNull();
    press("ArrowDown");
    expect(cellSel()).toMatchObject({ kind: "cell", row: 1 });
    await arrive();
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
});
