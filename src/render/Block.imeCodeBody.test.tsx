import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { editorIn, type EditorDriver } from "../tests/editorDriver";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { loadedPage, resetStore, setRaw } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import { Block } from "./BlockView";

// The body editor of a code block shows the code alone. While a word is composed in it, the screen keeps that body
// although another writer changed the block around it. The next composed character must never store the body as the
// whole block. Both editors run this file.

let dispose: (() => void) | undefined;
beforeAll(() => initParser());
beforeEach(() => { vi.spyOn(document, "hasFocus").mockReturnValue(true); });
afterEach(() => {
  dispose?.(); dispose = undefined;
  endEdit("page-navigation"); resetStore(); setToasts([]); vi.restoreAllMocks(); document.body.replaceChildren();
});
const settle = async () => { for (let i = 0; i < 6; i++) await new Promise(resolve => setTimeout(resolve, 0)); };
const raw = () => doc.byId.a.raw;
const compose = (editor: EditorDriver, value: string) =>
  editor.input(value, value.length, { inputType: "insertCompositionText", data: value.slice(-1), isComposing: true });

/** A block of `text` in its code body `x`, with `xy` composed there. */
function composing(text: string, format: "md" | "org" = "md") {
  loadSingle({ name: "Code", title: "Code", kind: "page", format, pre_block: null, blocks: [
    { id: "a", raw: text, collapsed: false, children: [] }, { id: "b", raw: "second", collapsed: false, children: [] }] });
  startEditing("a", text.indexOf("\nx\n") + 1);
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <For each={loadedPage("Code")?.roots ?? []}>{id => <Block id={id} />}</For>, root);
  const editor = editorIn(root);
  expect(editor.value()).toBe("x");
  editor.compositionStart();
  compose(editor, "xy");
  expect(raw()).toBe(text.replace("\nx\n", "\nxy\n"));
  return editor;
}

const FENCE = "```js\nx\n```";
const ID = "id:: 11111111-1111-4111-8111-111111111111";
it.each([
  ["a property below the code", "md", FENCE, (now: string) => `${now}\n${ID}`],
  ["a property above the code", "md", `Title\n${FENCE}`, (now: string) => now.replace("Title\n", `Title\n${ID}\n`)],
  ["the text above the code", "md", `before\n${FENCE}\nafter`, (now: string) => now.replace("before", "changed")],
  ["the text below the code", "md", `before\n${FENCE}\nafter`, (now: string) => now.replace("after", "changed")],
  ["another code block above", "md", `before\n${FENCE}`, (now: string) => now.replace("before", "```js\nz\n```")],
  ["a drawer above the code", "org", "Title\n#+BEGIN_SRC js\nx\n#+END_SRC",
    (now: string) => now.replace("Title\n", "Title\n:PROPERTIES:\n:id: 11111111-1111-4111-8111-111111111111\n:END:\n")],
] as const)("composing in a code body goes on in the block as another writer left it: %s", async (_name, format, text, change) => {
  const editor = composing(text, format);
  setRaw("a", change(raw()));
  compose(editor, "xyz");
  const want = change(text.replace("\nx\n", "\nxyz\n"));
  expect(raw()).toBe(want);
  compose(editor, "xyz!");
  expect(raw()).toBe(want.replace("\nxyz\n", "\nxyz!\n"));
  editor.compositionEnd();
  await settle();
  expect(raw()).toBe(want.replace("\nxyz\n", "\nxyz!\n"));
  expect(editor.value()).toBe("xyz!");
  expect(toasts()).toEqual([]);
});

it("a tap on another block after that keeps the code and the property", async () => {
  const editor = composing(FENCE);
  setRaw("a", `${raw()}\n${ID}`);
  compose(editor, "xyz");
  startEditing("b", 0);
  await settle();
  expect(raw()).toBe(`\`\`\`js\nxyz\n\`\`\`\n${ID}`);
});

it.each([
  ["the fence is gone", FENCE, () => "plain"],
  ["the code itself changed", FENCE, (now: string) => `${now.replace("xy", "other")}\n${ID}`],
  ["the code has another language", FENCE, (now: string) => now.replace("js", "ts")],
  ["two code blocks are equal", `before\n${FENCE}`, (now: string) => now.replace("before", "```js\nxy\n```")],
])("a body with no one place in the changed block is kept as a draft: %s", async (_name, text, change) => {
  const editor = composing(text);
  const changed = change(raw());
  setRaw("a", changed);
  // The refusal is reported and thrown: jsdom and CodeMirror print it.
  vi.spyOn(console, "error").mockImplementation(() => {});
  const swallow = (event: ErrorEvent) => event.preventDefault();
  window.addEventListener("error", swallow);
  try {
    try { compose(editor, "xyz"); } catch { /* CodeMirror's dispatch passes it on */ }
    expect(raw()).toBe(changed);
    expect(toasts().map(toast => [toast.kind, toast.copyText])).toEqual([["error", "xyz"]]);
    try { editor.compositionEnd(); } catch { /* as above */ }
    await settle();
    expect(raw()).toBe(changed);
    expect(editor.value()).toBe("xyz");
    startEditing("b", 0);
    expect(editingId()).toBe("a");
  } finally { window.removeEventListener("error", swallow); }
});

it("a code body whose block changed while nothing was composed shows the whole block, and typing there is stored as it is", async () => {
  const editor = composing(FENCE);
  editor.compositionEnd();
  await settle();
  setRaw("a", `intro\n${raw()}`);
  await settle();
  const whole = `intro\n${FENCE.replace("x", "xy")}`;
  expect(editor.value()).toBe(whole);
  editor.compositionStart();
  compose(editor, `${whole}\nmore`);
  expect(raw()).toBe(`${whole}\nmore`);
});
