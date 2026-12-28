import { describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { setToasts, toasts } from "./toasts";
import { mountCapture } from "./tests/captureApp";

const h = vi.hoisted(() => ({
  listeners: new Map<string, (event: { payload?: unknown }) => void>(),
  captureApi: null as null | { enterFiles: () => boolean },
}));

vi.mock("./text/parse", () => ({ initParser: async () => {}, parserFailed: () => false }));
vi.mock("./captureSeed", () => ({ CAPTURE_SCRATCH_NAME: "___Capture Scratch___", createCaptureScratchPage: () => ({}), captureText: () => "" }));
vi.mock("./shell/installRenderSlots", () => ({}));
vi.mock("./render", () => ({
  Block: () => null,
  CaptureCtx: { Provider: (props: { value: { enterFiles: () => boolean }; children: unknown }) => {
    h.captureApi = props.value;
    return props.children;
  } },
}));
vi.mock("./components/DatePicker", () => ({ DatePicker: () => null }));
vi.mock("./document", () => ({
  startEditing: () => {},
  ensurePageLoaded: () => {}, forgetPage: () => {}, clearUndoHistory: () => {}, endEdit: () => {}, loadedPage: () => ({ roots: [] }), blockSubtreeMarkdown: () => "",
  deleteBlock: () => {}, setRaw: () => {}, node: () => null,
}));
vi.mock("./actions/keybindings", () => ({ installKeybindings: () => () => {}, eventToBindingString: () => "" }));
vi.mock("./actions", async () => (await import("./tests/captureApp")).mockCaptureActions());
vi.mock("./ui", () => ({ datePicker: () => null, applyTaskWorkflow: () => {} }));
vi.mock("./prefs/state", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./prefs/state")>()),
  initSpellcheckSettings: async () => {},
  initRefCompletionSettings: async () => {},
}));
vi.mock("./plugins/lsShimInstall", () => ({}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, listener: (event: { payload?: unknown }) => void) => {
    h.listeners.set(name, listener);
    return () => h.listeners.delete(name);
  },
  emitTo: async () => {},
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ label: "capture", isVisible: async () => false,
    onCloseRequested: async () => () => {}, onFocusChanged: async () => () => {}, hide: async () => {} }),
}));

describe("capture preference request ownership", () => {
  it("keeps the newer enter-files setting when an older read finishes last", async () => {
    setToasts([]);
    vi.spyOn(backend(), "bindCaptureGraph").mockImplementation(() => new Promise(() => {}));
    let first!: (value: boolean) => void;
    let second!: (value: boolean) => void;
    const read = vi.spyOn(backend(), "getCaptureEnterFiles")
      .mockImplementationOnce(() => new Promise((resolve) => { first = resolve; }))
      .mockImplementationOnce(() => new Promise((resolve) => { second = resolve; }));
    await mountCapture();
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(h.listeners.has("capture-shown")).toBe(true));
    h.listeners.get("capture-shown")!({ payload: 1 });
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    second(true);
    await vi.waitFor(() => expect(h.captureApi?.enterFiles()).toBe(true));
    first(false);
    await Promise.resolve();
    await Promise.resolve();
    expect(h.captureApi?.enterFiles()).toBe(true);
    read.mockRejectedValueOnce(new Error("private capture preference detail"));
    h.listeners.get("capture-shown")!({ payload: 2 });
    await vi.waitFor(() => expect(toasts().some((toast) => toast.message === "Couldn't load the capture setting.")).toBe(true));
    expect(toasts().map((toast) => toast.message).join(" ")).not.toContain("private capture preference detail");
    read.mockRestore();
  });

  it("hosts the shared app-link consent prompt in the separate Capture entrypoint", async () => {
    vi.spyOn(backend(), "getAppString").mockResolvedValue("[]");
    const open = vi.spyOn(backend(), "openExternal").mockResolvedValue();
    // The scheme rule is core's (wasm): a link is only clickable once the
    // parser is ready, so ready it here past this file's no-op parser mock.
    const { initParser } = await vi.importActual<typeof import("./text/parse")>("./text/parse");
    await initParser();
    const { initLinkSchemeSettings } = await import("./prefs/linkSchemeSettings");
    await initLinkSchemeSettings();
    const { openOutboundLink } = await import("./navigation/outboundLink");
    const pending = openOutboundLink("shortcuts://capture", false);
    await vi.waitFor(() => expect(document.querySelector('.link-scheme-prompt')).not.toBeNull());
    const form = document.querySelector<HTMLFormElement>('.link-scheme-prompt form')!;
    expect(form.textContent).toContain("shortcuts://capture");
    form.requestSubmit(); await pending;
    expect(open).toHaveBeenCalledExactlyOnceWith("shortcuts://capture", "shortcuts");
  });
});
