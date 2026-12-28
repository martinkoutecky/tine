// Find opens folds for itself only, and folds them again when it closes (#1026).
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../../interface/backend";
import { ensurePageLoaded } from "../../document/workingSet";
import { isDirty, node, resetStore, undoTopTag, loadFeed, startEditing, endEdit } from "../../document";
import { replaceAllInPageFindMatches } from "../../inpageReplace";
import { selectBlock } from "../../actions/selection";
import { closeInPageFind, inPageFindActiveIndex, inPageFindMatches, openInPageFind, setInPageFindQuery, stepInPageFind } from "../../inpageFind";
import { resetNearObserverForTests } from "../../lazyObserve";
import { resetSharedQueryResultsForTests } from "../../query/queryResultCache";
import { initParser } from "../../text/parse";
import { mainPaneRouter, resetTabsToJournals } from "../../navigation/router";
import type { BlockDto, GraphMeta, PageRead } from "../../types";
import { setGraphMeta } from "../../graphSession";
import { GRAPH_CONFIG_DEFAULTS } from "../../graphConfigDefaults.gen";
import { InPageFind } from "./InPageFind";
import { PageView } from "../../render/Page";
import { layoutPaneIds, resetPaneLayoutToSingle, restorePaneLayout } from "../../navigation/panes";
import { PaneContext } from "../../navigation/paneContext";
import { paneRouter } from "../../navigation";
import type { PaneSnapshot } from "../../navigation/router";
import { RightSidebar } from "../../shell/RightSidebar";
import { setRightSidebar, setRightSidebarOpen } from "../../ui";
import { backendReadsQueries, blockRunResult } from "../../tests/queryReadingsTestkit";
import { maybeEditorIn } from "../../tests/editorDriver";

const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto =>
  ({ id, raw, collapsed: raw.includes("collapsed:: true") || raw.includes(":collapsed: true"), children });
const folded = (id: string, raw: string, children: BlockDto[]) => block(id, `${raw}\ncollapsed:: true`, children);
const page = (name: string, blocks: BlockDto[], extra: Partial<PageRead> = {}): PageRead => ({
  id: `pages/${name}.md`, name, title: name, kind: "page", format: "md", pre_block: null, blocks, ...extra,
});

beforeAll(initParser);
const snapshot = (name: string): PaneSnapshot => ({ tabs: [{ history: [{ kind: "page", name, pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
let dispose: (() => void) | undefined;
afterEach(() => {
  endEdit("page-navigation");
  closeInPageFind({ restoreFocus: false }); setInPageFindQuery("");
  dispose?.(); dispose = undefined;
  resetNearObserverForTests(); resetSharedQueryResultsForTests(); resetStore(); resetTabsToJournals();
  vi.unstubAllGlobals(); vi.restoreAllMocks(); document.body.replaceChildren();
});

const shown = (id: string) => !!document.querySelector(`.ls-block[data-block-id="${id}"]`);
const frames = async (n = 6) => { for (let i = 0; i < n; i++) await new Promise<void>(r => requestAnimationFrame(() => r())); };
const toggle = (id: string) => document.querySelector<HTMLElement>(`.ls-block[data-block-id="${id}"] > .block-main .collapse-toggle`)!.click();

async function mount(pages: PageRead[], name = pages[0].name, backlinks: { page: string; kind: "page"; blocks: BlockDto[] }[] = []) {
  Range.prototype.getClientRects = vi.fn(() => [] as unknown as DOMRectList);
  HTMLElement.prototype.scrollIntoView = vi.fn();
  vi.spyOn(backend(), "getPage").mockImplementation(async n => pages.find(p => p.name === n) ?? null);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => pages.find(p => p.id === path) ?? null);
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: backlinks });
  vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
  mainPaneRouter.replaceActiveRoute({ kind: "page", name, pageKind: "page" });
  const host = document.createElement("div"); document.body.append(host);
  dispose = render(() => <><div data-pane-id="main"><PageView /></div><InPageFind /></>, host);
  await vi.waitFor(() => expect(host.querySelector(".ls-block")).not.toBeNull());
  return host;
}

const stepTo = async (id: string) => {
  for (let i = 0; i < 20 && inPageFindMatches()[inPageFindActiveIndex()]?.blockId !== id; i++) stepInPageFind(1);
  expect(inPageFindMatches()[inPageFindActiveIndex()]?.blockId).toBe(id);
  await frames();
};

const count = () => inPageFindMatches().map(m => m.blockId);
const note = () => document.querySelector('.inpage-find-bar [role="status"]')?.textContent ?? "";
const notSearched = () => /1\b.*not searched yet/.test(note());

const nested = () => page("P", [
  folded("a", "alpha", [folded("b", "beta", [block("m1", "needle one")])]),
  folded("c", "gamma", [block("m2", "needle two"), block("m3", "needle three")]),
  folded("d", "delta", [block("m4", "needle four")]),
  folded("hand-open", "epsilon", [block("m5", "needle five")]),
  block("plain", "plain"),
]);

describe("Find folds what it opened", () => {
  it("opens per match and on close keeps only the stopped branch (#1026)", async () => {
    await mount([nested()]);
    openInPageFind(); setInPageFindQuery("needle");
    const count = inPageFindMatches().length;
    expect(count).toBe(5);
    await stepTo("m1");
    expect(shown("m1")).toBe(true);
    await stepTo("m2");
    expect(shown("m1") && shown("m2") && shown("m3")).toBe(true);
    await stepTo("m4");
    await stepTo("m2");
    expect(inPageFindMatches()).toHaveLength(count);
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect([shown("b"), shown("m1"), shown("m2"), shown("m4")]).toEqual([false, false, true, false]);
    expect(node("a")!.raw).toContain("collapsed:: true");
    expect(node("c")!.raw).toContain("collapsed:: true");
    expect(isDirty("P")).toBe(false);
    expect(undoTopTag()).toBeFalsy();
  });

  it("keeps a choice made by hand while Find is open", async () => {
    await mount([nested()]);
    openInPageFind(); setInPageFindQuery("needle");
    for (const id of ["m1", "m2", "m4", "m5"]) await stepTo(id);
    toggle("a"); await frames(); // fold what Find opened
    expect(shown("b")).toBe(false);
    toggle("hand-open"); await frames(); toggle("hand-open"); await frames();
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect([shown("b"), shown("m2"), shown("m4"), shown("m5")]).toEqual([false, false, false, true]);
    expect(node("a")!.raw).toContain("collapsed:: true");
    expect(node("hand-open")!.raw).not.toContain("collapsed:: true");
  });

  it("does not fold or open on a reload of the page", async () => {
    const pages = [nested()];
    await mount(pages);
    openInPageFind(); setInPageFindQuery("needle");
    await stepTo("m1");
    loadFeed([{ ...nested(), blocks: nested().blocks.map(b => b.id === "plain" ? block("plain", "changed elsewhere") : b) }]);
    await frames();
    expect([shown("m1"), shown("m4")]).toEqual([true, false]);
  });

  it("does not search what an embed's folded root keeps hidden, and says so until it is opened", async () => {
    await mount([...embedHost("{{embed ((src))}}\ncollapsed:: true", [block("tail", "needle tail")])]);
    await vi.waitFor(() => expect(shown("src")).toBe(true));
    openInPageFind(); setInPageFindQuery("needle");
    await vi.waitFor(() => expect(notSearched()).toBe(true));
    expect(count()).toEqual(["tail"]);
    toggle("src");
    toggle("inner");
    await vi.waitFor(() => expect(count()).toEqual(["tail", "deep"]));
    await vi.waitFor(() => expect(note()).not.toMatch(/not searched yet/));
  });

  it("does not search a query result's folded children, and says so until they are opened", async () => {
    const hit = block("hit", "TODO task", [block("lvl1", "one", [block("lvl2", "needle two")])]);
    backendReadsQueries({ "(task TODO)": { form: "(task TODO)", opts: "" } });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([{ page: "Tasks", kind: "page", blocks: [hit] }]) });
    await mount([page("Host", [block("q", "{{query (task TODO)}}"), block("tail", "needle tail")]), page("Tasks", [hit])]);
    await vi.waitFor(() => expect(shown("lvl1")).toBe(true));
    expect(shown("lvl2")).toBe(false);
    openInPageFind(); setInPageFindQuery("needle");
    await vi.waitFor(() => expect(notSearched()).toBe(true));
    expect(count()).toEqual(["tail"]);
    toggle("lvl1");
    await vi.waitFor(() => expect(count()).toEqual(["tail", "lvl2"]));
    await vi.waitFor(() => expect(note()).not.toMatch(/not searched yet/));
    expect(node("lvl1")!.raw).not.toContain("collapsed");
  });

  it("opens the page's outline only, not the same block folded in Linked References", async () => {
    const twice = folded("f", "folded", [block("o", "needle outline")]);
    await mount([page("Host", [twice])], "Host", [{ page: "Host", kind: "page", blocks: [twice] }]);
    const reference = () => document.querySelector<HTMLElement>('[data-inpage-find-references] .ls-block[data-block-id="f"]');
    await vi.waitFor(() => expect(reference()).not.toBeNull());
    if (reference()!.querySelector('[data-block-id="o"]')) reference()!.querySelector<HTMLElement>(":scope > .block-main .collapse-toggle")!.click();
    await vi.waitFor(() => expect(reference()!.querySelector('[data-block-id="o"]')).toBeNull());
    openInPageFind(); setInPageFindQuery("needle");
    await stepTo("o");
    expect(document.querySelector('.page-blocks [data-block-id="o"]')).not.toBeNull();
    expect(reference()!.querySelector('[data-block-id="o"]')).toBeNull();
  });

  it("opens Org folds the same way", async () => {
    await mount([page("P", [
      block("o", "org parent\n:PROPERTIES:\n:collapsed: true\n:END:", [block("ok", "needle org")]),
      block("o2", "needle tail"),
    ], { format: "org" })]);
    openInPageFind(); setInPageFindQuery("needle");
    await stepTo("ok");
    expect(shown("ok")).toBe(true);
    await stepTo("o2");
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect(shown("ok")).toBe(false);
    expect(node("o")!.raw).toContain(":collapsed: true");
  });

  it("opens a read-only page's fold in the view only", async () => {
    await mount([{ ...nested(), read_only: true }]);
    openInPageFind(); setInPageFindQuery("needle");
    await stepTo("m4");
    await stepTo("m1");
    expect(shown("m1")).toBe(true);
    closeInPageFind({ restoreFocus: false });
    await frames();
    // m1 was the stop: its branch stays.
    expect([shown("m1"), shown("m4")]).toEqual([true, false]);
  });

  it("names a query or embed inside a folded block as not searched", async () => {
    const host = await mount([page("P", [folded("f", "folded", [block("e", "{{embed [[Other]]}}"), block("q", "{{query (task TODO)}}")])])]);
    openInPageFind(); setInPageFindQuery("needle");
    await frames();
    expect(host.querySelector('.inpage-find-bar [role="status"]')?.textContent).toMatch(/2\b.*not searched yet/);
  });

  it("folds again in a split pane, a sidebar page card and a sidebar block card", async () => {
    const other = page("Other", [folded("o", "other", [block("o1", "needle other")])]);
    const card = page("Card", [block("root", "card root", [folded("cf", "card", [block("c1", "needle card")])])]);
    const pageCard = page("PageCard", [folded("pf", "page card", [block("p1", "needle page card")])]);
    await mount([nested(), other, card, pageCard]);
    ensurePageLoaded(other); ensurePageLoaded(card); ensurePageLoaded(pageCard);
    restorePaneLayout({ kind: "split", dir: "row", ratio: 0.5, children: [{ kind: "pane", paneId: "main" }, { kind: "pane", paneId: "pane-2" }] },
      new Map([["main", snapshot("P")], ["pane-2", snapshot("Other")]]), "main");
    const second = document.createElement("div"); second.dataset.paneId = layoutPaneIds()[1]; document.body.append(second);
    const side = document.createElement("div"); document.body.append(side);
    const disposeSecond = render(() => <PaneContext.Provider value={{ paneId: layoutPaneIds()[1], router: paneRouter(layoutPaneIds()[1]) }}><PageView /></PaneContext.Provider>, second);
    setRightSidebar([{ kind: "block", uuid: "root", page: "Card", pageKind: "page" }, { kind: "page", name: "PageCard", pageKind: "page" }]);
    setRightSidebarOpen(true);
    const disposeSide = render(() => <RightSidebar />, side);
    try {
      await vi.waitFor(() => expect(side.querySelector('[data-block-id="cf"]')).not.toBeNull());
      openInPageFind(); setInPageFindQuery("needle");
      for (const id of ["o1", "c1", "p1", "m4"]) await stepTo(id);
      expect([shown("o1"), shown("c1"), shown("p1"), shown("m4")]).toEqual([true, true, true, true]);
      closeInPageFind({ restoreFocus: false });
      await frames();
      expect([shown("o1"), shown("c1"), shown("p1"), shown("m4")]).toEqual([false, false, false, true]);
    } finally { disposeSide(); disposeSecond(); setRightSidebar([]); resetPaneLayoutToSingle(); }
  });

  for (const place of ["zoom", "sidebar card"] as const) for (const onPage of [false, true]) {
    it(`opens the folded top block of a ${place} there only, and folds it again (folded on its page: ${onPage})`, async () => {
      const kids = [block("kid", "needle kid")];
      const pages = [page("P", [onPage ? folded("r", "root", kids) : block("r", "root", kids), block("tail", "needle tail")])];
      const host = await mount(pages);
      const side = document.createElement("div"); document.body.append(side);
      const disposeSide = render(() => <RightSidebar />, side);
      try {
        setRightSidebar([{ kind: "block", uuid: "r", page: "P", pageKind: "page" }, { kind: "block", uuid: "r", page: "P", pageKind: "page" }]);
        setRightSidebarOpen(true);
        if (place === "zoom") mainPaneRouter.replaceActiveRoute({ kind: "page", name: "P", pageKind: "page", block: "r" });
        await frames();
        const cards = [...side.querySelectorAll<HTMLElement>(".rs-item")];
        const at = place === "zoom" ? host.querySelector<HTMLElement>(".zoomed-page")! : cards[0];
        const other = place === "zoom" ? cards[0] : cards[1];
        const arrow = (el: HTMLElement) => el.querySelector<HTMLElement>('[data-block-id="r"] .collapse-toggle')!.click();
        const open = (el: HTMLElement) => !!el.querySelector('.ls-block[data-block-id="kid"]');
        const raw = node("r")!.raw;
        arrow(at); arrow(other); await frames();
        expect([open(at), open(other)]).toEqual([false, false]);
        openInPageFind(); setInPageFindQuery("needle");
        const surface = at.closest<HTMLElement>("[data-sidebar-surface]")?.dataset.sidebarSurface ?? "main";
        for (let i = 0; i < 20; i++) {
          const m = inPageFindMatches()[inPageFindActiveIndex()];
          if (m?.blockId === "kid" && m.scopeId === surface) break;
          stepInPageFind(1);
        }
        await frames();
        expect([open(at), open(other)]).toEqual([true, false]);
        closeInPageFind({ restoreFocus: false }); await frames();
        expect(open(at)).toBe(true); // the match stopped on stays shown
        arrow(at); await frames();
        expect(open(at)).toBe(false);
        expect([node("r")!.raw, isDirty("P")]).toEqual([raw, false]);
      } finally { disposeSide(); setRightSidebar([]); setRightSidebarOpen(false); }
    });
  }

  it("does not count what a query result folded to its title hides, until it is opened (GH #1135)", async () => {
    setGraphMeta({ ...GRAPH_CONFIG_DEFAULTS, block_title_collapse: true } as GraphMeta);
    const hit = block("hit", "TODO needle title\nneedle body");
    backendReadsQueries({ "(task TODO)": { form: "(task TODO)", opts: "" } });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([{ page: "Tasks", kind: "page", blocks: [hit] }]) });
    try {
      await mount([page("Host", [block("q", "{{query (task TODO)}}")]), page("Tasks", [hit])]);
      await vi.waitFor(() => expect(shown("hit")).toBe(true));
      openInPageFind(); setInPageFindQuery("needle");
      await vi.waitFor(() => expect(count()).toEqual(["hit", "hit"]));
      toggle("hit");
      await vi.waitFor(() => expect(count()).toEqual(["hit"]));
      toggle("hit");
      await vi.waitFor(() => expect(count()).toEqual(["hit", "hit"]));
    } finally { setGraphMeta(null); }
  });

  const embedHost = (hostRaw: string, extra: BlockDto[] = []) => {
    const source = block("src", "embedded source", [folded("inner", "inner", [block("deep", "needle deep")])]);
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids =>
      ids.map(id => id === "src" ? { page: "Src", kind: "page" as const, blocks: [{ ...source, children: [] }] } : null));
    return [page("Host", [block("host", hostRaw), ...extra]), page("Src", [source])];
  };

  it("does not count or replace what a folded embed hides, and names it", async () => {
    await mount(embedHost("{{embed ((src))}}\ncollapsed:: true", [block("tail", "needle tail")]));
    await vi.waitFor(() => expect(shown("src")).toBe(true));
    openInPageFind(); setInPageFindQuery("needle");
    await vi.waitFor(() => expect(notSearched()).toBe(true));
    expect(replaceAllInPageFindMatches("pin")).toEqual({ replaced: 1, skipped: 0 });
    expect([node("deep")!.raw, node("tail")!.raw]).toEqual(["needle deep", "pin tail"]);
  });

  it("keeps the folds above the embed that draws the match stopped on", async () => {
    const drawn = block("src", "embedded source", [block("deep", "needle deep")]);
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids =>
      ids.map(id => id === "src" ? { page: "Src", kind: "page" as const, blocks: [{ ...drawn, children: [] }] } : null));
    await mount([page("Host", [folded("p", "parent", [block("m", "needle one"), block("e", "{{embed ((src))}}")])]), page("Src", [drawn])]);
    openInPageFind(); setInPageFindQuery("needle");
    await stepTo("m");
    await vi.waitFor(() => expect(inPageFindMatches().map(m => m.blockId)).toContain("deep"));
    await stepTo("deep");
    expect(shown("deep")).toBe(true);
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect(shown("deep")).toBe(true);
  });

  const editorKind = (id: string) => {
    const row = document.querySelector<HTMLElement>(`.ls-block[data-block-id="${id}"]`);
    return row ? maybeEditorIn(row)?.kind : undefined;
  };

  it("does not fold over the open editor", async () => {
    await mount([nested()]);
    openInPageFind(); setInPageFindQuery("needle");
    for (const id of ["m1", "m4", "m5"]) await stepTo(id);
    startEditing("m1", 0);
    await vi.waitFor(() => expect(editorKind("m1")).toBe("cm6"));
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect(editorKind("m1")).toBe("cm6");
    expect([shown("m1"), shown("m4"), shown("m5")]).toEqual([true, false, true]);
  });

  it("does not fold over the editor open inside an embed", async () => {
    const source = block("src", "embedded source", [block("deep", "embedded text")]);
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids =>
      ids.map(id => id === "src" ? { page: "Src", kind: "page" as const, blocks: [{ ...source, children: [] }] } : null));
    await mount([page("Host", [folded("p", "parent", [block("m", "needle one"), block("e", "{{embed ((src))}}")]),
      folded("d", "delta", [block("m4", "needle four")])]), page("Src", [source])]);
    openInPageFind(); setInPageFindQuery("needle");
    for (const id of ["m", "m4"]) await stepTo(id);
    await vi.waitFor(() => expect(shown("deep")).toBe(true));
    // Click the embed's row: only that copy edits.
    const wrapper = document.querySelector<HTMLElement>('.ls-block[data-block-id="deep"] > .block-main .block-content-wrapper')!;
    for (const type of ["mousedown", "mouseup"]) wrapper.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0 }));
    await vi.waitFor(() => expect(editorKind("deep")).toBe("cm6"));
    closeInPageFind({ restoreFocus: false });
    await frames();
    // Nothing but the editor holds "p": the match stopped on is elsewhere.
    expect(editorKind("deep")).toBe("cm6");
  });

  it("folds a block again that was selected before Find opened it", async () => {
    await mount([nested()]);
    selectBlock("a");
    openInPageFind(); setInPageFindQuery("needle");
    for (const id of ["m1", "m4"]) await stepTo(id);
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect([shown("b"), shown("m1")]).toEqual([false, false]);
  });

  it("does not replace a row an embedded table's filter leaves out", async () => {
    const source = block("src", "points\ntine.view:: table\ntine.fields:: points=number\ntine.filter:: points > 2", [
      block("low", "needle low\npoints:: 1"), block("high", "high\npoints:: 5")]);
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids =>
      ids.map(id => id === "src" ? { page: "Src", kind: "page" as const, blocks: [{ ...source, children: [] }] } : null));
    await mount([page("Host", [block("host", "{{embed ((src))}}\ncollapsed:: true"), block("tail", "needle tail")]), page("Src", [source])]);
    await vi.waitFor(() => expect(shown("src")).toBe(true));
    openInPageFind(); setInPageFindQuery("needle");
    await frames();
    expect(replaceAllInPageFindMatches("pin")).toEqual({ replaced: 1, skipped: 0 });
    expect([node("low")!.raw, node("tail")!.raw]).toEqual(["needle low\npoints:: 1", "pin tail"]);
  });

  it("does not replace what only a fold in Linked References keeps", async () => {
    const hit = block("hit", "TODO [[Host]] needle", [block("kid", "needle kid")]);
    backendReadsQueries({ "(task TODO)": { form: "(task TODO)", opts: "", view: { view: "table" } } });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([{ page: "Tasks", kind: "page", blocks: [hit] }]) });
    await mount([page("Host", [block("q", "{{query (task TODO)}}"), block("tail", "needle tail")]), page("Tasks", [hit])], "Host",
      [{ page: "Tasks", kind: "page", blocks: [hit] }]);
    const reference = () => document.querySelector<HTMLElement>('[data-inpage-find-references] .ls-block[data-block-id="hit"]');
    await vi.waitFor(() => expect(reference()).not.toBeNull());
    await vi.waitFor(() => expect(document.querySelector('.sheet-title-cell[data-block-id="hit"]')).not.toBeNull());
    reference()!.querySelector<HTMLElement>(":scope > .block-main .collapse-toggle")!.click();
    await frames();
    openInPageFind(); setInPageFindQuery("needle");
    await frames();
    replaceAllInPageFindMatches("pin");
    expect(node("kid")!.raw).toBe("needle kid");
  });

  it("does not fold over selected blocks", async () => {
    await mount([nested()]);
    openInPageFind(); setInPageFindQuery("needle");
    for (const id of ["m4", "m5"]) await stepTo(id);
    selectBlock("m4");
    await frames();
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect(shown("m4")).toBe(true);
  });
});
