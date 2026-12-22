// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// GH #767 (Louis-15, Doubao keyboard): text typed by hand was lost after Enter on Android. CodeMirror reads
// the user agent once, at module load, so the Android Chrome identity is set before it is imported.
vi.hoisted(() => Object.defineProperty(navigator, "userAgent", { configurable: true,
  value: "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36" }));

import { For, Show } from "solid-js";
import { render } from "solid-js/web";
import { EditorView } from "@codemirror/view";
import { Cm6BlockEditor } from "../editor/Cm6BlockEditor";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { loadedPage, resetStore, undo } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { recordImeTrace } from "../editor/imeTrace";
import * as clipboard from "../actions/clipboard";
import { dispatchFocusedEditorCommand } from "../actions/editorCommandBridge";
import { backend } from "../interface/backend";

/** Frames are held, so a test decides when CodeMirror's deferred DOM flush runs. */
let frames: FrameRequestCallback[] = [];
let dispose: (() => void) | undefined;
beforeEach(() => {
  frames = [];
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  vi.spyOn(window, "requestAnimationFrame").mockImplementation(cb => { frames.push(cb); return frames.length; });
  vi.spyOn(window, "cancelAnimationFrame").mockImplementation(id => { if (frames[id - 1]) frames[id - 1] = () => {}; });
});
afterEach(() => {
  dispose?.(); dispose = undefined;
  endEdit("page-navigation"); resetStore(); vi.restoreAllMocks(); vi.unstubAllGlobals();
  delete (window as { EditContext?: unknown }).EditContext;
  document.body.replaceChildren();
});

const settle = async () => { for (let i = 0; i < 4; i++) await Promise.resolve(); };
async function runFrames() {
  for (let round = 0; round < 4 && frames.length; round++) {
    const now = frames; frames = [];
    for (const cb of now) cb(performance.now());
    await settle();
  }
}

function mount(raw = "hello ") {
  loadSingle({ name: "Doubao", title: "Doubao", kind: "page", pre_block: null, blocks: [
    { id: "a", raw, collapsed: false, children: [] },
    { id: "b", raw: "next", collapsed: false, children: [] }] });
  startEditing("a", raw.length);
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <For each={loadedPage("Doubao")!.roots}>{id =>
    <Show when={editingId() === id} fallback={<div class="rendered">{doc.byId[id].raw}</div>}>
      <Cm6BlockEditor id={id} surface="main" scope={null} />
    </Show>}</For>, root);
  const view = EditorView.findFromDOM(root.querySelector(".cm-content")!)!;
  view.focus();
  return view;
}

const enterKey = (view: EditorView) => view.contentDOM.dispatchEvent(new KeyboardEvent("keydown",
  { key: "Enter", code: "Enter", keyCode: 13, bubbles: true, cancelable: true }));
/** The keyboard's final composition text lands in the DOM, with the caret after it, as a browser places it. */
function lateFinalText(content: HTMLElement, value: string) {
  const text = content.querySelector(".cm-line")!.firstChild as Text;
  text.nodeValue = value;
  document.getSelection()!.collapse(text, value.length);
}
const texts = () => loadedPage("Doubao")!.roots.map(id => doc.byId[id].raw);

it("M1: Enter right after the keyboard's late final composition change keeps the composed text and splits once", async () => {
  const view = mount();
  const content = view.contentDOM;
  content.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  content.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "你好" }));
  await settle();
  // Android reconciles the final composition text into the DOM after compositionend; CodeMirror holds that
  // change until its next frame. The keyboard's Enter arrives inside that frame.
  lateFinalText(content, "hello 你好");
  await settle();
  enterKey(view);
  await runFrames();
  expect(texts()).toEqual(["hello 你好", "", "next"]);
});

it("a tap on another block inside that frame keeps the late final text", async () => {
  const view = mount();
  const content = view.contentDOM;
  content.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  content.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "你好" }));
  await settle();
  lateFinalText(content, "hello 你好");
  await settle();
  startEditing("b", 0);
  await runFrames();
  expect(texts()).toEqual(["hello 你好", "next"]);
});

it("a paste whose withheld text arrives inside that frame keeps the late final text", async () => {
  let answer!: (text: string) => void;
  vi.spyOn(clipboard, "readClipboardText").mockReturnValue(new Promise(resolve => { answer = resolve; }));
  const view = mount();
  const content = view.contentDOM;
  content.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  content.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "你好" }));
  await settle();
  content.dispatchEvent(Object.defineProperty(new Event("paste", { bubbles: true, cancelable: true }), "clipboardData",
    { value: { types: ["text/plain"], items: [], getData: () => "" } }));
  lateFinalText(content, "hello 你好");
  await settle();
  answer("pasted");
  await settle();
  await runFrames();
  expect(texts()).toEqual(["hello 你好pasted", "next"]);
});

it("an image whose file is saved inside that frame keeps the late final text", async () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:asset", revokeObjectURL: () => {} }));
  vi.spyOn(backend(), "clipboardFiles").mockRejectedValue(new Error("no paths"));
  let saved!: () => void;
  const save = vi.spyOn(backend(), "saveAsset").mockImplementation(name => new Promise(resolve => { saved = () => resolve(name); }));
  const view = mount();
  const content = view.contentDOM;
  const image = new File([new Uint8Array([137, 80, 78, 71])], "image.png", { type: "image/png" });
  Object.defineProperty(image, "arrayBuffer", { value: async () => new Uint8Array([137, 80, 78, 71]).buffer });
  content.dispatchEvent(Object.defineProperty(new Event("paste", { bubbles: true, cancelable: true }), "clipboardData",
    { value: { types: ["Files"], items: [{ kind: "file", getAsFile: () => image }], getData: () => "" } }));
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce());
  content.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  content.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "你好" }));
  await settle();
  lateFinalText(content, "hello 你好");
  await settle();
  expect(view.state.doc.toString()).toBe("hello "); // CodeMirror still holds the change
  saved();
  await vi.waitFor(() => expect(texts()[0]).toContain("../assets/"));
  await runFrames();
  expect(texts()[0]).toMatch(/^hello 你好!\[.*\]\(\.\.\/assets\/.+\.png\)$/);
  expect(view.state.doc.toString()).toBe(texts()[0]);
});

/** `request` asks for a paste, a word is composed, and its late final text is held when the paste's `answer` arrives. */
async function heldUnderPaste(request: (content: HTMLElement) => void, answer: () => void) {
  const view = mount();
  const content = view.contentDOM;
  request(content);
  content.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  content.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "你好" }));
  await settle();
  lateFinalText(content, "hello 你好");
  await settle();
  expect(view.state.doc.toString()).toBe("hello "); // CodeMirror still holds the change
  answer();
  for (let i = 0; i < 5; i++) await settle();
  await runFrames();
  expect(view.state.doc.toString()).toBe(texts()[0]);
}

it.each([
  // The block changed while the clipboard was read, so the link is not made, as after ordinary typing.
  ["paste as link", "editor/paste-as-link", "hello 你好"],
  ["paste as plain text", "editor/paste-plain", "hello 你好https://example.com/x"],
] as const)("%s whose clipboard text arrives inside that frame keeps the late final text", async (_name, command, expected) => {
  let answer!: (text: string) => void;
  vi.spyOn(clipboard, "readClipboardText").mockReturnValue(new Promise(resolve => { answer = resolve; }));
  await heldUnderPaste(() => expect(dispatchFocusedEditorCommand(command)).toBe(true), () => answer("https://example.com/x"));
  expect(texts()).toEqual([expected, "next"]);
});

it("a file paste that turns out to hold only a link inside that frame keeps the late final text", async () => {
  let answer!: () => void;
  vi.spyOn(backend(), "clipboardFiles").mockReturnValue(new Promise(resolve => { answer = () => resolve({ files: [], skipped: 0, truncated: false }); }));
  await heldUnderPaste(content => content.dispatchEvent(Object.defineProperty(new Event("paste", { bubbles: true, cancelable: true }), "clipboardData",
    { value: { types: ["Files", "text/plain"], items: [], getData: (type: string) => type === "text/plain" ? "https://example.com/x" : "" } })), () => answer());
  expect(texts()).toEqual(["hello 你好https://example.com/x", "next"]);
});

// Chromium answers `getData` only until the clipboard changes, so a text Tine has read can be gone when CodeMirror's own
// paste handler reads the event again (seen on an Android emulator, GH #767). Each row also runs with the text there throughout.
describe.each([["stays readable", Infinity], ["can be read only once", 1]])("a pasted text that %s", (_name, readable) => {
  function paste(view: EditorView, text: string, types = ["text/plain"]) {
    let reads = 0;
    const event = Object.defineProperty(new Event("paste", { bubbles: true, cancelable: true }), "clipboardData",
      { value: { types, items: [], getData: (type: string) => type === "text/plain" && reads++ < readable ? text : "" } });
    view.contentDOM.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  }
  const caret = (view: EditorView) => [view.state.selection.main.anchor, view.state.selection.main.head];

  it("is inserted at the caret and saved, and Undo takes it back", async () => {
    const view = mount("hello end");
    view.dispatch({ selection: { anchor: 6 } });
    paste(view, "pasted ");
    expect(texts()).toEqual(["hello pasted end", "next"]);
    expect(view.state.doc.toString()).toBe("hello pasted end");
    expect(caret(view)).toEqual([13, 13]);
    expect(undo()).toBe(true);
    await settle();
    expect(texts()).toEqual(["hello end", "next"]);
  });

  it("replaces the selection", () => {
    const view = mount("hello old end");
    view.dispatch({ selection: { anchor: 6, head: 9 } });
    paste(view, "new");
    expect(texts()).toEqual(["hello new end", "next"]);
    expect(caret(view)).toEqual([9, 9]);
  });

  it("goes in with the image beside it on the clipboard", async () => {
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:asset", revokeObjectURL: () => {} }));
    vi.spyOn(backend(), "readClipboardImage").mockResolvedValue(new Uint8Array([137, 80, 78, 71]));
    vi.spyOn(backend(), "saveAsset").mockImplementation(async name => name);
    paste(mount(), "pasted", ["text/plain", "image/png"]);
    await vi.waitFor(() => expect(texts()[0]).toMatch(/^hello pasted!\[.*\]\(\.\.\/assets\/.+\.png\)$/));
  });

  it("goes in at the caret, not as a line above it, after Cut with nothing selected", () => {
    const view = mount("one\ntwo\nthree");
    view.dispatch({ selection: { anchor: 5 } });
    view.contentDOM.dispatchEvent(Object.defineProperty(new Event("cut", { bubbles: true, cancelable: true }), "clipboardData",
      { value: { clearData() {}, setData() {} } }));
    expect(texts()[0]).toBe("one\ntwo\nthree"); // Tine keeps CodeMirror from cutting the line
    paste(view, "two");
    expect(texts()[0]).toBe("one\nttwowo\nthree");
  });
});

it("a text dropped after a paste goes in as it was dropped", () => {
  const view = mount();
  view.contentDOM.dispatchEvent(Object.defineProperty(new Event("paste", { bubbles: true, cancelable: true }),
    "clipboardData", { value: { types: ["text/plain"], files: [], items: [], getData: () => "pasted" } }));
  expect(texts()).toEqual(["hello pasted", "next"]);
  // CodeMirror passes a paste and a drop through these filters.
  const drop = view.state.facet(EditorView.clipboardInputFilter).reduce((text, filter) => filter(text, view.state), "dropped");
  expect(drop).toBe("dropped");
});

it("a paste of no text after an ordinary one does not insert the earlier text again", () => {
  const view = mount();
  for (const text of ["pasted", ""]) view.contentDOM.dispatchEvent(Object.defineProperty(new Event("paste", { bubbles: true, cancelable: true }),
    "clipboardData", { value: { types: text ? ["text/plain"] : [], items: [], getData: (type: string) => type === "text/plain" ? text : "" } }));
  expect(texts()).toEqual(["hello pasted", "next"]);
});

/** The parts of the browser's EditContext CodeMirror uses (Chrome on Android, CM 6.43). */
class FakeEditContext extends EventTarget {
  text: string; selectionStart: number; selectionEnd: number;
  constructor(init: { text?: string; selectionStart?: number; selectionEnd?: number } = {}) {
    super();
    this.text = init.text ?? ""; this.selectionStart = init.selectionStart ?? 0; this.selectionEnd = init.selectionEnd ?? 0;
  }
  updateText(from: number, to: number, text: string) { this.text = this.text.slice(0, from) + text + this.text.slice(to); }
  updateSelection(start: number, end: number) { this.selectionStart = start; this.selectionEnd = end; }
  updateSelectionBounds() {}
  updateControlBounds() {}
  updateCharacterBounds() {}
  attachedElements() { return []; }
}

/** What the keyboard sends through an EditContext: composition events and text updates on the context, never
 *  on the element. */
function composeOnContext(context: FakeEditContext, steps: string[], at: number) {
  context.dispatchEvent(new Event("compositionstart"));
  let prev = 0;
  for (const text of steps) {
    const update = Object.assign(new Event("textupdate"), { updateRangeStart: at, updateRangeEnd: at + prev, text,
      selectionStart: at + text.length, selectionEnd: at + text.length });
    context.dispatchEvent(update);
    prev = text.length;
  }
  context.dispatchEvent(new Event("compositionend"));
}

it("M3: with an EditContext, a finished composition is saved, and Enter then splits once keeping it", async () => {
  (window as { EditContext?: unknown }).EditContext = FakeEditContext;
  const view = mount();
  const context = (view.contentDOM as HTMLElement & { editContext?: unknown }).editContext as FakeEditContext;
  expect(context).toBeInstanceOf(FakeEditContext);
  composeOnContext(context, ["ni", "你好"], 6);
  await settle();
  expect(view.state.doc.toString()).toBe("hello 你好");
  expect(doc.byId.a.raw).toBe("hello 你好");
  enterKey(view);
  await runFrames();
  expect(texts()).toEqual(["hello 你好", "", "next"]);
});

it("Enter sent as insertParagraph after the late final composition change keeps the text", async () => {
  // Not claimed: the split. CodeMirror reads the late change and the paragraph together, as one change that is
  // not a lone newline, so it inserts a line break instead of replaying Enter (CM view 6.43.15 applyDOMChangeInner).
  const view = mount();
  const content = view.contentDOM;
  content.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  content.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "你好" }));
  await settle();
  const line = content.querySelector(".cm-line")!;
  lateFinalText(content, "hello 你好");
  await settle();
  insertParagraph(content, line);
  await settle();
  await runFrames();
  expect(texts().join("|").replace("\n", "")).toBe("hello 你好|next");
});

it("Enter sent as insertParagraph, replayed by CodeMirror as a key, splits once over the text on screen", async () => {
  const view = mount();
  const content = view.contentDOM;
  view.dispatch({ changes: { from: 6, insert: "你好" }, selection: { anchor: 8 }, userEvent: "input.type" });
  await settle();
  insertParagraph(content, content.querySelector(".cm-line")!);
  await settle();
  await runFrames();
  expect(texts()).toEqual(["hello 你好", "", "next"]);
});

/** What Chrome does for insertParagraph at the end of the line: beforeinput, then a new line element. */
function insertParagraph(content: HTMLElement, line: Element) {
  content.dispatchEvent(new InputEvent("beforeinput", { inputType: "insertParagraph", bubbles: true, cancelable: true }));
  const next = document.createElement("div"); next.className = "cm-line"; next.append(document.createElement("br"));
  line.after(next);
}

it("the opt-in Enter trace records event names, codes and lengths, and none of the typed text", async () => {
  const view = mount();
  const content = view.contentDOM;
  const trace = recordImeTrace();
  content.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "你" }));
  content.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "你好" }));
  await settle();
  lateFinalText(content, "hello 你好");
  await settle();
  enterKey(view);
  await runFrames();
  const text = await trace;
  expect(text).toMatch(/^EditContext=false focused editor=true editContext=false doc=6 dom=6 domLines=1/);
  expect(text).toMatch(/element compositionend dataLength=2 doc=6 /);
  expect(text).toMatch(/domLines=1 stored=6/);
  expect(text).toMatch(/element keydown key=Enter keyCode=13 isComposing=false/);
  expect(text).not.toMatch(/你|好|hello|next/);
  expect(texts()).toEqual(["hello 你好", "", "next"]);
});
