import { maybeEditorIn } from "./tests/editorDriver";
// OG-MULTIWINDOW P4: a workspace window is disposed exactly once whichever door
// closes it, ends an edit typed in it, asks the save engine to flush, forgets
// its pane tree and destroys its native window. An iframe stands in for the
// native popup's engine-linked Document.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  calls: [] as { cmd: string; args: unknown }[],
  closeRequested: undefined as ((event: { payload: string }) => void) | undefined,
  destroyed: undefined as ((event: { payload: string }) => void) | undefined,
  label: 0,
  newWindow: undefined as ((event: { payload: boolean }) => void) | undefined,
}));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ listen: async (name: string, handler: (event: { payload: boolean }) => void) => {
    if (name === "new-window-requested") native.newWindow = handler;
    return () => { native.newWindow = undefined; };
  } }),
}));
vi.mock("./interface/backend", async (importOriginal) => ({ ...(await importOriginal<typeof import("./interface/backend")>()), isTauri: () => true }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string, args: unknown) => {
    native.calls.push({ cmd, args });
    return cmd === "workspace_window_prepare" ? `ws-main-${++native.label}` : undefined;
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: string }) => void) => {
    const slot = name === "workspace-window-destroyed" ? "destroyed" : "closeRequested";
    native[slot] = handler;
    return () => { native[slot] = undefined; };
  }),
}));
const zooms = vi.hoisted(() => [] as { label: string; scale: number }[]);
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ setZoom: async (scale: number) => { zooms.push({ label: "main", scale }); } }),
  Webview: { getByLabel: async (label: string) => ({ setZoom: async (scale: number) => { zooms.push({ label, scale }); } }) },
}));
const saves = vi.hoisted(() => ({ flushAll: vi.fn(async () => true) }));
vi.mock("./document", async (importOriginal) => ({ ...(await importOriginal<typeof import("./document")>()), flushAll: saves.flushAll }));

import { render } from "solid-js/web";
import {
  closeAllWorkspaceWindows,
  disposeWorkspaceWindow,
  installWorkspaceWindowShell,
  installWorkspaceWindows,
  openRouteInNewWindow,
  workspaceWindowCount,
  resetWorkspaceWindowsForTest,
} from "./workspaceWindows";
import { closePane, installPaneFocusTracking, layoutPaneIds, layoutRoot, layoutWindowIds, paneRouter, resetPaneLayoutToSingle, splitPane } from "./navigation/panes";
import { GraphSwitcher } from "./shell/Sidebar";
import { installWorkspaceWindowSession } from "./navigation/session";
import { MAIN_WINDOW_ID, MAX_WORKSPACE_WINDOWS, mainWindow, setActiveWindowId, windowById, windowIds } from "./windowRealm";
import { editingId, startEditing } from "./document/editorController";
import { setToasts, toasts } from "./toasts";
import { interfaceZoom, zoomIn, zoomReset } from "./prefs/zoom";

type Realm = Window & typeof globalThis;
const frames: HTMLIFrameElement[] = [];
const cleanups: (() => void)[] = [];

beforeEach(() => {
  native.calls = [];
  native.label = 0;
  saves.flushAll.mockClear();
  setToasts([]);
  setActiveWindowId(MAIN_WINDOW_ID);
  resetPaneLayoutToSingle();
  vi.spyOn(mainWindow, "open").mockImplementation(() => {
    const frame = document.createElement("iframe");
    document.body.append(frame);
    frames.push(frame);
    const win = frame.contentWindow as Realm;
    win.focus = () => {};
    // The native window's own close: the iframe goes away.
    win.close = () => { frame.remove(); };
    return win;
  });
  cleanups.push(installWorkspaceWindowShell((id, mount) => render(() => (
    <div class="shell" data-shell={id}><textarea class="block-editor" /></div>
  ), mount)));
  cleanups.push(installWorkspaceWindows(installWorkspaceWindowSession));
});
afterEach(() => {
  resetWorkspaceWindowsForTest();
  while (cleanups.length) cleanups.pop()!();
  for (const frame of frames.splice(0)) frame.remove();
  vi.restoreAllMocks();
});

const page = (name: string) => ({ kind: "page" as const, name, pageKind: "page" as const });
const destroys = () => native.calls.filter((c) => c.cmd === "workspace_window_destroy").map((c) => (c.args as { label: string }).label);

async function openReady(name = "Alpha"): Promise<{ id: string; win: Realm }> {
  const id = openRouteInNewWindow(page(name))!;
  expect(id).toBeTruthy();
  await vi.waitFor(() => expect(windowById(id)).toBeTruthy());
  return { id, win: windowById(id) as Realm };
}

describe("workspace window lifecycle (P4)", () => {
  it("dispatches fixed milestones before open and focus, sharing only the native counter", async () => {
    const stages = () => native.calls.filter(c => c.cmd === "diagnostic_workspace_open")
      .map(c => c.args as { sequence: number; stage: string; openElapsedMs: number });
    const originalOpen = vi.mocked(mainWindow.open).getMockImplementation()!;
    vi.mocked(mainWindow.open).mockImplementation((...args) => {
      expect(stages().map(s => s.stage)).toEqual(["prepare-done", "open-called"]);
      const popup = originalOpen(...args) as Realm;
      popup.focus = () => expect(stages().at(-1)?.stage).toBe("focus-called");
      return popup;
    });
    await openReady("PRIVATE PAGE TITLE");
    await vi.waitFor(() => expect(stages().at(-1)?.stage).toBe("focus-done"));
    expect(stages().map(s => s.stage)).toEqual(["prepare-done", "open-called", "open-returned",
      "document-ready", "bootstrap-done", "focus-called", "focus-done"]);
    for (const event of stages()) {
      expect(event).toEqual({ sequence: 1, stage: expect.any(String), openElapsedMs: expect.any(Number) });
      expect(event.openElapsedMs).toBeGreaterThanOrEqual(0);
    }
    expect(JSON.stringify(stages())).not.toMatch(/PRIVATE|ws-main/);
  });

  it("installs the pane tree synchronously, then opens, mirrors styles and renders the shell", async () => {
    const style = document.createElement("style");
    style.textContent = ".probe{color:red}";
    document.head.append(style);
    cleanups.push(() => style.remove());
    document.documentElement.setAttribute("data-theme", "dark");
    const id = openRouteInNewWindow(page("Alpha"))!;
    expect(layoutWindowIds()).toContain(id); // before any await
    await vi.waitFor(() => expect(windowById(id)).toBeTruthy());
    const doc = windowById(id)!.document;
    expect(doc.querySelector(`[data-shell="${id}"]`)).toBeTruthy();
    expect(doc.documentElement.getAttribute("data-theme")).toBe("dark");
    expect([...doc.head.querySelectorAll("style")].some((s) => s.textContent === ".probe{color:red}")).toBe(true);
    // A theme change in main reaches the open window.
    document.documentElement.setAttribute("data-theme", "light");
    await vi.waitFor(() => expect(doc.documentElement.getAttribute("data-theme")).toBe("light"));
    expect(native.calls[0]).toEqual({ cmd: "workspace_window_prepare", args: { geometry: null } });
    expect(mainWindow.open).toHaveBeenCalledWith("about:blank", "ws-main-1", "popup");
  });

  it("disposes exactly once whichever doors race, and ends an edit typed in the window", async () => {
    const { id, win } = await openReady();
    const editor = maybeEditorIn(win.document)!;
    editor.element.focus();
    startEditing("block-1", 0);
    expect(editingId()).toBe("block-1");
    const blurred = vi.fn();
    editor.element.addEventListener("blur", blurred);
    // Its last pane closing is the user's door.
    const paneId = layoutPaneIds(layoutRoot(id))[0];
    expect(closePane(paneId)).toBe(true);
    expect(editingId()).toBeNull();
    expect(saves.flushAll).toHaveBeenCalledOnce();
    expect(layoutWindowIds()).toEqual([MAIN_WINDOW_ID]);
    expect(windowIds()).not.toContain(id);
    // The native close request and main closing arrive late: nothing more happens.
    native.closeRequested?.({ payload: "ws-main-1" });
    expect(disposeWorkspaceWindow(id, "native")).toBe(false);
    closeAllWorkspaceWindows("quit");
    await vi.waitFor(() => expect(destroys()).toContain("ws-main-1"));
    // The stray request for an already-disposed label destroys natively again
    // (idempotent on the Rust side), but never re-disposes the window.
    expect(saves.flushAll).toHaveBeenCalledOnce();
    expect(blurred.mock.calls.length).toBeLessThanOrEqual(1);
  });

  it("a native title-bar close disposes the window named by its label", async () => {
    const { id } = await openReady();
    await vi.waitFor(() => expect(native.closeRequested).toBeTruthy());
    native.closeRequested!({ payload: "ws-main-1" });
    await vi.waitFor(() => expect(workspaceWindowCount()).toBe(0));
    expect(layoutWindowIds()).not.toContain(id);
    expect(saves.flushAll).toHaveBeenCalledOnce();
    await vi.waitFor(() => expect(destroys()).toEqual(["ws-main-1"]));
  });

  it("a native destroy with no close request and no pagehide still disposes (review F1)", async () => {
    const { id } = await openReady();
    await vi.waitFor(() => expect(native.destroyed).toBeTruthy());
    // The insisted second close (or an OS kill) destroyed the native window;
    // its document never fired pagehide, and no close request reached JS.
    native.destroyed!({ payload: "ws-main-1" });
    expect(workspaceWindowCount()).toBe(0);
    expect(layoutWindowIds()).not.toContain(id);
    expect(saves.flushAll).toHaveBeenCalledOnce();
    native.destroyed!({ payload: "ws-main-1" }); // idempotent
    expect(saves.flushAll).toHaveBeenCalledOnce();
  });

  it("a title-bar close settles on the popup's clock while main's is throttled (review F1)", async () => {
    const { win } = await openReady();
    await vi.waitFor(() => expect(native.closeRequested).toBeTruthy());
    // Main minimized: its timers are throttled to seconds (here: never fire).
    // The popup is the window the user is in, so its own clock runs.
    const realTimeout = setTimeout;
    win.setTimeout = ((fn: () => void, ms?: number) => realTimeout(fn, ms)) as unknown as typeof win.setTimeout;
    const frozen = vi.spyOn(mainWindow, "setTimeout").mockImplementation((() => 0) as unknown as typeof mainWindow.setTimeout);
    native.closeRequested!({ payload: "ws-main-1" });
    await new Promise((resolve) => realTimeout(resolve, 600));
    frozen.mockRestore();
    expect(workspaceWindowCount()).toBe(0);
  });

  it("re-mirrors only the stylesheet that changed, in main's order (review F9)", async () => {
    const a = document.createElement("style"); a.textContent = ".a{}";
    const b = document.createElement("style"); b.textContent = ".b{}";
    document.head.append(a, b);
    cleanups.push(() => { a.remove(); b.remove(); });
    const { win } = await openReady();
    const sheets = () => [...win.document.head.querySelectorAll("style")].filter((s) => /^\.[a-z]\{\}$/.test(s.textContent ?? ""));
    const [copyA, copyB] = sheets();
    expect([copyA.textContent, copyB.textContent]).toEqual([".a{}", ".b{}"]);
    // A new sheet in the middle, and a change to b: a's copy is untouched.
    const c = document.createElement("style"); c.textContent = ".c{}";
    a.after(c);
    cleanups.push(() => c.remove());
    b.textContent = ".d{}";
    await vi.waitFor(() => expect(sheets().map((s) => s.textContent)).toEqual([".a{}", ".c{}", ".d{}"]));
    expect(sheets()[0]).toBe(copyA);
    // A removal drops only that copy.
    c.remove();
    await vi.waitFor(() => expect(sheets().map((s) => s.textContent)).toEqual([".a{}", ".d{}"]));
    expect(sheets()[0]).toBe(copyA);
  });

  it("mirrors the interface zoom into the window's own webview, now and on change (review F8)", async () => {
    zooms.length = 0;
    await openReady();
    await vi.waitFor(() => expect(zooms).toContainEqual({ label: "ws-main-1", scale: interfaceZoom() }));
    zoomIn();
    const zoomed = interfaceZoom();
    await vi.waitFor(() => expect(zooms).toContainEqual({ label: "ws-main-1", scale: zoomed }));
    zoomReset(); // restore the stored preference for the other tests
  });

  it("a title-bar close lets input already on its way land before the edit ends", async () => {
    const { win } = await openReady();
    await vi.waitFor(() => expect(native.closeRequested).toBeTruthy());
    const editor = maybeEditorIn(win.document)!;
    editor.element.focus();
    startEditing("block-1", 0);
    native.closeRequested!({ payload: "ws-main-1" });
    native.closeRequested!({ payload: "ws-main-1" }); // a repeated request is ignored
    // A keystroke the engine delivers after the close request still finds the editor live.
    await new Promise((resolve) => setTimeout(resolve, 60));
    expect(workspaceWindowCount()).toBe(1);
    expect(editingId()).toBe("block-1");
    editor.reportInput({ bubbles: true }, "plain");
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(workspaceWindowCount()).toBe(1);
    await vi.waitFor(() => expect(workspaceWindowCount()).toBe(0));
    expect(editingId()).toBeNull();
    expect(saves.flushAll).toHaveBeenCalledOnce();
    await vi.waitFor(() => expect(destroys()).toEqual(["ws-main-1"]));
  });

  it("another door disposes at once while a title-bar close is settling", async () => {
    await openReady();
    await vi.waitFor(() => expect(native.closeRequested).toBeTruthy());
    native.closeRequested!({ payload: "ws-main-1" });
    closeAllWorkspaceWindows("quit");
    expect(workspaceWindowCount()).toBe(0);
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(destroys()).toEqual(["ws-main-1"]);
  });

  it("main reloading closes every window without a session save", async () => {
    await openReady("Alpha");
    await openReady("Beta");
    saves.flushAll.mockClear();
    mainWindow.dispatchEvent(new Event("pagehide"));
    expect(workspaceWindowCount()).toBe(0);
    expect(layoutWindowIds()).toEqual([MAIN_WINDOW_ID]);
    await vi.waitFor(() => expect(destroys().sort()).toEqual(["ws-main-1", "ws-main-2"]));
    expect(saves.flushAll).not.toHaveBeenCalled();
  });

  it("the app menu's and the graph menu's New window open the page the user is on (GH #1108)", async () => {
    paneRouter("main").replaceActiveRoute(page("Alpha"));
    await vi.waitFor(() => expect(native.newWindow).toBeDefined());
    native.newWindow!({ payload: false });
    expect(workspaceWindowCount()).toBe(1);

    const host = document.createElement("div");
    document.body.append(host);
    cleanups.push(render(() => <GraphSwitcher actions={{} as never} />, host), () => host.remove());
    host.querySelector<HTMLButtonElement>(".graph-switch-btn")!.click();
    const entry = document.querySelector<HTMLButtonElement>("[data-graph-menu-new-window]")!;
    expect(entry.textContent).toBe("New window for this graph");
    entry.click();
    expect(workspaceWindowCount()).toBe(2);
    expect(document.querySelector(".graph-switch-menu")).toBeNull();
    for (const id of windowIds().filter((id) => id !== MAIN_WINDOW_ID)) await vi.waitFor(() => expect(windowById(id)).toBeTruthy());
    for (const id of layoutWindowIds().filter((id) => id !== MAIN_WINDOW_ID)) {
      expect(paneRouter(layoutPaneIds(layoutRoot(id))[0]).route()).toMatchObject({ kind: "page", name: "Alpha" });
    }
  });

  /** A split main window with the real pane-focus listeners, and the graph menu
   * beside the panes, as the sidebar is. `press` is a pointer press and its click. */
  function splitMainWithGraphMenu() {
    paneRouter("main").replaceActiveRoute(page("Alpha"));
    const second = splitPane("main")!;
    paneRouter(second).replaceActiveRoute(page("Beta"));
    const host = document.createElement("div");
    document.body.append(host);
    cleanups.push(render(() => (
      <>
        <div data-pane-id="main" />
        <div data-pane-id={second} />
        <GraphSwitcher actions={{} as never} />
      </>
    ), host), () => host.remove(), installPaneFocusTracking());
    const press = (selector: string) => {
      const target = document.querySelector<HTMLElement>(selector)!;
      target.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
      target.click();
    };
    return { second, press };
  }

  it.each([["second", "Beta"], ["first", "Alpha"]])(
    "the graph menu's New window opens the page of the %s pane, the one worked in (GH #1108)",
    async (which, name) => {
      const { second, press } = splitMainWithGraphMenu();
      press(`[data-pane-id="${which === "second" ? second : "main"}"]`);
      press(".graph-switch-btn");
      press("[data-graph-menu-new-window]");
      const id = layoutWindowIds().find((id) => id !== MAIN_WINDOW_ID)!;
      await vi.waitFor(() => expect(windowById(id)).toBeTruthy());
      expect(paneRouter(layoutPaneIds(layoutRoot(id))[0]).route()).toMatchObject({ kind: "page", name });
    },
  );

  it.each([".graph-switch-menu > button.ctx-item:not([data-graph-menu-new-window])", "[data-graph-menu-other-graph-window]"])(
    "the graph menu's %s still opens All graphs in the main pane",
    (entry) => {
      const { second, press } = splitMainWithGraphMenu();
      press(`[data-pane-id="${second}"]`);
      press(".graph-switch-btn");
      press(entry);
      expect(paneRouter("main").route()).toEqual({ kind: "all-graphs" });
      expect(paneRouter(second).route()).toMatchObject({ kind: "page", name: "Beta" });
    },
  );

  it("the app menu and the graph menu lead to another graph in its own window (GH #1108)", async () => {
    paneRouter("main").replaceActiveRoute(page("Alpha"));
    await vi.waitFor(() => expect(native.newWindow).toBeDefined());
    native.newWindow!({ payload: true });
    expect(paneRouter("main").route()).toEqual({ kind: "all-graphs" });

    paneRouter("main").replaceActiveRoute(page("Alpha"));
    const host = document.createElement("div");
    document.body.append(host);
    cleanups.push(render(() => <GraphSwitcher actions={{} as never} />, host), () => host.remove());
    host.querySelector<HTMLButtonElement>(".graph-switch-btn")!.click();
    const entry = document.querySelector<HTMLButtonElement>("[data-graph-menu-other-graph-window]")!;
    expect(entry.textContent).toBe("Open another graph in a new window…");
    entry.click();
    expect(paneRouter("main").route()).toEqual({ kind: "all-graphs" });
    expect(document.querySelector(".graph-switch-menu")).toBeNull();
    expect(workspaceWindowCount()).toBe(0);
  });

  it("refuses past MAX_WORKSPACE_WINDOWS with a visible reason", () => {
    for (let i = 0; i < MAX_WORKSPACE_WINDOWS; i++) expect(openRouteInNewWindow(page(`P${i}`))).toBeTruthy();
    expect(openRouteInNewWindow(page("One too many"))).toBeNull();
    expect(workspaceWindowCount()).toBe(MAX_WORKSPACE_WINDOWS);
    expect(toasts().some((t) => t.kind === "error" && t.message.includes(String(MAX_WORKSPACE_WINDOWS)))).toBe(true);
  });

  it("a window closed before its native window appears never opens it", async () => {
    const id = openRouteInNewWindow(page("Alpha"))!;
    expect(disposeWorkspaceWindow(id, "user")).toBe(true);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(mainWindow.open).not.toHaveBeenCalled();
    expect(windowIds()).not.toContain(id);
  });
});
