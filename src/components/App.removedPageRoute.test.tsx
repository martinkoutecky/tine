import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { backend, type GraphAnswersChange } from "../backend";
import { initParser } from "../render/parse";
import { applyGraphChange, applyGraphChangesBulk } from "../document/external";
import { ensurePageLoaded, resetStore } from "../document/workingSet";
import { focusedPaneId, layoutPaneIds, mainPaneRouter, resetPaneLayoutToSingle, splitPane } from "../navigation";
import type { Route } from "../routeTypes";
import type { PageRead } from "../types";
import "../App"; // The application's removal/navigation handler.
import { tryFreezeGraphRewrite } from "../document/graphRewriteState";
import { replayDeferredExternalReloads } from "../document/deferredReload";

beforeAll(() => initParser());
afterEach(() => { resetStore(); resetPaneLayoutToSingle(); vi.restoreAllMocks(); });

const removed: PageRead = { name: "Removed", title: "Removed", kind: "page", id: "pages/Removed.md", rev: "1",
  pre_block: null, blocks: [{ id: "removed-block", raw: "gone", collapsed: false, children: [] }] };
const publication = (rev: string, pages: string[]): GraphAnswersChange => ({ rev, inventoryChanged: false, blockRefCounts: {},
  summary: { rev, pages, blocks: [], linksTo: [], props: {}, inventoryChanged: false, full: false } });

it("a publication deferred during a rewrite keeps a reader who moved to a same-named file", async () => {
  ensurePageLoaded(removed);
  mainPaneRouter.openPageTarget({ name: "Removed", pageKind: "page", path: removed.id! });
  const read = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
  const release = tryFreezeGraphRewrite();
  try {
    await applyGraphChangesBulk({ changes: [], answers: publication("1", ["removed"]) });
    mainPaneRouter.openPageTarget({ name: "Removed", pageKind: "page", path: "pages/keeper.md" });
  } finally { release?.(); }
  replayDeferredExternalReloads();
  await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Removed", path: "pages/keeper.md" });
});

// Load-freshness review HOLD on c64fb2fad: the removal handler navigated panes from a route snapshot taken before the
// read, so a reader who had already left the removed page was sent back (goBack) onto it.
it("a missing publication target does not navigate a pane that already left it", async () => {
  ensurePageLoaded(removed);
  mainPaneRouter.openPageTarget({ name: "Removed", pageKind: "page" });
  let deliver!: (dto: PageRead | null) => void;
  const read = vi.spyOn(backend(), "getPageByPath").mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }));
  vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  const pending = applyGraphChangesBulk({ changes: [], answers: publication("1", ["removed"]) });
  await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
  mainPaneRouter.openPageTarget({ name: "Elsewhere", pageKind: "page" });
  deliver(null);
  await pending;
  expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Elsewhere" });
});

// Review HOLD on 12bcbeee0: a name-only recheck still sent a reader who had opened another file with the same page name
// back onto the removed file.
it("a missing publication target does not navigate a pane that moved to a same-named file", async () => {
  ensurePageLoaded(removed);
  mainPaneRouter.openPageTarget({ name: "Removed", pageKind: "page", path: "pages/Removed.md" });
  let deliver!: (dto: PageRead | null) => void;
  const read = vi.spyOn(backend(), "getPageByPath").mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }));
  vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  const pending = applyGraphChangesBulk({ changes: [], answers: publication("1", ["removed"]) });
  await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
  mainPaneRouter.openPageTarget({ name: "Removed", pageKind: "page", path: "pages/keeper.md" });
  deliver(null);
  await pending;
  expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Removed", path: "pages/keeper.md" });
});

it("a pane still showing the missing page leaves it", async () => {
  ensurePageLoaded(removed);
  mainPaneRouter.openPageTarget({ name: "Before", pageKind: "page" });
  mainPaneRouter.openPageTarget({ name: "Removed", pageKind: "page" });
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
  vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  await applyGraphChangesBulk({ changes: [], answers: publication("1", ["removed"]) });
  expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Before" });
});

const feed = { kind: "journals" } as const;
const missing = { kind: "page", name: removed.name, pageKind: removed.kind, path: removed.id } as const;
const tab = (history: Route[]) => ({ history, pos: history.length - 1, pinned: false });

for (const event of ["watcher removal", "missing publication"] as const) {
  it.each([
    { placement: "same strip", history: [missing] },
    { placement: "same strip", history: [feed, missing] },
    { placement: "active split", history: [feed, missing] },
    { placement: "background split", history: [missing, feed, missing] },
    { placement: "active split", history: [missing] },
  ])(`${event} leaves the missing page with a feed in the $placement and history $history`, async ({ placement, history }) => {
    ensurePageLoaded(removed);
    const sameStrip = placement === "same strip";
    resetPaneLayoutToSingle({ tabs: [tab(history), ...(sameStrip ? [tab([feed])] : [])], activeIndex: 0 });
    const reader = mainPaneRouter.activeId();
    const other = sameStrip ? null : splitPane("main", "row", {
      focusNew: false,
      snapshot: { tabs: placement === "active split"
        ? [tab([feed])]
        : [tab([{ kind: "all-pages" }]), tab([feed])], activeIndex: 0 },
    });

    if (event === "watcher removal") {
      await applyGraphChange({ name: removed.name, kind: removed.kind, path: removed.id, created: false, removed: true });
    } else {
      vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
      vi.spyOn(backend(), "getPage").mockResolvedValue(null);
      await applyGraphChangesBulk({ changes: [], answers: publication("1", ["removed"]) });
    }

    if (other && history.length === 1) {
      expect(layoutPaneIds()).toEqual([other]);
    } else {
      expect(mainPaneRouter.route()).toEqual(feed);
      expect(mainPaneRouter.activeId()).toBe(reader);
      expect(focusedPaneId()).toBe("main");
      expect(mainPaneRouter.activeTab().pos).toBe(history.length > 1 ? history.length - 2 : 1);
    }
  });
}
