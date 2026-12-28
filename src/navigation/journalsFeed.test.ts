// @vitest-environment jsdom
// The Journals key on the feed goes to today (GH #1084), and a window has one Journals feed.
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  closePane, focusedPaneId, layoutPaneIds, moveTabToPane, moveTabToSplitPane, paneRouter, removePageTargetAcrossPanes,
  resetPaneLayoutToSingle, setFocusedPaneId, splitPane,
} from "./panes";
import { tabRoute, type PaneSnapshot } from "./router";
import "../actions";
import { open } from "./open";
import { openJournalsFromClick } from "./journalsNavigation";
import { goHome } from "./homePage";
import { applyParsedSession, parsePersistedSession } from "./session";
import type { Route } from "./routeTypes";
import { editingId, startEditing } from "../document";
import { setDoc } from "../document/model";
import { journalTitle } from "../journal";

const J: Route = { kind: "journals" };
const P: Route = { kind: "page", name: "Project", pageKind: "page" };
const Q: Route = { kind: "page", name: "Other", pageKind: "page" };
const today = (): Route => ({ kind: "page", name: journalTitle(new Date()), pageKind: "journal" });

type TabSpec = Route | Route[];
function snap(tabs: TabSpec[], activeIndex = 0): PaneSnapshot {
  return {
    tabs: tabs.map((spec) => {
      const history = Array.isArray(spec) ? spec : [spec];
      return { history, pos: history.length - 1, pinned: false };
    }),
    activeIndex,
  };
}

/** Pane "main" and a second pane beside it, each with the given tabs. */
function panes(a: PaneSnapshot, b: PaneSnapshot): string {
  resetPaneLayoutToSingle(a);
  const other = splitPane("main", "row", { snapshot: b })!;
  setFocusedPaneId("main");
  return other;
}

const shownFeeds = () => layoutPaneIds().filter((id) => paneRouter(id).route().kind === "journals");
const shape = (id: string) => paneRouter(id).tabs().map((t) => ({ history: t.history, pos: t.pos }));

function scroller(top: number, paneId = "main"): HTMLElement {
  const el = document.createElement("div");
  el.className = "main-content";
  Object.defineProperty(el, "scrollTop", { value: top, writable: true });
  document.body.replaceChildren(el);
  paneRouter(paneId).setScrollerElement(el);
  return el;
}

const click = (init: Partial<MouseEvent> = {}) => openJournalsFromClick(
  { button: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...init } as MouseEvent);

const presses: [string, () => void | Promise<void>][] = [
  ["the Journals key", () => open(J)],
  ["a click on Journals", () => void click()],
  ["the Home key without a home page", async () => { goHome(); await Promise.resolve(); await Promise.resolve(); }],
];

beforeEach(() => {
  document.body.replaceChildren();
  resetPaneLayoutToSingle(snap([J]));
  paneRouter("main").setScrollerElement(null);
});

describe("a Journals press on the feed goes to today (#1084)", () => {
  it.each(presses)("%s shows the top and moves nothing else", async (_name, press) => {
    resetPaneLayoutToSingle(snap([J, [P, J]], 1));
    const before = shape("main");
    const active = paneRouter("main").activeId();
    setDoc("byId", "row", { id: "row", raw: "typed", parent: null, page: "Day", children: [], collapsed: false } as never);
    startEditing("row", 0);
    const el = scroller(900);

    await press();

    await vi.waitFor(() => expect(el.scrollTop).toBe(0));
    expect(editingId()).toBeNull();
    expect(shape("main")).toEqual(before);
    expect(paneRouter("main").activeId()).toBe(active);
  });

  it.each(presses)("%s at the top changes nothing", async (_name, press) => {
    setDoc("byId", "row", { id: "row", raw: "typed", parent: null, page: "Day", children: [], collapsed: false } as never);
    startEditing("row", 0);
    const before = shape("main");
    const el = scroller(0);

    await press();

    expect(el.scrollTop).toBe(0);
    expect(editingId()).toBe("row");
    expect(shape("main")).toEqual(before);
  });

  it("an app-made move to the feed it already shows leaves the reader's place (#987)", () => {
    const el = scroller(900);
    open(J, "here", { inPlace: true });
    expect(el.scrollTop).toBe(900);
  });
});

describe("one Journals feed in a window", () => {
  it("Back onto the feed shows today's page in that entry, and the next Back goes on", () => {
    const b = panes(snap([[Q, J, P]]), snap([J]));
    paneRouter("main").goBack();
    expect(shownFeeds()).toEqual([b]);
    expect(focusedPaneId()).toBe("main");
    expect(shape("main")).toEqual([{ history: [Q, today(), P], pos: 1 }]);
    paneRouter("main").goBack();
    expect(paneRouter("main").route()).toEqual(Q);
  });

  it("Forward onto the feed shows today's page in that entry", () => {
    const b = panes(snap([P]), snap([Q]));
    paneRouter("main").openRoute(J);
    paneRouter("main").goBack();
    paneRouter(b).openRoute(J);
    setFocusedPaneId("main");
    paneRouter("main").goForward();
    expect(shownFeeds()).toEqual([b]);
    expect(focusedPaneId()).toBe("main");
    expect(shape("main")).toEqual([{ history: [P, today()], pos: 1 }]);
  });

  it("Reopen closed tab brings the open feed forward; the tab returns unselected with its history", async () => {
    const b = panes(snap([Q, [P, J]], 1), snap([Q]));
    await paneRouter("main").closeTab(paneRouter("main").activeId());
    paneRouter(b).openRoute(J);
    setFocusedPaneId("main");
    paneRouter("main").reopenClosedTab();
    expect(shownFeeds()).toEqual([b]);
    expect(focusedPaneId()).toBe(b);
    expect(paneRouter("main").route()).toEqual(Q);
    expect(shape("main")).toEqual([{ history: [Q], pos: 0 }, { history: [P, J], pos: 1 }]);
  });

  it("closing a tab that leaves only a parked Journals tab shows today's page there", async () => {
    const b = panes(snap([J, P], 1), snap([J]));
    await paneRouter("main").closeTab(paneRouter("main").activeId());
    expect(shownFeeds()).toEqual([b]);
    expect(paneRouter("main").route()).toEqual(today());
  });

  it("deleting the shown page shows today's page where the feed was next in history", () => {
    const b = panes(snap([[J, P]]), snap([J]));
    removePageTargetAcrossPanes({ name: "Project", pageKind: "page" });
    expect(shownFeeds()).toEqual([b]);
    expect(paneRouter("main").route()).toEqual(today());
  });

  it("moving a parked Journals tab into another pane does not put a second feed there", () => {
    const b = panes(snap([P, J]), snap([Q]));
    const c = splitPane(b, "row", { snapshot: snap([J]) })!;
    moveTabToPane("main", paneRouter("main").tabs()[1].id, b);
    expect(shownFeeds()).toEqual([c]);
    expect(paneRouter(b).tabs().map(tabRoute)).toEqual([Q, J]);
    expect(paneRouter(b).route()).toEqual(Q);
  });

  it("dragging a parked Journals tab into a new split shows today's page there", () => {
    const b = panes(snap([P, J]), snap([J]));
    const c = moveTabToSplitPane("main", paneRouter("main").tabs()[1].id, "main", "right")!;
    expect(shownFeeds()).toEqual([b]);
    expect(paneRouter(c).route()).toEqual(today());
  });

  it("with the feed pane closed, Back shows the feed here again", () => {
    const b = panes(snap([[J, P]]), snap([J]));
    closePane(b);
    paneRouter("main").goBack();
    expect(paneRouter("main").route()).toEqual(J);
  });
});

describe("a restart keeps the tabs that were open", () => {
  const session = (a: PaneSnapshot, b: PaneSnapshot) => JSON.stringify({
    ...a, focusedPaneId: "main",
    layout: { kind: "split", dir: "row", ratio: 0.5, children: [
      { kind: "pane", paneId: "main", ...a }, { kind: "pane", paneId: "pane-90", ...b }] },
  });

  it("keeps Journals tabs that are not on screen", () => {
    const a = snap([J, P], 1);
    const b = snap([J]);
    applyParsedSession(parsePersistedSession(session(a, b))!);
    expect(layoutPaneIds()).toEqual(["main", "pane-90"]);
    expect(paneRouter("main").tabs().map(tabRoute)).toEqual([J, P]);
    expect(paneRouter("main").route()).toEqual(P);
    expect(paneRouter("pane-90").tabs().map(tabRoute)).toEqual([J]);
  });

  it("keeps a second Journals tab in one pane", () => {
    applyParsedSession(parsePersistedSession(JSON.stringify(snap([J, [P, J]], 1)))!);
    expect(shape("main")).toEqual([{ history: [J], pos: 0 }, { history: [P, J], pos: 1 }]);
  });

  it("a saved session with two feeds on screen keeps both tabs and shows one feed", () => {
    applyParsedSession(parsePersistedSession(session(snap([J]), snap([[P, J]])))!);
    expect(shownFeeds()).toEqual(["main"]);
    expect(shape("pane-90")).toEqual([{ history: [P, today()], pos: 1 }]);
  });
});
