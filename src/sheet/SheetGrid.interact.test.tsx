import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { maybeEditorIn, editorsIn, type EditorDriver } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { readFileSync } from "node:fs";
import { useEditorKind, onBothEditors } from "../tests/editorKind";
import { Block, SurfaceContext } from "../render/BlockView";
import { SheetGrid } from "./SheetGrid";
import { ContextMenu } from "../actions/ContextMenu";
import { initParser } from "../text/parse";
import { blockProperty, blockIsGridView, resetStore, undo } from "../document";
import { clearSelection, exitPaneSelect, hasSelection, isSelected, selectBlock, topSelected, cellSel } from "../actions";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { setGraphMeta } from "../graphSession";
import { editingId, editingOwner, endEdit, startEditing } from "../document/editorController";
import { installKeybindings } from "../actions/keybindings";
import { setFocusedPaneId } from "../navigation/panes";
import { resetCommentAuthorNameForTests } from "../comments/commentIdentity";
import { commentNameRequest, resetCommentNamePromptForTests } from "../comments/commentNamePrompt";
import { QuickSwitcher } from "../references/view/QuickSwitcher";
import { closeSwitcher } from "../ui";
import {
  colSeamSel,
  handleCellSelectionKey,
  resetCellSelectionForTests,
  rowSeamSel,
  setCellSel,
  registerSheetViewAdapter,
} from "./selection";

beforeAll(async () => {
  await initParser();
});

let disposeKeys: (() => void) | null = null;
let restoreCaretRange: (() => void) | null = null;
let restoreClipboard: (() => void) | null = null;
const mountedRoots = new Set<() => void>();

afterEach(() => {
  for (const dispose of mountedRoots) dispose();
  mountedRoots.clear();
  disposeKeys?.();
  disposeKeys = null;
  restoreCaretRange?.();
  restoreCaretRange = null;
  restoreClipboard?.();
  restoreClipboard = null;
  resetCellSelectionForTests();
  resetCommentAuthorNameForTests();
  resetCommentNamePromptForTests();
  setGraphMeta(null);
  setFocusedPaneId("main");
  resetStore();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const unmount = render(node, root);
  const dispose = () => { mountedRoots.delete(dispose); unmount(); };
  mountedRoots.add(dispose);
  return { root, dispose };
}

function page(roots: string[]): FeedPage {
  return {
    name: "Sheet",
    kind: "page",
    title: "Sheet",
    preBlock: null,
    roots,
    format: "md",
    readOnly: false,
    guide: false, ...pageNow(),
  };
}

function node(id: string, raw: string, parent: string | null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

function loadSheetDoc() {
  setDoc({
    byId: {
      before: node("before", "Before", null),
      grid: node("grid", "Grid parent\ntine.view:: grid\ntine.col-widths:: 0=120;1=80", null, ["r1", "r2"]),
      r1: node("r1", "", "grid", ["c1", "c2"]),
      c1: node("c1", "Alpha", "r1"),
      c2: node("c2", "Beta", "r1"),
      r2: node("r2", "", "grid", ["c3"]),
      c3: node("c3", "Gamma", "r2"),
      after: node("after", "After", null),
    },
    pages: [page(["before", "grid", "after"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

function loadEmptyGridDoc() {
  setDoc({
    byId: {
      grid: node("grid", "Blank\ntine.view:: grid", null),
    },
    pages: [page(["grid"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

function loadSheetDocWithSubgrid() {
  loadSheetDoc();
  setDoc({
    byId: {
      ...doc.byId,
      c2: node("c2", "Nested grid\ntine.view:: grid", "r1", ["nr1"]),
      nr1: node("nr1", "", "c2", ["n11"]),
      n11: node("n11", "Inner", "nr1"),
    },
    pages: [page(["before", "grid", "after"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

function loadSheetDocWithOutlineChild() {
  loadSheetDoc();
  setDoc({
    byId: {
      ...doc.byId,
      c1: node("c1", "Alpha", "r1", ["c1child"]),
      c1child: node("c1child", "Child", "c1"),
    },
    pages: [page(["before", "grid", "after"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

function loadSheetDocWithNestedHostGrid() {
  loadSheetDoc();
  setDoc({
    byId: {
      ...doc.byId,
      c1: node("c1", "Alpha", "r1", ["host"]),
      host: node("host", "Nested host\ntine.view:: grid", "c1", ["hr1"]),
      hr1: node("hr1", "", "host", ["hc1"]),
      hc1: node("hc1", "Inner", "hr1"),
    },
    pages: [page(["before", "grid", "after"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

function setup(): { root: HTMLDivElement; dispose: () => void } {
  loadSheetDoc();
  disposeKeys = installKeybindings();
  return mount(() => <Block id="grid" />);
}

describe.each(["textarea", "cm6"] as const)("grid Enter in %s", kind => {
  useEditorKind(kind);
  it("Ctrl+Enter changes the cell's state once and shows it", async () => {
    loadSheetDoc();
    setGraphMeta({ enable_timetracking: true, logbook_with_second_support: true } as Parameters<typeof setGraphMeta>[0]);
    setDoc("byId", "c1", "raw", "TODO Buy milk");
    disposeKeys = installKeybindings();
    const { root } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    const editor = activeEditor(root);
    editor.select(13);
    keydown(editor, "Enter", { ctrlKey: true });
    await tick();
    expect(doc.byId.c1.raw).toMatch(/^DOING Buy milk\n:LOGBOOK:\nCLOCK: \[[^\]]*\]\n:END:$/);
    expect(activeEditor(root).value()).toBe("DOING Buy milk");
    expect(activeEditor(root).selection()).toEqual([14, 14]);
  });
  it.each([
    ["literal line", "Title\n$$\n1+1\n$$", 11, "Title\n$$\n1+\n1\n$$", null],
    ["at a line boundary", "First\nSecond", 5, "First", "Second"],
    ["after a line boundary", "First\nSecond", 6, "First", "Second"],
  ] as const)("%s", async (_label, raw, caret, kept, tail) => {
    loadSheetDoc();
    setDoc("byId", "c1", "raw", raw);
    disposeKeys = installKeybindings();
    const { root } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    const editor = activeEditor(root);
    expect(editor.kind).toBe(kind);
    editor.select(caret);
    keydown(editor, "Enter");
    await tick();
    expect(doc.byId.c1.raw).toBe(kept);
    const child = doc.byId.c1.children[0];
    if (tail === null) {
      expect(child).toBeUndefined();
      expect(editingId()).toBe("c1");
    } else {
      expect(doc.byId[child].raw).toBe(tail);
      expect(editingId()).toBe(child);
      expect(activeEditor(root).selection()).toEqual([0, 0]);
    }
    expect(undo()).toBe(true);
    expect(doc.byId.c1.raw).toBe(raw);
    expect(doc.byId.c1.children).toEqual([]);
  });

  it.each([
    ["regrouped property", "md", "Alpha\nid:: retained", "Alpha\nstatus:: open\nBody prefix\npriority:: high",
      "Alpha\nstatus:: open\nid:: retained\nBody pref", "ix\npriority:: high", "grid"],
    ["Markdown built-in", "md", "Alpha", "Alpha\nid:: authored-id\nBody prefix", "Alpha\nid:: authored-id\nBody pref", "ix", "grid"],
    ["sheet property", "md", "Alpha", "Alpha\ntine.custom:: authored\nBody prefix", "Alpha\ntine.custom:: authored\nBody pref", "ix", "grid"],
    ["configured property", "md", "Alpha", "Alpha\nsecret:: authored\nBody prefix", "Alpha\nsecret:: authored\nBody pref", "ix", "grid"],
    ["Org drawer", "org", "Alpha",
      "Alpha 🗺\n:PROPERTIES:\n:ID: authored-id\n:END:\nBody prefix\n:PROPERTIES:\n:priority: high\n:END:",
      "Alpha 🗺\n:PROPERTIES:\n:ID: authored-id\n:END:\nBody pref", "ix\n:PROPERTIES:\n:priority: high\n:END:", "grid"],
    ...(["md", "org"] as const).map(format => {
      const drawer = "Alpha\n:LOGBOOK:\nCLOCK: [2026-12-08 Tue 12:00]\n:END:\nBody pref";
      return ["LOGBOOK", format, "Alpha", drawer + "ix", drawer, "ix", "grid"] as const;
    }),
    ["regrouped property after selection", "md", "Alpha\nid:: retained",
      "Alpha\nstatus:: open\nBody prefXXix\npriority:: high", "Alpha\nstatus:: open\nid:: retained\nBody pref", "ix\npriority:: high", "grid"],
    ["hidden row formed by selection", "md", "Alpha", "Alpha\nBody prefix\nid:XX: authored-id",
      "Alpha\nBody prefix\nid:: authored-id", "", "grid"],
    ["regrouped property in the outline", "md", "Alpha\nid:: retained", "Alpha\nstatus:: open\nBody prefix\npriority:: high",
      "Alpha\nstatus:: open\nid:: retained\nBody pref", "ix\npriority:: high", "outline"],
    ["hidden comment context in the outline", "md", "Alpha\ntine.quote:: old", "Alpha\nBody prefix\ntine.quote-prefix:: new",
      "Alpha\nBody pref\ntine.quote-prefix:: new\ntine.quote:: old", "ix", "outline"],
  ] as const)("cuts the buffer on screen with %s (%s)", async (_label, format, initial, draft, kept, tail, surface) => {
    loadSheetDoc();
    setGraphMeta({ block_hidden_properties: ["secret"] } as Parameters<typeof setGraphMeta>[0]);
    setDoc("pages", 0, "format", format);
    if (format === "org") setDoc("byId", "grid", "raw", "Grid\n:PROPERTIES:\n:tine.view: grid\n:END:");
    const id = surface === "grid" ? "c1" : "before";
    setDoc("byId", id, "raw", initial);
    disposeKeys = installKeybindings();
    const { root } = mount(() => <Block id={surface === "grid" ? "grid" : id} />);
    if (surface === "grid") {
      setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
      keydown(window, "Enter");
    } else startEditing(id, 0);
    await tick();
    const editor = activeEditor(root);
    editor.input(draft);
    expect(editor.value()).toBe(draft);
    const before = doc.byId[id].raw;
    const selection = draft.indexOf("XX");
    const caret = selection < 0 ? draft.indexOf("Body pref") + "Body pref".length : selection;
    editor.select(caret, caret + (selection < 0 ? 0 : 2));
    keydown(editor, "Enter");
    await tick();
    const child = surface === "grid" ? doc.byId[id].children[0] : doc.pages[0].roots[1];
    expect([doc.byId[id].raw, doc.byId[child]?.raw]).toEqual([kept, tail]);
    expect(editingId()).toBe(child);
    expect(undo()).toBe(true);
    expect(doc.byId[id].raw).toBe(before);
    expect(doc.byId[child]).toBeUndefined();
  });
});

function tick(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function cell(root: HTMLElement, row: number, col: number): HTMLElement {
  const el = root.querySelector(
    `.sheet-cell[data-sheet-grid-id="grid"][data-row="${row}"][data-col="${col}"]`
  ) as HTMLElement | null;
  if (!el) throw new Error(`missing cell ${row},${col}`);
  return el;
}

function keydown(target: EventTarget | EditorDriver, key: string, init: Partial<KeyboardEvent> = {}): KeyboardEvent {
  const event = new KeyboardEvent("keydown", {
    key,
    code: init.code ?? (key === "Tab" ? "Tab" : key.startsWith("Arrow") ? key : ""),
    bubbles: true,
    cancelable: true,
    shiftKey: init.shiftKey ?? false,
    ctrlKey: init.ctrlKey ?? false,
    metaKey: init.metaKey ?? false,
    altKey: init.altKey ?? false,
  });
  if ("kind" in target) target.keydown(event); else target.dispatchEvent(event);
  return event;
}

function doubleClick(target: EventTarget, init: Partial<MouseEventInit> = {}): MouseEvent {
  const event = new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0, ...init });
  target.dispatchEvent(event);
  return event;
}

function pointer(type: string, x: number, y: number, init: Partial<MouseEventInit> = {}): Event {
  return new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: y, ...init });
}

function pointerEnter(target: EventTarget): Event {
  const event = new Event("pointerenter", { bubbles: false, cancelable: true });
  target.dispatchEvent(event);
  return event;
}

function textRange(root: globalThis.Node, needle: string, offset: number): Range {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node: Text | null;
  while ((node = walker.nextNode() as Text | null)) {
    const idx = (node.textContent ?? "").indexOf(needle);
    if (idx !== -1) {
      const range = document.createRange();
      range.setStart(node, idx + offset);
      return range;
    }
  }
  throw new Error(`text node not found: ${needle}`);
}

function stubCaretRange(range: Range | null): () => number {
  const prev = (document as Document & { caretRangeFromPoint?: unknown }).caretRangeFromPoint;
  let calls = 0;
  (document as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null }).caretRangeFromPoint =
    () => {
      calls++;
      return range;
  };
  restoreCaretRange = () => {
    const docWithCaret = document as unknown as { caretRangeFromPoint?: unknown };
    if (prev === undefined) delete docWithCaret.caretRangeFromPoint;
    else docWithCaret.caretRangeFromPoint = prev;
  };
  return () => calls;
}

function selectedCell(root: HTMLElement): HTMLElement | null {
  return root.querySelector(".sheet-cell-selected") as HTMLElement | null;
}

function activeEditor(root: HTMLElement): EditorDriver {
  const textarea = maybeEditorIn(root) as EditorDriver | null;
  if (!textarea) throw new Error("missing active editor");
  return textarea;
}

function installAppStyles(): HTMLStyleElement {
  const style = document.createElement("style");
  style.textContent = readFileSync("src/styles/app.css", "utf8");
  document.head.appendChild(style);
  return style;
}

function cssRule(selector: string): CSSStyleRule | null {
  for (const sheet of [...document.styleSheets]) {
    for (const rule of [...sheet.cssRules]) {
      if ("selectorText" in rule && rule.selectorText === selector) return rule as CSSStyleRule;
    }
  }
  return null;
}

function inputText(textarea: EditorDriver, text: string): void {
  if (textarea.kind === "textarea") {
    // Keep coverage of WebViews that report a plain Event for native input.
    textarea.replaceText(text);
    textarea.reportInput(new Event("input", { bubbles: true }) as InputEvent);
  } else textarea.input(text);
}

function mockClipboard(): string[] {
  const writes: string[] = [];
  const desc = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: {
      writeText: vi.fn(async (text: string) => {
        writes.push(text);
      }),
    },
  });
  restoreClipboard = () => {
    if (desc) Object.defineProperty(navigator, "clipboard", desc);
    else Reflect.deleteProperty(navigator, "clipboard");
  };
  return writes;
}

function pasteText(text: string): ClipboardEvent {
  const event = new Event("paste", { bubbles: true, cancelable: true }) as ClipboardEvent;
  Object.defineProperty(event, "clipboardData", {
    value: { getData: (type: string) => (type === "text/plain" ? text : "") },
  });
  window.dispatchEvent(event);
  return event;
}

function pasteInto(target: EventTarget | EditorDriver, text: string): ClipboardEvent {
  const event = new Event("paste", { bubbles: true, cancelable: true }) as ClipboardEvent;
  Object.defineProperty(event, "clipboardData", {
    value: { getData: (type: string) => (type === "text/plain" ? text : "") },
  });
  if ("kind" in target) target.paste(event); else target.dispatchEvent(event);
  return event;
}

function clickMenuItem(label: string): void {
  const item = [...document.body.querySelectorAll(".ctx-item")].find((el) => el.textContent?.trim() === label) as
    | HTMLElement
    | undefined;
  if (!item) throw new Error(`missing menu item: ${label}`);
  item.click();
}

describe("SheetGrid interaction", () => {
  it("bounds initial work for duplicate 100k-row Grids and reuses navigation metadata", () => {
    const byId: Record<string, StoreNode> = {};
    const rowIds: string[] = [];
    let rowLengthReads = 0;
    for (let row = 0; row < 100_001; row++) {
      const rowId = `perf-row-${row}`;
      const children = new Proxy([] as string[], {
        get(target, property, receiver) {
          if (property === "length") rowLengthReads++;
          return Reflect.get(target, property, receiver);
        },
      });
      rowIds.push(rowId);
      byId[rowId] = node(rowId, "", "perf-grid", children);
    }
    byId["perf-grid"] = node("perf-grid", "Large grid\ntine.view:: grid", null, rowIds);
    setDoc({ byId, pages: [page(["perf-grid"])], feed: ["Sheet"], loaded: true });

    const readsBeforeMount = rowLengthReads;
    const { root, dispose } = mount(() => <>
      <SurfaceContext.Provider value="pane:left"><SheetGrid id="perf-grid" /></SurfaceContext.Provider>
      <SurfaceContext.Provider value="pane:right"><SheetGrid id="perf-grid" /></SurfaceContext.Provider>
    </>);
    // 200 shared discovery reads + one 200-row active-window pass per surface.
    // A per-pane dimension scan would push this to at least 800.
    expect(rowLengthReads - readsBeforeMount).toBeLessThanOrEqual(650);
    expect(root.querySelectorAll(":scope .sheet-grid > .sheet-cell")).toHaveLength(400);
    const surfaceId = "pane:left";
    setCellSel({ gridId: "perf-grid", surfaceId, row: 0, col: 0 });
    const readsAfterMount = rowLengthReads;
    for (let step = 0; step < 40; step++) {
      handleCellSelectionKey(new KeyboardEvent("keydown", { key: "ArrowDown" }));
    }
    const finalSelection = cellSel();
    expect(finalSelection?.kind).toBe("cell");
    expect(finalSelection?.kind === "cell" ? finalSelection.row : -1).toBe(20);
    expect(rowLengthReads).toBe(readsAfterMount);

    dispose();
  });

  it("enters the focused duplicate grid from outline selection with instance-scoped history", async () => {
    loadSheetDoc();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <>
      <div data-pane-id="main">
        <SurfaceContext.Provider value="main"><SheetGrid id="grid" /></SurfaceContext.Provider>
      </div>
      <div data-pane-id="pane-2">
        <SurfaceContext.Provider value="pane:pane-2"><SheetGrid id="grid" /></SurfaceContext.Provider>
      </div>
    </>);

    const leftSecond = root.querySelector<HTMLElement>(
      '.sheet-cell[data-sheet-surface-id="main"][data-row="0"][data-col="1"]'
    )!;
    leftSecond.dispatchEvent(pointer("pointerdown", 10, 10));
    setFocusedPaneId("pane-2");
    selectBlock("grid");

    keydown(window, "Enter");
    const selected = cellSel();
    expect(selected).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
    expect(selected?.surfaceId).toBe("pane:pane-2");

    await tick();
    const editors = editorsIn(root);
    expect(editors).toHaveLength(1);
    expect(editors[0].element.closest('[data-sheet-surface-id="pane:pane-2"]')).not.toBeNull();
    endEdit("select-block");
    dispose();
  });

  it("a cell editor's Mod+A does not escalate into the outline block selection ladder (GH #262 boundary)", async () => {
    loadSheetDoc();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    selectBlock("grid");
    keydown(window, "Enter"); // outline selection → cell edit
    expect(cellSel()?.kind).toBe("cell");
    await tick();
    const textarea = activeEditor(root);
    expect(textarea.value().length).toBeGreaterThan(0);

    // In a cell editor, the grid owns Mod+A: one press must NOT enter the
    // outline block-selection ladder (no block selection at all; the cell's
    // own text selection stays a browser-local affair).
    keydown(textarea, "a", { ctrlKey: true });
    await tick();
    expect(hasSelection()).toBe(false);
    expect(editingId()).not.toBeNull(); // still editing the same cell
    endEdit("select-block");
    dispose();
  });

  it("enters a uniquely rendered nested grid from outline selection", async () => {
    loadSheetDocWithSubgrid();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => (
      <div data-pane-id="main">
        <SurfaceContext.Provider value="main"><SheetGrid id="grid" /></SurfaceContext.Provider>
      </div>
    ));
    const nested = root.querySelector<HTMLElement>('[data-sheet-grid-id="c2"][data-sheet-surface-id]')!;
    const surface = nested.dataset.sheetSurfaceId!;
    expect(new Set(
      [...root.querySelectorAll<HTMLElement>('[data-sheet-grid-id="c2"][data-sheet-surface-id]')]
        .map((el) => el.dataset.sheetSurfaceId)
    )).toEqual(new Set([surface]));
    expect(blockIsGridView("c2")).toBe(true);
    selectBlock("c2");
    expect(hasSelection()).toBe(true);

    keydown(window, "Enter");
    const selected = cellSel();
    expect(selected).toEqual({ kind: "cell", gridId: "c2", row: 0, col: 0 });
    expect(selected?.surfaceId).toBe(surface);

    await tick();
    expect(editingId()).toBe("n11");
    expect(editorsIn(root)).toHaveLength(1);
    endEdit("select-block");
    dispose();
  });

  it("clearing or escaping a selected nested grid stops a later Enter from re-entering it", async () => {
    loadSheetDocWithSubgrid();
    disposeKeys = installKeybindings();
    const { dispose } = mount(() => (
      <div data-pane-id="main">
        <SurfaceContext.Provider value="main"><SheetGrid id="grid" /></SurfaceContext.Provider>
      </div>
    ));
    selectBlock("c2");
    expect(hasSelection()).toBe(true);
    expect(topSelected()).toEqual(["c2"]);

    clearSelection();
    expect(hasSelection()).toBe(false);
    expect(topSelected()).toEqual([]);
    keydown(window, "Enter");
    await tick();
    expect(cellSel()).toBeNull();
    expect(editingId()).toBeNull();

    selectBlock("c2");
    keydown(window, "Escape");
    expect(hasSelection()).toBe(false);
    exitPaneSelect();
    keydown(window, "Enter");
    await tick();
    expect(cellSel()).toBeNull();
    expect(editingId()).toBeNull();
    dispose();
  });

  it("keeps keyboard seam navigation and overtype in the selected duplicate surface", async () => {
    loadSheetDoc();
    const { root, dispose } = mount(() => <>
      <SurfaceContext.Provider value="pane:left"><SheetGrid id="grid" /></SurfaceContext.Provider>
      <SurfaceContext.Provider value="pane:right"><SheetGrid id="grid" /></SurfaceContext.Provider>
    </>);
    const right = root.querySelector<HTMLElement>(
      '.sheet-cell[data-sheet-grid-id="grid"][data-sheet-surface-id="pane:right"][data-row="0"][data-col="0"]'
    )!;

    right.dispatchEvent(pointer("pointerdown", 10, 10));
    expect(cellSel()?.surfaceId).toBe("pane:right");

    handleCellSelectionKey(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    expect(cellSel()?.kind).toBe("col-seam");
    expect(cellSel()?.surfaceId).toBe("pane:right");

    handleCellSelectionKey(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    expect(cellSel()?.kind).toBe("cell");
    expect(cellSel()?.surfaceId).toBe("pane:right");

    handleCellSelectionKey(new KeyboardEvent("keydown", { key: "Z" }));
    await tick();
    const editors = editorsIn(root);
    expect(editors).toHaveLength(1);
    expect(editors[0].element.closest('[data-sheet-surface-id="pane:right"]')).not.toBeNull();
    endEdit("select-block");
    dispose();
  });

  it("cell context menu Add child selects and edits the copy the user clicked even when another pane registered first", async () => {
    loadSheetDoc();
    // Mount sidebar first so it is first in the adapter map, then main second.
    const { root, dispose } = mount(() => <>
      <SurfaceContext.Provider value="sidebar:k1"><SheetGrid id="grid" /></SurfaceContext.Provider>
      <SurfaceContext.Provider value="main"><SheetGrid id="grid" /></SurfaceContext.Provider>
      <ContextMenu />
    </>);
    const mainCell = root.querySelector<HTMLElement>(
      '.sheet-cell[data-sheet-grid-id="grid"][data-sheet-surface-id="main"][data-row="0"][data-col="1"]'
    )!;
    expect(mainCell).not.toBeNull();
    mainCell.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }));
    await tick();
    // Drop active cell selection while the menu is open (F3 path).
    resetCellSelectionForTests();
    const addChild = [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((el) => /add child/i.test(el.textContent ?? ""));
    expect(addChild).toBeDefined();
    addChild!.click();
    await tick();

    expect(cellSel()?.surfaceId).toBe("main");
    expect(editingOwner()).toBe("sheet:main:grid:0:1");
    const editors = editorsIn(root);
    expect(editors).toHaveLength(1);
    expect(editors[0].element.closest('[data-sheet-surface-id="main"]')).not.toBeNull();
    endEdit("select-block");
    dispose();
  });

  it("keeps nested-grid Esc ascent and the next edit in the selected duplicate surface", async () => {
    loadSheetDocWithSubgrid();
    const { root, dispose } = mount(() => <>
      <SurfaceContext.Provider value="pane:left"><SheetGrid id="grid" /></SurfaceContext.Provider>
      <SurfaceContext.Provider value="pane:right"><SheetGrid id="grid" /></SurfaceContext.Provider>
    </>);
    const nestedRight = root.querySelector<HTMLElement>(
      '.sheet-cell[data-sheet-grid-id="c2"][data-sheet-surface-id="pane:right"][data-row="0"][data-col="0"]'
    )!;

    expect(nestedRight).not.toBeNull();
    const undraw = registerSheetViewAdapter("c2", { bounds: () => ({ rows: 1, cols: 1 }) }, "sheet:pane:right:grid");
    setCellSel(rowSeamSel("c2", 0, 0, "sheet:pane:right:grid"));
    expect(cellSel()?.surfaceId).toBe("sheet:pane:right:grid");

    handleCellSelectionKey(new KeyboardEvent("keydown", { key: "Escape" }));
    const outer = cellSel();
    expect(outer).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });
    expect(outer?.surfaceId).toBe("pane:right");

    handleCellSelectionKey(new KeyboardEvent("keydown", { key: "Enter" }));
    await tick();
    const editors = editorsIn(root);
    expect(editors).toHaveLength(1);
    expect(editors[0].element.closest('[data-sheet-surface-id="pane:right"]')).not.toBeNull();
    endEdit("select-block");
    undraw();
    dispose();
  });

  it("leaves a press in a nested editable control with that editor", () => {
    loadSheetDocWithOutlineChild();
    const { root } = mount(() => <Block id="grid" />);
    const control = document.createElement("div");
    control.setAttribute("contenteditable", "true");
    control.innerHTML = "<span>Editable text</span>";
    root.querySelector('[data-sheet-block-id="c1child"]')!.append(control);
    const target = control.firstElementChild!;
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true });

    target.dispatchEvent(down);

    expect(down.defaultPrevented).toBe(false);
    expect(editingId()).toBeNull();
    expect(cellSel()).toBeNull();
  });

  it("selects and edits a grid cell on a pointer press inside an outer control", () => {
    const { root } = setup();
    root.setAttribute("contenteditable", "true");
    cell(root, 0, 0).dispatchEvent(pointer("pointerdown", 10, 10));
    window.dispatchEvent(pointer("pointerup", 10, 10));

    expect(cellSel()).toMatchObject({ gridId: "grid", row: 0, col: 0 });
    expect(editingId()).toBe("c1");
  });

  it("edits a grid cell on a double-click inside an outer control", () => {
    const { root } = setup();
    root.setAttribute("contenteditable", "true");

    doubleClick(cell(root, 0, 0));

    expect(editingId()).toBe("c1");
  });

  it("empty grid placeholder creates the first row and cell and enters edit", async () => {
    loadEmptyGridDoc();
    const { root, dispose } = mount(() => <Block id="grid" />);

    expect(document.body.textContent).not.toContain("empty grid");
    const placeholder = root.querySelector(".sheet-grid-placeholder") as HTMLElement | null;
    expect(placeholder).not.toBeNull();
    expect(placeholder!.tabIndex).toBe(0);

    placeholder!.click();
    await tick();

    expect(doc.byId.grid.children).toHaveLength(1);
    const rowId = doc.byId.grid.children[0];
    expect(doc.byId[rowId].children).toHaveLength(1);
    const cellId = doc.byId[rowId].children[0];
    expect(editingId()).toBe(cellId);
    expect(activeEditor(root).value()).toBe("");

    dispose();
  });

  it("top-level grid edge buttons grow columns and rows", async () => {
    const { root, dispose } = setup();
    const grid = root.querySelector('.sheet-grid[data-sheet-grid-id="grid"]') as HTMLElement | null;
    expect(grid).not.toBeNull();

    pointerEnter(grid!);

    const addCol = grid!.querySelector(":scope > .sheet-grid-add-col") as HTMLButtonElement | null;
    const addRow = grid!.querySelector(":scope > .sheet-grid-add-row") as HTMLButtonElement | null;
    expect(addCol).not.toBeNull();
    expect(addRow).not.toBeNull();
    expect(addCol!.classList.contains("sheet-grid-add-visible")).toBe(true);
    expect(addRow!.classList.contains("sheet-grid-add-visible")).toBe(true);

    addCol!.click();
    await tick();

    expect(doc.byId.r1.children).toHaveLength(3);
    expect(editingId()).toBe(doc.byId.r1.children[2]);

    const nextAddRow = grid!.querySelector(":scope > .sheet-grid-add-row") as HTMLButtonElement | null;
    expect(nextAddRow).not.toBeNull();
    nextAddRow!.click();
    await tick();

    expect(doc.byId.grid.children).toHaveLength(3);
    const rowId = doc.byId.grid.children[2];
    expect(doc.byId[rowId].children).toHaveLength(1);
    expect(editingId()).toBe(doc.byId[rowId].children[0]);

    dispose();
  });

  it("nested grids do not render edge growth buttons", () => {
    loadSheetDocWithSubgrid();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    const outer = root.querySelector('.sheet-grid[data-sheet-grid-id="grid"]') as HTMLElement | null;
    const inner = root.querySelector('.sheet-grid[data-sheet-grid-id="c2"]') as HTMLElement | null;
    expect(outer).not.toBeNull();
    expect(inner).not.toBeNull();

    pointerEnter(outer!);

    expect(outer!.querySelector(":scope > .sheet-grid-add-col")).not.toBeNull();
    expect(inner!.querySelector(":scope > .sheet-grid-add-col")).toBeNull();
    expect(inner!.querySelector(":scope > .sheet-grid-add-row")).toBeNull();

    dispose();
  });

  it("single-click edits with click-point caret (GH874)", async () => {
    const { root, dispose } = setup();

    stubCaretRange(null);
    cell(root, 0, 1).dispatchEvent(pointer("pointerdown", 20, 15));
    window.dispatchEvent(pointer("pointerup", 20, 15));
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });
    expect(cell(root, 0, 1).classList.contains("sheet-cell-selected")).toBe(true);
    expect(editingId()).toBe("c2");

    const calls = stubCaretRange(textRange(cell(root, 0, 0), "Alpha", 2));
    cell(root, 0, 0).dispatchEvent(pointer("pointerdown", 20, 15));
    window.dispatchEvent(pointer("pointerup", 20, 15));
    await tick();

    expect(calls()).toBe(1);
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
    expect(editingId()).toBe("c1");
    expect(activeEditor(root).selection()[0]).toBe(2);

    dispose();
  });

  it("selects first-column sticky cells visibly and walks the left ladder through them", async () => {
    const style = installAppStyles();
    const { root, dispose } = setup();
    try {
      const first = cell(root, 0, 0);
      expect(first.dataset.sheetGridId).toBe("grid");
      expect(first.dataset.row).toBe("0");
      expect(first.dataset.col).toBe("0");
      expect(first.classList.contains("sheet-sticky-left")).toBe(true);

      first.dispatchEvent(pointer("pointerdown", 20, 15));
      await tick();

      expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
      expect(first.classList.contains("sheet-cell-selected")).toBe(true);
      expect(getComputedStyle(first).zIndex).toBe("4");
      expect(cssRule(".sheet-cell-selected.sheet-sticky-left")?.style.getPropertyValue("box-shadow")).toContain(
        "inset 0 0 0 2px"
      );

      setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
      keydown(window, "ArrowLeft");
      expect(cellSel()).toEqual(colSeamSel("grid", 1, 0, "main"));
      keydown(window, "ArrowLeft");
      expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
      await tick();
      expect(selectedCell(root)).toBe(first);
      keydown(window, "ArrowLeft");
      expect(cellSel()).toEqual(colSeamSel("grid", 0, 0, "main"));
      keydown(window, "ArrowLeft");
      expect(cellSel()).toEqual(colSeamSel("grid", 0, 0, "main"));
    } finally {
      dispose();
      style.remove();
    }
  });

  it("keeps grid column tracks unchanged when a selected cell enters edit", async () => {
    const { root, dispose } = setup();
    const grid = root.querySelector(".sheet-grid") as HTMLElement;

    cell(root, 0, 1).dispatchEvent(pointer("pointerdown", 20, 15));
    await tick();
    const before = grid.style.gridTemplateColumns;

    doubleClick(cell(root, 0, 1));
    await tick();

    expect(editingId()).toBe("c2");
    expect(grid.style.gridTemplateColumns).toBe(before);

    dispose();
  });

  it("uses the Esc ladder from cell edit to cell selection to outline selection", async () => {
    const { root, dispose } = setup();
    stubCaretRange(textRange(cell(root, 0, 0), "Alpha", 1));
    doubleClick(cell(root, 0, 0));
    await tick();

    keydown(activeEditor(root), "Escape");
    await tick();

    expect(editingId()).toBeNull();
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
    expect(cell(root, 0, 0).classList.contains("sheet-cell-selected")).toBe(true);

    keydown(window, "Escape");

    expect(cellSel()).toBeNull();
    expect(hasSelection()).toBe(true);
    expect(isSelected("grid")).toBe(true);

    dispose();
  });

  it("moves selection with arrows through seams, including holes, and keeps boundary seams visible", async () => {
    const { root, dispose } = setup();

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "ArrowRight");
    expect(cellSel()).toEqual(colSeamSel("grid", 1, 0, "main"));
    await tick();
    expect(root.querySelector(".sheet-seam-selected")).not.toBeNull();

    keydown(window, "ArrowRight");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });

    keydown(window, "ArrowDown");
    expect(cellSel()).toEqual(rowSeamSel("grid", 1, 1, "main"));

    keydown(window, "ArrowDown");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 1, col: 1 });
    expect(cell(root, 1, 1).classList.contains("sheet-hole")).toBe(true);
    expect(selectedCell(root)).toBe(cell(root, 1, 1));

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "ArrowUp");
    expect(cellSel()).toEqual(rowSeamSel("grid", 0, 0, "main"));

    keydown(window, "ArrowUp");
    expect(cellSel()).toEqual(rowSeamSel("grid", 0, 0, "main"));

    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 0 });
    keydown(window, "ArrowDown");
    expect(cellSel()).toEqual(rowSeamSel("grid", 2, 0, "main"));

    keydown(window, "ArrowDown");
    expect(cellSel()).toEqual(rowSeamSel("grid", 2, 0, "main"));

    dispose();
  });

  it("GH874: Tab stays in Edit at the next cell's start, and stops at grid ends", async () => {
    const { root, dispose } = setup();
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    keydown(activeEditor(root), "Tab", { shiftKey: true });
    await tick();
    expect(editingId()).toBe("c1");
    keydown(activeEditor(root), "Tab");
    await tick();
    expect(editingId()).toBe("c2");
    expect(activeEditor(root).selection()).toEqual([0, 0]);
    keydown(activeEditor(root), "Tab");
    await tick();
    expect(editingId()).toBe("c3");
    keydown(activeEditor(root), "Tab");
    await tick();
    expect(editingId()).toBe("c3");
    dispose();
  });

  it("GH874: Enter splits cell text into its first child and keeps metadata and the row", async () => {
    loadSheetDocWithOutlineChild();
    setDoc("byId", "c1", "raw", "Alpha\nid:: keep-me");
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    activeEditor(root).select(2, 2);
    keydown(activeEditor(root), "Enter");
    await tick();
    const first = doc.byId.c1.children[0];
    expect(doc.byId.c1.raw).toBe("Al\nid:: keep-me");
    expect(doc.byId[first].raw).toBe("pha");
    expect(doc.byId.c1.children[1]).toBe("c1child");
    expect(doc.byId.r1.children).toEqual(["c1", "c2"]);
    expect(editingId()).toBe(first);
    expect(activeEditor(root).value()).toBe("pha");
    keydown(activeEditor(root), "Enter");
    await tick();
    expect(doc.byId.c1.children).toHaveLength(3);
    expect(doc.byId[editingId()!].parent).toBe("c1");
    dispose();
  });

  it("GH874: nested Tab/outdent and move keys stay inside the cell and keep editing", async () => {
    loadSheetDocWithOutlineChild();
    setDoc("byId", "other", node("other", "Other", "c1"));
    setDoc("byId", "c1", "children", ["c1child", "other"]);
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    activeEditor(root).select(5, 5);
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    keydown(activeEditor(root), "Tab", { shiftKey: true });
    expect(doc.byId.c1child.parent).toBe("c1");
    keydown(activeEditor(root), "ArrowDown", { altKey: true, shiftKey: true });
    await tick();
    expect(doc.byId.c1.children).toEqual(["other", "c1child"]);
    keydown(activeEditor(root), "ArrowDown", { altKey: true, shiftKey: true });
    expect(doc.byId.c1child.parent).toBe("c1");
    keydown(activeEditor(root), "Tab");
    await tick();
    expect(doc.byId.c1child.parent).toBe("other");
    expect(editingId()).toBe("c1child");
    expect(activeEditor(root).value()).toBe("Child");
    keydown(activeEditor(root), "Tab", { shiftKey: true });
    await tick();
    expect(doc.byId.c1child.parent).toBe("c1");
    expect(editingId()).toBe("c1child");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
    dispose();
  });

  it("GH874: Backspace protects the cell's first child and merges later nested blocks", async () => {
    loadSheetDocWithOutlineChild();
    setDoc("byId", "other", node("other", "Other", "c1"));
    setDoc("byId", "c1", "children", ["c1child", "other"]);
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    activeEditor(root).select(0, 0);
    keydown(activeEditor(root), "Backspace");
    expect(doc.byId.c1.raw).toBe("Alpha");
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    activeEditor(root).select(0, 0);
    keydown(activeEditor(root), "Backspace");
    expect(doc.byId.c1child.raw).toBe("Child");
    activeEditor(root).select(5, 5);
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    activeEditor(root).select(0, 0);
    keydown(activeEditor(root), "Backspace");
    await tick();
    expect(doc.byId.c1child.raw).toBe("ChildOther");
    expect(doc.byId.other).toBeUndefined();
    expect(editingId()).toBe("c1child");
    expect(activeEditor(root).value()).toBe("ChildOther");
    expect(doc.byId.c1.raw).toBe("Alpha");
    dispose();
  });

  it("GH874: nested multiline paste creates an outline within the cell", async () => {
    loadSheetDocWithOutlineChild();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    activeEditor(root).select(5, 5);
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    pasteInto(activeEditor(root), "- One\n- Two");
    await tick();
    const kids = doc.byId.c1.children;
    expect(kids.map(id => doc.byId[id].raw)).toEqual(["Child", "One", "Two"]);
    expect(editingId()).toBe(kids[2]);
    expect(activeEditor(root).value()).toBe("Two");
    expect(doc.byId.r1.children).toEqual(["c1", "c2"]);
    dispose();
  });

  it("GH874: nested Enter uses the sheet's visible caret when hidden properties precede text", async () => {
    loadSheetDocWithOutlineChild();
    setDoc("byId", "c1child", "raw", "tine.marker:: retained\nChild");
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    activeEditor(root).select(5, 5);
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    expect(activeEditor(root).value()).toBe("Child");
    activeEditor(root).select(2, 2);
    keydown(activeEditor(root), "Enter");
    await tick();
    expect(doc.byId.c1child.raw).toContain("Ch");
    expect(doc.byId.c1child.raw).toContain("tine.marker:: retained");
    expect(activeEditor(root).value()).toBe("ild");
    expect(doc.byId[editingId()!].parent).toBe("c1");
    dispose();
  });

  it("GH874: vertical outline entry edits top-left and bottom-left's last child", async () => {
    loadSheetDoc();
    setDoc("byId", "last", node("last", "Last child", "c3"));
    setDoc("byId", "c3", "children", ["last"]);
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <><Block id="grid" /><Block id="after" /></>);
    selectBlock("grid");
    // Use the ordinary block editor entry, independent of grid selection.
    const { startEditing } = await import("../document/editorController");
    startEditing("grid", 4);
    await tick();
    activeEditor(root).select(activeEditor(root).value().length, activeEditor(root).value().length);
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    expect(editingId()).toBe("c1");
    expect(activeEditor(root).selection()).toEqual([5, 5]);
    startEditing("after", 2);
    await tick();
    keydown(activeEditor(root), "ArrowUp");
    await tick();
    expect(editingId()).toBe("last");
    expect(activeEditor(root).selection()).toEqual([2, 2]);
    dispose();
  });

  it("tabs across cells with row wrap but not past the grid edges", () => {
    const { root, dispose } = setup();

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
    keydown(window, "Tab");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 1, col: 0 });
    expect(selectedCell(root)).toBe(cell(root, 1, 0));

    keydown(window, "Tab", { shiftKey: true });
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Tab", { shiftKey: true });
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });

    dispose();
  });

  it("GH874: empty nested Enter, Delete and cell structure commands preserve the cell boundary", async () => {
    loadSheetDocWithOutlineChild();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    keydown(activeEditor(root), "ArrowDown", { altKey: true, shiftKey: true });
    keydown(activeEditor(root), "Tab", { shiftKey: true });
    expect(doc.byId.r1.children).toEqual(["c1", "c2"]);
    activeEditor(root).select(5, 5);
    keydown(activeEditor(root), "Delete");
    // A first child with text is never merged into the cell (an empty one is removed:
    // SheetGrid.cellJoin.test.tsx).
    expect(doc.byId.c1.raw).toBe("Alpha");
    expect(doc.byId.c1child.raw).toBe("Child");
    setDoc("byId", "c1child", "raw", "");
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    keydown(activeEditor(root), "Enter");
    await tick();
    expect(doc.byId[editingId()!].parent).toBe("c1");
    expect(doc.byId.r1.children).toEqual(["c1", "c2"]);
    keydown(activeEditor(root), "Delete");
    expect(doc.byId.c2.raw).toBe("Beta");
    dispose();
  });

  it("GH874: nested clicks edit that block and nested drags select a cell range", async () => {
    loadSheetDocWithOutlineChild();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    const body = cell(root, 0, 0).querySelector<HTMLElement>(".sheet-nested-line .sheet-cell-body")!;
    const previous = document.elementFromPoint;
    document.elementFromPoint = () => cell(root, 0, 1);
    body.dispatchEvent(pointer("pointerdown", 20, 20));
    window.dispatchEvent(pointer("pointermove", 100, 20));
    window.dispatchEvent(pointer("pointerup", 100, 20));
    expect(cellSel()).toEqual({ kind: "range", gridId: "grid", anchor: { row: 0, col: 0 }, focus: { row: 0, col: 1 } });
    expect(editingId()).toBeNull();
    document.elementFromPoint = previous;
    stubCaretRange(textRange(body, "Child", 2));
    body.dispatchEvent(pointer("pointerdown", 20, 20));
    window.dispatchEvent(pointer("pointerup", 20, 20));
    await tick();
    expect(editingId()).toBe("c1child");
    expect(activeEditor(root).selection()).toEqual([2, 2]);
    dispose();
  });

  it("GH874: collapsed nested blocks hide descendants and caret moves skip them", async () => {
    loadSheetDocWithOutlineChild();
    setDoc("byId", "grandchild", node("grandchild", "Grandchild", "c1child"));
    setDoc("byId", "c1child", "children", ["grandchild"]);
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    activeEditor(root).select(5, 5);
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    keydown(activeEditor(root), "ArrowUp", { ctrlKey: true });
    await tick();
    expect(doc.byId.c1child.collapsed).toBe(true);
    expect(cell(root, 0, 0).textContent).not.toContain("Grandchild");
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    expect(editingId()).toBe("c3");
    dispose();
  });

  it("GH874: nested block selection stays inside the cell and Enter edits the selected block", async () => {
    loadSheetDocWithOutlineChild();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    activeEditor(root).select(5, 5);
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    activeEditor(root).select(0, 0);
    keydown(activeEditor(root), "ArrowUp", { shiftKey: true });
    await tick();
    expect(isSelected("c1child")).toBe(true);
    expect(isSelected("c1")).toBe(false);
    expect(cell(root, 0, 0).querySelector(".sheet-cell-line.selected")).not.toBeNull();
    keydown(window, "Tab", { shiftKey: true });
    keydown(window, "ArrowUp", { altKey: true, shiftKey: true });
    expect(doc.byId.c1child.parent).toBe("c1");
    keydown(window, "Enter");
    await tick();
    expect(editingId()).toBe("c1child");
    expect(activeEditor(root).value()).toBe("Child");
    dispose();
  });

  it("GH874: a nested comment keeps its cell owner after the name prompt", async () => {
    loadSheetDocWithOutlineChild();
    resetCommentAuthorNameForTests("", true);
    resetCommentNamePromptForTests({ repository: true, loaded: true });
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    activeEditor(root).select(5, 5);
    keydown(activeEditor(root), "ArrowDown");
    await tick();
    keydown(activeEditor(root), "r", { ctrlKey: true });
    expect(commentNameRequest()).not.toBeNull();
    commentNameRequest()!.finish(null);
    await tick();
    const comment = doc.byId.c1child.children[0];
    expect(comment).toBeDefined();
    expect(editingId()).toBe(comment);
    expect(activeEditor(root).element.closest('.sheet-cell[data-row="0"][data-col="0"]')).not.toBeNull();
    expect(doc.byId.r1.children).toEqual(["c1", "c2"]);
    dispose();
  });

  it.each([false, true])("returns palette comment focus to the grid cell (nested=%s)", async nested => {
    loadSheetDocWithOutlineChild();
    disposeKeys = installKeybindings();
    const { root } = mount(() => <><Block id="grid" /><QuickSwitcher /></>);
    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    if (nested) {
      activeEditor(root).select(5);
      keydown(activeEditor(root), "ArrowDown");
      await tick();
    }
    const source = nested ? "c1child" : "c1";
    expect(editingId()).toBe(source);
    const editor = activeEditor(root);
    editor.focus();
    editor.select(0, 3);
    const hasFocus = vi.spyOn(document, "hasFocus").mockReturnValue(true);
    try {
      expect(keydown(editor, "P", { ctrlKey: true, shiftKey: true }).defaultPrevented).toBe(true);
      await tick();
      const input = document.querySelector<HTMLInputElement>('[role="combobox"]')!;
      expect(document.activeElement).toBe(input);
      expect(editingId()).toBeNull();
      input.value = "Comment on selection";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      expect(document.querySelector('[role="option"]')?.textContent).toContain("Comment on selection");
      keydown(input, "Enter");
      await tick();
      const comment = doc.byId[source].children.at(-1)!;
      expect(blockProperty(comment, "tine.quote")).toBe(nested ? "Chi" : "Alp");
      const opened = activeEditor(root);
      expect(document.activeElement).toBe(opened.element);
      expect(opened.element.closest("[data-sheet-block-id]")?.getAttribute("data-sheet-block-id")).toBe(comment);
      expect(opened.selection()).toEqual([0, 0]);
      expect(cellSel("grid")).toMatchObject({ row: 0, col: 0 });
    } finally {
      closeSwitcher();
      hasFocus.mockRestore();
    }
  });

  onBothEditors(() => {
    it("tabs from an actively edited cell through the block-editor ownership path", async () => {
      const { root, dispose } = setup();

      setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
      keydown(window, "Enter");
      await tick();
      const editor = activeEditor(root);
      inputText(editor, "Edited Beta");

      const forward = keydown(editor, "Tab");
      await tick();
      expect(forward.defaultPrevented).toBe(true);
      expect(doc.byId.c2.raw).toBe("Edited Beta");
      expect(editingId()).toBe("c3");
      expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 1, col: 0 });
      expect(selectedCell(root)).toBe(cell(root, 1, 0));
      expect(activeEditor(root).selection()).toEqual([0, 0]);
      const reverse = keydown(activeEditor(root), "Unidentified", { code: "Tab", shiftKey: true });
      await tick();
      expect(reverse.defaultPrevented).toBe(true);
      expect(editingId()).toBe("c2");
      expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });
      expect(selectedCell(root)).toBe(cell(root, 0, 1));

      dispose();
    });
  });

  it("overtype edits through the mounted editor and Enter creates a child without moving cells", async () => {
    const { root, dispose } = setup();
    const beforeRaws = Object.fromEntries(Object.entries(doc.byId).map(([id, n]) => [id, n.raw]));

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Z");
    await tick();

    expect(editingId()).toBe("c1");
    expect(activeEditor(root).value()).toBe("Z");
    expect(doc.byId.c1.raw).toBe("Z");

    keydown(activeEditor(root), "Enter");
    await tick();

    const child = doc.byId.c1.children[0];
    expect(editingId()).toBe(child);
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
    expect(doc.byId.r1.children).toEqual(["c1", "c2"]);
    expect(doc.byId[child].raw).toBe("");
    expect(Object.keys(doc.byId).sort()).toEqual([...Object.keys(beforeRaws), child].sort());
    for (const [id, raw] of Object.entries(beforeRaws)) {
      if (id === "c1") expect(doc.byId[id].raw).toBe("Z");
      else expect(doc.byId[id].raw).toBe(raw);
    }

    dispose();
  });

  onBothEditors(() => {
    it("sheet-cell editing hides tine and built-in props, rejoins them on commit, and keeps raw on Escape (GH874)", async () => {
      loadSheetDoc();
      setDoc("byId", "c1", "raw", "Visible body\ntine.view:: grid\nid:: abc-123");
      disposeKeys = installKeybindings();
      const { root, dispose } = mount(() => <Block id="grid" />);

      setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
      keydown(window, "Enter");
      await tick();

      let editor = activeEditor(root);
      expect(editor.value()).toBe("Visible body");
      inputText(editor, "Changed body");
      expect(doc.byId.c1.raw).toBe("Changed body\ntine.view:: grid\nid:: abc-123");

      keydown(editor, "Escape");
      await tick();
      expect(editingId()).toBeNull();
      expect(doc.byId.c1.raw).toBe("Changed body\ntine.view:: grid\nid:: abc-123");

      keydown(window, "Enter");
      await tick();
      editor = activeEditor(root);
      inputText(editor, "Scratch");
      expect(doc.byId.c1.raw).toBe("Scratch\ntine.view:: grid\nid:: abc-123");

      keydown(editor, "Escape");
      await tick();

      expect(editingId()).toBeNull();
      expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
      expect(doc.byId.c1.raw).toBe("Scratch\ntine.view:: grid\nid:: abc-123");

      dispose();
});
  });

  it("ArrowDown from the last editor line enters a hosted sub-grid's first cell in Edit (GH #874)", async () => {
    loadSheetDocWithSubgrid();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
    keydown(window, "Enter");
    await tick();

    const editor = activeEditor(root);
    editor.select(editor.value().length, editor.value().length);
    keydown(editor, "ArrowDown");
    await tick();

    expect(editingId()).toBe("n11");
    expect(activeEditor(root).value()).toBe("Inner");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "c2", row: 0, col: 0 });
    const innerGrid = root.querySelector('.sheet-grid[data-sheet-grid-id="c2"]') as HTMLElement | null;
    expect(innerGrid?.querySelector(":scope > .sheet-seam-selected")).toBeNull();

    dispose();
  });

  it("ArrowDown from a sheet-cell editor descends into the first outline child", async () => {
    loadSheetDocWithOutlineChild();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();

    const editor = activeEditor(root);
    editor.select(editor.value().length, editor.value().length);
    keydown(editor, "ArrowDown");
    await tick();

    expect(editingId()).toBe("c1child");
    expect(activeEditor(root).value()).toBe("Child");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });

    keydown(activeEditor(root), "Escape");
    await tick();

    expect(editingId()).toBeNull();
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });

    dispose();
  });

  it("mousedown on a nested outline line enters sheet-owned edit mode", async () => {
    loadSheetDocWithOutlineChild();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    const nestedBody = cell(root, 0, 0).querySelector(".sheet-nested-line .sheet-cell-body") as HTMLElement | null;
    expect(nestedBody).not.toBeNull();
    nestedBody!.dispatchEvent(pointer("mousedown", 20, 20));
    await tick();

    expect(editingId()).toBe("c1child");
    expect(activeEditor(root).value()).toBe("Child");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });

    dispose();
  });

  it("nested host grid faces render as grids and face clicks do not edit the host line", async () => {
    loadSheetDocWithNestedHostGrid();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    const innerGrid = root.querySelector('.sheet-grid[data-sheet-grid-id="host"]') as HTMLElement | null;
    expect(innerGrid).not.toBeNull();
    innerGrid!.dispatchEvent(pointer("pointerdown", 20, 20));
    innerGrid!.dispatchEvent(pointer("mousedown", 20, 20));
    await tick();

    expect(editingId()).toBeNull();

    dispose();
  });

  it("ArrowDown mid-text in a sheet-cell editor stays in edit mode", async () => {
    loadSheetDocWithSubgrid();
    setDoc("byId", "c2", "raw", "Top\nBottom\ntine.view:: grid");
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
    keydown(window, "Enter");
    await tick();

    const editor = activeEditor(root);
    editor.select(1, 1);
    keydown(editor, "ArrowDown");
    await tick();

    expect(editingId()).toBe("c2");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });

    dispose();
  });

  it("Left/Right at a cell's text edge walk reading order in Edit, across a row's end (GH #874)", async () => {
    loadSheetDoc();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    const first = activeEditor(root);
    first.select(first.value().length, first.value().length);
    keydown(first, "ArrowRight");
    await tick();

    expect(editingId()).toBe("c2");
    expect(activeEditor(root).selection()).toEqual([0, 0]);
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });

    const second = activeEditor(root);
    second.select(second.value().length, second.value().length);
    keydown(second, "ArrowRight");
    await tick();

    expect(editingId()).toBe("c3");
    expect(activeEditor(root).selection()).toEqual([0, 0]);
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 1, col: 0 });

    keydown(activeEditor(root), "ArrowLeft");
    await tick();

    expect(editingId()).toBe("c2");
    expect(activeEditor(root).selection()).toEqual([4, 4]);
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 1 });

    dispose();
  });

  it("Up/Down at a cell's edge go to the cell above/below in Edit and leave the grid at its edges (GH #874)", async () => {
    loadSheetDoc();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();
    const top = activeEditor(root);
    top.select(top.value().length, top.value().length);
    keydown(top, "ArrowDown");
    await tick();

    expect(editingId()).toBe("c3");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 1, col: 0 });

    activeEditor(root).select(0, 0);
    keydown(activeEditor(root), "ArrowUp");
    await tick();

    expect(editingId()).toBe("c1");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });

    activeEditor(root).select(0, 0);
    keydown(activeEditor(root), "ArrowUp");
    await tick();

    // Up from the top row: the grid block's own text, an ordinary outline edit.
    expect(editingId()).toBe("grid");
    expect(cellSel()).toBeNull();

    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 0 });
    keydown(window, "Enter");
    await tick();
    const bottom = activeEditor(root);
    bottom.select(bottom.value().length, bottom.value().length);
    keydown(bottom, "ArrowDown");
    await tick();

    // Down from the bottom row: the block after the grid.
    expect(editingId()).toBe("after");
    expect(cellSel()).toBeNull();

    dispose();
  });

  it("multiline paste inside a cell editor inserts plain text and creates no blocks", async () => {
    loadSheetDoc();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();

    const beforeIds = Object.keys(doc.byId).sort();
    const editor = activeEditor(root);
    editor.select(editor.value().length, editor.value().length);
    const event = pasteInto(editor, "\nline two\twith tab");
    await tick();

    expect(event.defaultPrevented).toBe(true);
    expect(doc.byId.c1.raw).toBe("Alpha\nline two\twith tab");
    expect(Object.keys(doc.byId).sort()).toEqual(beforeIds);
    expect(editingId()).toBe("c1");

    dispose();
  });

  it("Alt+Enter on a plain sheet cell appends a child bullet and enters it", async () => {
    loadSheetDoc();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "Enter");
    await tick();

    keydown(activeEditor(root), "Enter", { altKey: true });
    await tick();

    const child = doc.byId.c1.children[0];
    expect(doc.byId[child].raw).toBe("");
    expect(editingId()).toBe(child);
    expect(activeEditor(root).value()).toBe("");

    dispose();
  });

  it("Alt+Enter on a compact-grid cell wraps the grid and inserts the first child (GH874)", async () => {
    loadSheetDocWithSubgrid();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <Block id="grid" />);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
    keydown(window, "Enter");
    await tick();

    keydown(activeEditor(root), "Enter", { altKey: true });
    await tick();

    expect(doc.byId.c2.raw).toBe("Nested grid");
    expect(doc.byId.c2.children).toHaveLength(2);
    const [bullet, host] = doc.byId.c2.children;
    expect(doc.byId[host].raw).toBe("tine.view:: grid");
    expect(doc.byId[host].children).toEqual(["nr1"]);
    expect(doc.byId[bullet].raw).toBe("");
    expect(editingId()).toBe(bullet);

    dispose();
  });

  it("the sheet-cell context menu can add and enter a child bullet", async () => {
    loadSheetDoc();
    disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => (
      <>
        <Block id="grid" />
        <ContextMenu />
      </>
    ));

    cell(root, 0, 0).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 15, clientY: 20 }));
    await tick();
    clickMenuItem("Add child bullet");
    await tick();

    const child = doc.byId.c1.children[0];
    expect(doc.byId[child].raw).toBe("");
    expect(editingId()).toBe(child);
    expect(activeEditor(root).value()).toBe("");

    dispose();
  });

  it("typing on a row seam inserts a row and mounts the editor", async () => {
    const { root, dispose } = setup();
    const before = doc.byId.grid.children.length;

    setCellSel(rowSeamSel("grid", 1, 0, "main"));
    keydown(window, "N");
    await tick();
    await tick();

    expect(doc.byId.grid.children).toHaveLength(before + 1);
    const rowId = doc.byId.grid.children[1];
    const cellId = doc.byId[rowId].children[0];
    expect(editingId()).toBe(cellId);
    expect(activeEditor(root).value()).toBe("N");
    expect(doc.byId[cellId].raw).toBe("N");

    dispose();
  });

  it("Backspace on a row seam deletes the row before it and one undo restores it", () => {
    const { dispose } = setup();

    setCellSel(rowSeamSel("grid", 1, 0, "main"));
    keydown(window, "Backspace");

    expect(doc.byId.grid.children).toEqual(["r2"]);
    expect(doc.byId.r1).toBeUndefined();

    undo();
    expect(doc.byId.grid.children).toEqual(["r1", "r2"]);
    expect(doc.byId.r1.children).toEqual(["c1", "c2"]);

    dispose();
  });

  it("typing on a hole materializes exactly the missing cells", async () => {
    const { root, dispose } = setup();

    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 1 });
    keydown(window, "H");
    await tick();
    await tick();

    expect(doc.byId.r2.children).toHaveLength(2);
    const made = doc.byId.r2.children[1];
    expect(editingId()).toBe(made);
    expect(activeEditor(root).value()).toBe("H");
    expect(doc.byId[made].raw).toBe("H");

    dispose();
  });

  it("typing on a column seam inserts a column and shifts col-width keys", async () => {
    const { root, dispose } = setup();

    setCellSel(colSeamSel("grid", 1, 0, "main"));
    keydown(window, "C");
    await tick();
    await tick();

    expect(doc.byId.r1.children).toHaveLength(3);
    const made = doc.byId.r1.children[1];
    expect(editingId()).toBe(made);
    expect(activeEditor(root).value()).toBe("C");
    expect(blockProperty("grid", "tine.col-widths")).toBe("0=120;2=80");

    dispose();
  });

  it("outline Enter and ArrowRight enter the selected grid block", () => {
    const { dispose } = setup();

    selectBlock("grid");
    keydown(window, "Enter");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
    expect(editingId()).toBe("c1");

    setCellSel(null);
    selectBlock("grid");
    keydown(window, "ArrowRight");
    expect(cellSel()).toEqual({ kind: "cell", gridId: "grid", row: 0, col: 0 });
    expect(editingId()).toBe("c1");

    dispose();
  });

  it("renders Shift+Arrow ranges with a focused cell", async () => {
    const { root, dispose } = setup();

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 0 });
    keydown(window, "ArrowRight", { shiftKey: true });
    await tick();

    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 0 },
      focus: { row: 0, col: 1 },
    });
    expect(cell(root, 0, 0).classList.contains("sheet-cell-in-range")).toBe(true);
    expect(cell(root, 0, 1).classList.contains("sheet-cell-in-range")).toBe(true);
    expect(cell(root, 0, 1).classList.contains("sheet-cell-selected")).toBe(true);

    dispose();
  });

  it("drag-selects a cell range and shift-click extends from the current anchor", async () => {
    const { root, dispose } = setup();
    const prevElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => cell(root, 1, 1);

    cell(root, 0, 0).dispatchEvent(pointer("pointerdown", 10, 10));
    window.dispatchEvent(pointer("pointermove", 20, 20));
    window.dispatchEvent(pointer("pointerup", 20, 20));

    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 0 },
      focus: { row: 1, col: 1 },
    });
    expect(cell(root, 1, 1).classList.contains("sheet-cell-selected")).toBe(true);

    document.elementFromPoint = prevElementFromPoint;

    setCellSel({ gridId: "grid", surfaceId: "main", row: 0, col: 1 });
    cell(root, 1, 0).dispatchEvent(pointer("pointerdown", 20, 15, { shiftKey: true }));
    expect(cellSel()).toEqual({
      kind: "range",
      gridId: "grid",
      anchor: { row: 0, col: 1 },
      focus: { row: 1, col: 0 },
    });

    dispose();
  });

  it("renders selected seams as the anchored cell edge segment", async () => {
    const originalRect = HTMLElement.prototype.getBoundingClientRect;
    const originalScrollWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollWidth");
    const originalScrollHeight = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollHeight");
    const rect = (left: number, top: number, width: number, height: number): DOMRect => ({
      x: left,
      y: top,
      left,
      top,
      right: left + width,
      bottom: top + height,
      width,
      height,
      toJSON: () => ({}),
    } as DOMRect);
    Object.defineProperty(HTMLElement.prototype, "scrollWidth", {
      configurable: true,
      get() {
        return this.classList.contains("sheet-grid") ? 200 : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, "scrollHeight", {
      configurable: true,
      get() {
        return this.classList.contains("sheet-grid") ? 60 : 0;
      },
    });
    HTMLElement.prototype.getBoundingClientRect = function () {
      if (this.classList.contains("sheet-grid")) return rect(0, 0, 200, 60);
      if (this.classList.contains("sheet-cell")) {
        const row = Number(this.dataset.row ?? 0);
        const col = Number(this.dataset.col ?? 0);
        return rect(col * 100, row * 30, 100, 30);
      }
      return originalRect.call(this);
    };

    const { root, dispose } = setup();
    try {
      setCellSel(colSeamSel("grid", 1, 1, "main"));
      await tick();
      let seam = root.querySelector(".sheet-seam-selected") as HTMLElement | null;
      expect(seam?.style.height).toBe("30px");
      expect(seam?.style.top).toBe("30px");

      setCellSel(colSeamSel("grid", 0, 1, "main"));
      await tick();
      seam = root.querySelector(".sheet-seam-selected") as HTMLElement | null;
      expect(seam?.style.left).toBe("0px");
      expect(seam?.style.height).toBe("30px");
      expect(seam?.style.top).toBe("30px");

      setCellSel(rowSeamSel("grid", 1, 1, "main"));
      await tick();
      seam = root.querySelector(".sheet-seam-selected") as HTMLElement | null;
      expect(seam?.style.width).toBe("100px");
      expect(seam?.style.left).toBe("100px");
    } finally {
      dispose();
      HTMLElement.prototype.getBoundingClientRect = originalRect;
      if (originalScrollWidth) Object.defineProperty(HTMLElement.prototype, "scrollWidth", originalScrollWidth);
      else delete (HTMLElement.prototype as { scrollWidth?: number }).scrollWidth;
      if (originalScrollHeight) Object.defineProperty(HTMLElement.prototype, "scrollHeight", originalScrollHeight);
      else delete (HTMLElement.prototype as { scrollHeight?: number }).scrollHeight;
    }
  });

  it("Ctrl+D fills down through the key handler", () => {
    const { dispose } = setup();

    setCellSel({ kind: "range", gridId: "grid", surfaceId: "main", anchor: { row: 0, col: 0 }, focus: { row: 1, col: 0 } });
    keydown(window, "d", { ctrlKey: true });

    expect(doc.byId.c3.raw).toBe("Alpha");
    undo();
    expect(doc.byId.c3.raw).toBe("Gamma");

    dispose();
  });

  it("mod+c copies a selected range as TSV", async () => {
    const writes = mockClipboard();
    const { dispose } = setup();

    setCellSel({ kind: "range", gridId: "grid", surfaceId: "main", anchor: { row: 0, col: 0 }, focus: { row: 1, col: 1 } });
    keydown(window, "c", { ctrlKey: true });
    await tick();

    expect(writes).toEqual(["Alpha\tBeta\nGamma\t"]);

    dispose();
  });

  it("select-mode paste of a structural grid copy splats into the selected grid", async () => {
    const writes = mockClipboard();
    const { dispose } = setup();

    setCellSel({ kind: "range", gridId: "grid", surfaceId: "main", anchor: { row: 0, col: 0 }, focus: { row: 1, col: 1 } });
    keydown(window, "c", { ctrlKey: true });
    await tick();
    expect(writes).toEqual(["Alpha\tBeta\nGamma\t"]);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 1 });
    const event = pasteText(writes[0]);
    await tick();

    expect(event.defaultPrevented).toBe(true);
    expect(doc.byId.grid.children).toHaveLength(3);
    expect(doc.byId.r2.children.map((id) => doc.byId[id].raw)).toEqual(["Gamma", "Alpha", "Beta"]);
    const newRow = doc.byId.grid.children[2];
    expect(doc.byId[newRow].children.map((id) => doc.byId[id].raw)).toEqual(["", "Gamma", ""]);
    const anchor = doc.byId.r2.children[1];
    expect(doc.byId[anchor].children.some((id) => blockIsGridView(id))).toBe(false);

    dispose();
  });

  it("edit-mode paste of a structural grid copy nests a subgrid in the edited cell", async () => {
    const writes = mockClipboard();
    const { root, dispose } = setup();

    setCellSel({ kind: "range", gridId: "grid", surfaceId: "main", anchor: { row: 0, col: 0 }, focus: { row: 1, col: 1 } });
    keydown(window, "c", { ctrlKey: true });
    await tick();
    expect(writes).toEqual(["Alpha\tBeta\nGamma\t"]);

    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 0 });
    keydown(window, "Enter");
    await tick();
    const editor = activeEditor(root);
    const event = pasteInto(editor, writes[0]);
    await tick();

    expect(event.defaultPrevented).toBe(true);
    expect(doc.byId.c3.raw).toBe("Gamma");
    const host = doc.byId.c3.children[0];
    expect(blockIsGridView(host)).toBe(true);
    expect(doc.byId[host].raw).toBe("tine.view:: grid");
    const [row0, row1] = doc.byId[host].children;
    expect(doc.byId[row0].children.map((id) => doc.byId[id].raw)).toEqual(["Alpha", "Beta"]);
    expect(doc.byId[row1].children.map((id) => doc.byId[id].raw)).toEqual(["Gamma", ""]);

    dispose();
  });

  it("paste TSV grows the grid from the selected anchor", async () => {
    const { dispose } = setup();

    setCellSel({ gridId: "grid", surfaceId: "main", row: 1, col: 1 });
    const event = pasteText("P\tQ\nR\tS");
    await tick();

    expect(event.defaultPrevented).toBe(true);
    expect(doc.byId.grid.children).toHaveLength(3);
    expect(doc.byId.r2.children.map((id) => doc.byId[id].raw)).toEqual(["Gamma", "P", "Q"]);
    const newRow = doc.byId.grid.children[2];
    expect(doc.byId[newRow].children.map((id) => doc.byId[id].raw)).toEqual(["", "R", "S"]);

    dispose();
  });
});
