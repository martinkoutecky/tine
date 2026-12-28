// Quick Capture as one window through its life: what an earlier Tine left is shown when it opens, and what is
// typed ends only by being filed or by "Throw away". One mount, in order: the window is one for a whole start.
import { expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { mountCapture } from "./tests/captureApp";
import { maybeEditorIn } from "./tests/editorDriver";
import { ensurePageLoaded, forgetPage, loadedPage, node, redo, undo } from "./document";
import { CAPTURE_SCRATCH_NAME, createCaptureScratchPage, type CaptureBlock } from "./captureSeed";
import { generatedOutline, OUTLINES } from "./tests/captureOutlines";
import type { BlockDto } from "./types";

const h = vi.hoisted(() => ({
  hide: vi.fn(), listeners: new Map<string, (event: { payload?: unknown }) => void>(),
  /** While set, the parser has not come yet. */
  parser: undefined as Promise<void> | undefined,
  focus: undefined as undefined | ((focused: boolean) => void),
  emitted: [] as Array<{ event: string; payload: { id: string; text: string; title: string; titles?: string[] } }>,
}));
vi.mock("./interface", async (original) => ({ ...await original<typeof import("./interface")>(), invokeNative: async () => 1 }));
vi.mock("./text/parse", async (original) => {
  const real = await original<typeof import("./text/parse")>();
  return { ...real, initParser: () => h.parser ?? real.initParser(),
    outlineApply: (request: string) => { if (h.parser) throw new Error("Structural edit refused: parser is not ready"); return real.outlineApply(request); } };
});
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, run: never) => { h.listeners.set(name, run); return () => {}; },
  emitTo: async (_target: string, event: string, payload: never) => { h.emitted.push({ event, payload }); },
}));
vi.mock("@tauri-apps/api/window", () => ({ LogicalSize: class {}, getCurrentWindow: () => ({ label: "capture",
  isVisible: async () => true, setSize: async () => {}, setFocus: async () => {}, onCloseRequested: async () => () => {},
  onFocusChanged: async (run: (event: { payload: boolean }) => void) => { h.focus = (payload) => run({ payload }); return () => {}; }, hide: h.hide }) }));

const files = async () => (await backend().keptTexts(null)).texts.map(({ place, text }) => ({ title: (place as { title: string }).title, text }));
const raws = () => {
  const walk = (ids: readonly string[]): unknown[] => ids.map((id) => [node(id).raw, ...walk(node(id).children)]);
  return walk(loadedPage(CAPTURE_SCRATCH_NAME)?.roots ?? []);
};
const title = () => document.querySelector<HTMLInputElement>(".capture-title")!;
const typeTitle = (text: string) => { title().value = text; title().dispatchEvent(new Event("input", { bubbles: true })); };
const typeText = async (text: string) => { const editor = await vi.waitFor(() => { const it = maybeEditorIn(document.body); expect(it).toBeTruthy(); return it!; }); editor.focus(); editor.input(text); };
const throwAway = () => [...document.querySelectorAll<HTMLButtonElement>(".capture-actions button")].find((button) => button.textContent === "Throw away");
const escape = () => title().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));

it("shows, whole, what an earlier start left: title, blocks and their nesting, also when the parser came late", async () => {
  let came!: () => void;
  h.parser = new Promise((done) => { came = done; });
  await backend().keepText(null, { id: "earlier.json", rev: "r", at: 1, text: "- one\n\t- two\n- three", place: { kind: "capture", title: "Later" } }, []);
  const root = await mountCapture();
  await new Promise((done) => setTimeout(done, 50));
  expect(root.innerHTML, "no window before the parser").toBe("");
  h.parser = undefined;
  came();
  await vi.waitFor(() => expect(raws()).toEqual([["one", ["two"]], ["three"]]));
  expect(title().value).toBe("Later");
  expect(await files()).toEqual([{ title: "Later", text: "- one\n\t- two\n- three" }]);
});

it("Throw away empties the window and the text does not come back", async () => {
  throwAway()!.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  expect(raws()).toEqual([[""]]);
  expect(title().value).toBe("");
  expect(throwAway(), "nothing to throw away").toBeUndefined();
});

it("the window losing the focus writes text and title at that moment", async () => {
  await typeText("a");
  await vi.waitFor(async () => expect(await files()).toHaveLength(1));
  await typeText("a thought");
  typeTitle("Its page");
  window.dispatchEvent(new Event("blur"));
  await vi.waitFor(async () => expect(await files()).toEqual([{ title: "Its page", text: "- a thought" }]), { timeout: 400 });
});

it("Escape hides the window and keeps the text; it is there when the window is shown again", async () => {
  h.hide.mockClear();
  escape();
  await vi.waitFor(() => expect(h.hide).toHaveBeenCalled());
  expect(raws()).toEqual([["a thought"]]);
  expect(await files()).toEqual([{ title: "Its page", text: "- a thought" }]);
});

it("a full disk keeps the window open, with the text and a message", async () => {
  h.hide.mockClear();
  const full = vi.spyOn(backend(), "keepText").mockRejectedValue(new Error("no space left"));
  await typeText("a longer thought");
  escape();
  await vi.waitFor(() => expect(document.querySelector(".capture-shell")!.textContent).toContain("Couldn't keep a copy"));
  expect(h.hide).not.toHaveBeenCalled();
  expect(raws()).toEqual([["a longer thought"]]);
  full.mockRestore();
  escape();
  await vi.waitFor(() => expect(h.hide).toHaveBeenCalled());
  expect(await files()).toEqual([{ title: "Its page", text: "- a longer thought" }]);
});

it("shown again after another window gave the capture a new title, it shows that one, and the next key keeps it", async () => {
  const [file] = (await backend().keptTexts(null)).texts;
  await backend().keepText(null, { ...file, rev: "theirs", place: { kind: "capture", title: "Their page" } }, [file.rev]);
  h.listeners.get("capture-shown")!({ payload: 2 });
  await vi.waitFor(() => expect(title().value).toBe("Their page"));
  expect(raws()).toEqual([["a longer thought"]]);
  await typeText("a longer thought");
  typeTitle("Its page");
  await vi.waitFor(async () => expect(await files()).toEqual([{ title: "Its page", text: "- a longer thought" }]), { timeout: 2000 });
});

it("a capture that is sent stays kept until the graph window says it is saved", async () => {
  title().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
  const sent = await vi.waitFor(() => { const it = h.emitted.find(({ event }) => event === "quick-capture"); expect(it).toBeTruthy(); return it!.payload; });
  expect(sent).toMatchObject({ text: "- a longer thought", title: "Its page" });
  expect(await files()).toHaveLength(1);
  h.listeners.get("quick-capture-ack")!({ payload: { id: sent.id, ok: true } });
  await vi.waitFor(async () => expect(await files()).toEqual([]));
});

const sentNow = async (than: number) => {
  title().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
  return vi.waitFor(() => { const sent = h.emitted.filter(({ event }) => event === "quick-capture"); expect(sent.length).toBeGreaterThan(than); return sent.at(-1)!.payload; });
};
let shows = 10;
const show = () => { h.listeners.get("capture-shown")!({ payload: ++shows }); };
const outlineNow = (ids: readonly string[] = loadedPage(CAPTURE_SCRATCH_NAME)!.roots): CaptureBlock[] => ids.map((id) => ({ raw: node(id).raw, children: outlineNow(node(id).children) }));

it("the outline after a restart is the one before it, block for block", async () => {
  const dto = ({ raw, children }: CaptureBlock): BlockDto => ({ id: crypto.randomUUID(), raw, collapsed: false, children: children.map(dto) }) as unknown as BlockDto;
  for (const outline of [...OUTLINES, ...Array.from({ length: 24 }, (_, seed) => generatedOutline(seed + 1))]) {
    forgetPage(CAPTURE_SCRATCH_NAME);
    ensurePageLoaded({ ...createCaptureScratchPage(), blocks: outline.map(dto) });
    await vi.waitFor(async () => { window.dispatchEvent(new Event("blur")); expect(await files()).toHaveLength(1); });
    const [kept] = (await backend().keptTexts(null)).texts;
    throwAway()!.click();
    await vi.waitFor(async () => expect(await files()).toEqual([]));
    // What a new start finds is the file.
    await backend().keepText(null, { ...kept, id: "left.json" }, []);
    show();
    await vi.waitFor(() => expect(throwAway()).toBeTruthy());
    expect(outlineNow()).toEqual(outline);
    window.dispatchEvent(new Event("blur"));
    await new Promise((done) => setTimeout(done, 0));
    expect((await backend().keptTexts(null)).texts, "read back is not typed: the file is as it was").toEqual([{ ...kept, id: "left.json" }]);
    throwAway()!.click();
    await vi.waitFor(async () => expect(await files()).toEqual([]));
  }
});

it("Undo stops at what was read back", async () => {
  const file = { id: "left.json", rev: "r", at: 1, text: "- kept\n\t- whole", place: { kind: "capture", title: "Its page" } };
  await backend().keepText(null, file, []);
  show();
  await vi.waitFor(() => expect(raws()).toEqual([["kept", ["whole"]]]));
  for (let n = 0; n < 30; n++) undo();
  expect(raws()).toEqual([["kept", ["whole"]]]);
  expect(title().value).toBe("Its page");
  window.dispatchEvent(new Event("blur"));
  await new Promise((done) => setTimeout(done, 20));
  expect((await backend().keptTexts(null)).texts).toEqual([file]);
});

it("an attempt to file ends with its text: thrown away elsewhere, the next capture is filed as it is shown", async () => {
  const before = h.emitted.length;
  await typeText("kept, whole");
  const first = await sentNow(h.emitted.filter(({ event }) => event === "quick-capture").length);
  h.listeners.get("quick-capture-ack")!({ payload: { id: first.id, ok: false, landed: true } });
  await vi.waitFor(() => expect(document.querySelector(".capture-shell")!.textContent).toContain("text kept"));
  escape();
  await vi.waitFor(() => expect(h.hide).toHaveBeenCalled());
  const [kept] = (await backend().keptTexts(null)).texts;
  await backend().dropKeptText(null, kept.id, [kept.rev]);
  show();
  await vi.waitFor(() => expect(raws()).toEqual([[""]]));
  expect(document.querySelector(".capture-shell")!.textContent).not.toContain("text kept");
  await typeText("another thought");
  typeTitle("Another page");
  const second = await sentNow(h.emitted.filter(({ event }) => event === "quick-capture").length);
  expect(second).toMatchObject({ text: "- another thought", title: "Another page" });
  expect(second.id).not.toBe(first.id);
  expect(h.emitted.slice(before).filter(({ event }) => event === "quick-capture-abandon")).toHaveLength(1);
  h.listeners.get("quick-capture-ack")!({ payload: { id: second.id, ok: true } });
  await vi.waitFor(async () => expect(await files()).toEqual([]));
});

it("cleared and typed anew while the first is being filed: the new capture stays whole", async () => {
  await typeText("milk");
  const first = await sentNow(h.emitted.filter(({ event }) => event === "quick-capture").length);
  await typeText("");
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  await typeText("milkshake recipe");
  h.listeners.get("quick-capture-ack")!({ payload: { id: first.id, ok: true } });
  await new Promise((done) => setTimeout(done, 60));
  expect(raws()).toEqual([["milkshake recipe"]]);
  throwAway()!.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]));
});

it("asked at the end of Tine, it names the capture that it could not write, also when it is hidden", async () => {
  const answer = async () => {
    h.emitted.length = 0;
    h.listeners.get("capture-request-unsaved")!({ payload: { target: "main" } });
    return vi.waitFor(() => { const said = h.emitted.find(({ event }) => event === "capture-unsaved"); expect(said).toBeTruthy(); return said!.payload.titles; });
  };
  const full = vi.spyOn(backend(), "keepText").mockRejectedValue(new Error("no space left"));
  await typeText("not written");
  typeTitle("Its page");
  expect(await answer()).toEqual(["Its page"]);
  full.mockRestore();
  expect(await answer(), "it writes what it can first").toEqual([]);
  expect(await files()).toEqual([{ title: "Its page", text: "- not written" }]);
});

it("a filed outline of several blocks is gone from the window", async () => {
  throwAway()?.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  await backend().keepText(null, { id: "left.json", rev: "r", at: 1, text: "- one\n\t- two\n- three", place: { kind: "capture", title: "" } }, []);
  show();
  await vi.waitFor(() => expect(raws()).toEqual([["one", ["two"]], ["three"]]));
  const filed = await sentNow(h.emitted.filter(({ event }) => event === "quick-capture").length);
  h.listeners.get("quick-capture-ack")!({ payload: { id: filed.id, ok: true } });
  await vi.waitFor(() => expect(raws()).toEqual([[""]]));
  await vi.waitFor(async () => expect(await files()).toEqual([]));
});

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));
/** The window has the focus for longer than the 200 ms that count as holding it. */
const heldFocus = async () => { h.focus!(true); await pause(220); };
const ways: Record<string, () => void> = {
  Escape: escape,
  "a click elsewhere": () => { window.dispatchEvent(new Event("blur")); h.focus!(false); },
};
const returns: Record<string, () => void> = {
  "a click in it": () => { document.querySelector(".capture-shell")!.dispatchEvent(new Event("pointerdown", { bubbles: true })); },
  "the focus": () => h.focus!(true),
  "the shortcut": show,
};
it.each([
  ["Escape", "a click in it"], ["Escape", "the shortcut"],
  ["a click elsewhere", "the focus"], ["a click elsewhere", "the shortcut"],
])("left with %s while its text is still being written, and come back to with %s: it stays open, takes keys, and hides when it is left again", async (left, back) => {
  throwAway()?.click();
  await vi.waitFor(async () => expect(await files()).toEqual([]));
  await heldFocus();
  h.hide.mockClear();
  const real = backend().keepText.bind(backend());
  let written!: () => void;
  const slow = new Promise<void>((done) => { written = done; });
  const keep = vi.spyOn(backend(), "keepText").mockImplementation(async (...args) => { await slow; return real(...args); });
  await typeText("slow disk");
  ways[left]();
  await vi.waitFor(() => expect(keep).toHaveBeenCalled());
  await pause(5);
  returns[back]();
  await pause(5);
  written();
  await vi.waitFor(async () => expect(await files()).toHaveLength(1));
  await pause(30);
  expect(h.hide).not.toHaveBeenCalled();
  await typeText("slow disk, and more");
  expect(raws()).toEqual([["slow disk, and more"]]);
  // The shortcut gives the window the focus too.
  if (back === "the shortcut" && left !== "Escape") h.focus!(true);
  await pause(220);
  keep.mockRestore();
  ways["a click elsewhere"]();
  await vi.waitFor(() => expect(h.hide).toHaveBeenCalledOnce());
  expect(await files()).toEqual([{ title: "", text: "- slow disk, and more" }]);
});

/** What the browser reports for a paste, which is a step of its own. */
const pasteText = async (whole: string) => { const editor = await vi.waitFor(() => { const it = maybeEditorIn(document.body); expect(it).toBeTruthy(); return it!; }); editor.focus(); editor.input(whole, undefined, { inputType: "insertFromPaste" }); };
const empty = async () => { throwAway()?.click(); await vi.waitFor(async () => expect(await files()).toEqual([])); expect(raws()).toEqual([[""]]); };
const acknowledge = (sent: { id: string }) => h.listeners.get("quick-capture-ack")!({ payload: { id: sent.id, ok: true } });
const sendNow = () => sentNow(h.emitted.filter(({ event }) => event === "quick-capture").length);

it("Undo in the next capture does not bring back a pasted one that was filed", async () => {
  await empty();
  await pasteText("filed line");
  acknowledge(await sendNow());
  await vi.waitFor(() => expect(raws()).toEqual([[""]]));
  show();
  await typeText("next line");
  for (let n = 0; n < 5; n++) { undo(); expect(raws()).toEqual([[""]]); }
  redo();
  expect(raws()).toEqual([["next line"]]);
});

it("nor one that was thrown away", async () => {
  await empty();
  await pasteText("thrown line");
  await empty();
  await typeText("next line");
  for (let n = 0; n < 5; n++) { undo(); expect(raws()).toEqual([[""]]); }
});

it("nor what was filed while more was typed", async () => {
  await empty();
  await pasteText("filed line");
  const sent = await sendNow();
  await pasteText("filed line, and more");
  acknowledge(sent);
  await vi.waitFor(() => expect(raws()).toEqual([[", and more"]]));
  await typeText(", and more yet");
  for (let n = 0; n < 5; n++) { undo(); expect(raws()).toEqual([[", and more"]]); }
  await empty();
});
