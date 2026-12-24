// A reference whose page name holds a link, `[[Lorem [[Impsum]]]]`: each part names its own page (GH #1052).
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { Block } from "./BlockView";
import { PageView } from "./Page";
import { renderInlines } from "./inline";
import { renderedBlockText } from "./renderedText";
import { openRenderedSelectionInEditor } from "./renderedSelectionDelete";
import { backend } from "../interface/backend";
import { doc, setDoc } from "../document/model";
import { ensurePageLoaded, resetStore } from "../document";
import { endEdit, editingId } from "../document/editorController";
import { loadSingle } from "../document/workingSet";
import { setGraphMeta } from "../graphSession";
import { initParser, parseBlock } from "../text/parse";
import { layoutPaneIds, paneRouter, resetPaneLayoutToSingle } from "../navigation/panes";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { fromRow } from "../names";
import { closeContextMenu, contextMenu, rightSidebar, setRightSidebar, setRightSidebarOpen } from "../ui";
import { LONG_PRESS_DELAY } from "../actions/longPress";
import { nearestLink } from "../actions/nearestLink";
import { editorIn } from "../tests/editorDriver";
import * as wasm from "../interface/wasm/lsdoc_wasm.js";
import { initHoverPreviewSettings } from "../prefs/hoverPreviewSettings";

vi.mock("../interface/wasm/lsdoc_wasm.js", async (original) => {
  const actual = await original<typeof import("../interface/wasm/lsdoc_wasm.js")>();
  return { ...actual, nested_reference_ranges: vi.fn(actual.nested_reference_ranges) };
});

const C = "[[Lorem [[Impsum]]]]";
const O = "Lorem [[Impsum]]";
const snapshot = () => ({ tabs: [{ history: [{ kind: "journals" as const }], pos: 0, pinned: false }], activeIndex: 0 });

beforeAll(() => initParser());
afterEach(() => {
  endEdit("page-navigation");
  closeContextMenu();
  vi.useRealTimers();
  vi.restoreAllMocks();
  window.getSelection()?.removeAllRanges();
  resetStore();
  setGraphMeta(null);
  setRightSidebar([]);
  setRightSidebarOpen(false);
  resetPaneLayoutToSingle(snapshot());
  resetTabsToJournals();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(node, root);
  return { root, dispose };
}
const page = (name: string, raw: string) => ({ name, kind: "page" as const, title: name, pre_block: null,
  blocks: [{ id: "b", raw, collapsed: false, children: [] }] });
function mountBlock(raw: string) {
  loadSingle(page("Source", raw));
  return mount(() => <Block id="b" />);
}
const inline = (raw: string) => {
  const block = parseBlock(raw, false)[0];
  return mount(() => renderInlines("inline" in block ? block.inline : []) as JSX.Element);
};

const GESTURES = [
  ["click", {}, "here"], ["Shift", { shiftKey: true }, "sidebar"], ["Ctrl", { ctrlKey: true }, "background"],
  ["Cmd", { metaKey: true }, "background"], ["middle", { button: 1 }, "background"], ["Alt", { altKey: true }, "pane"],
] as const;

/** The name the gesture on `el` asked for. */
async function destination(el: HTMLElement, gesture: string, modifier: object, where: string): Promise<string> {
  resetPaneLayoutToSingle(snapshot());
  setRightSidebar([]);
  el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, ...modifier }));
  el.dispatchEvent(new MouseEvent(gesture === "middle" ? "auxclick" : "click", { bubbles: true, cancelable: true, ...modifier }));
  return vi.waitFor(() => {
    const route = (where === "sidebar" ? rightSidebar()[0] : where === "background" ? paneRouter("main").tabs()[1].history[0]
      : paneRouter(layoutPaneIds()[where === "pane" ? 1 : 0]).route()) as { text?: string; name?: string };
    const name = route.text ?? route.name;
    expect(name).toBeDefined();
    return name!;
  });
}

describe("every gesture on a part opens that part's page", () => {
  const inner = (root: HTMLElement) => root.querySelector<HTMLElement>("a a")!;
  const parts = {
    "the inner name": inner,
    "the rest of the outer name": (root: HTMLElement) => root.querySelector<HTMLElement>("a")!,
    "an outer bracket": (root: HTMLElement) => root.querySelector<HTMLElement>("a .bracket")!,
  };
  const cases = [
    [C, "the inner name", "Impsum"], [C, "the rest of the outer name", O], [C, "an outer bracket", O],
    [`#${C}`, "the inner name", "Impsum"], [`#${C}`, "the rest of the outer name", O],
    ["[[Lorem [[Imp]]]]", "the inner name", "Imp"],
  ] as const;
  for (const [raw, part, name] of cases) {
    it.each(GESTURES)(`${raw}, ${part}: %s`, async (gesture, modifier, where) => {
      const { root, dispose } = mountBlock(raw);
      try {
        const el = await vi.waitFor(() => { expect(inner(root)).not.toBeNull(); return parts[part](root); });
        expect(await destination(el, gesture, modifier, where)).toBe(name);
      } finally { dispose(); }
    });
  }

  it("an existing outer page is opened the same way", async () => {
    const { root, dispose } = mountBlock(C);
    try {
      ensurePageLoaded({ ...page(O, "x"), id: `pages/${O}.md`, format: "md" });
      const part = await vi.waitFor(() => { expect(inner(root)).not.toBeNull(); return inner(root); });
      expect(await destination(part, "click", {}, "here")).toBe("Impsum");
      expect(await destination(root.querySelector<HTMLElement>("a")!, "click", {}, "here")).toBe(O);
    } finally { dispose(); }
  });

  it("the editor follows the part the caret is in, in the link and the tag form", () => {
    for (const raw of [C, `#${C}`]) {
      const at = (needle: string, offset = 1) => nearestLink(raw, raw.indexOf(needle) + offset, { format: "md" })?.value;
      expect([at("Impsum"), at("Lorem")], raw).toEqual(["Impsum", O]);
    }
  });
});

describe("one preview, one hold", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.spyOn(backend(), "getAppString").mockImplementation(async (_key, fallback) => fallback);
    initHoverPreviewSettings();
    await vi.advanceTimersByTimeAsync(0);
  });
  const pointer = (el: Element, type: string) => el.dispatchEvent(new PointerEvent(type, { bubbles: false, pointerType: "mouse", isPrimary: true }));

  it("entering at the inner part and moving O, I, O shows one preview from one read", async () => {
    const read = vi.spyOn(backend(), "getPage").mockResolvedValue({ id: `pages/${O}.md`, name: O, title: O, kind: "page", pre_block: null,
      blocks: [{ id: "p", raw: "outer body", collapsed: false, children: [] }] });
    const { root, dispose } = inline(C);
    try {
      const outer = root.querySelector("a")!, part = root.querySelector("a a")!;
      // The browser enters the ancestor first; it does not leave it for a child.
      pointer(outer, "pointerenter"); pointer(part, "pointerenter");
      await vi.advanceTimersByTimeAsync(1100);
      pointer(part, "pointerleave"); pointer(part, "pointerenter"); pointer(part, "pointerleave");
      await vi.advanceTimersByTimeAsync(1100);
      expect(document.querySelectorAll(".peek-popup")).toHaveLength(1);
      expect(read).toHaveBeenCalledTimes(1);
      expect(read).toHaveBeenCalledWith(O);
    } finally { dispose(); }
  });

  it("a hold on the inner part is the outer reference's hold", async () => {
    const { root, dispose } = inline(C);
    try {
      const part = root.querySelector<HTMLElement>("a a")!;
      const touch = (type: string) => part.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerType: "touch", isPrimary: true, pointerId: 7, clientX: 3, clientY: 4 }));
      touch("pointerdown");
      await vi.advanceTimersByTimeAsync(LONG_PRESS_DELAY);
      expect(contextMenu()).toMatchObject({ name: O });
      touch("pointerup");
      expect(mainPaneRouter.route()).toEqual({ kind: "journals" });
    } finally { dispose(); }
  });

  it("a right click on the inner part names the inner page", () => {
    const { root, dispose } = inline(C);
    try {
      root.querySelector("a a")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 }));
      expect(contextMenu()).toMatchObject({ name: "Impsum" });
    } finally { dispose(); }
  });
});

describe("the screen, Find and Copy read the same text", () => {
  const CASES = [
    [C, "[[Lorem [[Impsum]]]]", "Lorem [[Impsum]]"],
    [`#${C}`, "#Lorem [[Impsum]]", "#Lorem [[Impsum]]"],
    ["x [[é [[ü]] and [[z [[w]]]]]] y", "x [[é [[ü]] and [[z [[w]]]]]] y", "x é [[ü]] and [[z [[w]]]] y"],
  ];
  it.each(CASES)("%s", (raw, shownWith, shownWithout) => {
    for (const [brackets, expected] of [[true, shownWith], [false, shownWithout]] as const) {
      setGraphMeta({ show_brackets: brackets } as never);
      const { root, dispose } = inline(raw);
      const options = { typographicGlyphs: false, removeTags: false, removeProperties: false, stripLinks: !brackets };
      expect(root.textContent, `screen, ${brackets}`).toBe(expected);
      expect(renderedBlockText(raw, "md", options), `Find and Copy, ${brackets}`).toBe(expected);
      dispose();
    }
  });
});

describe("a rendered selection across the reference", () => {
  /** The editor's selection after Delete on a rendered selection from `from` chars into the first text to `to` into the last. */
  async function selectAcross(raw: string, iconOn: string): Promise<[number, number]> {
    const { root, dispose } = mountBlock(raw);
    try {
      ensurePageLoaded({ ...page(iconOn, ""), id: `pages/${iconOn}.md`, format: "md", pre_block: "icon:: AB" });
      await vi.waitFor(() => expect(root.querySelector("a")).not.toBeNull());
      if (iconOn === O) await vi.waitFor(() => expect(root.querySelector(".page-ref-icon")).not.toBeNull());
      const wrapper = root.querySelector(".block-content-wrapper")!;
      const walker = document.createTreeWalker(wrapper, NodeFilter.SHOW_TEXT);
      const texts: Text[] = [];
      for (let node = walker.nextNode(); node; node = walker.nextNode()) texts.push(node as Text);
      const first = texts.find(t => t.data.startsWith("aa"))!, last = texts.find(t => t.data.endsWith("bb"))!;
      const range = document.createRange();
      range.setStart(first, 1);
      range.setEnd(last, last.data.length - 1);
      window.getSelection()!.removeAllRanges();
      window.getSelection()!.addRange(range);
      expect(openRenderedSelectionInEditor(() => {})).toBe(true);
      expect(editingId()).toBe("b");
      expect(doc.byId.b.raw).toBe(raw);
      return editorIn(root).selection() as [number, number];
    } finally { endEdit("page-navigation"); dispose(); resetStore(); }
  }
  it.each([["an ordinary reference", "[[Page]]", "Page"], ["the outer page", C, O], ["the inner page", C, "Impsum"]])(
    "loses exactly what was selected: %s has an icon", async (_name, reference, iconOn) => {
      const raw = `aa ${reference} bb`;
      expect(await selectAcross(raw, iconOn)).toEqual([1, raw.length - 1]);
    });
  it("an icon is drawn on the whole reference only", async () => {
    const { root, dispose } = mountBlock(C);
    try {
      ensurePageLoaded({ ...page(O, ""), id: `pages/${O}.md`, format: "md", pre_block: "icon:: AB" });
      ensurePageLoaded({ ...page("Impsum", ""), id: "pages/Impsum.md", format: "md", pre_block: "icon:: CD" });
      await vi.waitFor(() => expect([...root.querySelectorAll(".page-ref-icon")].map(el => el.textContent)).toEqual(["AB"]));
    } finally { dispose(); }
  });
});

describe("the title of a page whose name holds a link", () => {
  it.each([true, false])("opens the inner page from the link; the rest renames on a double click (brackets %s)", async brackets => {
    setGraphMeta({ show_brackets: brackets } as never);
    loadSingle(page(O, "body"));
    const dto = { ...page(O, "body"), id: `pages/${O}.md` };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    setDoc("pages", 0, "id", dto.id);
    mainPaneRouter.openPageTarget(fromRow({ name: O, pageKind: "page", path: dto.id }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      const title = await vi.waitFor(() => { const el = root.querySelector<HTMLElement>("h1.page-title a"); expect(el).not.toBeNull(); return el!.closest("h1")!; });
      expect(title.textContent).toBe(O);
      title.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      await vi.waitFor(() => expect(root.querySelector<HTMLInputElement>(".page-title-input")?.value).toBe(O));
      root.querySelector(".page-title-input")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      const link = await vi.waitFor(() => { const el = root.querySelector<HTMLElement>("h1.page-title a"); expect(el).not.toBeNull(); return el!; });
      link.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      await vi.waitFor(() => { const route = mainPaneRouter.route() as { text?: string; name?: string }; expect(route.text ?? route.name).toBe("Impsum"); });
    } finally { dispose(); }
  });
});

describe("cost", () => {
  it("2,000 sibling parts are one scan", () => {
    const raw = `[[x ${"[[a]] ".repeat(2000)}]]`;
    vi.mocked(wasm.nested_reference_ranges).mockClear();
    const { root, dispose } = inline(raw);
    try {
      expect(root.querySelectorAll("a")).toHaveLength(2001);
      expect(wasm.nested_reference_ranges).toHaveBeenCalledTimes(1);
    } finally { dispose(); }
  });
  it("8,192 levels render, with links to depth 8", () => {
    const raw = `${"[[a ".repeat(8192)}x${"]]".repeat(8192)}`;
    setGraphMeta({ show_brackets: true } as never);
    const started = performance.now();
    const { root, dispose } = inline(raw);
    console.log("8192 levels, ms", Math.round(performance.now() - started));
    try {
      expect(root.querySelectorAll("a")).toHaveLength(9);
      expect(root.textContent).toBe(raw);
    } finally { dispose(); }
  });
});
