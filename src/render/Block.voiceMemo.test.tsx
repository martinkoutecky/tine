// GH #1127: a voice memo belongs to the block it began in, and what shows and
// stops it must not depend on the editor that began it still being there. The
// Android permission prompt closes the keyboard, ends the edit and hides the
// editing dock before the recording has even started.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createRoot, For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { EditorView } from "@codemirror/view";
import { Blob as NodeBlob } from "node:buffer";
import { readFileSync } from "node:fs";
vi.mock("../inputCapability", async (original) => ({
  ...(await original<typeof import("../inputCapability")>()),
  touchPrimary: () => true,
}));
import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { beginPageHeaderEdit, bindHost, deleteBlock, loadedPage, resetStore, setRaw, splitBlock, undo } from "../document";
import { loadSingle, reloadPage } from "../document/workingSet";
import { loadGraphPath } from "../graph";
import { submittedPages } from "../document/host/wiring.test.support";
import { doc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { installBackgroundFlush } from "../backgroundFlush";
import { dispatchFocusedEditorCommand } from "../actions/editorCommandBridge";
import { setGraphMeta } from "../graphSession";
import { setToasts, toasts } from "../toasts";
import { Toasts } from "../components/Toasts";
import { MobileKeyboardToolbar, NATIVE_IME_EVENT } from "../editor/MobileKeyboardToolbar";
import { editorAssets } from "../editor/editorAssets";
import { isRecordingAudio, stopVoiceMemo } from "../mediaCapture";
import type { BlockDto, PageDto } from "../types";
import { Block, SurfaceContext } from "./BlockView";
import { setPreserveEditorBlur } from "../ui";

const STORED = "20261223_memo.m4a";
const LINK = `![](../assets/${STORED})`;

beforeAll(async () => {
  await initParser();
});

beforeEach(() => {
  setGraphMeta({ root: "/graphs/A" } as never);
});

let disposers: (() => void)[] = [];

afterEach(async () => {
  stopVoiceMemo();
  await settle();
  disposers.splice(0).forEach((dispose) => dispose());
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  resetStore();
  setToasts([]);
  setGraphMeta(null);
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(node, root);
  disposers.push(dispose);
  return { root, dispose };
}

const blk = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [] });
const page = (name: string, blocks: BlockDto[]): PageDto => ({ name, kind: "page", title: name, pre_block: null, blocks });
const tick = () => new Promise<void>((resolve) => setTimeout(resolve, 0));
async function settle() {
  for (let i = 0; i < 8; i++) await tick();
}

/** The mobile app surface: the blocks of `name`, the editing dock and the toasts. */
function app(name: string) {
  mount(() => <><MobileKeyboardToolbar /><Toasts /></>);
  const blocks = mount(() => <For each={loadedPage(name)?.roots ?? []}>{(id) => <Block id={id} />}</For>);
  return blocks;
}

function ime(up: boolean) {
  window.dispatchEvent(new CustomEvent(NATIVE_IME_EVENT, { detail: up }));
}

/** Every Stop control a person could see and press. */
function stopControls(): HTMLButtonElement[] {
  return Array.from(document.querySelectorAll("button")).filter((button) =>
    !button.closest("[hidden]")
    && [button.getAttribute("aria-label"), button.textContent?.trim()].includes("Stop recording"));
}

const dockStop = () => stopControls().find((button) => !button.closest(".toast"))!;

function nativeRecorder(start: () => Promise<unknown> = async () => ({ status: "recording" })) {
  return {
    start: vi.spyOn(backend(), "startRecording").mockImplementation(start as never),
    stop: vi.spyOn(backend(), "stopRecording").mockResolvedValue({ status: "ok", path: "/cache/tine_memo_1.m4a", ext: "m4a" } as never),
    import: vi.spyOn(backend(), "importNativeCapture").mockResolvedValue(STORED),
  };
}

/** Edit block `index` of `name` with the keyboard up and tap the dock's mic. */
async function tapMic(root: HTMLElement, id: string) {
  startEditing(id, 0);
  await settle();
  (maybeEditorIn(root) as EditorDriver).element.focus();
  ime(true);
  expect(dispatchFocusedEditorCommand("editor/voice-memo")).toBe(true);
  await settle();
}

/** The Android order: the dialog blurs the editor and closes the keyboard. */
function closeEditorLikeThePrompt(root: HTMLElement) {
  const hasFocus = vi.spyOn(document, "hasFocus").mockReturnValue(true);
  (maybeEditorIn(root) as EditorDriver).element.blur();
  hasFocus.mockRestore();
  ime(false);
}

function memoBlocks(...raws: string[]) {
  loadSingle(page("Memo", raws.map((raw, i) => blk(`memo-${i}`, raw))));
  return loadedPage("Memo")!.roots;
}

describe("a voice memo started in the mobile editor", () => {
  it("keeps a Stop control when the permission prompt closes the editor, and puts the link in the block", async () => {
    const [a] = memoBlocks("meeting");
    const blocks = app("Memo");
    let allow!: (value: unknown) => void;
    nativeRecorder(() => new Promise((resolve) => { allow = resolve; }));
    await tapMic(blocks.root, a);
    closeEditorLikeThePrompt(blocks.root);
    await settle();
    expect(editingId()).toBeNull();
    allow({ status: "recording" });
    await settle();

    expect(stopControls()).toHaveLength(1);
    stopControls()[0].click();
    await settle();

    expect(isRecordingAudio()).toBe(false);
    expect(doc.byId[a].raw).toBe(`meeting\n${LINK}`);
    expect(stopControls()).toHaveLength(0);
    undo();
    expect(doc.byId[a].raw).toBe("meeting");
  });

  it("keeps the Stop control when the user closes its notice area by other means: no close button", async () => {
    const [a] = memoBlocks("one");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    const notice = stopControls().find((button) => button.closest(".toast"))!.closest<HTMLElement>(".toast")!;
    expect(notice.querySelector(".toast-close")).toBeNull();
    notice.click();
    expect(stopControls().length).toBeGreaterThan(0);
  });

  it("puts the link at the caret while the same editor is still open", async () => {
    const [a] = memoBlocks("");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    dispatchFocusedEditorCommand("editor/voice-memo");
    await settle();
    expect(doc.byId[a].raw).toBe(LINK);
  });

  it("puts the link in the block it began in while another block is edited, and leaves that one alone", async () => {
    const [a, b] = memoBlocks("first\nid:: 11111111-1111-4111-8111-111111111111", "second");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    startEditing(b, 0);
    await settle();
    stopControls()[0].click();
    await settle();
    expect(doc.byId[a].raw).toBe(`first\n${LINK}\nid:: 11111111-1111-4111-8111-111111111111`);
    expect(doc.byId[b].raw).toBe("second");
  });

  it("shows the link in an editor reopened on the same block, and keeps what is typed there", async () => {
    const [a] = memoBlocks("first");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    closeEditorLikeThePrompt(blocks.root);
    await settle();
    startEditing(a, 5);
    await settle();
    stopControls()[0].click();
    await settle();
    // A new last line; the caret at the very end of the text stays before it.
    const editor = maybeEditorIn(blocks.root) as EditorDriver;
    expect(editor.value()).toBe(`first\n${LINK}`);
    expect(editor.selection()).toEqual([5, 5]);
    editor.type("!");
    expect(doc.byId[a].raw).toBe(`first!\n${LINK}`);
  });

  it("keeps the recording and names the file when the block has been deleted", async () => {
    const [a, b] = memoBlocks("gone", "stays");
    const blocks = app("Memo");
    const recorder = nativeRecorder();
    await tapMic(blocks.root, a);
    endEdit("blur");
    deleteBlock(a);
    await settle();
    stopControls()[0].click();
    await settle();
    expect(recorder.import).toHaveBeenCalledOnce();
    expect(toasts().some((toast) => toast.message.includes(`assets/${STORED}`) && toast.sticky)).toBe(true);
    expect(doc.byId[b].raw).toBe("stays");
  });

  it("follows the block through an outside reload that renumbers it", async () => {
    const [a] = memoBlocks("target");
    const editor = app("Memo");
    nativeRecorder();
    await tapMic(editor.root, a);
    endEdit("blur");
    reloadPage(page("Memo", [blk("new-0", "added by sync"), blk("new-1", "target")]));
    stopVoiceMemo();
    await settle();
    expect(loadedPage("Memo")!.roots.map((id) => doc.byId[id].raw)).toEqual(["added by sync", `target\n${LINK}`]);
  });

  it("finds its block again after an edit around it was undone", async () => {
    const [a] = memoBlocks("alpha beta");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    endEdit("blur");
    splitBlock(a, 5);
    undo();
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toBe(`alpha beta\n${LINK}`);
  });

  it("survives the app going to the background", async () => {
    const [a] = memoBlocks("walk");
    const blocks = app("Memo");
    nativeRecorder();
    let hidden = false;
    disposers.push(installBackgroundFlush({
      endEdit: () => endEdit("graph-switch"), flushAll: () => Promise.resolve(true), closeInFlight: () => false,
      isHidden: () => hidden,
    }));
    await tapMic(blocks.root, a);
    hidden = true;
    document.dispatchEvent(new Event("visibilitychange"));
    ime(false);
    await settle();
    hidden = false;
    expect(stopControls()).toHaveLength(1);
    stopControls()[0].click();
    await settle();
    expect(doc.byId[a].raw).toBe(`walk\n${LINK}`);
  });

  it("says so and records nothing when permission is refused", async () => {
    const [a] = memoBlocks("kept");
    const blocks = app("Memo");
    nativeRecorder(() => Promise.reject(new Error("Microphone permission denied")));
    await tapMic(blocks.root, a);
    expect(isRecordingAudio()).toBe(false);
    expect(stopControls()).toHaveLength(0);
    expect(toasts().some((toast) => toast.message.includes("permission denied"))).toBe(true);
    expect(doc.byId[a].raw).toBe("kept");
  });
});

/** Start a memo in `a`, lose the editor to the prompt, reopen it and compose a word there. */
async function composingInReopenedEditor() {
  const [a] = memoBlocks("first ");
  const blocks = app("Memo");
  nativeRecorder();
  await tapMic(blocks.root, a);
  closeEditorLikeThePrompt(blocks.root);
  await settle();
  startEditing(a, 6);
  await settle();
  const editor = maybeEditorIn(blocks.root) as EditorDriver;
  editor.focus();
  editor.compositionStart();
  const compose = (value: string) =>
    editor.input(value, value.length, { inputType: "insertCompositionText", data: value.slice(-1), isComposing: true });
  compose("first he");
  stopVoiceMemo();
  await settle();
  return { a, editor, compose };
}

/** Start a memo in a block of `raw`, lose the editor to the prompt and reopen it at `caret`. */
async function reopened(raw: string, caret: number) {
  const [a] = memoBlocks(raw);
  const blocks = app("Memo");
  nativeRecorder();
  await tapMic(blocks.root, a);
  closeEditorLikeThePrompt(blocks.root);
  await settle();
  startEditing(a, caret);
  await settle();
  const editor = maybeEditorIn(blocks.root) as EditorDriver;
  editor.focus();
  ime(true);
  await settle();
  return { a, editor };
}

describe("where the link goes when the block is not simply the one still open", () => {
  it("waits for a word being composed in a reopened editor, then goes in as a new last line", async () => {
    const { a, editor, compose } = await composingInReopenedEditor();
    compose("first hello");
    expect(doc.byId[a].raw).toBe("first hello");
    editor.compositionEnd();
    await settle();
    expect(editor.value()).toBe(`first hello\n${LINK}`);
    expect(doc.byId[a].raw).toBe(`first hello\n${LINK}`);
    expect(editor.selection()).toEqual([11, 11]);
    editor.type("!");
    expect(doc.byId[a].raw).toBe(`first hello!\n${LINK}`);
  });

  it("stops at once from the dock while a word is composed in the editor it began in, and goes in after the word", async () => {
    const [a] = memoBlocks("first ");
    const blocks = app("Memo");
    const recorder = nativeRecorder();
    await tapMic(blocks.root, a);
    const editor = maybeEditorIn(blocks.root) as EditorDriver;
    editor.select(6);
    editor.compositionStart();
    const compose = (value: string) =>
      editor.input(value, value.length, { inputType: "insertCompositionText", data: value.slice(-1), isComposing: true });
    compose("first he");
    dockStop().click();
    await settle();
    expect(recorder.stop).toHaveBeenCalledOnce();
    expect(isRecordingAudio()).toBe(false);
    expect(doc.byId[a].raw).toBe("first he");
    compose("first hello");
    editor.compositionEnd();
    await settle();
    expect(doc.byId[a].raw).toBe(`first hello${LINK}`);
  });

  it("keeps text selected in a reopened editor, and that selection", async () => {
    const { a, editor } = await reopened("some chosen words", 0);
    editor.select(5, 11, "backward");
    dockStop().click();
    await settle();
    expect(doc.byId[a].raw).toBe(`some chosen words\n${LINK}`);
    expect(editor.selection()).toEqual([5, 11]);
    expect(editor.direction()).toBe("backward");
    expect(document.activeElement).toBe(editor.element);
  });

  it("goes in once, as the last line, when the block is open in two panes, and moves neither focus nor caret", async () => {
    const [a] = memoBlocks("two panes");
    mount(() => <><MobileKeyboardToolbar /><Toasts /></>);
    const main = mount(() => <SurfaceContext.Provider value="main"><Block id={a} /></SurfaceContext.Provider>);
    const side = mount(() => <SurfaceContext.Provider value="sidebar"><Block id={a} /></SurfaceContext.Provider>);
    nativeRecorder();
    await tapMic(main.root, a);
    endEdit("blur");
    await settle();
    startEditing(a, 0);
    await settle();
    const [one, other] = [maybeEditorIn(main.root), maybeEditorIn(side.root)] as EditorDriver[];
    other.select(9);
    one.focus();
    one.select(3);
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toBe(`two panes\n${LINK}`);
    expect([one.value(), other.value()]).toEqual([doc.byId[a].raw, doc.byId[a].raw]);
    expect(document.activeElement).toBe(one.element);
    expect(one.selection()).toEqual([3, 3]);
    other.focus();
    expect(other.selection()).toEqual([9, 9]);
  });

  it("leaves the focus in Find, and gives the editor its caret back with the focus", async () => {
    const { a, editor } = await reopened("look here", 0);
    editor.select(4);
    const find = document.body.appendChild(document.createElement("input"));
    setPreserveEditorBlur(true);
    disposers.push(() => { setPreserveEditorBlur(false); });
    find.focus();
    stopVoiceMemo();
    await settle();
    expect(document.activeElement).toBe(find);
    expect(doc.byId[a].raw).toBe(`look here\n${LINK}`);
    editor.focus();
    expect(editor.selection()).toEqual([4, 4]);
  });

  it("is undone on its own, without the typing before it", async () => {
    const { a, editor } = await reopened("typed", 5);
    editor.type(" more");
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toBe(`typed more\n${LINK}`);
    undo();
    expect(doc.byId[a].raw).toBe("typed more");
  });

  it("stays in the code while its block's code is edited", async () => {
    const { a, editor } = await reopened("```js\nlet x;\n```", 8);
    expect(editor.value()).toBe("let x;");
    editor.select(3);
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toBe(`\`\`\`js\nlet x;\n\`\`\`\n${LINK}`);
    expect(editor.value()).toBe("let x;");
    expect(editor.selection()).toEqual([3, 3]);
    editor.type("s");
    expect(doc.byId[a].raw).toBe(`\`\`\`js\nlets x;\n\`\`\`\n${LINK}`);
  });

  it("keeps text that CodeMirror has not reported yet", async () => {
    const { a, editor } = await reopened("first", 5);
    if (editor.kind !== "cm6") return; // the textarea reports every input at once
    const view = EditorView.findFromDOM(editor.element)!;
    // CodeMirror holds a DOM change back for a frame on Android.
    (view as unknown as { observer: { delayedFlush: number } }).observer.delayedFlush = 1;
    document.createTreeWalker(editor.element, NodeFilter.SHOW_TEXT).nextNode()!.nodeValue = "first word";
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toBe(`first word\n${LINK}`);
    expect(editor.value()).toBe(doc.byId[a].raw);
  });

  it("still lands when that editor closes with the word unfinished", async () => {
    const { a } = await composingInReopenedEditor();
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toContain("first he");
    expect(doc.byId[a].raw.split(LINK)).toHaveLength(2);
  });

  it("never writes into a block that was deleted, also when a reload gives its key out again", async () => {
    const [a] = memoBlocks("gone", "stays");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    endEdit("blur");
    deleteBlock(a);
    reloadPage(page("Memo", [blk(a, "unrelated"), blk("x", "stays")]));
    reloadPage(page("Memo", [blk(a, "unrelated"), blk("x", "stays"), blk("y", "more")]));
    stopVoiceMemo();
    await settle();
    expect(loadedPage("Memo")!.roots.map((id) => doc.byId[id].raw)).toEqual(["unrelated", "stays", "more"]);
    expect(toasts().some((toast) => toast.message.includes(`assets/${STORED}`) && toast.sticky)).toBe(true);
  });

  it("leaves a page header alone once its editor has closed, and names the file", async () => {
    loadSingle({ ...page("Memo", [blk("body", "text")]), pre_block: "icon:: x" });
    const header = beginPageHeaderEdit("Memo")!;
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, header);
    closeEditorLikeThePrompt(blocks.root);
    await settle();
    stopVoiceMemo();
    await settle();
    expect(doc.byId[header].raw).toBe("icon:: x");
    expect(toasts().some((toast) => toast.message.includes(`assets/${STORED}`) && toast.sticky)).toBe(true);
  });

  it.each([
    ["under an existing page header", { ...page("Memo", [blk("a", "type:: meeting")]), pre_block: "icon:: x" }],
    ["with blocks below it", page("Memo", [{ ...blk("a", "type:: meeting"), children: [blk("b", "below")] }])],
  ])("still lands in a first block of properties %s, which is no page header", async (_, dto) => {
    loadSingle(dto);
    const [a] = loadedPage("Memo")!.roots;
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    endEdit("blur");
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toContain(LINK);
    expect(toasts().some((toast) => toast.message.includes(STORED))).toBe(false);
  });

  it("still lands in an empty first block, which is no page header", async () => {
    const [a] = memoBlocks("");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    closeEditorLikeThePrompt(blocks.root);
    await settle();
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toBe(LINK);
  });

  it("keeps the first recording's block when a second start is refused", async () => {
    const [a] = memoBlocks("target");
    const blocks = app("Memo");
    let starts = 0;
    let allow!: (value: unknown) => void;
    nativeRecorder(() => starts++ ? Promise.reject(new Error("Already recording"))
      : new Promise((resolve) => { allow = resolve; }));
    await tapMic(blocks.root, a);
    dispatchFocusedEditorCommand("editor/voice-memo");
    await settle();
    allow({ status: "recording" });
    await settle();
    endEdit("blur");
    reloadPage(page("Memo", [blk("new-0", "added by sync"), blk("new-1", "target")]));
    stopVoiceMemo();
    await settle();
    expect(doc.byId["new-1"].raw).toBe(`target\n${LINK}`);
  });

  it("writes nothing into a Quick Capture draft cleared while the audio was being saved", async () => {
    const [a] = memoBlocks("old draft");
    let saved!: (name: string) => void;
    const save = vi.spyOn(backend(), "captureSaveAsset").mockImplementation(() => new Promise((resolve) => { saved = resolve; }));
    mount(() => <Toasts />);
    const editor = desktopEditor(a, true);
    startEditing(a, 0);
    await editor.assets.desktopVoiceMemoToggle();
    endEdit("blur");
    editor.close();
    await settle();
    expect(save).toHaveBeenCalledOnce();
    // Cancel and a successful File both clear the draft in place and open a new editor on it.
    setRaw(a, "");
    const blocks = mount(() => <Block id={a} />);
    startEditing(a, 0);
    await settle();
    saved("20261223_memo.webm");
    await settle();
    expect(doc.byId[a].raw).toBe("");
    expect((maybeEditorIn(blocks.root) as EditorDriver).value()).toBe("");
    expect(toasts().some((toast) => toast.message.includes("assets/20261223_memo.webm") && toast.sticky)).toBe(true);
  });

  it("leaves Stop to the dock's mic while the dock is up, and shows the notice the moment it goes", async () => {
    // The stylesheet's own rules for a notice under the dock.
    const style = document.head.appendChild(document.createElement("style"));
    style.textContent = readFileSync("src/styles/app.css", "utf8")
      .match(/[^{}\/]*data-mobile-editing-dock[^{}]*\.toast[^{}]*\{[^{}]*\}/g)?.join("\n") ?? "";
    disposers.push(() => style.remove());
    const shown = (el: Element | null): boolean => !el || (getComputedStyle(el).display !== "none" && shown(el.parentElement));
    const where = () => stopControls().filter(shown).map((button) => button.closest(".toast") ? "notice" : "dock");
    const [a] = memoBlocks("one");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    expect(where()).toEqual(["dock"]);
    closeEditorLikeThePrompt(blocks.root);
    await settle();
    expect(where()).toEqual(["notice"]);
  });
});

class FakeRecorder {
  state: RecordingState = "inactive";
  mimeType = "audio/webm";
  ondataavailable: ((event: BlobEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  onstop: ((event: Event) => void) | null = null;
  start() { this.state = "recording"; }
  stop() {
    this.state = "inactive";
    this.ondataavailable?.({ data: new NodeBlob([new Uint8Array([1, 2])], { type: this.mimeType }) } as unknown as BlobEvent);
    queueMicrotask(() => this.onstop?.(new Event("stop")));
  }
}

/** The desktop `/record` path of one editor on block `id`, closable. */
function desktopEditor(id: string, capture = false) {
  vi.stubGlobal("Blob", NodeBlob);
  Object.defineProperty(URL, "createObjectURL", { configurable: true, value: () => "blob:memo" });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: () => {} });
  vi.stubGlobal("MediaRecorder", FakeRecorder);
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: { getUserMedia: vi.fn(async () => ({ getTracks: () => [] })) },
  });
  const element = document.body.appendChild(document.createElement("textarea"));
  let mounted = true;
  return createRoot((dispose) => {
    const assets = editorAssets({ id, element: () => element, mounted: () => mounted, settled: () => true, keepingPlace: (write) => write(), insert: () => {}, capture });
    return { assets, close: () => { mounted = false; dispose(); element.remove(); } };
  });
}

describe("a voice recording started with /record on the desktop", () => {
  it("is not dropped when its editor closes, and lands in its block", async () => {
    const [a] = memoBlocks("desk");
    mount(() => <Toasts />);
    vi.spyOn(backend(), "saveAsset").mockResolvedValue("20261223_memo.webm");
    const editor = desktopEditor(a);
    startEditing(a, 0);
    await editor.assets.desktopVoiceMemoToggle();
    endEdit("blur");
    editor.close();
    expect(isRecordingAudio()).toBe(true);
    stopControls()[0].click();
    await settle();
    expect(doc.byId[a].raw).toBe("desk\n![](../assets/20261223_memo.webm)");
  });

  it("is saved and linked before a graph switch takes its graph away", async () => {
    await bindHost();
    loadSingle({ ...page("Memo", [blk("memo-0", "desk")]), id: "pages/Memo.md", rev: "r1" } as PageDto);
    const [a] = loadedPage("Memo")!.roots;
    mount(() => <Toasts />);
    const save = vi.spyOn(backend(), "saveAsset").mockResolvedValue("20261223_memo.webm");
    const submit = vi.spyOn(backend(), "pageSubmit");
    const editor = desktopEditor(a);
    await editor.assets.desktopVoiceMemoToggle();
    editor.close();
    vi.spyOn(backend(), "inspectGraphAccess").mockResolvedValue({ graph_root: "/graphs/B", external_assets_path: null, approved: true, same_graph: false });
    vi.spyOn(backend(), "loadGraph").mockRejectedValue(new Error("B will not open"));
    vi.spyOn(backend(), "appPlatform").mockResolvedValue("desktop");
    await expect(loadGraphPath("/graphs/B")).rejects.toThrow("B will not open");
    expect(save).toHaveBeenCalledOnce();
    expect(isRecordingAudio()).toBe(false);
    expect(submittedPages(submit, "Memo").at(-1)?.blocks[0].raw).toBe("desk\n![](../assets/20261223_memo.webm)");
  });
});
