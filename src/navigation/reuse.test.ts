import { beforeEach, expect, it, vi } from "vitest";
import { openJournalsFromClick } from "../journalsNavigation";
import { setNavReuseTabs } from "../navSettings";
import { flushSession, parsePersistedSession, restoreSession, scheduleSessionSave } from "../session";
import type { Route } from "../routeTypes";
import { current, focusedPaneId, layoutPaneIds, open, paneRouter, removePageTargetAcrossPanes, resetPaneLayoutToSingle, splitPane } from ".";
import { installSessionPersistence, tabRoute } from "./router";

const feed = { kind: "journals" } as const;
const page = (name: string) => ({ kind: "page", name, pageKind: "page" } as const);
const source = page("Source");
const target = page("Target");
const tab = (history: Route[], pos = 0) => ({ history, pos, pinned: false });

beforeEach(() => {
  setNavReuseTabs(true);
  resetPaneLayoutToSingle({ tabs: [tab([source])], activeIndex: 0 });
});

it.each(["tab", "background", "pane"] as const)("opens a fresh tab for a %s open even with a matching page", (where) => {
  const main = current();
  const id = where === "pane" ? splitPane("main", "row", {
    focusNew: false, snapshot: { tabs: [tab([source]), tab([target])], activeIndex: 0 },
  })! : "main";
  const router = paneRouter(id);
  if (where !== "pane") router.openInNewTab(target);
  const sourceId = router.activeId();

  open(target, where);

  expect(router.tabs().map(tabRoute)).toEqual([source, target, target]);
  expect(router.activeId()).toBe(where === "background" ? sourceId : router.tabs()[2].id);
  expect(focusedPaneId()).toBe(main.paneId);
});

it("opening a matching page in a background tab schedules one session write without changing focus", () => {
  const router = current();
  router.openInNewTab(target);
  const id = router.activeId();
  const schedule = vi.fn();
  installSessionPersistence({ schedule, flush: flushSession, restore: restoreSession });
  try {
    open(target, "background");
    expect(schedule).toHaveBeenCalledTimes(1);
    expect(router.activeId()).toBe(id);
    expect(router.tabs().map(tabRoute)).toEqual([source, target, target]);
  } finally {
    installSessionPersistence({ schedule: scheduleSessionSave, flush: flushSession, restore: restoreSession });
  }
});

it.each(["here", "background"] as const)("opens the window's existing background Journals feed from %s", (where) => {
  setNavReuseTabs(false);
  const main = current();
  const pane = splitPane(main.paneId, "row", {
    focusNew: false, snapshot: { tabs: [tab([page("Companion")]), tab([feed])], activeIndex: 0 },
  })!;
  if (where === "here") openJournalsFromClick({ button: 0 } as MouseEvent);
  else open(feed, where);
  expect(main.route()).toEqual(source);
  expect(paneRouter(pane).route()).toEqual(feed);
  expect(focusedPaneId()).toBe(pane);
});

it.each([
  { history: [feed, source], pos: 1, step: "goBack" },
  { history: [source, feed], pos: 0, step: "goForward" },
] as const)("$step reveals the incumbent Journals tab without moving the losing cursor", ({ history, pos, step }) => {
  resetPaneLayoutToSingle({ tabs: [tab([...history], pos)], activeIndex: 0 });
  const main = current();
  const pane = splitPane(main.paneId, "row", {
    focusNew: false, snapshot: { tabs: [tab([feed])], activeIndex: 0 },
  })!;

  main[step]();

  expect(focusedPaneId()).toBe(pane);
  expect(main.route()).toEqual(source);
  expect(main.activeTab().history).toEqual(history);
  expect(main.activeTab().pos).toBe(pos);
});

it.each([
  { history: [target, feed, source], pos: 2, step: "goBack" },
  { history: [source, feed, target], pos: 0, step: "goForward" },
] as const)("$step can reach the next page past an already-held feed", ({ history, pos, step }) => {
  resetPaneLayoutToSingle({ tabs: [tab([...history], pos), tab([feed])], activeIndex: 0 });

  current()[step]();

  expect(current().tabs().map(tabRoute)).toEqual([target, feed]);
  expect(current().route()).toEqual(target);
});

it("reuses Journals on route replacement", () => {
  const router = current();
  open(feed, "background");
  const feedId = router.tabs()[1].id;
  router.replaceActiveRoute(feed);
  expect(router.activeId()).toBe(feedId);
  expect(router.tabs().map(tabRoute)).toEqual([source, feed]);
});

it.each([{ prior: undefined }, { prior: target }])("reopens around an already-held feed (previous page: $prior)", async ({ prior }) => {
  const router = current();
  router.openInNewTab(prior ?? feed, true);
  if (prior) router.openRoute(feed);
  await router.closeTab(router.activeId());
  open(feed, "background");
  const feedId = router.tabs()[1].id;
  router.reopenClosedTab();
  expect(router.route()).toEqual(prior ?? feed);
  expect(router.tabs().map(tabRoute)).toEqual(prior ? [source, feed, prior] : [source, feed]);
  expect(router.tabs()[1].id).toBe(feedId);
});

it("closes a reader whose only previous entry is the feed of another pane", async () => {
  open(feed, "here");
  const pdf: Route = { kind: "pdf", filename: "paper.pdf", label: "Paper", viewId: "reader" };
  const reader = splitPane("main", "row", {
    snapshot: { tabs: [tab([feed, pdf], 1)], activeIndex: 0 },
  })!;
  await paneRouter(reader).closePdf();
  expect(layoutPaneIds()).toEqual(["main"]);
  expect(current().route()).toEqual(feed);
});

it.each([true, false])("keeps one feed when deletion exhausts tabs (existing feed: %s)", (existing) => {
  resetPaneLayoutToSingle({ tabs: [tab([target]), tab([target]), ...(existing ? [tab([feed])] : [])], activeIndex: 0 });
  const router = current();
  const winner = router.tabs()[existing ? 2 : 0].id;
  splitPane(router.paneId, "row", { focusNew: false, snapshot: { tabs: [tab([target])], activeIndex: 0 } });

  removePageTargetAcrossPanes(target);

  expect(layoutPaneIds()).toEqual([router.paneId]);
  expect(router.tabs().map(tabRoute)).toEqual([feed]);
  expect(router.activeId()).toBe(winner);
});

it("restores only one feed from a layout-free session", () => {
  const restored = parsePersistedSession(JSON.stringify({
    tabs: [tab([feed]), tab([target, feed], 1)], activeIndex: 1,
  }))?.snapshots.get("main");
  expect(restored?.tabs.map((tab) => tab.history[tab.pos])).toEqual([feed, target]);
});

const retainedRoutes: Route[] = [
  { kind: "query", id: "draft", sourceKind: "search", source: "pages tagged working draft", presentation: "search" },
  { kind: "pdf", filename: "paper.pdf", label: "Paper", viewId: "reader", page: 17, scale: 1.5 },
  { kind: "all-pages" },
];

for (const route of retainedRoutes) {
  it.each(["back", "forward"] as const)(`reopens a ${route.kind} entry on the %s side of a held feed`, async (side) => {
    const history = side === "back" ? [route, feed] : [feed, route];
    resetPaneLayoutToSingle({ tabs: [tab([source]), tab(history, history.indexOf(feed))], activeIndex: 1 });
    const router = current();
    await router.closeTab(router.activeId());
    open(feed, "background");
    router.reopenClosedTab();

    expect(router.tabs().map(tabRoute)).toEqual([source, feed, route]);
    expect(router.route()).toEqual(route);
    expect(router.activeTab().history).toEqual(history);
  });

  it.each(["back", "forward"] as const)(`keeps a ${route.kind} entry on the %s side after deleting the current page`, (side) => {
    const history = side === "back" ? [route, feed, target] : [feed, target, route];
    const companion = splitPane("main", "row", {
      snapshot: { tabs: [tab(history, history.indexOf(target))], activeIndex: 0 },
    })!;
    paneRouter("main").openInNewTab(feed);

    removePageTargetAcrossPanes(target);

    expect(layoutPaneIds()).toContain(companion);
    expect(paneRouter(companion).route()).toEqual(route);
    expect(paneRouter(companion).activeTab().history).toEqual(history.filter((entry) => entry !== target));
  });

  it.each(["back", "forward"] as const)(`restores a ${route.kind} entry on the %s side from a layout-free session`, (side) => {
    const history = side === "back" ? [route, feed] : [feed, route];
    const saved = { tabs: [tab([feed]), tab(history, history.indexOf(feed))], activeIndex: 1 };
    const restored = parsePersistedSession(JSON.stringify(saved))?.snapshots.get("main");
    expect(restored?.tabs.map((tab) => tab.history[tab.pos])).toEqual([feed, route]);
    expect(restored?.tabs[restored.activeIndex].history).toEqual(history);
    const withLayout = parsePersistedSession(JSON.stringify({
      layout: { kind: "pane", paneId: "main", ...saved },
    }))?.snapshots.get("main");
    expect(withLayout?.tabs.map((tab) => tab.history[tab.pos])).toEqual([feed]);
  });
}
