// GH #1127: a voice memo belongs to the block it began in, and what shows and
// stops it must not depend on the editor that began it still being there. The
// Android permission prompt closes the keyboard, ends the edit and hides the
// editing dock before the recording has even started.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createRoot, For, Show, type JSX } from "solid-js";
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
import { beginPageHeaderEdit, bindHost, createPage, deleteBlock, flushAll, loadedPage, resetStore, setRaw, splitBlock, undo } from "../document";
import { loadSingle, reloadPage } from "../document/workingSet";
import { loadGraphPath } from "../graph";
import { createSafeCloseCoordinator } from "../navigation";
import { submittedPages } from "../document/host/wiring.test.support";
import { pageToDto } from "../document/convert";
import { doc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { installBackgroundFlush } from "../backgroundFlush";
import { cellOwner } from "../actions";
import { dispatchFocusedEditorCommand } from "../actions/editorCommandBridge";
import { setGraphMeta } from "../graphSession";
import { pushToast, setToasts, toasts } from "../toasts";
import { Toasts } from "../components/Toasts";
import { MobileKeyboardToolbar, NATIVE_IME_EVENT } from "../editor/MobileKeyboardToolbar";
import { editorAssets } from "../editor/editorAssets";
import { isRecordingAudio, stopVoiceMemo } from "../mediaCapture";
import type { BlockDto, PageDto } from "../types";
import { Block, CaptureCtx, SurfaceContext } from "./BlockView";
import { SheetCellContext } from "../sheet/context";
import { Editor } from "../editor/ClassicBlockEditor";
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
async function reopened(raw: string, caret: number, format: "md" | "org" = "md") {
  loadSingle({ ...page("Memo", [blk("memo-0", raw)]), format });
  const [a] = loadedPage("Memo")!.roots;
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
  it("waits past the word composed in a reopened editor, until that editor closes", async () => {
    const { a, editor, compose } = await composingInReopenedEditor();
    compose("first hello");
    editor.compositionEnd();
    await settle();
    expect(editor.value()).toBe("first hello");
    expect(editor.selection()).toEqual([11, 11]);
    editor.type("!");
    expect(doc.byId[a].raw).toBe("first hello!");
    endEdit("blur");
    await settle();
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

  it("goes in once, after the last of two panes on the block has closed", async () => {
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
    one.focus();
    one.select(3);
    stopVoiceMemo();
    await settle();
    expect([one.value(), other.value(), doc.byId[a].raw]).toEqual(["two panes", "two panes", "two panes"]);
    expect(document.activeElement).toBe(one.element);
    expect(one.selection()).toEqual([3, 3]);
    side.dispose();
    await settle();
    expect(doc.byId[a].raw).toBe("two panes");
    expect(waitingNotices()).toHaveLength(1);
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toBe(`two panes\n${LINK}`);
    expect(waitingNotices()).toHaveLength(0);
  });

  it("leaves the focus in Find while a reopened editor is open", async () => {
    const { a, editor } = await reopened("look here", 0);
    editor.select(4);
    const find = document.body.appendChild(document.createElement("input"));
    setPreserveEditorBlur(true);
    disposers.push(() => { setPreserveEditorBlur(false); });
    find.focus();
    stopVoiceMemo();
    await settle();
    expect(document.activeElement).toBe(find);
    editor.focus();
    expect(editor.selection()).toEqual([4, 4]);
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toBe(`look here\n${LINK}`);
  });

  it("is undone on its own, without the typing before it", async () => {
    const { a, editor } = await reopened("typed", 5);
    editor.type(" more");
    stopVoiceMemo();
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toBe(`typed more\n${LINK}`);
    undo();
    expect(doc.byId[a].raw).toBe("typed more");
  });

  it("goes in after text that CodeMirror had not reported when its editor closed", async () => {
    const { a, editor } = await reopened("first", 5);
    if (editor.kind !== "cm6") return; // the textarea reports every input at once
    const view = EditorView.findFromDOM(editor.element)!;
    stopVoiceMemo();
    await settle();
    // CodeMirror holds a DOM change back for a frame on Android.
    (view as unknown as { observer: { delayedFlush: number } }).observer.delayedFlush = 1;
    document.createTreeWalker(editor.element, NodeFilter.SHOW_TEXT).nextNode()!.nodeValue = "first word";
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toBe(`first word\n${LINK}`);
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

  it("names the file for a first block of properties that ends in a newline: the save makes it the page header", async () => {
    const [a] = memoBlocks("");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    (maybeEditorIn(blocks.root) as EditorDriver).input("type:: meeting\n");
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toBe("type:: meeting\n");
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toBe("type:: meeting\n");
    expect(toasts().some((toast) => toast.message.includes(`assets/${STORED}`) && toast.sticky)).toBe(true);
    expect(pageToDto("Memo")).toMatchObject({ pre_block: "type:: meeting", blocks: [] });
  });

  it("still lands in a block below the first one, also a nested one", async () => {
    loadSingle(page("Memo", [{ ...blk("a", "above"), children: [blk("b", "type:: meeting")] }]));
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, "b");
    endEdit("blur");
    stopVoiceMemo();
    await settle();
    expect(doc.byId.b.raw).toContain(LINK);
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

const waitingNotices = () => toasts().filter((toast) => toast.message.includes("when you leave the block"));
const namedFile = () => toasts().some((toast) => toast.message.includes(`assets/${STORED}`) && toast.sticky);

describe("a link that arrives while the block is open in another editor", () => {
  const ID = "11111111-1111-4111-8111-111111111111";
  const property = (format: "md" | "org", key: string, value: string) => format === "md"
    ? { before: `meeting\n${key}:: ${value}`, after: "" }
    : { before: `meeting\n:PROPERTIES:\n:${key}: ${value}`, after: "\n:END:" };
  // A hidden line, a visible one, and a second group below the text: a write to the stored text regroups them.
  const REGROUPED = `title\nid:: ${ID}\nowner:: me\na paragraph\nstatus:: open`;

  it.each([
    ["a plain block", "some chosen words"],
    ["properties around the text", REGROUPED],
    ["a code block", "```js\nlet x = 1;\n```"],
  ])("leaves text, caret, selection and focus alone, says so, and goes in when it closes (%s)", async (_, raw) => {
    const { a, editor } = await reopened(raw, raw.indexOf("let") > 0 ? 8 : 0);
    const shown = editor.value();
    const from = Math.max(0, shown.indexOf("paragraph")), at = from + 3;
    editor.select(from, at, "backward");
    dockStop().click();
    await settle();
    expect(doc.byId[a].raw).toBe(raw);
    expect(editor.value()).toBe(shown);
    expect(editor.selection()).toEqual([from, at]);
    expect(editor.direction()).toBe("backward");
    expect(document.activeElement).toBe(editor.element);
    expect(waitingNotices()).toHaveLength(1);
    editor.select(at);
    editor.type("X");
    editor.type("Y");
    const typed = shown.slice(0, at) + "XY" + shown.slice(at);
    expect(editor.value()).toBe(typed);
    expect(editor.selection()).toEqual([at + 2, at + 2]);
    expect(doc.byId[a].raw).not.toContain(STORED);
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw.split(LINK)).toHaveLength(2);
    expect(waitingNotices()).toHaveLength(0);
    for (const line of typed.split("\n")) expect(doc.byId[a].raw.split("\n")).toContain(line);
    startEditing(a, 0);
    await settle();
    expect((maybeEditorIn() as EditorDriver).value().split("\n").at(-1)).toBe(LINK);
  });

  it.each(["a click on another block", "Escape", "the app going to the background"])("goes in after %s", async (way) => {
    const [a, b] = memoBlocks("first", "second");
    const blocks = app("Memo");
    nativeRecorder();
    let hidden = false;
    disposers.push(installBackgroundFlush({
      endEdit: () => endEdit("graph-switch"), flushAll: () => Promise.resolve(true), closeInFlight: () => false,
      isHidden: () => hidden,
    }));
    await tapMic(blocks.root, a);
    closeEditorLikeThePrompt(blocks.root);
    await settle();
    startEditing(a, 5);
    await settle();
    const editor = maybeEditorIn(blocks.root) as EditorDriver;
    editor.focus();
    stopVoiceMemo();
    await settle();
    editor.type("!");
    expect(doc.byId[a].raw).toBe("first!");
    if (way === "Escape") editor.keydown({ key: "Escape" });
    else if (way === "a click on another block") {
      const content = blocks.root.querySelector<HTMLElement>(`[data-block-id="${b}"] .block-content`)!;
      for (const type of ["mousedown", "mouseup", "click"]) content.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true }));
      await settle();
      expect(editingId()).toBe(b);
    } else {
      hidden = true;
      document.dispatchEvent(new Event("visibilitychange"));
    }
    await settle();
    expect(editingId()).not.toBe(a);
    expect(doc.byId[a].raw).toBe(`first!\n${LINK}`);
    expect(doc.byId[b].raw).toBe("second");
  });

  it("asks what the block is when it closes: a page header by then gets nothing, and the file is named", async () => {
    const { a, editor } = await reopened("meeting", 7);
    stopVoiceMemo();
    await settle();
    editor.input("type:: meeting\n");
    expect(namedFile()).toBe(false);
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toBe("type:: meeting\n");
    expect(namedFile()).toBe(true);
    expect(waitingNotices()).toHaveLength(0);
  });

  it("still goes in when the block only looked like a page header while it was edited", async () => {
    const { a, editor } = await reopened("meeting", 7);
    editor.input("type:: meeting\n");
    stopVoiceMemo();
    await settle();
    expect(namedFile()).toBe(false);
    editor.input("ordinary text");
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toBe(`ordinary text\n${LINK}`);
    expect(namedFile()).toBe(false);
  });

  it("names the file when the block is deleted while the link waits", async () => {
    const { a } = await reopened("gone", 4);
    stopVoiceMemo();
    await settle();
    expect(waitingNotices()).toHaveLength(1);
    deleteBlock(a);
    await settle();
    expect(namedFile()).toBe(true);
    expect(waitingNotices()).toHaveLength(0);
  });

  it.each(["quitting", "a graph switch"])("is in the same save as the editor's last text on %s", async (way) => {
    const name = `Saved on ${way}`;
    await bindHost();
    await createPage(name, page(name, [blk("memo-0", "note")]));
    loadSingle((await backend().getPage(name, "page"))!);
    const [a] = loadedPage(name)!.roots;
    const blocks = app(name);
    nativeRecorder();
    await tapMic(blocks.root, a);
    endEdit("blur");
    await settle();
    startEditing(a, 4);
    await settle();
    const editor = maybeEditorIn(blocks.root) as EditorDriver;
    editor.focus();
    stopVoiceMemo();
    await settle();
    expect(waitingNotices()).toHaveLength(1);
    const submit = vi.spyOn(backend(), "pageSubmit");
    editor.type("s");
    if (way === "quitting") {
      const yes = () => Promise.resolve(true), nothing = () => {};
      await createSafeCloseCoordinator({
        blurActive: () => (document.activeElement as HTMLElement | null)?.blur(), endEdit: () => endEdit("graph-switch"),
        flushPdfWork: yes, flushAll, confirmDiscard: yes, flushSession: async () => {}, setTransition: nothing,
        notifyPdfFailure: nothing, notifyStillSaving: nothing, notifyConfirmationFailure: nothing,
      }).prepare();
    } else {
      vi.spyOn(backend(), "inspectGraphAccess").mockResolvedValue({ graph_root: "/graphs/B", external_assets_path: null, approved: true, same_graph: false });
      vi.spyOn(backend(), "loadGraph").mockRejectedValue(new Error("B will not open"));
      vi.spyOn(backend(), "appPlatform").mockResolvedValue("desktop");
      await expect(loadGraphPath("/graphs/B")).rejects.toThrow("B will not open");
    }
    expect(submittedPages(submit, name).map((sent) => sent.blocks[0].raw)).toEqual([`notes\n${LINK}`]);
  });

  it.each((["md", "org"] as const).flatMap((format) => ([["heading", "tr", "ue"], ["id", ID.slice(0, -1), "1"], ["collapsed", "tr", "ue"]] as const)
    .map(([key, typed, rest]) => [format, key, typed, rest] as const)))(
    "waits while a hidden property is typed by hand there (%s %s)", async (format, key, typed, rest) => {
      const { a, editor } = await reopened("meeting", 7, format);
      const { before, after } = property(format, key, typed);
      editor.input(before + after, before.length);
      stopVoiceMemo();
      await settle();
      expect(editor.value()).toBe(before + after);
      expect(editor.selection()).toEqual([before.length, before.length]);
      for (const letter of rest) editor.type(letter);
      await settle();
      expect(editor.value()).toBe(before + rest + after);
      expect(doc.byId[a].raw).not.toContain(STORED);
      endEdit("blur");
      await settle();
      const lines = doc.byId[a].raw.split("\n");
      const own = property(format, key, typed + rest).before.split("\n").at(-1)!;
      expect(lines.filter((line) => line.includes(STORED))).toHaveLength(1);
      expect(lines).toContain(own);
      startEditing(a, 0);
      await settle();
      expect((maybeEditorIn() as EditorDriver).value().split("\n").at(-1)).toContain(STORED);
    });

  it("waits while that editor holds a draft the block refused, and keeps both", async () => {
    const rows = `\n:PROPERTIES:\n:id: ${ID}\n:END:`;
    const { a, editor } = await reopened(`one${rows}`, 3);
    const quiet = (event: ErrorEvent) => event.preventDefault();
    window.addEventListener("error", quiet);
    disposers.push(() => window.removeEventListener("error", quiet));
    editor.input("draft", undefined, { inputType: "insertFromPaste", data: null });
    expect(doc.byId[a].raw).toBe(`one${rows}`);
    stopVoiceMemo();
    await settle();
    expect(editor.value()).toBe("draft");
    expect(doc.byId[a].raw).toBe(`one${rows}`);
    editor.input(`draft${rows}`, undefined, { inputType: "insertFromPaste", data: null });
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw).toContain("draft");
    expect(doc.byId[a].raw).toContain(ID);
    expect(doc.byId[a].raw.split(LINK)).toHaveLength(2);
  });

  it("waits for a table cell to close, so Escape there takes back only the cell's edit", async () => {
    const [a] = memoBlocks("cell text");
    const blocks = app("Memo");
    nativeRecorder();
    await tapMic(blocks.root, a);
    endEdit("blur");
    await settle();
    blocks.dispose();
    const cell = { gridId: "grid", surfaceId: "main", row: 0, col: 0 };
    const table = mount(() => <SheetCellContext.Provider value={cell}><Show when={editingId() === a}><Editor id={a} /></Show></SheetCellContext.Provider>);
    startEditing(a, 0, cellOwner(cell));
    await settle();
    const editor = maybeEditorIn(table.root) as EditorDriver;
    editor.focus();
    editor.input("other text");
    stopVoiceMemo();
    await settle();
    expect(doc.byId[a].raw).toBe("other text");
    editor.keydown({ key: "Escape" });
    await settle();
    expect(maybeEditorIn(table.root)).toBeNull();
    expect(doc.byId[a].raw).toBe(`cell text\n${LINK}`);
  });

  it("waits for the one of two panes that holds a property line, and lands once", async () => {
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
    const other = maybeEditorIn(side.root) as EditorDriver;
    other.focus();
    other.input("two panes\nheading:: tr");
    stopVoiceMemo();
    await settle();
    expect(other.value()).toBe("two panes\nheading:: tr");
    expect(doc.byId[a].raw).toBe("two panes\nheading:: tr");
    endEdit("blur");
    await settle();
    expect(doc.byId[a].raw.split(LINK)).toHaveLength(2);
    expect(doc.byId[a].raw).toContain("heading:: tr");
  });
});

/** A press as the browser makes it: `mousedown` moves the focus to the button unless prevented, then `click`. */
function press(button: HTMLButtonElement) {
  const hasFocus = vi.spyOn(document, "hasFocus").mockReturnValue(true);
  if (button.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }))) button.focus();
  hasFocus.mockRestore();
  button.click();
}

describe("pressing the notice's button", () => {
  it.each(["a page", "Quick Capture"])("stops and leaves the editor open, so the link goes in at its caret (%s)", async (where) => {
    const [a] = memoBlocks("before after");
    mount(() => <Toasts />);
    const capture = where === "a page" ? null
      : { submit: () => {}, cancel: () => {}, enterFiles: () => true, quickSwitch: async () => [] };
    const blocks = mount(() => <CaptureCtx.Provider value={capture}><Block id={a} /></CaptureCtx.Provider>);
    nativeRecorder();
    await tapMic(blocks.root, a);
    const editor = maybeEditorIn(blocks.root) as EditorDriver;
    editor.select(7);
    press(stopControls()[0]);
    await settle();
    expect(editingId()).toBe(a);
    expect(document.activeElement).toBe(editor.element);
    expect(doc.byId[a].raw).toBe(`before ${LINK}after`);
  });

  it("still takes the focus for any other notice, such as Undo", async () => {
    const [a] = memoBlocks("text");
    const blocks = app("Memo");
    startEditing(a, 0);
    await settle();
    (maybeEditorIn(blocks.root) as EditorDriver).focus();
    const run = vi.fn();
    pushToast("Deleted", "info", { action: { label: "Undo", run } });
    press(document.querySelector<HTMLButtonElement>(".toast-action")!);
    await settle();
    expect(run).toHaveBeenCalledOnce();
    expect(editingId()).toBeNull();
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
    const assets = editorAssets({ id, element: () => element, mounted: () => mounted, settled: () => true, insert: () => {}, capture });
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
