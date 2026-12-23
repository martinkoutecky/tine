import { afterAll, beforeAll, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { CAPTURE_SCRATCH_NAME } from "./captureSeed";
import { deleteBlock, endEdit, insertOutlineAfter, loadedPage, node, setRaw, startEditing } from "./document";
import { setCm6EditorEnabled } from "./editor/cm6Setting";
import { mountCapture } from "./tests/captureApp";
import { editorIn, maybeEditorIn } from "./tests/editorDriver";

const h = vi.hoisted(() => ({
  ready: vi.fn(async (_command: string, args: { generation: number | null }) => args.generation === null ? 1 : null),
  listeners: new Map<string, (e: { payload: unknown }) => void>(),
}));
vi.unmock("./editor/cm6Setting");
vi.mock("./interface", async original => ({ ...await original<typeof import("./interface")>(), invokeNative: h.ready }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, cb: (e: { payload: unknown }) => void) => { h.listeners.set(name, cb); return () => h.listeners.delete(name); },
  emitTo: async () => {}, emit: async () => {},
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({
  label: "capture", isVisible: async () => false, onCloseRequested: async () => () => {}, onFocusChanged: async () => () => {},
  setSize: async () => {},
}) }));

// Capture owns its root for the life of this WebView; drain its layout timers.
afterAll(() => new Promise<void>(resolve => setTimeout(resolve, 300)));

// The driver preloads a chosen CodeMirror before the tests. Here it must still be loading when Capture opens
// its first editor, so the stored choice below is the first to name it.
vi.spyOn(backend(), "setAppBool").mockResolvedValue();
setCm6EditorEnabled(false);

let cm6 = true;
let bound!: () => void;
let shows = 1;
const first = () => loadedPage(CAPTURE_SCRATCH_NAME)!.roots[0];
/** The window is shown again after Settings chose the other editor. */
async function showWith(kind: "cm6" | "textarea") {
  cm6 = kind === "cm6";
  const generation = ++shows;
  h.listeners.get("capture-shown")!({ payload: generation });
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation }));
  const shown = editorIn();
  expect(shown.kind).toBe(kind);
  expect(document.activeElement).toBe(shown.element);
  return shown;
}
/** A fresh editor of the current kind on the first block, holding `raw`. */
async function draft(raw: string) {
  endEdit("blur");
  for (const later of loadedPage(CAPTURE_SCRATCH_NAME)!.roots.slice(1)) deleteBlock(later);
  setRaw(first(), raw);
  startEditing(first(), raw.length);
  return vi.waitFor(() => editorIn(document, first()));
}

beforeAll(async () => {
  // The first show waits for the graph binding, as it does on a busy machine.
  const binding = new Promise<void>(resolve => { bound = resolve; });
  vi.spyOn(backend(), "getAppBool").mockImplementation(async (key, fallback) => key === "experimental_cm6_editor" ? cm6 : fallback);
  vi.spyOn(backend(), "getCaptureEnterFiles").mockResolvedValue(false);
  vi.spyOn(backend(), "captureTarget").mockResolvedValue("main");
  vi.spyOn(backend(), "onGraphConfigChanged").mockResolvedValue(() => {});
  const bind = vi.spyOn(backend(), "bindCaptureGraph");
  bind.mockImplementation(async () => { await binding; return { root: "/capture-graph", preferred_workflow: "now" } as Awaited<ReturnType<ReturnType<typeof backend>["bindCaptureGraph"]>>; });
  await mountCapture();
  await vi.waitFor(() => expect(bind).toHaveBeenCalled());
});

it("keeps the block and caret of text typed when the first show replaces the editor", async () => {
  const early = await vi.waitFor(() => editorIn());
  const root = early.blockId!;
  expect(early.kind).toBe("textarea");
  early.focus();
  early.type("[");
  expect([early.value(), early.selection()]).toEqual(["[]", [1, 1]]);

  bound();
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 1 }));
  const shown = editorIn();
  expect([shown.kind, shown.blockId, shown.selection()]).toEqual(["cm6", root, [1, 1]]);
  expect(document.activeElement).toBe(shown.element);
  shown.type("[");
  expect(shown.value()).toBe("[[]]");
  expect(node(root)!.raw).toBe("[[]]");
});

it("keeps the caret in a later one-line block", async () => {
  await showWith("textarea");
  await draft("one");
  insertOutlineAfter(first(), [{ raw: "later", children: [] }]);
  const second = loadedPage(CAPTURE_SCRATCH_NAME)!.roots[1];
  startEditing(second, 2);
  await vi.waitFor(() => expect(maybeEditorIn(document, second)?.selection()).toEqual([2, 2]));
  const shown = await showWith("cm6");
  expect([shown.blockId, shown.selection()]).toEqual([second, [2, 2]]);
  shown.type("X");
  expect(node(second)!.raw).toBe("laXter");
});

it("types into the expressions of a calculator that reopens in the plain text box", async () => {
  await showWith("cm6");
  const calc = await draft("```calc\n1+1\n```");
  expect(calc.value()).toBe("1+1");
  calc.select(1);
  const shown = await showWith("textarea");
  expect(shown.value()).toBe("1+1");
  shown.type("2");
  expect(node(first())!.raw).toBe("```calc\n1+12\n```");
});

it("types after the text, not over a selection made while a hidden property was visible", async () => {
  await showWith("textarea");
  const box = await draft("");
  const typed = "Title\nheading:: true\nbody text that is long enough";
  box.input(typed, typed.length, { inputType: "insertFromPaste", data: null });
  expect(box.value()).toBe(typed);
  box.selectByUser(6, 19);
  const shown = await showWith("cm6");
  expect(shown.value()).toBe("Title\nbody text that is long enough");
  shown.type("X");
  expect(node(first())!.raw).toBe(typed + "X");
});

it("types after the expressions, not over a selection made in a calculator's source", async () => {
  await showWith("textarea");
  const box = await draft("");
  const pasted = "```calc\n123456789\n```";
  box.input(pasted, pasted.length, { inputType: "insertFromPaste", data: null });
  expect(box.value()).toBe(pasted);
  box.selectByUser(3, 7);
  const shown = await showWith("cm6");
  expect(shown.value()).toBe("123456789");
  shown.type("0");
  expect(node(first())!.raw).toBe("```calc\n1234567890\n```");
});

it.each(["```calc", "heading:: true", "ls-type:: annotation", "logseq.order-list-type:: number", "id:: 66f5b1b5-8b3e-4d2a-9c57-0f6f6a1f2b11"])("leaves a later line the new editor does not show for the end of the first block: %s", async line => {
  await showWith("textarea");
  await draft("one");
  insertOutlineAfter(first(), [{ raw: "", children: [] }]);
  const second = loadedPage(CAPTURE_SCRATCH_NAME)!.roots[1];
  startEditing(second, 0);
  const box = await vi.waitFor(() => editorIn(document, second));
  box.input(line, line.length, { inputType: "insertFromPaste", data: null });
  expect([box.value(), node(second)!.raw]).toEqual([line, line]);
  const shown = await showWith("cm6");
  expect([shown.blockId, shown.selection()]).toEqual([first(), [3, 3]]);
  shown.type("X");
  expect([node(first())!.raw, node(second)!.raw]).toEqual(["oneX", line]);
});

it.each(["[[a]]", "a ", " a", "status:: [[x]]", "**b** c", "$$x$$", "![](a.png)", "# h", "TODO x", "```js", "- a", "é🙂z", "SCHEDULED: <2026-12-23 Wed>"])("keeps every caret of the ordinary line %j", async line => {
  for (const caret of [0, 1, line.length]) {
    await showWith("textarea");
    const box = await draft(line);
    expect(box.value()).toBe(line);
    box.select(caret);
    const shown = await showWith("cm6");
    expect([shown.blockId, shown.value(), shown.selection()]).toEqual([first(), line, [caret, caret]]);
  }
});
