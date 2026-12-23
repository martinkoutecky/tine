import { afterAll, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { CAPTURE_SCRATCH_NAME } from "./captureSeed";
import { insertOutlineAfter, loadedPage, node, startEditing } from "./document";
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

it("keeps the block and caret of text typed when a show replaces the editor", async () => {
  // The show waits for the graph binding, as it does on a busy machine.
  let cm6 = true;
  let bound!: () => void;
  const binding = new Promise<void>(resolve => { bound = resolve; });
  vi.spyOn(backend(), "getAppBool").mockImplementation(async (key, fallback) => key === "experimental_cm6_editor" ? cm6 : fallback);
  vi.spyOn(backend(), "getCaptureEnterFiles").mockResolvedValue(false);
  vi.spyOn(backend(), "captureTarget").mockResolvedValue("main");
  vi.spyOn(backend(), "onGraphConfigChanged").mockResolvedValue(() => {});
  const bind = vi.spyOn(backend(), "bindCaptureGraph");
  bind.mockImplementation(async () => { await binding; return { root: "/capture-graph", preferred_workflow: "now" } as Awaited<ReturnType<ReturnType<typeof backend>["bindCaptureGraph"]>>; });
  await mountCapture();
  await vi.waitFor(() => expect(bind).toHaveBeenCalled());
  const first = await vi.waitFor(() => editorIn());
  const root = first.blockId!;
  expect(first.kind).toBe("textarea");
  first.focus();
  first.type("[");
  expect([first.value(), first.selection()]).toEqual(["[]", [1, 1]]);

  bound();
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 1 }));
  const shown = editorIn();
  expect([shown.kind, shown.blockId, shown.selection()]).toEqual(["cm6", root, [1, 1]]);
  expect(document.activeElement).toBe(shown.element);
  shown.type("[");
  expect(shown.value()).toBe("[[]]");
  expect(node(root)!.raw).toBe("[[]]");

  // The same replacement after the setting changed, with the caret inside a later block of the draft.
  insertOutlineAfter(root, [{ raw: "later", children: [] }]);
  const second = loadedPage(CAPTURE_SCRATCH_NAME)!.roots[1];
  startEditing(second, 2);
  await vi.waitFor(() => expect(maybeEditorIn(document, second)?.kind).toBe("cm6"));
  cm6 = false;
  h.listeners.get("capture-shown")!({ payload: 2 });
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 2 }));
  const reshown = editorIn();
  expect([reshown.kind, reshown.blockId, reshown.selection()]).toEqual(["textarea", second, [2, 2]]);
  expect(document.activeElement).toBe(reshown.element);
});
