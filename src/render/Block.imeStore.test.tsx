import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { editorIn, type EditorDriver } from "../tests/editorDriver";
import { backend } from "../interface/backend";
import { endEdit, startEditing } from "../document/editorController";
import { pageByName, redo, resetStore, setRaw, tryFreezeGraphRewrite, undo } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import { Block } from "./BlockView";

// GH #767: while an input method or voice keyboard composes, the text on screen is in the store, and a paste that
// arrives then is inserted (a dictation tool may deliver by paste). Both editors run this file: the textarea and
// CodeMirror each hold a composition.

let dispose: (() => void) | undefined;
beforeAll(() => initParser());
beforeEach(() => { vi.spyOn(document, "hasFocus").mockReturnValue(true); });
afterEach(() => {
  dispose?.(); dispose = undefined;
  endEdit("page-navigation"); resetStore(); setToasts([]); vi.unstubAllGlobals(); vi.restoreAllMocks(); document.body.replaceChildren();
});

const raws = () => pageByName("Voice")!.roots.map(id => doc.byId[id].raw);
const settle = async () => { for (let i = 0; i < 6; i++) await new Promise(resolve => setTimeout(resolve, 0)); };

function mount(raw = "first ") {
  loadSingle({ name: "Voice", title: "Voice", kind: "page", pre_block: null, blocks: [
    { id: "a", raw, collapsed: false, children: [] }, { id: "b", raw: "second", collapsed: false, children: [] }] });
  startEditing("a", raw.length);
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <For each={pageByName("Voice")?.roots ?? []}>{id => <Block id={id} />}</For>, root);
  return editorIn(root);
}
const compose = (editor: EditorDriver, value: string, caret = value.length) =>
  editor.input(value, caret, { inputType: "insertCompositionText", data: value.slice(-1), isComposing: true });
function composing(...steps: string[]) {
  const editor = mount();
  editor.compositionStart();
  for (const step of steps) compose(editor, step);
  return editor;
}
async function end(editor: EditorDriver) { editor.compositionEnd(); await settle(); }

it("text of an open composition is in the store at every step, so an app that is killed has it", () => {
  const editor = composing("first he");
  expect(raws()).toEqual(["first he", "second"]);
  compose(editor, "first hello");
  expect(raws()).toEqual(["first hello", "second"]);
});

it("Undo during a composition clears the screen too, and text composed after it is stored", async () => {
  composing("first he", "first hello");
  expect(undo()).toBe(true);
  await settle();
  expect(raws()).toEqual(["first ", "second"]);
  expect(editorIn().value()).toBe("first ");
  redo();
  await settle();
  expect(raws()).toEqual(["first hello", "second"]);
  undo();
  await settle();
  const now = editorIn();
  compose(now, "first new");
  expect(raws()).toEqual(["first new", "second"]);
  await end(now);
  expect(raws()).toEqual(["first new", "second"]);
  expect(now.value()).toBe("first new");
});

it("the text a composition ended with is stored again when it is typed after the block was changed", async () => {
  const editor = composing("first a");
  await end(editor);
  setRaw("a", "first ");
  editor.input("first a");
  expect(raws()).toEqual(["first a", "second"]);
});

it("another writer's change is not drawn under the keyboard, and is kept when the composition ends", async () => {
  const editor = composing("first hello");
  setRaw("a", "first hello there");
  expect(editor.value()).toBe("first hello");
  await end(editor);
  expect(editor.value()).toBe("first hello there");
  expect(raws()).toEqual(["first hello there", "second"]);
  expect(editor.selection()).toEqual([11, 11]);
});

it("a tap on another block during a composition keeps the text", async () => {
  composing("first hello");
  startEditing("b", 0);
  await settle();
  expect(raws()).toEqual(["first hello", "second"]);
});

it.each([["plain text", "pasted"], ["several lines", "one\ntwo\nthree"]])(
  "a paste of %s during a composition is inserted at the caret, stays after the end, and Undo takes it back", async (_name, text) => {
    const editor = composing("first hello");
    expect(editor.paste({ text }).defaultPrevented).toBe(true);
    await settle();
    expect(editor.value()).toBe(`first hello${text}`);
    expect(raws()).toEqual([`first hello${text}`, "second"]);
    expect(editor.selection()[0]).toBe(editor.value().length);
    compose(editor, `first hello${text} more`);
    expect(raws()).toEqual([`first hello${text} more`, "second"]);
    await end(editor);
    expect(raws()).toEqual([`first hello${text} more`, "second"]);
    undo();
    await settle();
    expect(raws()).toEqual(["first ", "second"]);
  });

it("Enter after a paste during a composition splits the block, though the browser never reported the composition's end", async () => {
  const editor = composing("first hello");
  editor.paste({ text: "pasted" });
  await settle();
  editor.keydown({ key: "Enter" });
  await settle();
  expect(raws()).toEqual(["first hellopasted", "", "second"]);
});

it("an image pasted during a composition is linked at the caret and stays after more composing and the end", async () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:asset", revokeObjectURL: () => {} }));
  vi.spyOn(backend(), "clipboardFiles").mockRejectedValue(new Error("no paths"));
  vi.spyOn(backend(), "saveAsset").mockImplementation(async name => name);
  const editor = composing("first hello");
  const image = new File([new Uint8Array([137, 80, 78, 71])], "image.png", { type: "image/png" });
  Object.defineProperty(image, "arrayBuffer", { value: async () => new Uint8Array([137, 80, 78, 71]).buffer });
  editor.paste({ files: [image] });
  await settle();
  const linked = editor.value();
  expect(linked).toMatch(/^first hello!\[.*\]\(\.\.\/assets\/.+\.png\)/);
  expect(raws()).toEqual([linked, "second"]);
  compose(editor, `${linked} more`);
  await end(editor);
  expect(raws()).toEqual([`${linked} more`, "second"]);
  undo();
  await settle();
  expect(raws()).toEqual(["first ", "second"]);
});

it("a paste into a block that takes no edits says so and offers the text", () => {
  const editor = mount();
  const release = tryFreezeGraphRewrite()!;
  try {
    expect(editor.paste({ text: "pasted" }).defaultPrevented).toBe(true);
    expect(raws()).toEqual(["first ", "second"]);
    expect(toasts().map(toast => [toast.kind, toast.copyText])).toEqual([["error", "pasted"]]);
  } finally { release(); }
});
