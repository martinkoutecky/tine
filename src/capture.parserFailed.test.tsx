import { afterAll, expect, it, vi } from "vitest";
import { mountCapture } from "./tests/captureApp";

const h = vi.hoisted(() => ({
  fail: false,
  ready: vi.fn(async (_command: string, args: { generation: number | null }) => args.generation === null ? 1 : null),
}));
vi.mock("./interface/wasm/lsdoc_wasm.js", async original => {
  const wasm = await original<typeof import("./interface/wasm/lsdoc_wasm.js")>();
  return { ...wasm, default: async (input: Parameters<typeof wasm.default>[0]) => {
    if (h.fail) throw new Error("no parser");
    return wasm.default(input);
  } };
});
vi.mock("./interface", async original => ({ ...await original<typeof import("./interface")>(), invokeNative: h.ready }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {}, emitTo: async () => {}, emit: async () => {} }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({
  label: "capture", isVisible: async () => false, onCloseRequested: async () => () => {}, onFocusChanged: async () => () => {},
  setSize: async () => {},
}) }));

afterAll(() => new Promise<void>(resolve => setTimeout(resolve, 300)));

it("opens, answers the show and says the block renderer failed when the parser cannot be loaded", async () => {
  h.fail = true;
  vi.resetModules(); // the harness started the parser for itself; Capture's start fails
  vi.spyOn(console, "error").mockImplementation(() => {});
  const { backend } = await import("./interface/backend");
  vi.spyOn(backend(), "captureTarget").mockResolvedValue("main");
  vi.spyOn(backend(), "onGraphConfigChanged").mockResolvedValue(() => {});
  vi.spyOn(backend(), "bindCaptureGraph").mockResolvedValue({ root: "/capture-graph", preferred_workflow: "now" } as Awaited<ReturnType<ReturnType<typeof backend>["bindCaptureGraph"]>>);

  const root = await mountCapture();
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 1 }));
  expect(root.querySelector(".parser-error-banner[role=alert]")?.textContent).toContain("block renderer failed to load");
  expect(root.querySelector(".capture-title")).not.toBeNull();
});
