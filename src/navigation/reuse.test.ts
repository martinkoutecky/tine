import { beforeEach, expect, it, vi } from "vitest";
import { setNavReuseTabs } from "../prefs/navSettings";
import { flushSession, restoreSession, scheduleSessionSave } from "./session";
import { type Route } from "../routeTypes";
import { fromRow } from "../names";
import { current, focusedPaneId, open, paneRouter, resetPaneLayoutToSingle, splitPane } from ".";
import { installSessionPersistence } from "../sessionPersistence";
import { tabRoute } from "./router";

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

  open(fromRow(target), where);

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
    open(fromRow(target), "background");
    expect(schedule).toHaveBeenCalledTimes(1);
    expect(router.activeId()).toBe(id);
    expect(router.tabs().map(tabRoute)).toEqual([source, target, target]);
  } finally {
    installSessionPersistence({ schedule: scheduleSessionSave, flush: flushSession, restore: restoreSession });
  }
});
