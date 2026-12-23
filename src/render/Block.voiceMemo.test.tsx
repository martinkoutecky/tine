// GH #1127: a voice memo belongs to the block it began in, and what shows and
// stops it must not depend on the editor that began it still being there. The
// Android permission prompt closes the keyboard, ends the edit and hides the
// editing dock before the recording has even started.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createRoot, For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { Blob as NodeBlob } from "node:buffer";
vi.mock("../inputCapability", async (original) => ({
  ...(await original<typeof import("../inputCapability")>()),
  touchPrimary: () => true,
}));
import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { bindHost, deleteBlock, loadedPage, resetStore, splitBlock, undo } from "../document";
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
import { Block } from "./BlockView";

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
    expect((maybeEditorIn(blocks.root) as EditorDriver).value()).toBe(`first\n${LINK}`);
    expect(doc.byId[a].raw).toBe(`first\n${LINK}`);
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
function desktopEditor(id: string) {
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
    const assets = editorAssets({ id, element: () => element, mounted: () => mounted, insert: () => {} });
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
