import { afterAll, expect, it, vi } from "vitest";
import { mountCapture } from "./tests/captureApp";

// Quick Capture's start, with the parser's start held open. No timing: the parser stays unstarted until
// `start()`, and everything that does not need it has run by the time the window is looked at.
const h = vi.hoisted(() => ({
  held: undefined as Promise<void> | undefined,
  ready: vi.fn(async (_command: string, args: { generation: number | null }) => args.generation === null ? 1 : null),
}));
vi.mock("./interface/wasm/lsdoc_wasm.js", async original => {
  const wasm = await original<typeof import("./interface/wasm/lsdoc_wasm.js")>();
  return { ...wasm, default: async (input: Parameters<typeof wasm.default>[0]) => { await h.held; return wasm.default(input); } };
});
vi.mock("./interface", async original => ({ ...await original<typeof import("./interface")>(), invokeNative: h.ready }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {}, emitTo: async () => {}, emit: async () => {} }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({
  label: "capture", isVisible: async () => false, onCloseRequested: async () => () => {}, onFocusChanged: async () => () => {},
  setSize: async () => {},
}) }));

// Capture owns its root for the life of this WebView; drain its layout timers.
afterAll(() => new Promise<void>(resolve => setTimeout(resolve, 300)));

it("shows no block, takes no text and does not say it is ready until the parser's start has ended", async () => {
  let start!: () => void;
  h.held = new Promise<void>(resolve => { start = resolve; });
  vi.resetModules(); // the harness started the parser for itself; Capture gets one that has not
  const { backend } = await import("./interface/backend");
  const settings = vi.spyOn(backend(), "getAppBool").mockImplementation(async (_key, fallback) => fallback);
  vi.spyOn(backend(), "getCaptureEnterFiles").mockResolvedValue(false);
  vi.spyOn(backend(), "captureTarget").mockResolvedValue("main");
  vi.spyOn(backend(), "onGraphConfigChanged").mockResolvedValue(() => {});
  vi.spyOn(backend(), "bindCaptureGraph").mockResolvedValue({ root: "/capture-graph", preferred_workflow: "now" } as Awaited<ReturnType<ReturnType<typeof backend>["bindCaptureGraph"]>>);

  const root = await mountCapture();
  const { startUiLanguage } = await import("./i18n/preference");
  await startUiLanguage();
  await new Promise<void>(resolve => setTimeout(resolve, 0));
  // What needs no parser does not wait for it: the choice of editor is already being read.
  expect(settings).toHaveBeenCalledWith("experimental_cm6_editor", expect.anything());
  expect(root.innerHTML).toBe("");
  expect(h.ready).not.toHaveBeenCalled();

  start();
  // The show asked for before the window was there is answered, once.
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 1 }));
  expect(h.ready.mock.calls.map(([, args]) => args.generation)).toEqual([null, 1]);
  const { editorIn } = await import("./tests/editorDriver");
  const editor = editorIn();
  expect(document.activeElement).toBe(editor.element);
  editor.type("[");
  editor.type("[");
  for (const key of "later text") editor.type(key);
  const { endEdit, loadedPage, node } = await import("./document");
  const { CAPTURE_SCRATCH_NAME } = await import("./captureSeed");
  const block = loadedPage(CAPTURE_SCRATCH_NAME)!.roots[0];
  expect(node(block)!.raw).toBe("[[later text]]");
  endEdit("blur");
  await vi.waitFor(() => expect(root.querySelector(".ls-block .page-ref")?.textContent).toContain("later text"));
  expect(root.textContent).not.toContain("could not be displayed");
  expect(root.querySelector(".parser-error-banner")).toBeNull();
});
