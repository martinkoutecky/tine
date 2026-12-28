import { blockNow, pageNow } from "./tests/shownNow.test.support";
import { fromRow } from "./names";
import { createRequire } from "node:module";
import { afterEach, describe, expect, it, vi } from "vitest";

// The reload-chord tests flip this; every other test sees the real isTauri().
const desktopApp = vi.hoisted(() => ({ on: null as boolean | null }));
const mousePlatform = vi.hoisted(() => ({ mac: false, mobile: false }));
const nativeHistory = vi.hoisted(() => ({ listener: undefined as undefined | ((event: { payload: { direction: string; target: string } }) => void), unlisten: vi.fn() }));
vi.mock("./nativeChrome", async (importOriginal) => ({
  ...await importOriginal<typeof import("./nativeChrome")>(),
  get isMac() { return mousePlatform.mac; },
  get isMobilePlatform() { return mousePlatform.mobile; },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async (name, listener) => {
  if (name === "history-navigate") nativeHistory.listener = listener;
  return nativeHistory.unlisten;
}) }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: "main" }) }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({ getCurrentWebviewWindow: () => ({ listen: async () => () => {} }) }));
vi.mock("./interface/backend", async (importOriginal) => {
  const real = await importOriginal<typeof import("./interface/backend")>();
  return { ...real, isTauri: () => desktopApp.on ?? real.isTauri() };
});
import { MAIN_WINDOW_ID, registerWindow } from "./windowRealm";
import { closeInPageFind } from "./inpageFind";
import { inPageFindOpen, applySidebarSession, openSidebarTarget, rightSidebar, rightSidebarOpen, closeSettings, settingsOpen, closeSwitcher, focusMode, openSwitcher, setFocusMode, setWorkflow, switcherEmbryo, switcherMode, switcherOpen, switcherPluginBlock } from "./ui";
import { commandDefaults, installKeybindings, paletteCommands, goAdjacentJournal, runGlobalCommand } from "./actions/keybindings";
import { eventToBindingString, isPermittedTabGesture } from "./actions";
import { makePdfRoute } from "./navigation/router";
import { bumpGraphEpoch, setGraphMeta } from "./graphSession";
import { closePane, focusedPaneId, focusPane, layoutPaneIds, layoutRoot, paneRouter, resetPaneLayoutToSingle, splitRootAtEdge } from "./navigation/panes";
import { journalClock, journalTitle } from "./journal";
import { clearTransientLayersForTest, registerTransientLayer } from "./actions/transientLayers";
import { exitPaneSelect, paneSel } from "./actions/paneSelect";
import { resetStore, setRaw, undo } from "./document";
import { clearSelection, hasSelection, moveSelection, selectBlock, selectedIds } from "./actions";
import { loadSingle } from "./document/workingSet";
import { doc, setDoc } from "./document/model";
import { editingId, endEdit, startEditing } from "./document/editorController";
import { pluginManager } from "./plugins";
import { current as currentRouter } from "./navigation";
import type { PaneSnapshot } from "./navigation/router";
import type { GraphMeta } from "./types";
import { GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";
import { backend } from "./interface/backend";
import { clearClipboardPayload, peekClipboardPayload } from "./document";
import { CLIPBOARD_PAYLOAD_MAX_RAW_BYTES } from "./document/clipboardSlot";

const pluginGraphMeta: GraphMeta = {
  ...GRAPH_CONFIG_DEFAULTS, display_root: "/plugin-test", root: "/plugin-test", key: "/plugin-test" as never, session_id: "plugin-test", preferred_workflow: "now",
  shortcuts: {}, start_of_week: 6, block_hidden_properties: [], linked_references_collapsed_threshold: 100, ref_default_open_blocks_level: 2, default_journal_template: null,
  favorites: [], journal_page_title_format: "MMM do, yyyy", journal_file_name_format: "yyyy_MM_dd",
  preferred_format: "md", macros: {}, enable_tooltip: true, file_name_format: "legacy", doc_mode_enter_for_new_block: false, logical_outdenting: false, enable_search_remove_accents: true, quick_capture_template_text: null, quick_capture_template_media: null, quick_capture_default_page: null, quick_capture_insert_today: false, quick_capture_redirect_page: false, enable_timetracking: true, show_brackets: true, logbook_with_second_support: true,
  logbook_enabled_in_timestamped_blocks: false, logbook_enabled_in_all_blocks: false, guide_announced: true, mobile_gestures_disabled_in_block_with_tags: [],
};

it("offers the journal navigation hotstrings and steps from the current journal day", async () => {
  const defaults = Object.fromEntries(commandDefaults().map((command) => [command.id, command.binding]));
  expect(defaults["go/home"]).toBe("g h");
  expect(defaults["go/journal-next"]).toBe("g n");
  expect(defaults["go/journal-prev"]).toBe("g p");
  currentRouter().openPageTarget(fromRow({ name: "Jul 31st, 2026", pageKind: "journal" }));
  goAdjacentJournal(1);
  await vi.waitFor(() => expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Aug 1st, 2026", pageKind: "journal" }));
  goAdjacentJournal(-1);
  await vi.waitFor(() => expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Jul 31st, 2026", pageKind: "journal" }));
});

it("keeps unbound commands in the palette and offers reset zoom and pane controls", () => {
  const defaults = Object.fromEntries(commandDefaults().map((command) => [command.id, command.binding]));
  expect(defaults["ui/reset-zoom"]).toBe("");
  expect(defaults["pane/toggle-maximize"]).toBe("mod+alt+m");
  expect(defaults["pane/grow-width"]).toBe("");
  expect(defaults["editor/select-embedding-block"]).toBe("");
  installFakeWindow();
  const dispose = installKeybindings({ "go/home": "false" });
  expect(paletteCommands().find((command) => command.id === "go/home")?.binding).toBe("");
  expect(paletteCommands().find((command) => command.id === "editor/select-embedding-block")?.label).toBe("Select embedding block");
  dispose();
  restoreFakeGlobals?.();
});

function keyEvent(init: Partial<KeyboardEvent>): KeyboardEvent {
  return {
    key: "",
    code: "",
    shiftKey: false,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    ...init,
  } as KeyboardEvent;
}

type FakeListener = {
  type: string;
  listener: EventListener;
  capture: boolean;
};

let restoreFakeGlobals: (() => void) | null = null;

let mouseClock = 0;
const lastMouseUp = new Map<number, number>();

function installFakeWindow() {
  const listeners: FakeListener[] = [];
  const windowDescriptor = Object.getOwnPropertyDescriptor(globalThis, "window");
  const documentDescriptor = Object.getOwnPropertyDescriptor(globalThis, "document");
  const fakeWindow = {
    getSelection: () => null,
    addEventListener(type: string, listener: EventListener, options?: boolean | AddEventListenerOptions) {
      listeners.push({ type, listener, capture: options === true || !!(options as AddEventListenerOptions | undefined)?.capture });
    },
    removeEventListener(type: string, listener: EventListener, options?: boolean | EventListenerOptions) {
      const capture = options === true || !!(options as EventListenerOptions | undefined)?.capture;
      const i = listeners.findIndex((l) => l.type === type && l.listener === listener && l.capture === capture);
      if (i >= 0) listeners.splice(i, 1);
    },
  };

  const fakeDocument = {
    activeElement: null,
    querySelector: () => null,
    querySelectorAll: () => [],
  };
  // A window owns its document and refers to itself, as a real one does. It
  // has a clock too: the browser core (ADR 0081) reads `window.performance`.
  Object.assign(fakeWindow, { document: fakeDocument, window: fakeWindow, performance: globalThis.performance });

  Object.defineProperty(globalThis, "window", { value: fakeWindow, configurable: true });
  Object.defineProperty(globalThis, "document", { value: fakeDocument, configurable: true });

  // The app registers its real main window at load (src/windowRealm.ts); this
  // node-pool fake stands in for it so installKeybindings' onEachWindow reaches it.
  const unregisterFake = registerWindow(MAIN_WINDOW_ID, fakeWindow as unknown as Window);

  restoreFakeGlobals = () => {
    unregisterFake();
    if (windowDescriptor) Object.defineProperty(globalThis, "window", windowDescriptor);
    else delete (globalThis as { window?: Window }).window;
    if (documentDescriptor) Object.defineProperty(globalThis, "document", documentDescriptor);
    else delete (globalThis as { document?: Document }).document;
    restoreFakeGlobals = null;
  };

  return {
    dispatchMouse(type: string, button: number, buttons = 0, clientX = 20) {
      // Blink gives an auxclick its release's timestamp (GH #948).
      const timeStamp = ++mouseClock;
      if (type === "mouseup") lastMouseUp.set(button, timeStamp);
      const event = { type, button, buttons, clientX, clientY: 20, timeStamp, preventDefault() {} } as unknown as MouseEvent;
      listeners.filter(l => l.type === type && l.capture).forEach(l => l.listener(event));
    },
    dispatchCaptureKeydown(event: KeyboardEvent) {
      listeners
        .filter((l) => l.type === "keydown" && l.capture)
        .forEach((l) => l.listener(event));
    },
    dispatchAuxClick(button: number) {
      let prevented = false;
      const timeStamp = lastMouseUp.get(button) ?? ++mouseClock;
      lastMouseUp.delete(button);
      const event = { button, buttons: 0, timeStamp, preventDefault: () => { prevented = true; } } as unknown as MouseEvent;
      listeners
        .filter((l) => l.type === "auxclick" && l.capture)
        .forEach((l) => l.listener(event as unknown as Event));
      return { prevented: () => prevented };
    },
  };
}

function modFEvent() {
  let prevented = false;
  let stopped = false;
  const event = {
    key: "f",
    code: "KeyF",
    shiftKey: false,
    ctrlKey: true,
    metaKey: false,
    altKey: false,
    target: null,
    preventDefault: () => {
      prevented = true;
    },
    stopPropagation: () => {
      stopped = true;
    },
  } as unknown as KeyboardEvent;
  return {
    event,
    prevented: () => prevented,
    stopped: () => stopped,
  };
}

function trackedKeyEvent(init: Partial<KeyboardEvent>) {
  let prevented = false;
  const event = {
    key: "",
    code: "",
    shiftKey: false,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    target: null,
    preventDefault: () => {
      prevented = true;
    },
    stopPropagation: () => {},
    stopImmediatePropagation: () => {},
    ...init,
  } as unknown as KeyboardEvent;
  return {
    event,
    prevented: () => prevented,
  };
}

const { JSDOM }: { JSDOM: new () => { window: { document: Document } } } = createRequire(import.meta.url)("jsdom");
const targetDocument = new JSDOM().window.document;

function editableTarget(tagName: string, options: { blockEditor?: boolean; contentEditable?: boolean } = {}) {
  const target = targetDocument.createElement(tagName);
  if (options.blockEditor) target.classList.add("block-editor");
  if (options.contentEditable) target.setAttribute("contenteditable", "true");
  return target;
}

const pageSnapshot = (name: string): PaneSnapshot => ({
  tabs: [{ history: [{ kind: "page", name, pageKind: "page" }], pos: 0, pinned: false }],
  activeIndex: 0,
});

const journalsSnapshot = (): PaneSnapshot => ({
  tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }],
  activeIndex: 0,
});

it("GH #663 exposes unbound page-name and content search commands", () => {
  for (const mode of ["pages", "content"] as const) {
    const command = paletteCommands().find((c) => c.id === `go/search-${mode}`);
    expect(command).toBeDefined();
    expect(command!.binding).toBe("");
    command!.run();
    expect(switcherOpen()).toBe(true);
    expect(switcherMode()).toBe(mode);
    closeSwitcher();
  }
});

it("GH #428 can remap Escape to editing a single selected block", () => {
  loadSingle({ name: "Selection", kind: "page", title: "Selection", pre_block: null, blocks: [
    { id: "selected", raw: "Body", collapsed: false, children: [] },
    { id: "second", raw: "Other", collapsed: false, children: [] },
  ] });
  const fake = installFakeWindow();
  const dispose = installKeybindings({ "editor/edit-selected-block": "esc" });
  selectBlock("selected");
  fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
  expect(editingId()).toBe("selected");
  expect(hasSelection()).toBe(false);
  expect(paneSel()).toBeNull();
  endEdit("blur");
  selectBlock("selected");
  moveSelection(1, true);
  paletteCommands().find((c) => c.id === "editor/edit-selected-block")!.run();
  expect(editingId()).toBeNull();
  expect(selectedIds()).toHaveLength(2);
  dispose();
});

it("editing a selected folded subtree returns to its root, not a hidden child (GH #941)", () => {
  loadSingle({ name: "Selection", kind: "page", title: "Selection", pre_block: null, blocks: [
    { id: "parent", raw: "Parent", collapsed: true, children: [
      { id: "hidden", raw: "Child", collapsed: false, children: [] },
    ] },
  ] });
  selectBlock("parent");
  expect(selectedIds()).toEqual(["parent", "hidden"]);
  paletteCommands().find(c => c.id === "editor/edit-selected-block")!.run();
  expect(editingId()).toBe("parent");
  expect(hasSelection()).toBe(false);
});

it("GH #587 activates visible tab slots in the focused pane, with slot nine meaning last", () => {
  const snapshot: PaneSnapshot = {
    tabs: Array.from({ length: 11 }, (_, i) => ({ history: [{ kind: "page" as const, name: `Tab ${i + 1}`, pageKind: "page" as const }], pos: 0, pinned: i === 0 })),
    activeIndex: 0,
  };
  resetPaneLayoutToSingle(pageSnapshot("Main"));
  const other = splitRootAtEdge("right", "main", { snapshot })!;
  focusPane(other);
  for (const slot of [3, 8, 9, 1]) {
    const command = commandDefaults().find((c) => c.id === `tab/activate-${slot}`);
    expect(command).toBeDefined();
    expect(command!.binding).toBe("");
    expect(runGlobalCommand(command!.id)).toBe(true);
    expect(paneRouter(other).route()).toMatchObject({ name: `Tab ${slot === 9 ? 11 : slot}` });
    expect(paneRouter("main").route()).toMatchObject({ name: "Main" });
  }
  resetPaneLayoutToSingle(pageSnapshot("Only"));
  runGlobalCommand("tab/activate-8");
  expect(paneRouter("main").route()).toMatchObject({ name: "Only" });
});

afterEach(() => {
  desktopApp.on = null;
  vi.restoreAllMocks();
  clearClipboardPayload();
  endEdit("blur");
  resetStore();
  clearTransientLayersForTest();
  setWorkflow("now");
  setFocusMode(false);
  setGraphMeta(null);
  exitPaneSelect();
  clearSelection();
  if (switcherOpen()) closeSwitcher();
  resetPaneLayoutToSingle(journalsSnapshot());
  if (inPageFindOpen()) closeInPageFind({ restoreFocus: false });
  restoreFakeGlobals?.();
});

describe("mouse side-button navigation (#156)", () => {
  // The native build injects the history owner; the user agent no longer decides it (GH #948).
  const useTauriHistory = (platform: string, userAgent = platform === "windows" ? "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" : "") => {
    Object.assign(globalThis, { __TINE_MOUSE_HISTORY__: platform === "windows" ? "webview2" : platform === "linux" ? "gtk" : "dom" });
    return Object.assign(window, { __TAURI_INTERNALS__: {}, navigator: { userAgent } });
  };
  afterEach(() => { delete (globalThis as { __TINE_MOUSE_HISTORY__?: string }).__TINE_MOUSE_HISTORY__; });

  it.each(["windows", "linux"])("%s workspace popups keep their DOM history owner (GH #948)", async (platform) => {
    installFakeWindow();
    useTauriHistory(platform);
    nativeHistory.listener = undefined;
    const dispose = installKeybindings();
    const popup = new EventTarget();
    Object.assign(popup, { document: new EventTarget(), getSelection: () => null });
    const unregister = registerWindow("workspace-history", popup as unknown as Window);
    try {
      await vi.waitFor(() => expect(nativeHistory.listener).toBeDefined());
      for (let i = 0; i <= 7; i++) currentRouter().openPageTarget(fromRow({ name: `Popup history ${i}`, pageKind: "page" }));
      currentRouter().goBack();
      for (const direction of ["back", "forward"] as const) {
        for (let i = 0; i < 6; i++) {
          const button = direction === "back" ? 3 : 4;
          for (const type of ["mousedown", "mouseup", "auxclick"]) {
            const event = new Event(type, { cancelable: true });
            Object.assign(event, { button, buttons: type === "mousedown" ? (button === 3 ? 8 : 16) : 0, clientX: 20, clientY: 20 });
            // Blink gives the auxclick its release's timestamp.
            Object.defineProperty(event, "timeStamp", { value: type === "mousedown" ? 2 * i : 2 * i + 1 });
            popup.dispatchEvent(event);
          }
          expect(currentRouter().route()).toMatchObject({ kind: "page", name: `Popup history ${direction === "back" ? 5 - i : i + 1}` });
        }
      }
    } finally {
      unregister();
      dispose();
    }
  });

  it.each([
    ...["partial", "paired", "native-first", "native-only"].map(delivery => ({ platform: "linux", delivery })),
    // Windows mixed arrival orders are exercised at the Win32 boundary in
    // windows-core, since forwarded mouse commands must never become Tauri events.
    ...["native-only", "browser-only", "browser-partial", "browser-aux-only"].map(delivery => ({ platform: "windows", delivery })),
    ...["macos", "ios", "android"].map(platform => ({ platform, delivery: "paired" })),
  ])("$platform $delivery accepts every rapid history press once, matching keyboard steps (GH #948)", async ({ platform, delivery }) => {
    mousePlatform.mac = platform === "macos";
    mousePlatform.mobile = platform === "ios" || platform === "android";
    const native = platform === "windows" || platform === "linux";
    const fake = installFakeWindow();
    useTauriHistory(platform);
    nativeHistory.listener = undefined;
    const dispose = installKeybindings();
    try {
      await vi.waitFor(() => expect(nativeHistory.listener).toBeDefined());
      for (let i = 0; i <= 7; i++) currentRouter().openPageTarget(fromRow({ name: `History ${i}`, pageKind: "page" }));
      currentRouter().goBack();
      const step = (direction: "back" | "forward", keyboard: boolean) => {
        if (keyboard) {
          fake.dispatchCaptureKeydown(trackedKeyEvent({ key: direction === "back" ? "ArrowLeft" : "ArrowRight", altKey: true }).event);
        } else {
          const button = direction === "back" ? 3 : 4;
          const nativeRelease = () => {
            nativeHistory.listener?.({ payload: { direction, target: "other-window" } });
            nativeHistory.listener?.({ payload: { direction, target: "main" } });
          };
          if (native && delivery === "native-first") nativeRelease();
          if (delivery !== "native-only" && delivery !== "browser-aux-only") {
            if (delivery !== "partial" && delivery !== "browser-partial") fake.dispatchMouse("mousedown", button, button === 3 ? 8 : 16);
            fake.dispatchMouse("mouseup", button);
          }
          if (delivery !== "native-only") fake.dispatchAuxClick(button);
          if (native && delivery !== "native-first" && !delivery.startsWith("browser-")) nativeRelease();
        }
        return currentRouter().route();
      };
      for (const direction of ["back", "forward"] as const) {
        const mouse = Array.from({ length: 6 }, (_, i) => {
          const route = step(direction, false);
          expect(route).toMatchObject({ kind: "page", name: `History ${direction === "back" ? 5 - i : i + 1}` });
          return route;
        });
        for (let i = 0; i < 6; i++) step(direction === "back" ? "forward" : "back", true);
        expect(Array.from({ length: 6 }, () => step(direction, true))).toEqual(mouse);
      }
    } finally {
      dispose();
      mousePlatform.mac = false;
      mousePlatform.mobile = false;
    }
  });

  it("Linux native presses wait while a selection, drag or moved side-button press holds the gesture, and never stay blocked (GH #948)", async () => {
    const fake = installFakeWindow();
    useTauriHistory("linux");
    nativeHistory.listener = undefined;
    const dispose = installKeybindings();
    try {
      await vi.waitFor(() => expect(nativeHistory.listener).toBeDefined());
      for (let i = 0; i <= 3; i++) currentRouter().openPageTarget(fromRow({ name: `Gesture ${i}`, pageKind: "page" }));
      const back = () => { nativeHistory.listener?.({ payload: { direction: "back", target: "main" } }); return currentRouter().route(); };
      const at = (i: number) => ({ kind: "page", name: `Gesture ${i}` });
      fake.dispatchMouse("mousedown", 0, 1);
      expect(back()).toMatchObject(at(3));
      fake.dispatchMouse("mouseup", 0);
      expect(back()).toMatchObject(at(2));
      fake.dispatchMouse("dragstart", 0, 1);
      expect(back()).toMatchObject(at(2));
      fake.dispatchMouse("dragend", 0);
      expect(back()).toMatchObject(at(1));
      // A primary release the webview never delivered must not block later presses.
      fake.dispatchMouse("mousedown", 0, 1);
      fake.dispatchMouse("mousemove", 0, 0);
      expect(back()).toMatchObject(at(0));
      currentRouter().goForward(); currentRouter().goForward();
      // A side-button press that moved is a drag, whichever of DOM release and native release arrives first.
      fake.dispatchMouse("mousedown", 3, 8);
      fake.dispatchMouse("mousemove", 0, 8, 60);
      fake.dispatchMouse("mouseup", 3, 0, 60);
      expect(back()).toMatchObject(at(2));
      fake.dispatchMouse("mousedown", 3, 8);
      fake.dispatchMouse("mousemove", 0, 8, 60);
      expect(back()).toMatchObject(at(2));
      fake.dispatchMouse("mouseup", 3, 0, 60);
      // The cancelled gestures leave nothing behind: the next presses step, in either order.
      fake.dispatchMouse("mousedown", 3, 8);
      fake.dispatchMouse("mouseup", 3);
      expect(back()).toMatchObject(at(1));
      fake.dispatchMouse("mousedown", 3, 8);
      expect(back()).toMatchObject(at(0));
      fake.dispatchMouse("mouseup", 3);
      currentRouter().goForward(); currentRouter().goForward();
      // A cancelled press whose DOM release never arrives vetoes only its own native release.
      fake.dispatchMouse("mousedown", 3, 8);
      fake.dispatchMouse("mousemove", 0, 8, 60);
      expect(back()).toMatchObject(at(2));
      expect(back()).toMatchObject(at(1));
      expect(back()).toMatchObject(at(0));
    } finally {
      dispose();
    }
  });

  it("Windows with a custom WebView2 user agent still steps on DOM side-button clicks (GH #948)", async () => {
    const fake = installFakeWindow();
    useTauriHistory("windows", "TineCustomUA");
    nativeHistory.listener = undefined;
    const dispose = installKeybindings();
    try {
      await vi.waitFor(() => expect(nativeHistory.listener).toBeDefined());
      for (let i = 0; i <= 2; i++) currentRouter().openPageTarget(fromRow({ name: `Custom UA ${i}`, pageKind: "page" }));
      fake.dispatchMouse("mousedown", 3, 8);
      fake.dispatchMouse("mouseup", 3);
      fake.dispatchAuxClick(3);
      expect(currentRouter().route()).toMatchObject({ name: "Custom UA 1" });
    } finally {
      dispose();
    }
  });

  it("Windows keeps cancelled DOM gestures and standalone native commands independent (GH #948)", async () => {
    const fake = installFakeWindow();
    useTauriHistory("windows");
    nativeHistory.listener = undefined;
    const dispose = installKeybindings();
    try {
      await vi.waitFor(() => expect(nativeHistory.listener).toBeDefined());
      for (let i = 0; i <= 3; i++) currentRouter().openPageTarget(fromRow({ name: `Gesture ${i}`, pageKind: "page" }));
      const nativeBack = () => nativeHistory.listener?.({ payload: { direction: "back", target: "main" } });
      const release = () => {
        fake.dispatchMouse("mouseup", 3);
        fake.dispatchAuxClick(3);
      };
      fake.dispatchMouse("mousedown", 0, 1);
      fake.dispatchMouse("mousedown", 3, 9);
      nativeBack();
      release();
      expect(currentRouter().route()).toMatchObject({ name: "Gesture 3" });
      fake.dispatchMouse("mouseup", 0);
      fake.dispatchMouse("dragstart", 0, 1);
      nativeBack();
      expect(currentRouter().route()).toMatchObject({ name: "Gesture 3" });
      fake.dispatchMouse("dragend", 0);
      fake.dispatchMouse("mousedown", 3, 8);
      fake.dispatchMouse("mousemove", 3, 8, 60);
      release();
      expect(currentRouter().route()).toMatchObject({ name: "Gesture 3" });
      // A stray release is insufficient by itself. The next real click still steps.
      fake.dispatchMouse("mouseup", 3);
      expect(currentRouter().route()).toMatchObject({ name: "Gesture 3" });
      fake.dispatchMouse("mousedown", 3, 8);
      nativeBack();
      expect(currentRouter().route()).toMatchObject({ name: "Gesture 2" });
      release();
      expect(currentRouter().route()).toMatchObject({ name: "Gesture 1" });
    } finally {
      dispose();
    }
  });

  it("routes the macOS Wry down/up events into page history (GH #780)", () => {
    const back = vi.spyOn(currentRouter(), "goBack").mockImplementation(() => {});
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    fake.dispatchMouse("mousedown", 3, 8);
    fake.dispatchMouse("mouseup", 3);
    expect(back).toHaveBeenCalledTimes(1);
    dispose();
  });
  it("aux button 3 (X1) goes back and button 4 (X2) goes forward, once each", () => {
    const back = vi.spyOn(currentRouter(), "goBack").mockImplementation(() => {});
    const fwd = vi.spyOn(currentRouter(), "goForward").mockImplementation(() => {});
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    const r3 = fake.dispatchAuxClick(3);
    expect(back).toHaveBeenCalledTimes(1);
    expect(fwd).not.toHaveBeenCalled();
    expect(r3.prevented()).toBe(true);

    const r4 = fake.dispatchAuxClick(4);
    expect(fwd).toHaveBeenCalledTimes(1);
    expect(back).toHaveBeenCalledTimes(1);
    expect(r4.prevented()).toBe(true);

    // Middle-click (button 1) must NOT navigate — it opens links in a new tab.
    const r1 = fake.dispatchAuxClick(1);
    expect(back).toHaveBeenCalledTimes(1);
    expect(fwd).toHaveBeenCalledTimes(1);
    expect(r1.prevented()).toBe(false);

    dispose();
  });
});

it("keyboard Cut keeps a selected block edited while the clipboard write is pending", async () => {
  loadSingle({
    name: "Cut", kind: "page", title: "Cut", pre_block: null,
    blocks: [{ id: "cut-me", raw: "Original", collapsed: false, children: [] }],
  });
  selectBlock("cut-me");
  let finish!: () => void;
  vi.spyOn(backend(), "writeRich").mockReturnValue(new Promise<void>((resolve) => { finish = resolve; }));
  const fake = installFakeWindow();
  const dispose = installKeybindings();
  fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "x", code: "KeyX", ctrlKey: true }).event);
  setDoc("byId", "cut-me", "raw", "Edited");
  finish();
  await vi.waitFor(() => expect(peekClipboardPayload()?.op).toBe("copy"));
  expect(doc.byId["cut-me"].raw).toBe("Edited");
  dispose();
});

describe("plugin command context", () => {
  it("registers plugin default bindings in the same remappable dispatcher", async () => {
    setGraphMeta(pluginGraphMeta);
    setDoc({
      byId: {
        block: { id: "block", raw: "Heading me", collapsed: false, parent: null, page: "Page", children: [], ...blockNow() },
      },
      pages: [{ name: "Page", kind: "page", title: "Page", preBlock: null, roots: ["block"], format: "md", readOnly: false, guide: false, ...pageNow() }],
      feed: ["Page"],
      loaded: true,
    });
    startEditing("block", 0);
    vi.spyOn(pluginManager, "commands").mockReturnValue([{
      pluginId: "page.tine.heading-level-shortcuts",
      contribution: { id: "heading-1", title: "Set heading level 1", defaultBinding: "mod+alt+1" },
    }]);
    const invoke = vi.spyOn(pluginManager, "invokeCommand").mockResolvedValue(undefined);
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    const key = trackedKeyEvent({ key: "1", code: "Digit1", ctrlKey: true, altKey: true });
    fake.dispatchCaptureKeydown(key.event);
    await Promise.resolve();

    expect(key.prevented()).toBe(true);
    expect(invoke).toHaveBeenCalledWith(
      "page.tine.heading-level-shortcuts", "heading-1", expect.objectContaining({
        owner: expect.objectContaining({ graphRoot: "/plugin-test" }),
        block: expect.objectContaining({ id: "block", raw: "Heading me" }),
      })
    );
    dispose();
  });

  it("a palette command chosen with no edited block runs without one, whatever is edited since", async () => {
    setGraphMeta(pluginGraphMeta);
    setDoc({
      byId: { block: { id: "block", raw: "Edited since", collapsed: false, parent: null, page: "Page", children: [], ...blockNow() } },
      pages: [{ name: "Page", kind: "page", title: "Page", preBlock: null, roots: ["block"], format: "md", readOnly: false, guide: false, ...pageNow() }],
      feed: ["Page"],
      loaded: true,
    });
    vi.spyOn(pluginManager, "commands").mockReturnValue([
      { pluginId: "page.tine.query-filter", contribution: { id: "hide-completed", title: "Hide completed" } },
    ]);
    const invoke = vi.spyOn(pluginManager, "invokeCommand").mockResolvedValue(undefined);
    const command = paletteCommands(null).find((item) => item.id === "plugin:page.tine.query-filter:hide-completed");
    startEditing("block", 0);
    command?.run();
    await Promise.resolve();
    expect(invoke).toHaveBeenCalledWith("page.tine.query-filter", "hide-completed", undefined);
  });

  it("carries the edited block through Ctrl-K input focus and palette close", async () => {
    setGraphMeta(pluginGraphMeta);
    setDoc({
      byId: {
        query: { id: "query", raw: "{{query (todo TODO DONE)}}\ntine.view:: table", collapsed: false, parent: null, page: "Sheet", children: [], ...blockNow() },
      },
      pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["query"], format: "md", readOnly: false, guide: false, ...pageNow() }],
      feed: ["Sheet"],
      loaded: true,
    });
    startEditing("query", 0);
    vi.spyOn(pluginManager, "commands").mockReturnValue([
      {
        pluginId: "page.tine.query-filter",
        contribution: { id: "hide-completed", title: "Query view: hide completed rows", description: "Hide completed rows." },
      },
    ]);
    const invoke = vi.spyOn(pluginManager, "invokeCommand").mockResolvedValue(undefined);
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "k", code: "KeyK", ctrlKey: true }).event);
    const captured = switcherPluginBlock();
    expect(captured).toMatchObject({
      owner: { graphRoot: "/plugin-test" },
      block: { id: "query", raw: "{{query (todo TODO DONE)}}\ntine.view:: table" },
    });

    endEdit("blur");
    const command = paletteCommands(captured).find((item) => item.id === "plugin:page.tine.query-filter:hide-completed");
    closeSwitcher();
    command?.run();
    await Promise.resolve();

    expect(invoke).toHaveBeenCalledWith("page.tine.query-filter", "hide-completed", captured);
    dispose();
  });
});

describe("keyboard binding strings", () => {
  it("keeps an unbound global command in the palette while suppressing its chord", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings({ "go/find-in-page": "false" });

    const key = modFEvent();
    fake.dispatchCaptureKeydown(key.event);

    expect(inPageFindOpen()).toBe(false);
    expect(key.prevented()).toBe(false);
    const command = paletteCommands().find((candidate) => candidate.id === "go/find-in-page");
    expect(command).toMatchObject({ binding: "" });
    command!.run();
    expect(inPageFindOpen()).toBe(true);
    dispose();
  });

  it("records physical Control distinctly from Command on macOS (GH #378)", async () => {
    vi.resetModules();
    vi.stubGlobal("navigator", { platform: "MacIntel", language: "en-US" });
    try {
      const macBindings = await import("./actions");
      expect(macBindings.eventToBindingString(keyEvent({ key: "k", code: "KeyK", ctrlKey: true }))).toBe("ctrl+k");
      expect(macBindings.eventToBindingString(keyEvent({ key: "k", code: "KeyK", metaKey: true }))).toBe("mod+k");
      expect(macBindings.eventToBindingString(keyEvent({ key: "л", code: "KeyK", ctrlKey: true }))).toBe("ctrl+k");
      expect(macBindings.eventToBindingString(keyEvent({ key: "л", code: "KeyK", metaKey: true }))).toBe("mod+k");
    } finally {
      vi.unstubAllGlobals();
      vi.resetModules();
    }
  });

  it("binds Insert link to Mod-L by default", () => {
    const byId = Object.fromEntries(commandDefaults().map((c) => [c.id, c]));
    expect(byId["editor/insert-link"]).toMatchObject({ binding: "mod+l", scope: "editor" });
  });

  it("binds the show-brackets toggle to the OG two-chord shortcut", () => {
    const byId = Object.fromEntries(commandDefaults().map((c) => [c.id, c]));
    expect(byId["ui/toggle-brackets"]).toMatchObject({ binding: "mod+c mod+b", scope: "global" });
  });

  it("serializes Shift+/ as shift+? because KeyboardEvent.key is already shifted", () => {
    expect(eventToBindingString(keyEvent({ key: "?", code: "Slash", shiftKey: true }))).toBe("shift+?");
  });

  it("normalizes synthetic Shift+/ events that report key slash", () => {
    expect(eventToBindingString(keyEvent({ key: "/", code: "Slash", shiftKey: true }))).toBe("shift+?");
  });

  it("binds help and keyboard-shortcuts commands to non-editing shortcuts", () => {
    const byId = Object.fromEntries(commandDefaults().map((c) => [c.id, c]));

    expect(byId["ui/toggle-help"]).toMatchObject({ binding: "shift+?", scope: "select" });
    expect(byId["go/keyboard-shortcuts"]).toMatchObject({ binding: "g s", scope: "select" });
  });

  it("exposes pane-select mode as a palette command (discoverability)", () => {
    const byId = Object.fromEntries(commandDefaults().map((c) => [c.id, c]));
    expect(byId["pane/select-mode"]).toMatchObject({ binding: "", scope: "global" });
  });

  it("exposes Open Guide as a palette command without a default chord", () => {
    const byId = Object.fromEntries(commandDefaults().map((c) => [c.id, c]));
    expect(byId["guide/open"]).toMatchObject({
      binding: "",
      label: "Open Guide",
      scope: "global",
    });
  });

  it("binds developer tools to mod+shift+j as a global command (#31)", () => {
    // Ctrl+Shift+I / F12 / Ctrl+Shift+C are grabbed by WebKitGTK's own inspector;
    // mod+shift+j (Chrome's console shortcut) is free and reaches the dispatcher.
    const byId = Object.fromEntries(commandDefaults().map((c) => [c.id, c]));
    expect(byId["ui/toggle-devtools"]).toMatchObject({ binding: "mod+shift+j", scope: "global" });
  });
});

describe("editable Tab ownership (GH #157)", () => {
  it("reserves permitted Tab for outline editors instead of native form controls", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    const input = editableTarget("INPUT");
    const textarea = editableTarget("TEXTAREA");
    const contenteditable = editableTarget("DIV", { contentEditable: true });
    const editor = editableTarget("TEXTAREA", { blockEditor: true });

    const plainInput = trackedKeyEvent({ key: "Tab", code: "Tab", target: input });
    fake.dispatchCaptureKeydown(plainInput.event);
    expect(plainInput.prevented()).toBe(false);

    const shiftInput = trackedKeyEvent({ key: "Unidentified", code: "Tab", shiftKey: true, target: input });
    fake.dispatchCaptureKeydown(shiftInput.event);
    expect(shiftInput.prevented()).toBe(false);

    const plainTextarea = trackedKeyEvent({ key: "Tab", code: "Tab", target: textarea });
    fake.dispatchCaptureKeydown(plainTextarea.event);
    expect(plainTextarea.prevented()).toBe(false);

    const contenteditableTab = trackedKeyEvent({ key: "Tab", code: "Tab", target: contenteditable });
    fake.dispatchCaptureKeydown(contenteditableTab.event);
    expect(contenteditableTab.prevented()).toBe(false);

    // Editable targets must still clear global chord state, so typing the first
    // half of g j in a form cannot trigger navigation after focus leaves it.
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "g", code: "KeyG", target: input }).event);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "j", code: "KeyJ" }).event);
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "Source" });

    const plainEditor = trackedKeyEvent({ key: "Tab", code: "Tab", target: editor });
    fake.dispatchCaptureKeydown(plainEditor.event);
    expect(plainEditor.prevented()).toBe(true);

    const shiftEditor = trackedKeyEvent({ key: "Unidentified", code: "Tab", shiftKey: true, target: editor });
    fake.dispatchCaptureKeydown(shiftEditor.event);
    expect(shiftEditor.prevented()).toBe(true);

    expect(isPermittedTabGesture(keyEvent({ key: "Tab", code: "Tab", ctrlKey: true }))).toBe(false);
    expect(isPermittedTabGesture(keyEvent({ key: "Unidentified", code: "Tab", ctrlKey: true, shiftKey: true }))).toBe(false);

    for (const init of [
      { altKey: true },
      { ctrlKey: true },
      { metaKey: true },
    ]) {
      const modified = trackedKeyEvent({ key: "Tab", code: "Tab", target: editor, ...init });
      fake.dispatchCaptureKeydown(modified.event);
      expect(modified.prevented()).toBe(false);
    }

    // WebKitGTK/Wayland can omit metaKey from the Tab event, so exercise the
    // tracked Super fallback used by the global dispatcher.
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Super", code: "SuperLeft", type: "keydown" }).event);
    const trackedSuper = trackedKeyEvent({ key: "Tab", code: "Tab", target: editor });
    fake.dispatchCaptureKeydown(trackedSuper.event);
    expect(trackedSuper.prevented()).toBe(false);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Super", code: "SuperLeft", type: "keyup" }).event);
    dispose();
  });
});

describe("Alt-only shortcuts while editing (GH #461)", () => {
  const twoTabSnapshot = (): PaneSnapshot => ({
    tabs: [
      { history: [{ kind: "page", name: "First", pageKind: "page" }], pos: 0, pinned: false },
      { history: [{ kind: "page", name: "Second", pageKind: "page" }], pos: 0, pinned: false },
    ],
    activeIndex: 0,
  });

  it("fires a bare-Alt global shortcut with the caret in a block", () => {
    resetPaneLayoutToSingle(twoTabSnapshot());
    const fake = installFakeWindow();
    const dispose = installKeybindings({ "tab/next": "alt+s" });
    const editor = editableTarget("TEXTAREA", { blockEditor: true });
    const pressed = trackedKeyEvent({ key: "s", code: "KeyS", altKey: true, target: editor });
    fake.dispatchCaptureKeydown(pressed.event);
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "Second" });
    expect(pressed.prevented()).toBe(true);
    dispose();
  });

  it("still refuses unmodified keys while editing, so a sequence cannot fire", () => {
    resetPaneLayoutToSingle(twoTabSnapshot());
    const fake = installFakeWindow();
    const dispose = installKeybindings({ "tab/next": "alt+s" });
    const editor = editableTarget("TEXTAREA", { blockEditor: true });
    const typed = trackedKeyEvent({ key: "s", code: "KeyS", target: editor });
    fake.dispatchCaptureKeydown(typed.event);
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "First" });
    expect(typed.prevented()).toBe(false);
    dispose();
  });

  it("leaves an Alt chord nothing is bound to for the textarea (Option-composed characters)", () => {
    resetPaneLayoutToSingle(twoTabSnapshot());
    const fake = installFakeWindow();
    const dispose = installKeybindings({ "tab/next": "alt+s" });
    const editor = editableTarget("TEXTAREA", { blockEditor: true });
    const deadKey = trackedKeyEvent({ key: "e", code: "KeyE", altKey: true, target: editor });
    fake.dispatchCaptureKeydown(deadKey.event);
    expect(deadKey.prevented()).toBe(false);
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "First" });
    dispose();
  });
});

describe("find-in-page routing", () => {
  it("opens notes find on mod+f when no PDF is open", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    const e = modFEvent();

    fake.dispatchCaptureKeydown(e.event);

    expect(inPageFindOpen()).toBe(true);
    expect(e.prevented()).toBe(true);
    expect(e.stopped()).toBe(false);

    dispose();
  });

  it("leaves mod+f for the PDF viewer when a PDF is open", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    const e = modFEvent();
    paneRouter("main").openRoute(makePdfRoute("paper.pdf", "Paper"));

    fake.dispatchCaptureKeydown(e.event);

    expect(inPageFindOpen()).toBe(false);
    expect(e.prevented()).toBe(false);
    expect(e.stopped()).toBe(false);

    dispose();
  });
});

describe("block-selection commands", () => {
  it("Mod+C preserves public flavors and records the exact full private subtree", () => {
    setGraphMeta(pluginGraphMeta);
    loadSingle({
      name: "Tasks", kind: "page", title: "Tasks", pre_block: null, format: "md", id: "pages/tasks.md",
      blocks: [{
        id: "parent", raw: "Parent\ncollapsed:: true\nid:: 11111111-1111-1111-1111-111111111111", collapsed: true,
        children: [{ id: "child", raw: "Child\nid:: 22222222-2222-2222-2222-222222222222", collapsed: false, children: [] }],
      }],
    });
    selectBlock("parent");
    const write = vi.spyOn(backend(), "writeRich").mockResolvedValue();
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "c", code: "KeyC", ctrlKey: true }).event);

    // Defaults are selected-only + strip-collapsed; a selected COLLAPSED parent still
    // carries the children it hides in the public text (GH #943, D-20261112-SU941).
    expect(write).toHaveBeenCalledWith(
      "- Parent\n\t- Child",
      "<ul><li>Parent<ul><li>Child</li></ul></li></ul>",
    );
    expect(peekClipboardPayload()).toMatchObject({
      op: "copy",
      graph: "/plugin-test",
      text: "- Parent\n\t- Child",
      blocks: [{
        raw: "Parent\ncollapsed:: true\nid:: 11111111-1111-1111-1111-111111111111",
        sourceFormat: "md",
        children: [{ raw: "Child\nid:: 22222222-2222-2222-2222-222222222222", sourceFormat: "md" }], marks: blockNow(),
      }],
    });
    dispose();
  });

  it("Mod+X leaves a fresh one-shot cut payload with its exact source page", async () => {
    setGraphMeta(pluginGraphMeta);
    loadSingle({
      name: "Tasks", kind: "page", title: "Tasks", pre_block: null, id: "pages/tasks.md",
      blocks: [{ id: "cut-me", raw: "Cut me\nid:: 33333333-3333-3333-3333-333333333333", collapsed: false, children: [] }],
    });
    selectBlock("cut-me");
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "x", code: "KeyX", ctrlKey: true }).event);

    const payload = peekClipboardPayload();
    expect(payload?.op).toBe("cut");
    expect(payload?.sourcePages).toEqual([expect.objectContaining({
      name: "Tasks", kind: "page", path: "pages/tasks.md", generation: expect.any(Number),
    })]);
    expect(payload?.blocks[0].raw).toContain("id:: 33333333-3333-3333-3333-333333333333");
    await vi.waitFor(() => expect(doc.byId["cut-me"]).toBeUndefined());
    dispose();
  });

  it("Mod+X public text carries the whole subtree it deletes, under the selected-only copy default", async () => {
    setGraphMeta(pluginGraphMeta);
    loadSingle({
      name: "Tasks", kind: "page", title: "Tasks", pre_block: null, format: "md", id: "pages/tasks.md",
      blocks: [{
        id: "cut-parent", raw: "Parent", collapsed: false,
        children: [{ id: "cut-child", raw: "Child", collapsed: false, children: [] }],
      }],
    });
    selectBlock("cut-parent");
    const write = vi.spyOn(backend(), "writeRich").mockResolvedValue();
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "x", code: "KeyX", ctrlKey: true }).event);

    await vi.waitFor(() => expect(doc.byId["cut-parent"]).toBeUndefined());
    expect(doc.byId["cut-child"]).toBeUndefined();
    expect(write).toHaveBeenCalledWith(expect.stringContaining("Child"), expect.any(String));
    dispose();
  });

  it("Mod+X keeps the selected block if the clipboard write rejects", async () => {
    setGraphMeta(pluginGraphMeta);
    loadSingle({ name: "Tasks", kind: "page", title: "Tasks", pre_block: null,
      blocks: [{ id: "cut-failure", raw: "Keep me", collapsed: false, children: [] }] });
    selectBlock("cut-failure");
    vi.spyOn(backend(), "writeRich").mockRejectedValue(new Error("clipboard denied"));
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "x", code: "KeyX", ctrlKey: true }).event);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(doc.byId["cut-failure"]).toBeDefined();
    dispose();
  });

  it("Mod+C keeps the public write but records no payload when the selection exceeds the raw cap", () => {
    setGraphMeta(pluginGraphMeta);
    const raw = "x".repeat(CLIPBOARD_PAYLOAD_MAX_RAW_BYTES + 1);
    loadSingle({
      name: "Oversize", kind: "page", title: "Oversize", pre_block: null, format: "md",
      blocks: [{ id: "oversize", raw, collapsed: false, children: [] }],
    });
    selectBlock("oversize");
    const write = vi.spyOn(backend(), "writeRich").mockResolvedValue();
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "c", code: "KeyC", ctrlKey: true }).event);

    expect(peekClipboardPayload()).toBeNull();
    expect(write).toHaveBeenCalledWith(`- ${raw}`, expect.any(String));
    dispose();
  });

  it("routes a remapped cycle-todo command before generic Enter (GH #136)", () => {
    resetStore();
    setWorkflow("todo");
    loadSingle({
      name: "Tasks", kind: "page", title: "Tasks", pre_block: null,
      blocks: [
        { id: "task-a", raw: "one", collapsed: false, children: [] },
        { id: "task-b", raw: "TODO two", collapsed: false, children: [] },
      ],
    });
    selectBlock("task-a");
    moveSelection(1, true);
    const fake = installFakeWindow();
    const dispose = installKeybindings({ "editor/cycle-todo": "alt+enter" });
    const pressed = trackedKeyEvent({ key: "Enter", code: "Enter", altKey: true });

    fake.dispatchCaptureKeydown(pressed.event);

    expect(doc.byId["task-a"].raw).toBe("TODO one");
    expect(doc.byId["task-b"].raw).toContain("DOING two\n:LOGBOOK:\nCLOCK: [");
    expect(pressed.prevented()).toBe(true);
    dispose();
  });
});

describe("pane-select Esc cascade", () => {
  it("enters pane-select only after earlier Escape handlers decline", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    const e = trackedKeyEvent({ key: "Escape", code: "Escape" });

    fake.dispatchCaptureKeydown(e.event);

    expect(paneSel()).toEqual({ kind: "pane", paneId: "main" });
    expect(e.prevented()).toBe(true);
    dispose();
  });

  it("lets focus mode consume Escape before pane-select entry", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    const e = trackedKeyEvent({ key: "Escape", code: "Escape" });
    setFocusMode(true);

    fake.dispatchCaptureKeydown(e.event);

    expect(focusMode()).toBe(false);
    expect(paneSel()).toBeNull();
    expect(e.prevented()).toBe(true);
    dispose();
  });

  it("exits pane-select on the second Escape", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);

    expect(paneSel()).toBeNull();
    dispose();
  });

  it("a folded selected subtree survives the Escape round trip through pane-select (GH #941 review F3)", () => {
    loadSingle({ name: "Fold", kind: "page", title: "Fold", pre_block: null, blocks: [
      { id: "parent", raw: "Parent", collapsed: true, children: [{ id: "child", raw: "Child", collapsed: false, children: [] }] },
    ] });
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    try {
      selectBlock("parent");
      fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
      expect(paneSel()).not.toBeNull();
      fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
      expect(paneSel()).toBeNull();
      expect(selectedIds()).toEqual(["parent", "child"]);
    } finally { exitPaneSelect(); clearSelection(); dispose(); }
  });

  it("never intercepts keys while a text field has focus (stale mode)", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    // Enter pane-select, then simulate the user having clicked into an editor
    // (a stale mode): typing must reach the textarea untouched.
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    expect(paneSel()).not.toBeNull();

    const typed = trackedKeyEvent({
      key: "a",
      code: "KeyA",
      target: editableTarget("textarea"),
    });
    fake.dispatchCaptureKeydown(typed.event);

    expect(typed.prevented()).toBe(false);
    dispose();
  });

  it("cancels an embryo switcher by closing the materialized pane", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const embryo = splitRootAtEdge("right", "main")!;
    openSwitcher({ mode: "embryo", paneId: embryo, prefill: "x" });
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    const unregister = registerTransientLayer({ id: "test-switcher", dismiss: () => {
      const current = switcherEmbryo(); closeSwitcher(); if (current) closePane(current.paneId); return true;
    } });

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);

    expect(switcherOpen()).toBe(false);
    expect(layoutPaneIds()).toEqual(["main"]);
    unregister();
    dispose();
  });

  it("declares current-page block search as a remappable Mod-Shift-K command", () => {
    expect(commandDefaults()).toContainEqual(expect.objectContaining({
      id: "go/search-current-page",
      label: "Search blocks in current page",
      binding: "mod+shift+k",
      scope: "global",
    }));
  });

  it("typing on a selected edge materializes an embryo pane that Escape unsplits", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "ArrowRight", code: "ArrowRight" }).event);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "z", code: "KeyZ" }).event);

    expect(switcherOpen()).toBe(true);
    expect(layoutPaneIds()).toHaveLength(2);
    const unregister = registerTransientLayer({ id: "test-switcher", dismiss: () => {
      const current = switcherEmbryo(); closeSwitcher(); if (current) closePane(current.paneId); return true;
    } });

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);

    expect(switcherOpen()).toBe(false);
    expect(layoutPaneIds()).toEqual(["main"]);
    unregister();
    dispose();
  });

  it("Esc from block-select climbs STRAIGHT to pane-select (Martin's 2-rung ladder)", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    selectBlock("some-block");

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);

    expect(paneSel()).toEqual({ kind: "pane", paneId: "main" });
    dispose();
  });

  it("restores block selection and Arrow navigation after activating a pane", () => {
    loadSingle({
      name: "Tasks",
      kind: "page",
      title: "Tasks",
      pre_block: null,
      blocks: [
        { id: "first", raw: "First", collapsed: false, children: [] },
        { id: "second", raw: "Second", collapsed: false, children: [] },
      ],
    });
    selectBlock("first");
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    expect(hasSelection()).toBe(false);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Enter", code: "Enter" }).event);

    expect(hasSelection()).toBe(true);
    expect(selectedIds()).toEqual(["first"]);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "ArrowDown", code: "ArrowDown" }).event);
    expect(selectedIds()).toEqual(["second"]);
    dispose();
  });

  it("restores block selection and Arrow navigation after dismissing pane-select", () => {
    loadSingle({
      name: "Tasks",
      kind: "page",
      title: "Tasks",
      pre_block: null,
      blocks: [
        { id: "first", raw: "First", collapsed: false, children: [] },
        { id: "second", raw: "Second", collapsed: false, children: [] },
      ],
    });
    selectBlock("first");
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    expect(hasSelection()).toBe(false);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);

    expect(hasSelection()).toBe(true);
    expect(selectedIds()).toEqual(["first"]);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "ArrowDown", code: "ArrowDown" }).event);
    expect(selectedIds()).toEqual(["second"]);
    dispose();
  });

  it("Delete on a selected pane closes it and stays in the mode on the survivor", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const extra = splitRootAtEdge("right", "main")!;
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    expect(paneSel()).toEqual({ kind: "pane", paneId: extra }); // focus followed the split
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Delete", code: "Delete" }).event);

    expect(layoutPaneIds()).toEqual(["main"]);
    expect(paneSel()).toEqual({ kind: "pane", paneId: "main" });
    dispose();
  });

  it("Ctrl+K on a selected pane exits the mode and opens the switcher for THAT pane", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    splitRootAtEdge("right", "main");
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    const selected = paneSel();
    expect(selected?.kind).toBe("pane");
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "k", code: "KeyK", ctrlKey: true }).event);

    expect(paneSel()).toBeNull();
    expect(switcherOpen()).toBe(true);
    // focus-follows-selection means the switcher acts on the selected pane
    expect(focusedPaneId()).toBe((selected as { paneId: string }).paneId);
    dispose();
  });

  it("typing on a pane-edge SEGMENT splits only that pane, not the root", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    splitRootAtEdge("right", "main"); // row [main, extra]
    focusPane("main");
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "ArrowUp", code: "ArrowUp" }).event);
    expect(paneSel()).toEqual({ kind: "pane-edge", paneId: "main", side: "top" });
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "z", code: "KeyZ" }).event);

    // root is still the row split; only its LEFT branch became a col split
    const root = layoutRoot();
    expect(root.kind).toBe("split");
    if (root.kind === "split") {
      expect(root.dir).toBe("row");
      expect(root.children[0].kind).toBe("split");
      if (root.children[0].kind === "split") expect(root.children[0].dir).toBe("col");
      expect(root.children[1].kind).toBe("pane");
    }
    expect(layoutPaneIds()).toHaveLength(3);
    expect(switcherOpen()).toBe(true);
    dispose();
  });

  it("Enter on a selected edge makes a MIRROR split — no switcher (Martin's Jul 8 ruling)", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Escape", code: "Escape" }).event);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "ArrowRight", code: "ArrowRight" }).event);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "Enter", code: "Enter" }).event);

    expect(switcherOpen()).toBe(false); // mirror, not embryo
    expect(paneSel()).toBeNull();
    const ids = layoutPaneIds();
    expect(ids).toHaveLength(2);
    const newPane = ids.find((id) => id !== "main")!;
    // The new pane mirrors the source content and takes focus.
    const tabs = paneRouter(newPane).tabs();
    expect(tabs[0].history[tabs[0].pos]).toMatchObject({ kind: "page", name: "Source" });
    expect(focusedPaneId()).toBe(newPane);
    dispose();
  });
});

describe("g h opens the graph home page (config.edn :default-home)", () => {
  const homePage = { id: "pages/Directory.md", name: "Directory", kind: "page" as const, title: "Directory", pre_block: null, blocks: [], read_only: false, guide: false };
  const pressGH = (fake: ReturnType<typeof installFakeWindow>) => {
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "g", code: "KeyG" }).event);
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "h", code: "KeyH" }).event);
  };
  const settle = async () => { for (let i = 0; i < 8; i++) await Promise.resolve(); };

  it("opens the configured page when it resolves", async () => {
    setGraphMeta({ ...pluginGraphMeta, default_home: "Directory" });
    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue(homePage as never);
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    pressGH(fake);
    await settle();
    expect(getPage).toHaveBeenCalledExactlyOnceWith("Directory");
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "Directory", pageKind: "page", path: homePage.id });
    dispose();
  });

  it("falls back to the Journals feed when none is configured or the page no longer resolves", async () => {
    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    setGraphMeta({ ...pluginGraphMeta, default_home: null });
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    pressGH(fake);
    await settle();
    expect(getPage).not.toHaveBeenCalled();
    expect(paneRouter("main").route()).toMatchObject({ kind: "journals" });

    setGraphMeta({ ...pluginGraphMeta, default_home: "Deleted" });
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    pressGH(fake);
    await settle();
    expect(getPage).toHaveBeenCalledExactlyOnceWith("Deleted");
    expect(paneRouter("main").route()).toMatchObject({ kind: "journals" });
    dispose();
  });

  it("lets a navigation (including A→B→A) or a graph rebind made during the lookup win (I-20)", async () => {
    setGraphMeta({ ...pluginGraphMeta, default_home: "Directory" });
    let finish!: (page: unknown) => void;
    vi.spyOn(backend(), "getPage").mockImplementation(() => new Promise((resolve) => { finish = resolve as never; }));
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    pressGH(fake);
    currentRouter().openPageTarget(fromRow({ name: "User Chose This", pageKind: "page" }), { inPlace: true });
    finish(homePage);
    await settle();
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "User Chose This" });

    resetPaneLayoutToSingle(pageSnapshot("Source"));
    pressGH(fake);
    currentRouter().openPageTarget(fromRow({ name: "Elsewhere", pageKind: "page" }), { inPlace: true });
    currentRouter().openPageTarget(fromRow({ name: "Source", pageKind: "page" }), { inPlace: true }); // A→B→A: an equal route, a newer intent
    finish(homePage);
    await settle();
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "Source" });

    resetPaneLayoutToSingle(pageSnapshot("Source"));
    pressGH(fake);
    bumpGraphEpoch();
    finish(null);
    await settle();
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "Source" });
    dispose();
  });

  it("opens a journal-titled home page as that journal", async () => {
    setGraphMeta({ ...pluginGraphMeta, default_home: "Aug 1st, 2026" });
    const journal = { ...homePage, id: "journals/2026_08_01.md", name: "Aug 1st, 2026", title: "Aug 1st, 2026", kind: "journal" as const };
    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue(journal as never);
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    pressGH(fake);
    await settle();
    expect(getPage).toHaveBeenCalledExactlyOnceWith("Aug 1st, 2026");
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "Aug 1st, 2026", pageKind: "journal", path: journal.id });
    dispose();
  });

  it("does not land in another pane that gains focus during the lookup (I-20)", async () => {
    setGraphMeta({ ...pluginGraphMeta, default_home: "Directory" });
    let finish!: (page: unknown) => void;
    vi.spyOn(backend(), "getPage").mockImplementation(() => new Promise((resolve) => { finish = resolve as never; }));
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const other = splitRootAtEdge("right", "main", { focusNew: false, snapshot: pageSnapshot("Source") })!;
    focusPane("main");
    pressGH(fake);
    focusPane(other); // focus moves to another pane showing an equal route
    finish(homePage);
    await settle();
    expect(paneRouter(other).route()).toMatchObject({ kind: "page", name: "Source" });
    expect(paneRouter("main").route()).toMatchObject({ kind: "page", name: "Source" });
    dispose();
  });
});

describe("secondary default chords (aliases)", () => {
  it("mod+comma opens Settings outside and inside editing, while t s remains available", () => {
    const fake = installFakeWindow();
    const dispose = installKeybindings();
    try {
      for (const target of [null, editableTarget("textarea")]) {
        closeSettings();
        const alias = trackedKeyEvent({ key: ",", code: "Comma", ctrlKey: true, target });
        fake.dispatchCaptureKeydown(alias.event);
        expect(settingsOpen()).toBe(true);
        expect(alias.prevented()).toBe(true);
      }
      closeSettings();
      fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "t", code: "KeyT" }).event);
      fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "s", code: "KeyS" }).event);
      expect(settingsOpen()).toBe(true);
      const holders = commandDefaults().filter((c) => c.binding.split(/\s+/).includes("mod+,") || c.alias === "mod+,");
      expect(holders.map((c) => c.id)).toEqual(["ui/open-settings"]);
    } finally {
      dispose();
      closeSettings();
    }
  });

  it("remapping or disabling Settings suppresses its default alias", () => {
    const fake = installFakeWindow();
    for (const binding of ["mod+alt+s", "false"]) {
      const dispose = installKeybindings({ "ui/open-settings": binding });
      try {
        closeSettings();
        fake.dispatchCaptureKeydown(trackedKeyEvent({ key: ",", code: "Comma", ctrlKey: true }).event);
        expect(settingsOpen()).toBe(false);
      } finally { dispose(); }
    }
  });

  // GH #491: Ctrl+Z undid, Ctrl+Y did nothing. Logseq binds redo to
  // mod+shift+z and mod+y; Tine had only the first, so on Windows the key every
  // other editor treats as redo reached no command at all. GH #1044: the same
  // on macOS for Cmd+Y (src/render/Block.redoKeys.mac.test.tsx).
  //
  // These drive the real store rather than a spy: `run: redo` captures the
  // function reference when COMMANDS is built, so a module spy installed later
  // would never be the thing the dispatcher calls, and the test would pass on
  // an assertion about nothing.
  function seedUndoneEdit(): string {
    resetStore();
    loadSingle({
      name: "Redo", kind: "page", title: "Redo", pre_block: null, format: "md", id: "pages/redo.md",
      blocks: [{ id: "b1", raw: "Body", collapsed: false, children: [] }],
    });
    setRaw("b1", "Body edited");
    expect(doc.byId.b1.raw).toBe("Body edited");
    undo();
    expect(doc.byId.b1.raw).toBe("Body");
    return "b1";
  }

  it("Ctrl+Y redoes, and does not displace the primary Ctrl+Shift+Z", () => {
    seedUndoneEdit();
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    const alias = trackedKeyEvent({ key: "y", code: "KeyY", ctrlKey: true });
    fake.dispatchCaptureKeydown(alias.event);
    expect(doc.byId.b1.raw).toBe("Body edited");
    expect(alias.prevented()).toBe(true);

    // The binding Logseq ships still works, and Settings still owns it.
    undo();
    expect(doc.byId.b1.raw).toBe("Body");
    const primary = trackedKeyEvent({ key: "z", code: "KeyZ", ctrlKey: true, shiftKey: true });
    fake.dispatchCaptureKeydown(primary.event);
    expect(doc.byId.b1.raw).toBe("Body edited");
    expect(primary.prevented()).toBe(true);

    dispose();
    resetStore();
  });

  it("the alias fires while a block is being edited, like the binding it shadows", () => {
    seedUndoneEdit();
    const fake = installFakeWindow();
    const dispose = installKeybindings();

    fake.dispatchCaptureKeydown(trackedKeyEvent({
      key: "y",
      code: "KeyY",
      ctrlKey: true,
      target: editableTarget("textarea"),
    }).event);
    expect(doc.byId.b1.raw).toBe("Body edited");

    dispose();
    resetStore();
  });

  it("a user who rebinds Redo takes the alias with it", () => {
    // An alias is a default, not an extra binding layered over the user's
    // choice. It is not shown in the recorder and cannot be reset there, so
    // leaving it live after a remap would be an invisible binding.
    seedUndoneEdit();
    const fake = installFakeWindow();
    const dispose = installKeybindings({ "editor/redo": "mod+alt+r" });

    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "y", code: "KeyY", ctrlKey: true }).event);
    expect(doc.byId.b1.raw).toBe("Body");

    fake.dispatchCaptureKeydown(
      trackedKeyEvent({ key: "r", code: "KeyR", ctrlKey: true, altKey: true }).event,
    );
    expect(doc.byId.b1.raw).toBe("Body edited");

    dispose();
    resetStore();
  });

  it("an unbound command suppresses both its primary chord and built-in alias", () => {
    seedUndoneEdit();
    const fake = installFakeWindow();
    const dispose = installKeybindings({ "editor/redo": "false" });

    fake.dispatchCaptureKeydown(
      trackedKeyEvent({ key: "z", code: "KeyZ", ctrlKey: true, shiftKey: true }).event,
    );
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "y", code: "KeyY", ctrlKey: true }).event);
    expect(doc.byId.b1.raw).toBe("Body");

    dispose();
    resetStore();
  });

  it("Settings can show the alias: it travels with the command's defaults", () => {
    const row = commandDefaults().find((c) => c.id === "editor/redo");
    expect(row).toBeDefined();
    expect(row!.binding).toBe("mod+shift+z");
    expect(row!.alias).toBe("ctrl+y");
    // Exactly one Redo row — an alias must not become a second command.
    expect(commandDefaults().filter((c) => c.label === "Redo")).toHaveLength(1);
    expect(paletteCommands().filter((c) => c.id === "editor/redo")).toHaveLength(1);
  });
});

// GH #797: WebView2 reloads the whole app on Ctrl+R / F5. A stray press while
// using other hotkeys threw the UI state away, and Settings offered no way to
// change it.
describe("webview reload chords (GH #797)", () => {
  const press = (init: Partial<KeyboardEvent>, tauri = true) => {
    const fake = installFakeWindow();
    desktopApp.on = tauri;
    const dispose = installKeybindings();
    const tracked = trackedKeyEvent(init);
    fake.dispatchCaptureKeydown(tracked.event);
    dispose();
    return tracked.prevented();
  };

  it("consumes Ctrl/Cmd+R, Ctrl/Cmd+Shift+R and F5 in the desktop app, outside any editor", () => {
    expect(press({ key: "r", code: "KeyR", ctrlKey: true })).toBe(true);
    expect(press({ key: "r", code: "KeyR", metaKey: true })).toBe(true);
    expect(press({ key: "R", code: "KeyR", ctrlKey: true, shiftKey: true })).toBe(true);
    expect(press({ key: "F5", code: "F5" })).toBe(true);
    expect(press({ key: "к", code: "KeyR", ctrlKey: true })).toBe(true); // Cyrillic layout
  });

  it("leaves other chords, and every chord in a plain browser, alone", () => {
    expect(press({ key: "r", code: "KeyR" })).toBe(false);
    expect(press({ key: "r", code: "KeyR", ctrlKey: true, altKey: true })).toBe(false);
    expect(press({ key: "t", code: "KeyT", ctrlKey: true })).toBe(false);
    expect(press({ key: "r", code: "KeyR", ctrlKey: true }, false)).toBe(false);
  });

  it("lists a bindable Reload window command, unbound by default, that reloads on its chord", () => {
    const row = commandDefaults().find((c) => c.id === "ui/reload-window");
    expect(row).toMatchObject({ english: "Reload window", binding: "", scope: "global" });
    const reload = vi.fn();
    const fake = installFakeWindow();
    desktopApp.on = true;
    Object.assign(window, { location: { reload } });
    const dispose = installKeybindings({ "ui/reload-window": "mod+shift+u" });
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "u", code: "KeyU", ctrlKey: true, shiftKey: true }).event);
    expect(reload).toHaveBeenCalledTimes(1);
    // The user may even give it the old chord; it then reloads on purpose.
    dispose();
    const again = installKeybindings({ "ui/reload-window": "mod+r" });
    const tracked = trackedKeyEvent({ key: "r", code: "KeyR", ctrlKey: true });
    fake.dispatchCaptureKeydown(tracked.event);
    expect(reload).toHaveBeenCalledTimes(2);
    again();
  });
});

// GH #928: two remappable commands that park a page in the right sidebar, unbound by default.
describe("open in right sidebar commands (GH #928)", () => {
  const ids = ["sidebar/open-current-page", "sidebar/open-today"];
  const reset = () => applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  afterEach(reset);

  it("are listed with English labels, global scope and no default binding", () => {
    const rows = commandDefaults();
    expect(rows.find((c) => c.id === "sidebar/open-current-page")).toMatchObject({ english: "Open current page in right sidebar", binding: "", scope: "global" });
    expect(rows.find((c) => c.id === "sidebar/open-today")).toMatchObject({ english: "Open today's journal in right sidebar", binding: "", scope: "global" });
  });

  it("open today's journal in the sidebar even though that day has no file or loaded page yet", async () => {
    reset();
    paletteCommands().find((c) => c.id === "sidebar/open-today")!.run();
    await vi.waitFor(() => expect(rightSidebar()).toMatchObject([{ kind: "page", name: journalTitle(journalClock.now()), pageKind: "journal" }]));
    expect(rightSidebarOpen()).toBe(true);
    // Again: the same slot comes to the top, it is not duplicated.
    paletteCommands().find((c) => c.id === "sidebar/open-today")!.run();
    expect(rightSidebar()).toHaveLength(1);
  });

  it("open the focused pane's page exactly as the page menu's Open in sidebar does, file owner included", () => {
    reset();
    resetPaneLayoutToSingle({
      tabs: [{ history: [{ kind: "page", name: "Notes", pageKind: "page", path: "pages/Notes.md" }], pos: 0, pinned: false }],
      activeIndex: 0,
    });
    paletteCommands().find((c) => c.id === "sidebar/open-current-page")!.run();
    const viaCommand = rightSidebar();
    reset();
    openSidebarTarget(fromRow({ name: "Notes", pageKind: "page", path: "pages/Notes.md" })); // the menu's call
    expect(viaCommand).toEqual(rightSidebar());
    expect(viaCommand).toMatchObject([{ kind: "page", name: "Notes", pageKind: "page", path: "pages/Notes.md" }]);
  });

  it("open a journal page as a journal", () => {
    reset();
    resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Nov 3rd, 2026", pageKind: "journal" }], pos: 0, pinned: false }], activeIndex: 0 });
    paletteCommands().find((c) => c.id === "sidebar/open-current-page")!.run();
    expect(rightSidebar()).toMatchObject([{ kind: "page", name: "Nov 3rd, 2026", pageKind: "journal" }]);
  });

  it("offer Open current page only where a page is shown (not in the journals feed), and do nothing otherwise", () => {
    reset();
    expect(paletteCommands().some((c) => c.id === "sidebar/open-current-page")).toBe(false);
    expect(paletteCommands().some((c) => c.id === "sidebar/open-today")).toBe(true);
    expect(runGlobalCommand("sidebar/open-current-page")).toBe(true);
    expect(rightSidebar()).toEqual([]);
    expect(rightSidebarOpen()).toBe(false);
    resetPaneLayoutToSingle(pageSnapshot("Notes"));
    expect(paletteCommands().some((c) => c.id === "sidebar/open-current-page")).toBe(true);
  });

  it("can be bound to a key from config.edn and then fire on it, while editing too", async () => {
    reset();
    resetPaneLayoutToSingle(pageSnapshot("Notes"));
    const fake = installFakeWindow();
    const dispose = installKeybindings({ "sidebar/open-current-page": "alt+shift+d", "sidebar/open-today": "alt+shift+j" });
    const press = (key: string, code: string) => {
      const tracked = trackedKeyEvent({ key, code, altKey: true, shiftKey: true });
      fake.dispatchCaptureKeydown(tracked.event);
      return tracked.prevented();
    };
    expect(press("D", "KeyD")).toBe(true);
    expect(rightSidebar()).toMatchObject([{ name: "Notes", pageKind: "page" }]);
    expect(press("J", "KeyJ")).toBe(true);
    await vi.waitFor(() => expect(rightSidebar()).toMatchObject([{ name: journalTitle(journalClock.now()), pageKind: "journal" }, { name: "Notes" }]));
    dispose();
  });

  it("do nothing on those keys when unbound (no default)", () => {
    reset();
    resetPaneLayoutToSingle(pageSnapshot("Notes"));
    const fake = installFakeWindow();
    const dispose = installKeybindings({});
    fake.dispatchCaptureKeydown(trackedKeyEvent({ key: "J", code: "KeyJ", altKey: true, shiftKey: true }).event);
    expect(rightSidebar()).toEqual([]);
    dispose();
    for (const id of ids) expect(commandDefaults().find((c) => c.id === id)!.binding).toBe("");
  });
});
