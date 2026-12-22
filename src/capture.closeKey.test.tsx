// The close-window key in Quick Capture, driven through the real capture page,
// its editor and its shortcut table; only the Tauri window and events are fake.
import { expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { installKeybindings } from "./actions/keybindings";
import { paneRouter, resetPaneLayoutToSingle } from "./navigation/panes";
import { mountCapture } from "./tests/captureApp";
import { editorIn, focusedEditor } from "./tests/editorDriver";

const h = vi.hoisted(() => {
  let closeRequested: undefined | ((event: { preventDefault(): void }) => void);
  const window = {
    label: "capture",
    // Tauri's JS handler: a close request nobody prevents destroys the window.
    close: vi.fn(async () => {
      let prevented = false;
      closeRequested?.({ preventDefault: () => { prevented = true; } });
      if (!prevented) window.destroy();
    }),
    destroy: vi.fn(),
    hide: vi.fn(async () => {}),
    onCloseRequested: async (handler: typeof closeRequested) => { closeRequested = handler; return () => {}; },
    onFocusChanged: async () => () => {},
    isVisible: async () => false,
    setSize: async () => {},
  };
  return {
    window,
    listeners: new Map<string, (event: { payload: unknown }) => void>(),
    ready: vi.fn(async (_command: string, args: { generation: number | null }) => args.generation === null ? 1 : null),
  };
});
vi.mock("./interface", async original => ({ ...await original<typeof import("./interface")>(), invokeNative: h.ready }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => h.window }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, listener: (event: { payload: unknown }) => void) => {
    h.listeners.set(name, listener);
    return () => h.listeners.delete(name);
  },
  emitTo: async () => {},
}));

const closeKey = { key: "w", code: "KeyW", ctrlKey: true };

it("in a graph window mod+w still closes the active tab", () => {
  resetPaneLayoutToSingle({
    tabs: ["First", "Second"].map(name => ({ history: [{ kind: "page" as const, name, pageKind: "page" as const }], pos: 0, pinned: false })),
    activeIndex: 0,
  });
  const dispose = installKeybindings();
  window.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...closeKey }));
  dispose();
  expect(paneRouter("main").route()).toMatchObject({ name: "Second" });
  expect(h.window.close).not.toHaveBeenCalled();
});

it("mod+w in Quick Capture hides the window once and keeps the draft and caret", async () => {
  vi.spyOn(backend(), "bindCaptureGraph").mockResolvedValue({ root: "/capture-graph" } as never);
  vi.spyOn(backend(), "getCaptureEnterFiles").mockResolvedValue(false);
  vi.spyOn(backend(), "captureTarget").mockResolvedValue("main");
  vi.spyOn(backend(), "onGraphConfigChanged").mockResolvedValue(() => {});
  const root = await mountCapture();
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 1 }));
  editorIn(root).input("buy milk", 3);

  const key = editorIn(root).keydown(closeKey);
  await vi.waitFor(() => expect(h.window.hide).toHaveBeenCalled());
  expect(key.defaultPrevented).toBe(true);
  expect(h.window.close).toHaveBeenCalledTimes(1);

  h.listeners.get("capture-shown")!({ payload: 2 });
  await vi.waitFor(() => expect(h.ready).toHaveBeenCalledWith("capture_frontend_ready", { generation: 2 }));
  expect(h.window.hide).toHaveBeenCalledTimes(1);
  expect(h.window.destroy).not.toHaveBeenCalled();
  expect(focusedEditor()?.value()).toBe("buy milk");
  expect(focusedEditor()?.selection()).toEqual([3, 3]);

  // The user's own binding for the command is the one that closes.
  h.listeners.get("capture-apply-shortcuts")!({ payload: { "tab/close": "mod+shift+e" } });
  editorIn(root).keydown(closeKey);
  editorIn(root).keydown({ key: "E", code: "KeyE", ctrlKey: true, shiftKey: true });
  await vi.waitFor(() => expect(h.window.close).toHaveBeenCalledTimes(2));
});
