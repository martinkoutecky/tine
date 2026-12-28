import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { editorIn, type EditorDriver } from "../tests/editorDriver";
import * as clipboard from "../actions/clipboard";
import { backend } from "../interface/backend";
import { endEdit, startEditing } from "../document/editorController";
import { captureToPage, editingId, loadedPage, redo, resetStore, setRaw, tryFreezeGraphRewrite, undo } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { graphReads } from "../backends/graphForwards";
import { openMockGraph } from "../backends/mockGraph";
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

const raws = () => loadedPage("Voice")!.roots.map(id => doc.byId[id].raw);
const settle = async () => { for (let i = 0; i < 6; i++) await new Promise(resolve => setTimeout(resolve, 0)); };

function mount(raw = "first ") {
  loadSingle({ name: "Voice", title: "Voice", kind: "page", pre_block: null, blocks: [
    { id: "a", raw, collapsed: false, children: [] }, { id: "b", raw: "second", collapsed: false, children: [] }] });
  startEditing("a", raw.length);
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <For each={loadedPage("Voice")?.roots ?? []}>{id => <Block id={id} />}</For>, root);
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
  "a paste of %s during a composition is inserted at the caret, stays after the end, and Undo takes it back by itself", async (_name, text) => {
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
    for (const before of [`first hello${text}`, "first hello", "first "]) {
      undo();
      await settle();
      expect(raws()).toEqual([before, "second"]);
    }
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
  for (const before of [linked, "first hello", "first "]) {
    undo();
    await settle();
    expect(raws()).toEqual([before, "second"]);
  }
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

it("each refused paste offers its own text to copy", () => {
  const editor = mount();
  const release = tryFreezeGraphRewrite()!;
  try {
    for (const text of ["one", "two", "two"]) editor.paste({ text });
    expect(toasts().map(toast => [toast.copyText, toast.count ?? 1])).toEqual([["one", 1], ["two", 2]]);
  } finally { release(); }
});

it.each(["【【", "（（", "《〈"])("a paste of %s during a composition stays as it was pasted", async pasted => {
  const editor = composing("first hello");
  editor.paste({ text: pasted });
  await settle();
  expect(raws()).toEqual([`first hello${pasted}`, "second"]);
  expect(editor.value()).toBe(`first hello${pasted}`);
});

it("the end of a composition still turns composed full-width brackets into a link", async () => {
  const editor = composing("first 【【");
  await end(editor);
  expect(raws()).toEqual(["first [[]]", "second"]);
});

// Chromium lists `text/plain` but returns no text once the clipboard changed after the event was made, as when a
// keyboard sets the clipboard and pastes at once (seen on Android, GH #767).
const withheld = { text: "" };
const clipboardHolds = (text: string) => vi.spyOn(clipboard, "readClipboardText").mockResolvedValue(text);
function clipboardAnswersLater() {
  let answer!: (text: string) => void;
  vi.spyOn(clipboard, "readClipboardText").mockReturnValue(new Promise(resolve => { answer = resolve; }));
  return (text: string) => { answer(text); return settle(); };
}

it("a paste whose text the browser withholds inserts the clipboard's line at the caret", async () => {
  clipboardHolds("pasted");
  const editor = mount("first  end");
  editor.select(6);
  expect(editor.paste(withheld).defaultPrevented).toBe(true);
  await settle();
  expect(raws()).toEqual(["first pasted end", "second"]);
  expect(editor.value()).toBe("first pasted end");
  expect(editor.selection()).toEqual([12, 12]);
});

it("withheld text of several lines becomes the blocks the same paste makes when its text is there", async () => {
  mount("").paste({ text: "- one\n- two" });
  await settle();
  const whole = raws();
  expect(whole).toContain("two");
  dispose!(); endEdit("page-navigation"); resetStore(); document.body.replaceChildren();
  clipboardHolds("- one\n- two");
  mount("").paste(withheld);
  await settle();
  expect(raws()).toEqual(whole);
});

it.each([["one line", "pasted"], ["several lines", "- one\n- two"]])(
  "withheld text of %s goes in as it is during a composition, after what was composed meanwhile", async (_name, text) => {
    const answer = clipboardAnswersLater();
    const editor = composing("first he");
    const ended = vi.fn(() => raws()[0]);
    editor.element.addEventListener("compositionend", ended);
    editor.paste(withheld);
    await settle();
    expect(ended).not.toHaveBeenCalled();
    compose(editor, "first hello");
    await answer(text);
    expect(ended.mock.results.map(result => result.value)).toEqual([`first hello${text}`]);
    expect(raws()).toEqual([`first hello${text}`, "second"]);
    expect(editor.value()).toBe(`first hello${text}`);
    for (const before of ["first hello", "first "]) {
      undo();
      await settle();
      expect(raws()).toEqual([before, "second"]);
    }
  });

it.each([["with its text", "pasted"], ["whose text is withheld", ""]])(
  "a paste %s is kept when the composition has no text yet", async (_name, text) => {
    clipboardHolds("pasted");
    const editor = composing();
    editor.paste({ text });
    await settle();
    expect(raws()).toEqual(["first pasted", "second"]);
    expect(editor.value()).toBe("first pasted");
  });

it("withheld text pasted as plain text stays in the block as it is", async () => {
  clipboardHolds("- one\n- two");
  const editor = mount();
  editor.keydown({ key: "V", code: "KeyV", ctrlKey: true, shiftKey: true });
  editor.paste(withheld);
  await settle();
  expect(raws()).toEqual(["first - one\n- two", "second"]);
});

it.each([["no composition", false], ["an open composition", true]])(
  "an event that lists text over a clipboard with only an image links the image, with %s", async (_name, open) => {
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:asset", revokeObjectURL: () => {} }));
    const read = clipboardHolds("");
    vi.spyOn(backend(), "readClipboardImage").mockResolvedValue(new Uint8Array([137, 80, 78, 71]));
    vi.spyOn(backend(), "saveAsset").mockImplementation(async name => name);
    const editor = open ? composing("first hello") : mount("first hello");
    editor.paste(withheld);
    await settle();
    expect(read).toHaveBeenCalledOnce();
    expect(raws()[0]).toMatch(/^first hello!\[.*\]\(\.\.\/assets\/.+\.png\)$/);
    expect(editor.value()).toBe(raws()[0]);
  });

it.each([["no composition", false], ["an open composition", true]])(
  "withheld text that arrives after its block closed is offered to copy, with %s", async (_name, open) => {
    const answer = clipboardAnswersLater();
    const editor = open ? composing("first hello") : mount("first hello");
    editor.paste(withheld);
    startEditing("b", 0);
    await settle();
    await answer("pasted");
    expect(raws()).toEqual(["first hello", "second"]);
    expect(toasts().map(toast => [toast.kind, toast.copyText])).toEqual([["error", "pasted"]]);
  });

it("a withheld paste says so when the clipboard cannot be read", async () => {
  vi.spyOn(clipboard, "readClipboardText").mockRejectedValue(new Error("unavailable"));
  mount().paste(withheld);
  await settle();
  expect(raws()).toEqual(["first ", "second"]);
  expect(toasts().map(toast => toast.message)).toEqual(["Couldn't read the clipboard"]);
});

it("a quick capture that arrives as a composition opens in the page's one empty bullet leaves the bullet and its editor", async () => {
  const page = { id: "pages/Voice.md", rev: "r", name: "Voice", title: "Voice", kind: "page", format: "md", pre_block: null,
    blocks: [{ id: "a", raw: "", collapsed: false, children: [] }] } as never;
  const reads = graphReads(openMockGraph(new Map([["pages/Voice.md", "-\n"]])).read);
  vi.spyOn(backend(), "resolvePage").mockImplementation(reads.resolvePage);
  vi.spyOn(backend(), "getPage").mockResolvedValue(page);
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue(page);
  loadSingle({ name: "Elsewhere", title: "Elsewhere", kind: "page", id: "pages/Elsewhere.md", pre_block: null, blocks: [] });
  let rev = 0;
  installDiskHost(await bindTestHost(), { read: () => page, write: () => `w${++rev}` });
  loadSingle(page);
  startEditing("a");
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <For each={loadedPage("Voice")?.roots ?? []}>{id => <Block id={id} />}</For>, root);
  const editor = editorIn(root);
  editor.compositionStart(); // nothing composed yet: the store still holds a blank bullet
  expect(await captureToPage("Voice", "- captured")).toBe(true);
  expect(raws()).toEqual(["", "captured"]);
  expect(editingId()).toBe("a");
  compose(editor, "he");
  expect(raws()).toEqual(["he", "captured"]);
  await end(editor);
});
