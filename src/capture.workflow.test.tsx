import { afterAll, beforeAll, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import type { GraphConfigChange, GraphMeta } from "./interface/ipc.gen";
import { cycleMarkerSmart } from "./text/repeat";
import { setWorkflow, workflow } from "./ui";
import { pushToast, toasts } from "./toasts";
import { msg } from "./i18n";
import { disposeCapture, mountCapture } from "./tests/captureApp";

const h = vi.hoisted(() => ({
  ready: vi.fn(async (_command: string, args: { generation: number | null }) => args.generation === null ? 1 : null),
  listeners: new Map<string, (e: { payload: unknown }) => void>(),
  config: undefined as undefined | ((change: GraphConfigChange) => void),
}));
vi.mock("./shell/installRenderSlots", () => ({}));
vi.mock("./interface", async original => ({ ...await original<typeof import("./interface")>(), invokeNative: h.ready }));
vi.mock("./render", () => ({ Block: () => <textarea />,
  CaptureCtx: { Provider: (p: { children: unknown }) => p.children },
}));
vi.mock("./document/editorController", async (original) => ({ ...await original<typeof import("./document/editorController")>(), startEditing: () => {} }));
vi.mock("./actions/keybindings", () => ({ installKeybindings: () => () => {}, eventToBindingString: () => "" }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, cb: (e: { payload: unknown }) => void) => {
    h.listeners.set(name, cb); return () => h.listeners.delete(name);
  },
  emitTo: async () => {},
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({
  label: "capture", isVisible: async () => true, onCloseRequested: async () => () => {}, onFocusChanged: async () => () => {},
  setSize: async () => {}, setFocus: async () => {},
}) }));

const meta = (wf: string) => ({ root: "/capture-graph", preferred_workflow: wf } as GraphMeta);
beforeAll(async () => {
  setWorkflow("now"); // A separate WebView starts with OG's default.
  vi.spyOn(backend(), "bindCaptureGraph").mockResolvedValue(meta("todo"));
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(17);
  vi.spyOn(backend(), "onGraphConfigChanged").mockImplementation(async cb => { h.config = cb; return () => {}; });
  vi.spyOn(backend(), "getCaptureEnterFiles").mockResolvedValue(false);
  vi.spyOn(backend(), "captureTarget").mockResolvedValue("main");
  await mountCapture();
  await vi.waitFor(() => expect(h.listeners.has("capture-shown")).toBe(true));
  await vi.waitFor(() => expect(backend().bindCaptureGraph).toHaveBeenCalled());
});

afterAll(async () => {
  disposeCapture();
  pushToast(msg("toast-copied"), "success");
  expect(document.querySelector(".toast")).toBeNull();
  expect(toasts()).toHaveLength(1);
});

function sequence() {
  let raw = "buy milk";
  return Array.from({ length: 4 }, () => {
    raw = cycleMarkerSmart(raw, workflow(), "md").raw;
    return raw;
  });
}

it("cold Quick Capture uses TODO -> DOING -> DONE -> plain text from its bound graph", async () => {
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 1 }));
  await vi.waitFor(() => expect(sequence()).toEqual(["TODO buy milk", "DOING buy milk", "DONE buy milk", "buy milk"]));
});

it("live changes use the same cycle and ignore another graph's config", async () => {
  expect(h.config).toBeTypeOf("function");
  h.config!({ binding_generation: 17, meta: meta("now"), config_problem: null });
  expect(sequence()).toEqual(["LATER buy milk", "NOW buy milk", "DONE buy milk", "buy milk"]);
  h.config!({ binding_generation: 18, meta: meta("todo"), config_problem: null });
  expect(sequence()[0]).toBe("LATER buy milk");
  h.config!({ binding_generation: 17, meta: meta("todo"), config_problem: null });
  expect(sequence()).toEqual(["TODO buy milk", "DOING buy milk", "DONE buy milk", "buy milk"]);
});

it("reopening refreshes the workflow changed while hidden", async () => {
  vi.mocked(backend().bindCaptureGraph).mockResolvedValue(meta("now"));
  h.listeners.get("capture-shown")!({ payload: 2 });
  await vi.waitFor(() => expect(sequence()).toEqual(["LATER buy milk", "NOW buy milk", "DONE buy milk", "buy milk"]));
});

// The editor cannot take focus, so the page returns without answering; native
// maps such a show itself after a second (state.rs tests).
it("a show whose editor cannot be focused is not answered", async () => {
  vi.mocked(backend().bindCaptureGraph).mockResolvedValue(meta("now"));
  (document.activeElement as HTMLElement | null)?.blur();
  const focus = vi.spyOn(HTMLElement.prototype, "focus").mockImplementation(() => {});
  h.ready.mockClear();
  h.listeners.get("capture-shown")!({ payload: 3 });
  await vi.waitFor(() => expect(sequence()[0]).toBe("LATER buy milk"));
  await new Promise(done => setTimeout(done, 20));
  expect(h.ready).not.toHaveBeenCalled();
  focus.mockRestore();
  h.listeners.get("capture-shown")!({ payload: 4 });
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 4 }));
});

it("a delayed show snapshot cannot overwrite a newer live preference", async () => {
  let resolve!: (value: GraphMeta) => void;
  vi.mocked(backend().bindCaptureGraph).mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  h.listeners.get("capture-shown")!({ payload: 5 });
  await vi.waitFor(() => expect(resolve).toBeTypeOf("function"));
  h.config!({ binding_generation: 17, meta: meta("todo"), config_problem: null });
  resolve(meta("now"));
  await new Promise(done => setTimeout(done, 0));
  expect(sequence()).toEqual(["TODO buy milk", "DOING buy milk", "DONE buy milk", "buy milk"]);
});
