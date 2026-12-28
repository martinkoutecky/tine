import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  adjustPaneSize,
  closeLayoutPane,
  closePane,
  focusPane,
  openRouteInOtherPane,
  openPdf,
  openPdfNotes,
  layoutPaneIds,
  layoutRoot,
  focusedPaneId,
  focusedRouter,
  moveActiveTabToPane,
  moveTabToSplitPane,
  paneRouter,
  resetPaneLayoutToSingle,
  restorePaneLayout,
  setFocusedPaneId,
  splitLayoutNode,
  splitPane,
  splitRootAtEdge,
  togglePaneMaximize,
  visibleLayoutNode,
  type LayoutNode,
} from "./panes";
import { hasSelection, selectBlock, cellSel } from "../actions";
import { setDoc } from "../document/model";
import { setCellSel } from "../sheet/selection";
import type { PaneSnapshot } from "./router";
import { clearRecent, recentPages } from "../ui";
import { journalTitle } from "../journal";
import { exitPaneSelect, rememberBlockSelectionForPaneReturn } from "../actions/paneSelect";
import { pdfNavigationIntent, resetPdfNavigationForTest } from "./pdfNavigation";
import { invalidateBinding } from "../binding";
import { takeExternalPdfSource } from "../pdf/externalPdfSource";

const pageSnapshot = (name: string): PaneSnapshot => ({
  tabs: [{ history: [{ kind: "page", name, pageKind: "page" }], pos: 0, pinned: false }],
  activeIndex: 0,
});

const journalsSnapshot = (): PaneSnapshot => ({
  tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }],
  activeIndex: 0,
});

beforeEach(() => {
  resetPdfNavigationForTest();
  clearRecent();
  exitPaneSelect();
  resetPaneLayoutToSingle(journalsSnapshot());
  paneRouter("main").setScrollerElement(null);
});

it("an explicit outside link reauthorizes a restored reader in its existing tab", () => {
  const filename = "file:///tmp/outside.pdf";
  const first = openPdf(filename, "Outside")!;
  const reader = layoutPaneIds().find(id => paneRouter(id).route().kind === "pdf")!;
  paneRouter(reader).updateActivePdfViewState({ page: 2, scale: 1.75 });
  const before = paneRouter(reader).tabs().length;
  const read = async () => new Uint8Array([1]);
  const reopened = openPdf(filename, "Outside", undefined, undefined, { externalRead: read })!;
  expect(reopened.viewId).not.toBe(first.viewId);
  expect(reopened).toMatchObject({ filename, page: 2, scale: 1.75 });
  expect(paneRouter(reader).tabs()).toHaveLength(before);
  expect(takeExternalPdfSource(reopened.viewId, filename)).toBeTypeOf("function");
  expect(takeExternalPdfSource(reopened.viewId, filename)).toBeUndefined();
});

it("GH #499 splitting C right preserves the A/B row above it", () => {
  const leaf = (paneId: string): LayoutNode => ({ kind: "pane", paneId });
  const top: LayoutNode = { kind: "split", dir: "row", ratio: 0.3, children: [leaf("A"), leaf("B")] };
  const root: LayoutNode = { kind: "split", dir: "col", ratio: 0.6, children: [top, leaf("C")] };
  const result = splitLayoutNode(root, "C", "row", "D");
  expect(result).toEqual({ ...root, children: [top, { kind: "split", dir: "row", ratio: 0.5, children: [leaf("C"), leaf("D")] }] });
  const b = splitPane("main", "row")!;
  const c = splitRootAtEdge("bottom", "main")!;
  const before = layoutRoot();
  const d = splitPane(c, "row")!;
  expect(layoutRoot()).toEqual({ ...before, children: [before.kind === "split" ? before.children[0] : before, {
    kind: "split", dir: "row", ratio: 0.5, children: [leaf(c), leaf(d)],
  }] });
  expect(layoutPaneIds()).toEqual(["main", b, c, d]);
});

describe("PDF workspace routes", () => {
  it("opens a PDF in a companion tab and preserves its position on a plain reopen", () => {
    const route = openPdf("paper.pdf", "Paper")!;
    const readerId = layoutPaneIds().find((id) => paneRouter(id).route().kind === "pdf")!;
    expect(readerId).toBeTruthy();
    expect(paneRouter(readerId).route()).toMatchObject({ kind: "pdf", filename: "paper.pdf" });
    paneRouter(readerId).updateActivePdfViewState({ page: 7, scale: 1.75 });
    const serial = pdfNavigationIntent(route.viewId)()?.serial;

    openPdf("paper.pdf", "Paper");
    expect(paneRouter(readerId).route()).toMatchObject({ page: 7, scale: 1.75 });
    expect(pdfNavigationIntent(route.viewId)()?.serial).toBe(serial);
    expect(layoutPaneIds()).toHaveLength(2);

    openPdf("paper.pdf", "Paper", 3);
    expect(paneRouter(readerId).route()).toMatchObject({ page: 3 });
    expect(pdfNavigationIntent(route.viewId)()?.serial).not.toBe(serial);
  });

  it("opens another view of an open PDF beside it, at the source's page and zoom", () => {
    const first = openPdf("paper.pdf", "Paper")!;
    const readerId = layoutPaneIds().find((id) => paneRouter(id).route().kind === "pdf")!;
    const second = openPdf("paper.pdf", "Paper", 4, undefined, { anotherView: true, sourcePaneId: readerId, scale: 1.5 })!;
    expect(second).toMatchObject({ kind: "pdf", filename: "paper.pdf", page: 4, scale: 1.5 });
    expect(second.viewId).not.toBe(first.viewId);
    const besideId = layoutPaneIds().find((id) => id !== readerId && paneRouter(id).route().kind === "pdf")!;
    expect(paneRouter(besideId).route()).toMatchObject({ viewId: second.viewId });
    expect(paneRouter(readerId).route()).toMatchObject({ viewId: first.viewId });
    expect(focusedPaneId()).toBe(besideId);
    // A plain open still reuses a view rather than adding a third.
    expect([first.viewId, second.viewId]).toContain(openPdf("paper.pdf", "Paper")!.viewId);
    expect(layoutPaneIds().flatMap((id) => paneRouter(id).tabs())
      .filter((tab) => tab.history[tab.pos]?.kind === "pdf")).toHaveLength(2);
  });

  it("reuses an existing companion Notes tab", () => {
    const route = openPdf("paper.pdf", "Paper")!;
    const readerId = layoutPaneIds().find((id) => paneRouter(id).route().kind === "pdf")!;
    const notesId = openPdfNotes(readerId, "hls__paper.pdf")!;
    const tabsBefore = paneRouter(notesId).tabs().length;
    paneRouter(notesId).openRoute({ kind: "journals" });
    openPdfNotes(readerId, "hls__paper.pdf");
    expect(paneRouter(notesId).tabs()).toHaveLength(tabsBefore);
    expect(paneRouter(notesId).route()).toMatchObject({ kind: "page", name: "hls__paper.pdf" });
    expect(route.kind).toBe("pdf");
  });
});

function setJournalFeed(entries: { name: string; blockId?: string }[]) {
  setDoc({
    byId: Object.fromEntries(entries.flatMap(({ name, blockId }) => blockId ? [[blockId, {
      id: blockId, raw: "Journal block", collapsed: false, parent: null, page: name, children: [], ...blockNow(),
    }]] : [])),
    pages: entries.map(({ name, blockId }) => ({
      name, kind: "journal" as const, title: name, preBlock: null,
      roots: blockId ? [blockId] : [], format: "md" as const, readOnly: false, guide: false, ...pageNow(),
    })),
    feed: entries.map(({ name }) => name),
    loaded: true,
  });
}

describe("pane layout mutations", () => {
  it("maximizes transiently and restores the exact split tree", () => {
    const other = splitPane("main", "row")!;
    const original = layoutRoot();
    expect(togglePaneMaximize(other)).toBe(true);
    expect(visibleLayoutNode()).toEqual({ kind: "pane", paneId: other });
    expect(layoutRoot()).toEqual(original);
    expect(togglePaneMaximize(other)).toBe(true);
    expect(visibleLayoutNode()).toEqual(original);
  });

  it("drops a transient maximize when its graph binding is retired", () => {
    const other = splitPane("main", "row")!;
    expect(togglePaneMaximize(other)).toBe(true);
    invalidateBinding();
    expect(visibleLayoutNode()).toEqual(layoutRoot());
  });

  it("grows and shrinks the focused branch at the nearest matching split", () => {
    const other = splitPane("main", "row")!;
    expect(adjustPaneSize(other, "height", true)).toBe(false);
    expect(adjustPaneSize(other, "width", true)).toBe(true);
    expect(layoutRoot()).toMatchObject({ kind: "split", ratio: 0.45 });
    expect(adjustPaneSize(other, "width", false)).toBe(true);
    expect(layoutRoot()).toMatchObject({ kind: "split", ratio: 0.5 });
  });
  it("redirects a journals split to the selected feed day's plain, unpinned page", () => {
    setJournalFeed([{ name: "Selected journal day", blockId: "selected-feed-block" }]);
    resetPaneLayoutToSingle({
      tabs: [{
        history: [
          { kind: "page", name: "Different journal day", pageKind: "journal", block: "old-zoomed-block" },
          { kind: "journals" },
        ],
        pos: 1,
        pinned: true,
      }],
      activeIndex: 0,
    });
    rememberBlockSelectionForPaneReturn("selected-feed-block");

    const split = splitPane("main", "row")!;
    const tab = paneRouter(split).snapshot().tabs[0];

    expect(tab).toEqual({
      history: [{ kind: "page", name: "Selected journal day", pageKind: "journal" }],
      pos: 0,
      pinned: false,
    });
  });

  it("falls back to today's visible journal, then the first visible feed day", () => {
    const today = journalTitle(new Date());
    setJournalFeed([{ name: "Older journal day" }, { name: today }]);
    resetPaneLayoutToSingle({
      tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: true }],
      activeIndex: 0,
    });

    const todaySplit = splitPane("main", "row")!;
    expect(paneRouter(todaySplit).snapshot().tabs[0]).toEqual({
      history: [{ kind: "page", name: today, pageKind: "journal" }],
      pos: 0,
      pinned: false,
    });

    resetPaneLayoutToSingle({
      tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }],
      activeIndex: 0,
    });
    setJournalFeed([{ name: "First visible feed day" }]);

    const firstVisibleSplit = splitPane("main", "row")!;
    expect(paneRouter(firstVisibleSplit).snapshot().tabs[0]).toEqual({
      history: [{ kind: "page", name: "First visible feed day", pageKind: "journal" }],
      pos: 0,
      pinned: false,
    });
  });

  it("keeps a non-journals split as an exact mirror", () => {
    const history = [
      { kind: "page" as const, name: "Source", pageKind: "page" as const },
      { kind: "page" as const, name: "Zoomed", pageKind: "page" as const, block: "zoomed-block" },
    ];
    resetPaneLayoutToSingle({
      tabs: [{ history, pos: 1, pinned: true }],
      activeIndex: 0,
    });

    const split = splitPane("main", "row")!;

    expect(paneRouter(split).snapshot().tabs[0]).toEqual({ history, pos: 1, pinned: true });
  });

  it("promotes the route exposed by creating and focusing a split, but not a background split", () => {
    resetPaneLayoutToSingle(pageSnapshot("Left"));
    clearRecent();

    const background = splitPane("main", "row", {
      focusNew: false,
      snapshot: pageSnapshot("Background"),
    })!;
    expect(focusedPaneId()).toBe("main");
    expect(recentPages()).toEqual([]);

    const foreground = splitPane(background, "col", {
      snapshot: pageSnapshot("Foreground"),
    })!;
    expect(focusedPaneId()).toBe(foreground);
    expect(recentPages().map((item) => item.name)).toEqual(["Foreground"]);
  });

  it("promotes the sibling route exposed by closing the focused pane only", () => {
    resetPaneLayoutToSingle(pageSnapshot("Left"));
    const right = splitPane("main", "row", {
      focusNew: false,
      snapshot: pageSnapshot("Right"),
    })!;

    focusPane(right);
    clearRecent();
    expect(closePane(right)).toBe(true);
    expect(focusedPaneId()).toBe("main");
    expect(recentPages().map((item) => item.name)).toEqual(["Left"]);

    const background = splitPane("main", "row", {
      focusNew: false,
      snapshot: pageSnapshot("Background"),
    })!;
    clearRecent();
    expect(closePane(background)).toBe(true);
    expect(focusedPaneId()).toBe("main");
    expect(recentPages()).toEqual([]);
  });

  it("promotes the moved route when a real tab move creates and focuses a split", () => {
    resetPaneLayoutToSingle({
      tabs: [
        { history: [{ kind: "page", name: "Moved", pageKind: "page" }], pos: 0, pinned: false },
        { history: [{ kind: "page", name: "Spare", pageKind: "page" }], pos: 0, pinned: false },
      ],
      activeIndex: 0,
    });
    const movedId = paneRouter("main").activeId();
    clearRecent();

    const target = moveTabToSplitPane("main", movedId, "main", "right");

    expect(target).not.toBeNull();
    expect(focusedPaneId()).toBe(target);
    expect(paneRouter(target!).route()).toEqual({ kind: "page", name: "Moved", pageKind: "page" });
    expect(recentPages().map((item) => item.name)).toEqual(["Moved"]);
  });

  it("clears a sheet selection when focus moves to another pane", () => {
    splitPane("main", "row");
    focusPane("main");
    setCellSel({ gridId: "sheet", surfaceId: "main", row: 0, col: 0 });
    focusPane(layoutPaneIds().find((id) => id !== "main")!);
    expect(cellSel()).toBeNull();
  });
  it("splits a leaf into a binary split", () => {
    const root: LayoutNode = { kind: "pane", paneId: "main" };

    expect(splitLayoutNode(root, "main", "row", "pane-2")).toEqual({
      kind: "split",
      dir: "row",
      ratio: 0.5,
      children: [
        { kind: "pane", paneId: "main" },
        { kind: "pane", paneId: "pane-2" },
      ],
    });
  });

  it("closes a pane by collapsing its parent split", () => {
    const root: LayoutNode = {
      kind: "split",
      dir: "col",
      ratio: 0.5,
      children: [
        { kind: "pane", paneId: "main" },
        { kind: "pane", paneId: "pane-2" },
      ],
    };

    expect(closeLayoutPane(root, "pane-2")).toEqual({
      node: { kind: "pane", paneId: "main" },
      focusedPaneId: "main",
      closed: true,
    });
  });

  it("does not close the last remaining pane", () => {
    const root: LayoutNode = { kind: "pane", paneId: "main" };

    expect(closeLayoutPane(root, "main")).toEqual({
      node: root,
      focusedPaneId: "main",
      closed: false,
    });
  });

  it("closing the last tab of a page pane closes that pane", async () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const newPaneId = splitPane("main", "row")!;

    await paneRouter(newPaneId).closeTab(paneRouter(newPaneId).activeId());

    expect(layoutPaneIds(layoutRoot())).toEqual(["main"]);
  });

  it("the feed pane keeps its last tab", async () => {
    resetPaneLayoutToSingle(journalsSnapshot());

    await paneRouter("main").closeTab(paneRouter("main").activeId());

    expect(layoutPaneIds(layoutRoot())).toEqual(["main"]);
    expect(paneRouter("main").tabs()).toHaveLength(1);
  });

  it("adopts the active tab into another pane preserving history, pin, and scroll", () => {
    resetPaneLayoutToSingle({
      tabs: [
        {
          history: [
            { kind: "page", name: "One", pageKind: "page" },
            { kind: "page", name: "Two", pageKind: "page" },
          ],
          pos: 1,
          pinned: true,
        },
        { history: [{ kind: "page", name: "Spare", pageKind: "page" }], pos: 0, pinned: false },
      ],
      activeIndex: 0,
    });
    const target = splitPane("main", "row")!;
    const scroller = { scrollTop: 0, scrollHeight: 1000, clientHeight: 500, isConnected: true } as HTMLElement;
    paneRouter("main").setScrollerElement(scroller);
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { callback(0); return 1; });
    try {
      paneRouter("main").restoreScrollFor(paneRouter("main").route());
    } finally {
      vi.unstubAllGlobals();
    }
    scroller.scrollTop = 73;

    expect(moveActiveTabToPane("main", target)).toBe(true);

    const snap = paneRouter(target).snapshot();
    const adopted = snap.tabs[snap.activeIndex];
    expect(adopted).toMatchObject({
      history: [
        { kind: "page", name: "One", pageKind: "page" },
        { kind: "page", name: "Two", pageKind: "page" },
      ],
      pos: 1,
      pinned: true,
    });
    expect(snap.scrolls?.[snap.activeIndex]).toBe(73);
  });

  it("adopts an empty query route without changing its identity/source or the intended focus", () => {
    resetPaneLayoutToSingle({
      tabs: [{ history: [{ kind: "query", id: "query-empty-adopt", sourceKind: "search", source: "", presentation: "search" }], pos: 0, pinned: false }],
      activeIndex: 0,
    });
    const target = splitPane("main", "row", { focusNew: false })!;
    focusPane("main");
    expect(moveActiveTabToPane("main", target)).toBe(true);
    expect(paneRouter(target).route()).toEqual({ kind: "query", id: "query-empty-adopt", sourceKind: "search", source: "", presentation: "search" });
    expect(focusedPaneId()).toBe(target);
  });

  it("moving the last page tab out closes the emptied pane", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const target = splitPane("main", "row")!;

    expect(moveActiveTabToPane("main", target)).toBe(true);

    expect(layoutPaneIds(layoutRoot())).toEqual([target]);
    expect(focusedPaneId()).toBe(target);
  });

  it("does not move the feed pane's last journals tab", () => {
    resetPaneLayoutToSingle(journalsSnapshot());
    const target = splitPane("main", "row")!;

    expect(moveActiveTabToPane("main", target)).toBe(false);

    expect(layoutPaneIds(layoutRoot())).toEqual(["main", target]);
    expect(paneRouter("main").route()).toEqual({ kind: "journals" });
  });

  it("clears block selection when focus moves to another pane", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const target = splitPane("main", "row")!;
    focusPane("main");
    selectBlock("selected-block");

    focusPane(target);

    expect(hasSelection()).toBe(false);
  });
});

describe("openRouteInOtherPane", () => {
  it("a freshly-created pane ends with a SINGLE tab (target replaces the split duplicate)", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));

    const target = openRouteInOtherPane({ kind: "page", name: "Dest", pageKind: "page" }, "main");

    expect(target).not.toBeNull();
    const tabs = paneRouter(target!).tabs();
    expect(tabs).toHaveLength(1);
    expect(tabs[0].history[tabs[0].pos]).toMatchObject({ kind: "page", name: "Dest" });
    // Back-history keeps the source context (the duplicated entry).
    expect(tabs[0].history.length).toBeGreaterThan(1);
    expect(focusedPaneId()).toBe("main");
  });

  it("an EXISTING other pane gets the route as a new foreground tab", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const other = splitPane("main", "row", { focusNew: false })!;
    const before = paneRouter(other).tabs().length;

    openRouteInOtherPane({ kind: "page", name: "Dest", pageKind: "page" }, "main");

    expect(paneRouter(other).tabs().length).toBe(before + 1);
  });
});

// Master 4fdb9253b (GH #285 follow-up): every focus route, including the
// session/history adapters that call setFocusedPaneId directly, reveals the pane
// it focuses; a hidden pane never becomes the logical target under a maximize.
describe("pane maximize at the focus-state boundary", () => {
  it("restores the full layout when a hidden pane is focused through setFocusedPaneId", () => {
    resetPaneLayoutToSingle(pageSnapshot("Source"));
    const right = splitPane("main", "row")!;
    focusPane("main");
    expect(togglePaneMaximize("main")).toBe(true);
    expect(visibleLayoutNode()).toEqual({ kind: "pane", paneId: "main" });

    setFocusedPaneId(right);

    expect(visibleLayoutNode()).toEqual(layoutRoot());
    expect(focusedPaneId()).toBe(right);
  });
});

describe("legacy pdf pane id handling", () => {
  it("falls back to the window's first pane when focusedPaneId is an unmounted legacy pdf id", () => {
    resetPaneLayoutToSingle(pageSnapshot("Main"));
    const first = splitPane("main", "row", { position: "before" })!;
    expect(layoutPaneIds()).toEqual([first, "main"]);

    setFocusedPaneId("pdf");

    expect(focusedRouter().paneId).toBe(first);
  });

  it("uses a mounted pane whose id is literally pdf as an ordinary pane", () => {
    const ok = restorePaneLayout(
      { kind: "split", dir: "row", ratio: 0.5, children: [{ kind: "pane", paneId: "main" }, { kind: "pane", paneId: "pdf" }] },
      new Map([["main", pageSnapshot("Main")], ["pdf", pageSnapshot("Notes")]]),
      "pdf",
    );
    expect(ok).toBe(true);
    expect(focusedRouter().paneId).toBe("pdf");
    expect(focusedRouter().route()).toMatchObject({ kind: "page", name: "Notes" });
  });
});
