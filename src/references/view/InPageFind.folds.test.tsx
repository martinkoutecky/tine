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
import type { BlockDto, PageRead } from "../../types";
import { InPageFind } from "./InPageFind";
import { PageView } from "../../render/Page";
import { layoutPaneIds, resetPaneLayoutToSingle, restorePaneLayout } from "../../navigation/panes";
import { PaneContext } from "../../navigation/paneContext";
import { paneRouter } from "../../navigation";
import type { PaneSnapshot } from "../../navigation/router";
import { RightSidebar } from "../../shell/RightSidebar";
import { setRightSidebar, setRightSidebarOpen } from "../../ui";
import { backendReadsQueries, blockRunResult } from "../../tests/queryReadingsTestkit";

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

async function mount(pages: PageRead[], name = pages[0].name) {
  Range.prototype.getClientRects = vi.fn(() => [] as unknown as DOMRectList);
  HTMLElement.prototype.scrollIntoView = vi.fn();
  vi.spyOn(backend(), "getPage").mockImplementation(async n => pages.find(p => p.name === n) ?? null);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => pages.find(p => p.id === path) ?? null);
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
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

  it("counts and opens what an embed root's fold hides, then folds it again", async () => {
    const source = block("src", "embedded source", [folded("inner", "inner", [block("deep", "needle deep")])]);
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids =>
      ids.map(id => id === "src" ? { page: "Src", kind: "page" as const, blocks: [{ ...source, children: [] }] } : null));
    await mount([
      page("Host", [block("host", "{{embed ((src))}}\ncollapsed:: true"), block("tail", "needle tail")]),
      page("Src", [source]),
    ]);
    await vi.waitFor(() => expect(shown("src")).toBe(true));
    openInPageFind(); setInPageFindQuery("needle");
    await vi.waitFor(() => expect(inPageFindMatches().map(m => m.blockId)).toEqual(["tail", "deep"]));
    await stepTo("deep");
    expect(shown("deep")).toBe(true);
    expect(inPageFindMatches()).toHaveLength(2);
    await stepTo("tail");
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect([shown("src"), shown("inner")]).toEqual([true, false]);
    expect(node("host")!.raw).toContain("collapsed:: true");
    expect(isDirty("Host") || isDirty("Src")).toBe(false);
  });

  it("opens a folded query result row in that list only, and the count holds", async () => {
    const hit = block("hit", "TODO task", [block("lvl1", "one", [block("lvl2", "needle two")])]);
    backendReadsQueries({ "(task TODO)": { form: "(task TODO)", opts: "" } });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([{ page: "Tasks", kind: "page", blocks: [hit] }]) });
    await mount([page("Host", [block("q", "{{query (task TODO)}}")]), page("Tasks", [hit])]);
    await vi.waitFor(() => expect(shown("lvl1")).toBe(true));
    expect(shown("lvl2")).toBe(false);
    openInPageFind(); setInPageFindQuery("needle");
    expect(inPageFindMatches().map(m => m.blockId)).toEqual(["lvl2"]);
    await stepTo("lvl2");
    expect(shown("lvl2")).toBe(true);
    expect(inPageFindMatches()).toHaveLength(1);
    setInPageFindQuery("task");
    await frames();
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect(shown("lvl2")).toBe(false);
    expect(node("lvl1")!.raw).not.toContain("collapsed");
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

  const embedHost = (hostRaw: string, extra: BlockDto[] = []) => {
    const source = block("src", "embedded source", [folded("inner", "inner", [block("deep", "needle deep")])]);
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids =>
      ids.map(id => id === "src" ? { page: "Src", kind: "page" as const, blocks: [{ ...source, children: [] }] } : null));
    return [page("Host", [block("host", hostRaw), ...extra]), page("Src", [source])];
  };

  it("replaces the matches it counts under a fold, without stepping to them", async () => {
    await mount(embedHost("{{embed ((src))}}\ncollapsed:: true", [block("tail", "needle tail")]));
    await vi.waitFor(() => expect(shown("src")).toBe(true));
    openInPageFind(); setInPageFindQuery("needle");
    await vi.waitFor(() => expect(inPageFindMatches()).toHaveLength(2));
    expect(replaceAllInPageFindMatches("pin")).toEqual({ replaced: 2, skipped: 0 });
    expect([node("deep")!.raw, node("tail")!.raw]).toEqual(["pin deep", "pin tail"]);
  });

  it("keeps the folds above the embed that draws the match stopped on", async () => {
    await mount([...embedHost("host", [folded("p", "parent", [block("m", "needle one"), block("e", "{{embed ((src))}}")])])]);
    openInPageFind(); setInPageFindQuery("needle");
    await stepTo("m");
    await vi.waitFor(() => expect(inPageFindMatches().map(m => m.blockId)).toContain("deep"));
    await stepTo("deep");
    expect(shown("deep")).toBe(true);
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect(shown("deep")).toBe(true);
  });

  it("does not fold over the open editor", async () => {
    await mount([nested()]);
    openInPageFind(); setInPageFindQuery("needle");
    for (const id of ["m1", "m4", "m5"]) await stepTo(id);
    startEditing("m1", 0);
    await frames();
    const editor = () => document.querySelector('.ls-block[data-block-id="m1"] textarea, .ls-block[data-block-id="m1"] [data-block-editor]');
    expect(editor()).not.toBeNull();
    closeInPageFind({ restoreFocus: false });
    await frames();
    expect(editor()).not.toBeNull();
    expect([shown("m1"), shown("m4"), shown("m5")]).toEqual([true, false, true]);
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
