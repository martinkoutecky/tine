import { fromRow } from "../names";
import { maybeEditorIn } from "../tests/editorDriver";
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { CollapseSurfaceContext } from "../render/BlockView";
import { clearResultFolds, copyIn, resultView, setFolds, type FoldView } from "../actions";
import { backend } from "../interface/backend";
import { node, loadedPage, resetStore, outdentBlock, splitBlock, deleteBlock } from "../document";
import { extendSelectionTo, selectedIds, selectBlock } from "../actions";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { resetNearObserverForTests } from "../lazyObserve";
import { revealOutlineBlock } from "../navigation/outlineViewport";
import { openInPageFind, setInPageFindQuery, inPageFindMatches, closeInPageFind } from "../inpageFind";
import { installKeybindings } from "../actions/keybindings";
import { PageView } from "../render/Page";
import * as blockIdentity from "../blockIdentity";
import * as documentApi from "../document";
import { setDoc } from "../document/model";
import { open } from "../navigation";

class WindowObserver {
  static observers: WindowObserver[] = [];
  targets = new Set<Element>();
  constructor(private callback: IntersectionObserverCallback) { WindowObserver.observers.push(this); }
  observe(target: Element) { this.targets.add(target); }
  unobserve(target: Element) { this.targets.delete(target); }
  disconnect() { this.targets.clear(); }
  set(target: Element, near: boolean) {
    this.callback([{ target, isIntersecting: near } as IntersectionObserverEntry], this as unknown as IntersectionObserver);
  }
  static set(target: Element, near: boolean) {
    for (const observer of this.observers) if (observer.targets.has(target)) observer.set(target, near);
  }
}

afterEach(() => {
  // End a pointer gesture a test left open (a mousedown without mouseup): its document listener would keep the mount alive.
  document.dispatchEvent(new MouseEvent("mouseup"));
  closeInPageFind({ restoreFocus: false });
  endEdit("page-navigation");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  WindowObserver.observers = [];
  resetNearObserverForTests(); resetStore(); resetTabsToJournals();
  document.body.replaceChildren();
});

async function mount(count = 2000, nested = false, branched = false, collapse?: FoldView, allFoldable = false) {
  vi.stubGlobal("IntersectionObserver", WindowObserver);
  const blocks = Array.from({ length: count }, (_, i) => ({
    id: `window-${i}`, has_id: false, raw: `Row ${i} unique content`,
    children: allFoldable || i === 0 ? [{ id: i === 0 ? "child" : `child-${i}`, has_id: false, raw: `Child ${i}`, children: [], collapsed: false }] : [],
    collapsed: false,
  }));
  const dto = {
    id: "pages/Window.md", name: "Window", title: "Window", kind: "page" as const, pre_block: null,
    blocks: branched ? Array.from({ length: 50 }, (_, i) => ({ id: `branch-${i}`, raw: `Branch ${i}`, collapsed: false, children: blocks.slice(i * 40, (i + 1) * 40) }))
      : nested ? [{ id: "window-parent", raw: "Parent", collapsed: false, children: blocks }] : blocks,
  };
  vi.spyOn(backend(), "getPage").mockResolvedValue(dto);
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Window", pageKind: "page" });
  const pane = document.createElement("div"); pane.dataset.paneId = "main";
  const host = document.createElement("div"); host.className = "main-content";
  pane.append(host); document.body.append(pane);
  mainPaneRouter.setScrollerElement(host); // as App.tsx does for a pane's scroller
  const disposeRender = render(() => <CollapseSurfaceContext.Provider value={collapse ?? null}><PageView /></CollapseSurfaceContext.Provider>, host);
  const disposeKeys = installKeybindings();
  const dispose = () => { disposeKeys(); disposeRender(); };
  await vi.waitFor(() => expect(host.querySelector(".page-title")?.textContent).toContain("Window"));
  return { host, dispose };
}

it.each([400, 1500])("GH #248: typing in a zoomed block does not read identities of %i page siblings", async count => {
  const { host, dispose } = await mount(count);
  try {
    open("window-0", "here", { router: mainPaneRouter });
    await vi.waitFor(() => expect(host.querySelector(".zoomed-page")).not.toBeNull());
    startEditing("window-0", 0);
    await vi.waitFor(() => expect(maybeEditorIn(host)).not.toBeNull());
    const identityReads = vi.spyOn(blockIdentity, "existingBlockId");
    // Exercise the shared raw-write boundary used by input and ID stamping.
    for (const suffix of ["x", "xy", "x", ""]) {
      identityReads.mockClear();
      setDoc("byId", "window-0", "raw", `Row 0 unique content${suffix}`);
      expect(maybeEditorIn(host.querySelector<HTMLElement>(".zoomed-page")!)).not.toBeNull();
      expect(identityReads.mock.calls.length).toBeLessThan(30);
    }
  } finally { dispose(); }
});

it("GH #623: the routed 2,000-block page mounts bounded shells, including its first usable row", async () => {
  const { host, dispose } = await mount();
  try {
    expect(host.querySelector('[data-block-id="window-0"]')).not.toBeNull();
    expect(host.querySelectorAll(".ls-block").length).toBeLessThan(100);
    expect(node("window-1999")?.raw).toBe("Row 1999 unique content");
    expect(host.querySelector('[data-block-id="window-1999"]')).toBeNull();
  } finally { dispose(); }
});

it.each([false, true])("BIGLOAD-090: opening a 2,000-block page (read-only: %s) asks read-only per page, not per block", async readOnly => {
  // Window sizing and height estimates walk every block of the page; the
  // read-only fold choice belongs to the page, so a pass asks it once.
  const readOnlyAsks = vi.spyOn(documentApi, "blockPageReadOnly");
  if (readOnly) readOnlyAsks.mockReturnValue(true);
  const { host, dispose } = await mount(2000, true);
  try {
    expect(host.querySelector('[data-block-id="window-0"]')).not.toBeNull();
    expect(readOnlyAsks.mock.calls.length).toBeLessThan(400);
  } finally { dispose(); }
});

it.each([200, 1000, 2000])("opening a %i-child foldable page asks blockPageReadOnly at most once per drawn row", async (count) => {
  const readOnlyAsks = vi.spyOn(documentApi, "blockPageReadOnly");
  const { host, dispose } = await mount(count, true, false, undefined, true);
  try {
    const drawn = host.querySelectorAll(".ls-block").length;
    expect(drawn).toBeLessThan(100);
    expect(readOnlyAsks.mock.calls.length).toBeLessThanOrEqual(drawn);
  } finally { dispose(); }
});

it("a 2,000-block tree with only small sibling lists also bounds routed shells and reveals descendants", async () => {
  const { host, dispose } = await mount(2000, false, true);
  try {
    expect(host.querySelectorAll(".ls-block").length).toBeLessThan(100);
    revealOutlineBlock("window-1999", host);
    expect(host.querySelector('[data-block-id="window-1999"]')).not.toBeNull();
    expect(host.querySelectorAll(".ls-block").length).toBeLessThan(150);
  } finally { dispose(); }
});

it("occurrence-local collapse compacts large outline geometry without changing the source", async () => {
  const collapse = resultView({ defaultFold: (_id, stored) => stored });
  const { host, dispose } = await mount(2000, false, true, collapse);
  try {
    const reserved = () => [...host.querySelectorAll<HTMLElement>('[data-outline-window] > [aria-hidden="true"]')]
      .reduce((sum, spacer) => sum + parseFloat(spacer.style.height), 0);
    const expanded = reserved();
    expect(expanded).toBeGreaterThan(0);
    setFolds(loadedPage("Window")!.roots.map((id) => copyIn(collapse, id)), true, "collapse-all");
    // Folding keeps the list windowed (GH #795); what must compact is the space it reserves.
    expect(reserved()).toBeLessThan(expanded / 10);
    expect(host.querySelector('[data-block-id="window-0"]')).toBeNull();
    revealOutlineBlock("branch-49", host);
    expect(host.querySelector('[data-block-id="branch-49"]')).not.toBeNull();
    expect(node("branch-0")?.collapsed).toBe(false);
    setFolds(loadedPage("Window")!.roots.map((id) => copyIn(collapse, id)), false, "collapse-all");
    revealOutlineBlock("window-1999", host);
    expect(host.querySelector('[data-block-id="window-1999"]')).not.toBeNull();
    expect(host.querySelectorAll(".ls-block").length).toBeLessThan(150);
  } finally { clearResultFolds(collapse); dispose(); }
});

it("click-to-edit retains the clicked instance when editor state changes the page's root getter", async () => {
  const { host, dispose } = await mount();
  try {
    const content = host.querySelector<HTMLElement>('[data-block-id="window-0"] .block-content-wrapper')!;
    content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    await vi.waitFor(() => expect(maybeEditorIn(host.querySelector<HTMLElement>('[data-block-id="window-0"]')!)).not.toBeNull());
    expect(editingId()).toBe("window-0");
  } finally { dispose(); }
});

it("GH #745: outdenting a distant child retains previously visited windows above it", async () => {
  const { host, dispose } = await mount(2000, false, true);
  try {
    const first = host.querySelector('[data-block-id="branch-0"]')!;
    const firstWindow = first.closest("[data-outline-window]")!;
    // It has been measured/visited and left the viewport. A regroup below must
    // not replace its host or discard its measured spacer.
    WindowObserver.set(firstWindow, false);
    const spacer = firstWindow.firstElementChild;
    startEditing("window-1000", 4);
    await vi.waitFor(() => expect(maybeEditorIn(host.querySelector<HTMLElement>('[data-block-id="window-1000"]')!)).not.toBeNull());
    outdentBlock("window-1000", 4);
    expect(node("window-1000")?.parent).toBeNull();
    expect(firstWindow.isConnected).toBe(true);
    expect(firstWindow.firstElementChild).toBe(spacer);
  } finally { dispose(); }
});

it("GH #745: a structural edit inside a window keeps its other blocks, and the windows after it, mounted", async () => {
  const { host, dispose } = await mount(2000);
  try {
    // 24-row windows: window-0 .. window-23 share the first window; row 5 lives in it.
    const mountedRows = () => Array.from({ length: 30 }, (_, i) => host.querySelector(`[data-block-id="window-${i}"]`));
    const windowsOf = () => Array.from(host.querySelectorAll("[data-outline-window]"));
    // Render the edited window and the three after it; the rest stay shells, whose identity is checked below.
    for (const w of windowsOf().slice(0, 4)) WindowObserver.set(w, true);
    const rows = mountedRows();
    expect(rows.every(Boolean)).toBe(true);
    const windowsBefore = windowsOf();
    expect(windowsBefore.length).toBeGreaterThan(3);
    // Enter in the middle of a full window grows it past GROUP; it must neither
    // remount its other blocks nor shift every later window's boundary.
    splitBlock("window-5", 4);
    const after = mountedRows();
    expect(after.filter((el, i) => el !== rows[i]).length).toBe(0);
    const windowsAfter = windowsOf();
    expect(windowsAfter.length).toBe(windowsBefore.length);
    windowsBefore.forEach((w, i) => expect(windowsAfter[i]).toBe(w));
    // A merge back is as quiet.
    deleteBlock("window-6");
    expect(mountedRows()[3]).toBe(rows[3]);
    expect(windowsOf()[0]).toBe(windowsBefore[0]);
  } finally { dispose(); }
});

it("GH #745: successive structural edits retain the editor, window shells and later rows", async () => {
  const { host, dispose } = await mount(400);
  try {
    const windows = [...host.querySelectorAll("[data-outline-window]")];
    for (const window of windows) WindowObserver.set(window, true);
    for (const [row, at, key] of [[115, 8, "Enter"], [112, 0, "Enter"], [118, 0, "Backspace"], [104, -1, "Delete"]] as const) {
      endEdit("page-navigation");
      const id = `window-${row}`;
      startEditing(id, at < 0 ? node(id)!.raw.length : at);
      await vi.waitFor(() => expect(maybeEditorIn(host)?.blockId).toBe(id));
      const editor = maybeEditorIn(host)!;
      editor.focus();
      editor.select(at < 0 ? editor.value().length : at);
      editor.keydown({ key, bubbles: true, cancelable: true });
      expect(host.querySelector(".region-failure")).toBeNull();
      expect(maybeEditorIn(host)).not.toBeNull();
      await vi.waitFor(() => expect(maybeEditorIn(host)?.element).toBe(document.activeElement));
      expect(windows.filter(window => !window.isConnected)).toHaveLength(0);
      expect(host.querySelector('[data-block-id="window-110"]')).not.toBeNull();
    }
    expect(node("window-105")).toBeUndefined();
    expect(host.querySelector('[data-block-id="window-105"]')).toBeNull();
    expect(node("window-104")?.raw).toContain("Row 105 unique content");
    expect(maybeEditorIn(host)?.blockId).toBe("window-104");
  } finally { dispose(); }
});

it("revealing an already-visible row does not pin its window after scrolling away", async () => {
  const { host, dispose } = await mount();
  try {
    const window = host.querySelector<HTMLElement>("[data-outline-window]")!;
    revealOutlineBlock("window-0", host);
    WindowObserver.set(window, false);
    expect(host.querySelector('[data-block-id="window-0"]')).toBeNull();
  } finally { dispose(); }
});

it("an offscreen window updates its spacer after a multiline edit and still reveals the edited text", async () => {
  const { host, dispose } = await mount();
  try {
    revealOutlineBlock("window-1000", host);
    const shell = host.querySelector('[data-block-id="window-1000"]')!.closest<HTMLElement>("[data-outline-window]")!;
    WindowObserver.set(shell, true);
    WindowObserver.set(shell, false);
    const spacerHeight = () => parseFloat(shell.querySelector<HTMLElement>('[aria-hidden="true"]')!.style.height);
    const before = spacerHeight();
    const text = Array.from({ length: 30 }, (_, i) => `Updated line ${i}`).join("\n");
    setDoc("byId", "window-1000", "raw", text);
    expect(spacerHeight()).toBeGreaterThan(before);
    expect(host.querySelector('[data-block-id="window-1000"]')).toBeNull();
    expect(revealOutlineBlock("window-1000", host)).toBe(true);
    expect(host.querySelector('[data-block-id="window-1000"]')?.textContent).toContain("Updated line 29");
  } finally { dispose(); }
});

it("model edit intent mounts an unrendered destination and keeps its caret alive outside the window", async () => {
  const { host, dispose } = await mount();
  try {
    startEditing("window-1000", 4);
    await vi.waitFor(() => expect(maybeEditorIn(host.querySelector<HTMLElement>('[data-block-id="window-1000"]')!)).not.toBeNull());
    const editor = maybeEditorIn(host.querySelector<HTMLElement>('[data-block-id="window-1000"]')!)!;
    expect(editor.selection()[0]).toBe(4);
    const window = editor.element.closest<HTMLElement>("[data-outline-window]")!;
    WindowObserver.set(window, false);
    expect(editor.element.isConnected).toBe(true);
    expect(editingId()).toBe("window-1000");
    endEdit("page-navigation");
  } finally { dispose(); }
});

it("Shift selection across an unrendered range keeps model membership and mounts the focus on reveal", async () => {
  const { host, dispose } = await mount();
  try {
    selectBlock("window-20"); extendSelectionTo("window-1000");
    expect(selectedIds()).toHaveLength(981);
    expect(revealOutlineBlock("window-1000", host)).toBe(true);
    expect(host.querySelector('[data-block-id="window-1000"] .selected')).not.toBeNull();
    expect(host.querySelectorAll(".ls-block").length).toBeLessThan(100);
  } finally { dispose(); }
});

it("Find searches all model rows and renders a far-away match before scrolling it", async () => {
  const { host, dispose } = await mount();
  try {
    Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value: () => [] });
    openInPageFind(); setInPageFindQuery("Row 1999 unique");
    expect(inPageFindMatches().map((m) => m.blockId)).toEqual(["window-1999"]);
    await vi.waitFor(() => expect(host.querySelector('[data-block-id="window-1999"]')).not.toBeNull());
  } finally { dispose(); }
});

it("an outline whose windows are all offscreen still participates in browser print", async () => {
  const { host, dispose } = await mount();
  try {
    WindowObserver.set(host.querySelector("[data-outline-window]")!, false);
    expect(host.querySelectorAll(".ls-block")).toHaveLength(0);
    window.dispatchEvent(new Event("beforeprint"));
    expect(host.querySelectorAll(".ls-block")).toHaveLength(2001);
    expect(host.querySelectorAll(".ast-deferred")).toHaveLength(0);
    window.dispatchEvent(new Event("afterprint"));
    expect(host.querySelectorAll(".ls-block")).toHaveLength(0);
  } finally { window.dispatchEvent(new Event("afterprint")); dispose(); }
});

it.each([60, 2000])("print mounts the complete outline and returns to bounded shells afterward (%i rows)", async (count) => {
  const { host, dispose } = await mount(count);
  try {
    window.dispatchEvent(new Event("beforeprint"));
    expect(host.querySelectorAll(".ls-block")).toHaveLength(count + 1);
    expect(host.querySelectorAll(".ast-deferred")).toHaveLength(0);
    expect(host.querySelector(`[data-block-id="window-${count - 1}"]`)?.textContent).toContain(`Row ${count - 1} unique content`);
    window.dispatchEvent(new Event("afterprint"));
    expect(host.querySelectorAll(".ls-block").length).toBeLessThan(100);
  } finally { window.dispatchEvent(new Event("afterprint")); dispose(); }
});

it("collapse/expand and zoom retain a large child outline with model-driven descendant reveal", async () => {
  const { host, dispose } = await mount(2000, true);
  try {
    expect(host.querySelector('[data-block-id="window-1999"]')).toBeNull();
    host.querySelector<HTMLElement>('[data-block-id="window-parent"] > .block-main .collapse-toggle')!.click();
    expect(node("window-parent")?.collapsed).toBe(true);
    expect(host.querySelector('[data-block-id="window-0"]')).toBeNull();
    host.querySelector<HTMLElement>('[data-block-id="window-parent"] > .block-main .collapse-toggle')!.click();
    expect(node("window-parent")?.collapsed).toBe(false);
    open("window-parent", "here", { router: mainPaneRouter });
    await vi.waitFor(() => expect(host.querySelector(".zoomed-page")).not.toBeNull());
    revealOutlineBlock("window-1999", host);
    expect(host.querySelector('[data-block-id="window-1999"]')).not.toBeNull();
    expect(host.querySelectorAll(".ls-block").length).toBeLessThan(100);
  } finally { dispose(); }
});

it("openPageAtBlock reveals a far-down shell through the real router", async () => {
  const { host, dispose } = await mount();
  try {
    expect(host.querySelector('[data-block-id="window-1999"]')).toBeNull();
    mainPaneRouter.openPageAtBlock(fromRow({ name: "Window", pageKind: "page", block: "window-1999" }));
    await vi.waitFor(() => expect(host.querySelector('[data-block-id="window-1999"].block-flash')).not.toBeNull());
  } finally { dispose(); }
});

it.each(["ArrowDown", "ArrowUp", "Enter", "Backspace", "Tab"])("%s keeps the live editor across a shell-window edge", async (key) => {
  const { host, dispose } = await mount();
  try {
    const source = key === "ArrowUp" || key === "Backspace" || key === "Tab" ? "window-23" : "window-22";
    startEditing(source, key === "Backspace" || key === "ArrowUp" ? 0 : node(source)!.raw.length);
    await vi.waitFor(() => expect(maybeEditorIn(host)).not.toBeNull());
    const textarea = maybeEditorIn(host)!;
    textarea.keydown(new KeyboardEvent("keydown", { key, code: key, bubbles: true, cancelable: true }));
    await vi.waitFor(() => {
      const current = editingId();
      expect(current).not.toBeNull();
      expect(maybeEditorIn(host.querySelector<HTMLElement>(`[data-block-id="${current}"]`)!)).not.toBeNull();
      if (key === "ArrowDown") expect(current).toBe("window-23");
      if (key === "ArrowUp" || key === "Backspace") expect(current).toBe("window-22");
      if (key === "Enter") { expect(current).not.toBe(source); expect(loadedPage("Window")!.roots).toHaveLength(2001); }
      if (key === "Tab") expect(node("window-23")?.parent).toBe("window-22");
    });
    if (key === "Backspace") {
      expect(node("window-23")).toBeUndefined();
      expect(node("window-22")?.raw).toContain("Row 23 unique content");
    }
    expect(host.querySelectorAll(".ls-block").length).toBeLessThan(150);
  } finally { dispose(); }
});
