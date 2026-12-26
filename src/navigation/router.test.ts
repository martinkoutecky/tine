import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { focusedSurfaceOwner } from "./focusedSurface";
import "../query";
import { fromRow } from "../names";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  tabRoute,
  sameRoute,
  resetTabsToJournals,
} from "./router";
import { setNavReuseTabs } from "../prefs/navSettings";
import { doc, setDoc } from "../document/model";
import { flushPage, isDirty, resetStore } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { backend } from "../interface/backend";
import { current as currentRouter, makeQueryRoute, open } from ".";

// The router holds singleton tab state, so reset to a single unpinned journals
// tab before each test. confirm() is stubbed true so closing pinned tabs (which
// now prompts) doesn't hang the teardown.
beforeEach(() => {
  vi.stubGlobal("confirm", () => true);
  setNavReuseTabs(true);
  setDoc({ byId: {}, pages: [], feed: [], loaded: false });
  // Unpin everything first so closeTab (which prompts for pinned tabs, via the
  // mock's window.confirm) takes the synchronous unpinned path during teardown.
  for (const t of currentRouter().tabs()) if (t.pinned) currentRouter().togglePin(t.id);
  while (currentRouter().tabs().length > 1) void currentRouter().closeTab(currentRouter().tabs()[currentRouter().tabs().length - 1].id);
  currentRouter().setActiveTab(currentRouter().tabs()[0].id);
  currentRouter().openRoute({ kind: "journals" }); // reset its route in place
});

const pinActive = () => currentRouter().togglePin(currentRouter().activeId());

it("does not close a tab after its confirmation outlives the graph binding", async () => {
  currentRouter().openInNewTab({ kind: "page", name: "Pinned", pageKind: "page" }, true);
  const id = currentRouter().activeId();
  currentRouter().togglePin(id);
  let finish!: (confirmed: boolean) => void;
  vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const pending = currentRouter().closeTab(id);
  resetStore();
  finish(true);
  await pending;
  expect(currentRouter().tabs().some((tab) => tab.id === id)).toBe(true);
  vi.restoreAllMocks();
});

it("keeps a tab opened while pinned close confirmation is pending", async () => {
  currentRouter().openInNewTab({ kind: "page", name: "Pinned", pageKind: "page" }, true);
  const closingId = currentRouter().activeId();
  currentRouter().togglePin(closingId);
  let finish!: (confirmed: boolean) => void;
  vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const pending = currentRouter().closeTab(closingId);
  currentRouter().openInNewTab({ kind: "page", name: "New", pageKind: "page" }, true);
  const newId = currentRouter().activeId();
  finish(true);
  await pending;
  expect(currentRouter().tabs().some((tab) => tab.id === newId)).toBe(true);
  expect(currentRouter().tabs().some((tab) => tab.id === closingId)).toBe(false);
  vi.restoreAllMocks();
});

describe("independent empty query workspaces (GH #172)", () => {
  it("keeps same-timestamp empty query routes identity-distinct through edits, presentation, and tab history", () => {
    vi.spyOn(Date, "now").mockReturnValue(1_725_000_000_000);
    const first = makeQueryRoute("");
    open(first, "tab");
    const firstTab = currentRouter().activeId();
    const second = makeQueryRoute("");
    open(second, "tab");
    const secondTab = currentRouter().activeId();
    expect(first.id).not.toBe(second.id);
    expect(sameRoute(first, second)).toBe(false);

    currentRouter().setActiveTab(firstTab);
    currentRouter().updateActiveQuery({ source: "alpha", presentation: "table" });
    expect(currentRouter().route()).toMatchObject({ id: first.id, source: "alpha", presentation: "table" });
    expect(currentRouter().activeTab().history).toHaveLength(1);
    currentRouter().setActiveTab(secondTab);
    expect(currentRouter().route()).toMatchObject({ id: second.id, source: "", presentation: "search" });
    expect(currentRouter().activeTab().history).toHaveLength(1);
    vi.restoreAllMocks();
  });
});

describe("a query workspace edit is validated as one atomic patch (og E, master P5C)", () => {
  it("refuses an unreadable display, presentation or membership without touching the route", () => {
    open(makeQueryRoute("alpha"), "tab");
    currentRouter().updateActiveQuery({ pageDisplay: { columns: ["prop:owner"] } });
    const before = JSON.stringify(currentRouter().route());
    for (const bad of [
      { pageDisplay: { columns: ["bad;name"] } },
      { blockDisplay: { sort: [["priority", "sideways"]] } },
      { pageDisplay: { group_by: "status" } },
      { pageDisplay: "not-an-object" },
      { pagePresentation: "gallery" },
      { presentation: "gallery", source: "beta" },
      { pageMatchScope: "both-and-more" },
      { sourceKind: "sql" },
    ]) {
      currentRouter().updateActiveQuery(bad as never);
      expect(JSON.stringify(currentRouter().route()), JSON.stringify(bad)).toBe(before);
    }
  });

  it("keeps an untouched draft, clears on explicit undefined, and stores fresh normalized copies", () => {
    open(makeQueryRoute("alpha"), "tab");
    currentRouter().updateActiveQuery({ pageDisplay: {}, blockDisplay: { columns: ["state"] } });
    currentRouter().updateActiveQuery({ source: "beta" });
    expect(currentRouter().route()).toMatchObject({ source: "beta", pageDisplay: {}, blockDisplay: { columns: ["state"] } });
    const columns = ["prop:a"];
    currentRouter().updateActiveQuery({ pageDisplay: { columns } });
    columns.push("prop:b");
    expect(currentRouter().route()).toMatchObject({ pageDisplay: { columns: ["prop:a"] } });
    currentRouter().updateActiveQuery({ blockDisplay: undefined, pageMatchScope: "both" });
    const now = currentRouter().route();
    expect(Object.hasOwn(now, "blockDisplay")).toBe(false);
    expect(now).toMatchObject({ pageMatchScope: "both" });
  });
});

describe("reuse already-open tabs on user navigation", () => {
  it("edits a virtual query in one stable history entry and can materialize it in place", () => {
    open(makeQueryRoute("alpha"), "tab");
    const queryTab = currentRouter().activeTab();
    const original = currentRouter().route();
    expect(original).toMatchObject({ kind: "query", source: "alpha", presentation: "search" });

    currentRouter().updateActiveQuery({ source: "alpha -draft" });
    currentRouter().updateActiveQuery({ presentation: "table" });

    expect(currentRouter().activeTab().history).toHaveLength(1);
    expect(currentRouter().route()).toMatchObject({
      kind: "query",
      id: original.kind === "query" ? original.id : "",
      source: "alpha -draft",
      presentation: "table",
    });

    currentRouter().replaceActiveRoute({ kind: "page", name: "Saved search", pageKind: "page" });
    expect(currentRouter().activeId()).toBe(queryTab.id);
    expect(currentRouter().activeTab().history).toEqual([{ kind: "page", name: "Saved search", pageKind: "page" }]);
  });

  it("sticky navigation to a route already open in another pinned tab focuses it without changing the active tab's content", () => {
    pinActive();
    const journalsId = currentRouter().activeId();
    currentRouter().openInNewTab({ kind: "page", name: "Draft", pageKind: "page" }, true);
    const draftId = currentRouter().activeId();

    currentRouter().openRoute({ kind: "journals" });

    expect(currentRouter().activeId()).toBe(journalsId);
    expect(currentRouter().tabs().length).toBe(2);
    expect(tabRoute(currentRouter().tabs().find((t) => t.id === draftId)!)).toEqual({
      kind: "page",
      name: "Draft",
      pageKind: "page",
    });
    expect(tabRoute(currentRouter().tabs().find((t) => t.id === journalsId)!)).toEqual({ kind: "journals" });
  });

  it("prefers the first matching tab in strip order", () => {
    currentRouter().openInNewTab({ kind: "page", name: "Target", pageKind: "page" }, true);
    const firstTargetId = currentRouter().activeId();
    currentRouter().togglePin(firstTargetId);
    currentRouter().openInNewTab({ kind: "page", name: "Target", pageKind: "page" }, true);
    currentRouter().openInNewTab({ kind: "page", name: "Other", pageKind: "page" }, true);

    currentRouter().openPageTarget(fromRow({ name: "Target", pageKind: "page" }));

    expect(currentRouter().activeId()).toBe(firstTargetId);
  });

  it("toggle OFF restores duplicate/replace behavior", () => {
    setNavReuseTabs(false);
    pinActive();
    const journalsId = currentRouter().activeId();
    currentRouter().openInNewTab({ kind: "page", name: "Draft", pageKind: "page" }, true);
    const draftId = currentRouter().activeId();

    currentRouter().openRoute({ kind: "journals" });

    expect(currentRouter().activeId()).toBe(draftId);
    expect(currentRouter().tabs().length).toBe(2);
    expect(tabRoute(currentRouter().tabs().find((t) => t.id === draftId)!)).toEqual({ kind: "journals" });
    expect(tabRoute(currentRouter().tabs().find((t) => t.id === journalsId)!)).toEqual({ kind: "journals" });
  });

  it("inPlace navigation never retargets to another tab", () => {
    currentRouter().openInNewTab({ kind: "page", name: "Target", pageKind: "page" }, true);
    const existingTargetId = currentRouter().activeId();
    currentRouter().setActiveTab(currentRouter().tabs()[0].id);
    const sourceId = currentRouter().activeId();

    currentRouter().openPageTarget(fromRow({ name: "Target", pageKind: "page" }), { inPlace: true });

    expect(currentRouter().activeId()).toBe(sourceId);
    expect(currentRouter().activeId()).not.toBe(existingTargetId);
    expect(tabRoute(currentRouter().activeTab())).toEqual({ kind: "page", name: "Target", pageKind: "page" });
  });

  it("zoom navigation never retargets to another tab", async () => {
    setDoc({
      byId: { "block-zoom": { id: "block-zoom", raw: "Zoom target\nid:: block-zoom", collapsed: false, parent: null, page: "Target", children: [], ...blockNow() } },
      pages: [{ name: "Target", kind: "page", title: "Target", preBlock: null, roots: ["block-zoom"], format: "md", readOnly: false, guide: false, id: "pages/Target.md", ...pageNow() }],
      feed: ["Target"], loaded: true,
    });
    const zoomed = { kind: "page" as const, name: "Target", pageKind: "page" as const, path: "pages/Target.md", block: "block-zoom" };
    currentRouter().openInNewTab(zoomed, true);
    const existingZoomId = currentRouter().activeId();
    currentRouter().setActiveTab(currentRouter().tabs()[0].id);
    currentRouter().openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
    const sourceId = currentRouter().activeId();

    open("block-zoom", "here", { router: currentRouter() });

    expect(currentRouter().activeId()).toBe(sourceId);
    expect(currentRouter().activeId()).not.toBe(existingZoomId);
    await vi.waitFor(() => expect(currentRouter().route()).toEqual(zoomed));
  });

  it("zooming into a fresh block writes nothing: the route names the live block, not a stamped id", async () => {
    await bindTestHost();
    const writes = (["pageSubmit", "pageMove", "pageDelete"] as const).map((method) => vi.spyOn(backend(), method));
    const uuid = "12345678-1234-4234-8234-123456789abc";
    const random = vi.spyOn(crypto, "randomUUID").mockReturnValue(uuid);
    setDoc({
      byId: {
        "bfresh-route": {
          id: "bfresh-route",
          raw: "Fresh route target",
          collapsed: false,
          parent: null,
          page: "Target",
          children: [], ...blockNow(),
        },
      },
      pages: [{
        name: "Target", kind: "page", title: "Target", preBlock: null,
        roots: ["bfresh-route"], format: "md", readOnly: false, guide: false,
        id: "pages/Target.md", ...pageNow(),
      }],
      feed: ["Target"],
      loaded: true,
    });

    open("bfresh-route", "here", { router: currentRouter() });

    expect(currentRouter().route()).toEqual({
      kind: "page",
      name: "Target",
      pageKind: "page",
      path: "pages/Target.md",
      block: "bfresh-route",
    });
    // Browsing never mutates the graph (OG stamps id:: only when a reference is made).
    expect(doc.byId["bfresh-route"].raw).toBe("Fresh route target");
    expect(isDirty("Target")).toBe(false);
    // A barrier sends any input there is; there must be none.
    expect(await flushPage("Target")).toBe(true);
    for (const write of writes) expect(write).not.toHaveBeenCalled();
    expect(random).not.toHaveBeenCalled();
  });

  it("explicit new-tab navigation still duplicates", () => {
    const target = { kind: "page" as const, name: "Target", pageKind: "page" as const };
    currentRouter().openInNewTab(target, true);
    currentRouter().setActiveTab(currentRouter().tabs()[0].id);
    const sourceId = currentRouter().activeId();

    currentRouter().openInNewTab(target);

    expect(currentRouter().activeId()).toBe(sourceId);
    expect(currentRouter().tabs().filter((t) => sameRoute(tabRoute(t), target))).toHaveLength(2);
  });

  it("navigating to the current route is a no-op", () => {
    currentRouter().openPageTarget(fromRow({ name: "Current", pageKind: "page" }));
    const id = currentRouter().activeId();
    const historyLength = currentRouter().activeTab().history.length;

    currentRouter().openPageTarget(fromRow({ name: "Current", pageKind: "page" }));

    expect(currentRouter().activeId()).toBe(id);
    expect(currentRouter().activeTab().history).toHaveLength(historyLength);
    expect(currentRouter().route()).toEqual({ kind: "page", name: "Current", pageKind: "page" });
  });
});

describe("sticky (pinned) tabs", () => {
  it("a user navigation from a pinned tab opens a new FOREGROUND tab, leaving the pinned view", () => {
    pinActive();
    const pinnedId = currentRouter().activeId();
    expect(currentRouter().activeTab().pinned).toBe(true);

    currentRouter().openPageTarget(fromRow({ name: "Some Page", pageKind: "page" }));

    // A new tab was created and focused; the pinned tab still shows journals.
    expect(currentRouter().tabs().length).toBe(2);
    expect(currentRouter().activeId()).not.toBe(pinnedId);
    expect(currentRouter().activeTab().pinned).toBe(false);
    expect(currentRouter().route()).toEqual({ kind: "page", name: "Some Page", pageKind: "page" });
    const pinned = currentRouter().tabs().find((t) => t.id === pinnedId)!;
    expect(tabRoute(pinned)).toEqual({ kind: "journals" });
  });

  it("an UNPINNED tab navigates in place (no new tab)", () => {
    currentRouter().openPageTarget(fromRow({ name: "Page A", pageKind: "page" }));
    expect(currentRouter().tabs().length).toBe(1);
    expect(currentRouter().route()).toEqual({ kind: "page", name: "Page A", pageKind: "page" });
  });

  it("navigating to the route the pinned tab already shows is a no-op (no stray tab)", () => {
    currentRouter().openPageTarget(fromRow({ name: "Repeat", pageKind: "page" }));
    pinActive();
    currentRouter().openPageTarget(fromRow({ name: "Repeat", pageKind: "page" })); // same route → no redirect, no new tab
    expect(currentRouter().tabs().length).toBe(1);
  });

  it("inPlace navigation overrides stickiness (used by graph switch / post-delete)", () => {
    pinActive();
    currentRouter().openRoute({ kind: "journals" }, { inPlace: true });
    expect(currentRouter().tabs().length).toBe(1);
    expect(currentRouter().activeTab().pinned).toBe(true);
  });

  it("closing a pinned tab asks first and respects the answer", async () => {
    currentRouter().openInNewTab({ kind: "page", name: "Keep", pageKind: "page" }, true);
    const id = currentRouter().activeId();
    currentRouter().togglePin(id);
    vi.stubGlobal("confirm", () => false); // backend.confirm → mock → window.confirm
    await currentRouter().closeTab(id);
    expect(currentRouter().tabs().some((t) => t.id === id)).toBe(true); // cancelled → still open
    vi.stubGlobal("confirm", () => true);
    await currentRouter().closeTab(id);
    expect(currentRouter().tabs().some((t) => t.id === id)).toBe(false); // confirmed → closed
  });
});

describe("path-pinned routes (#21 — reach a duplicate-day stray)", () => {
  it("openFile pins the route to a specific file path", () => {
    currentRouter().openPageTarget(fromRow({ name: "Friday, 26-06-2026", pageKind: "journal", path: "journals/Friday, 26-06-2026.org" }));
    expect(currentRouter().route()).toEqual({
      kind: "page",
      name: "Friday, 26-06-2026",
      pageKind: "journal",
      path: "journals/Friday, 26-06-2026.org",
    });
  });

  it("sameRoute distinguishes two same-name pages pinned to different files", () => {
    const canonical = {
      kind: "page" as const,
      name: "Friday, 26-06-2026",
      pageKind: "journal" as const,
    };
    const stray = { ...canonical, path: "journals/Friday, 26-06-2026.org" };
    const strayB = { ...canonical, path: "journals/2026_06_26.org" };
    expect(sameRoute(stray, stray)).toBe(true);
    expect(sameRoute(stray, canonical)).toBe(false); // path-pinned ≠ by-name
    expect(sameRoute(stray, strayB)).toBe(false); // two distinct files
  });

  it("navigating from a name route to the same name pinned to a file is NOT a no-op", () => {
    currentRouter().openPageTarget(fromRow({ name: "Friday, 26-06-2026", pageKind: "journal" }));
    expect(currentRouter().route().kind).toBe("page");
    currentRouter().openPageTarget(fromRow({ name: "Friday, 26-06-2026", pageKind: "journal", path: "journals/Friday, 26-06-2026.org" }));
    // The path-pinned route is distinct, so it actually navigates (new history entry).
    expect((currentRouter().route() as { path?: string }).path).toBe("journals/Friday, 26-06-2026.org");
  });

  it("retains the loaded physical owner while zooming into and back out of a block", async () => {
    const path = "pages/client-b/Twin.md";
    const id = "11111111-1111-4111-8111-111111111111";
    const external = "22222222-2222-4222-8222-222222222222";
    const random = vi.spyOn(crypto, "randomUUID").mockReturnValue(external);
    setDoc({
      byId: {
        [id]: { id, raw: "Client B", collapsed: false, parent: null, page: "Twin", children: [], ...blockNow() },
      },
      pages: [{
        name: "Twin", kind: "page", title: "Twin", preBlock: null, roots: [id],
      format: "md", readOnly: false, guide: false, id: path, ...pageNow(),
      }],
      feed: ["Twin"],
      loaded: true,
    });
    currentRouter().openPageTarget(fromRow({ name: "Twin", pageKind: "page", path: path }));

    open(id, "here", { router: currentRouter() });
    // GH #373 + browsing-never-writes: a UUID-shaped runtime key is a locator for
    // this session only; zooming neither stamps an id:: nor mints one.
    expect(currentRouter().route()).toEqual({ kind: "page", name: "Twin", pageKind: "page", path, block: id });
    expect(doc.byId[id].raw).toBe("Client B");
    expect(random).not.toHaveBeenCalled();

    currentRouter().zoomOut();
    expect(currentRouter().route()).toEqual({ kind: "page", name: "Twin", pageKind: "page", path });
    random.mockRestore();
  });
});

describe("pinned-left ordering", () => {
  it("pinning moves the tab to the right end of the pinned group; pinned stay left", () => {
    // Three tabs: [journals, A, B], A active.
    currentRouter().openInNewTab({ kind: "page", name: "A", pageKind: "page" });
    currentRouter().openInNewTab({ kind: "page", name: "B", pageKind: "page" });
    const aId = currentRouter().tabs()[1].id;
    currentRouter().setActiveTab(aId);

    currentRouter().togglePin(aId); // pin A → should slide to the front (boundary = index 0)
    expect(currentRouter().tabs()[0].id).toBe(aId);
    expect(currentRouter().tabs()[0].pinned).toBe(true);

    // Pin B too → it goes to the end of the pinned group (rightmost pinned).
    const bId = currentRouter().tabs().find((t) => tabRoute(t).kind === "page" && (tabRoute(t) as any).name === "B")!.id;
    currentRouter().togglePin(bId);
    const pinnedIds = currentRouter().tabs().filter((t) => t.pinned).map((t) => t.id);
    expect(pinnedIds).toEqual([aId, bId]); // A then B, all to the left
    expect(currentRouter().tabs().every((t, i) => (t.pinned ? i < pinnedIds.length : true))).toBe(true);
  });

  it("unpinning moves the tab to the left end of the unpinned group", () => {
    currentRouter().openInNewTab({ kind: "page", name: "X", pageKind: "page" });
    const xId = currentRouter().tabs().find((t) => tabRoute(t).kind === "page" && (tabRoute(t) as any).name === "X")!.id;
    currentRouter().togglePin(xId); // X pinned, now leftmost
    expect(currentRouter().tabs()[0].id).toBe(xId);
    currentRouter().togglePin(xId); // unpin → boundary = first unpinned slot (index 0 here, journals follows)
    expect(currentRouter().tabs()[0].id).toBe(xId);
    expect(currentRouter().tabs()[0].pinned).toBe(false);
  });
});

describe("graph switch tab reset", () => {
  it("collapses every tab to a single fresh journals tab", () => {
    currentRouter().openPageTarget(fromRow({ name: "Page A", pageKind: "page" }));
    currentRouter().openInNewTab({ kind: "page", name: "Page B", pageKind: "page" });
    pinActive(); // pin one for good measure
    expect(currentRouter().tabs().length).toBeGreaterThan(1);

    resetTabsToJournals();

    expect(currentRouter().tabs().length).toBe(1);
    expect(currentRouter().tabs()[0].pinned).toBe(false);
    expect(currentRouter().route()).toEqual({ kind: "journals" });
    expect(currentRouter().activeId()).toBe(currentRouter().tabs()[0].id);
  });
});

describe("reopen closed tab (Ctrl+Shift+T)", () => {
  it("restores the most-recently-closed tab's route and focuses it", async () => {
    currentRouter().openInNewTab({ kind: "page", name: "Gamma", pageKind: "page" }, true);
    const gammaId = currentRouter().activeId();
    expect(currentRouter().route()).toEqual({ kind: "page", name: "Gamma", pageKind: "page" });

    await currentRouter().closeTab(gammaId);
    expect(currentRouter().tabs().some((t) => t.id === gammaId)).toBe(false);

    currentRouter().reopenClosedTab();
    expect(currentRouter().route()).toEqual({ kind: "page", name: "Gamma", pageKind: "page" });
    expect(currentRouter().activeTab().pinned).toBe(false);
  });

  it("reopens most-recent first (LIFO)", async () => {
    currentRouter().openInNewTab({ kind: "page", name: "One", pageKind: "page" }, true);
    const oneId = currentRouter().activeId();
    currentRouter().openInNewTab({ kind: "page", name: "Two", pageKind: "page" }, true);
    const twoId = currentRouter().activeId();

    await currentRouter().closeTab(oneId);
    await currentRouter().closeTab(twoId);

    currentRouter().reopenClosedTab(); // Two was closed last → comes back first
    expect(currentRouter().route()).toEqual({ kind: "page", name: "Two", pageKind: "page" });
    currentRouter().reopenClosedTab(); // then One
    expect(currentRouter().route()).toEqual({ kind: "page", name: "One", pageKind: "page" });
  });
});

describe("browser-style tab cycling (Ctrl+PgDn / Ctrl+PgUp)", () => {
  it("moves to the next / previous tab and wraps around", () => {
    // journals (idx0) + A (idx1) + B (idx2); B is active (last opened, foreground).
    currentRouter().openInNewTab({ kind: "page", name: "A", pageKind: "page" }, true);
    currentRouter().openInNewTab({ kind: "page", name: "B", pageKind: "page" }, true);
    const ids = currentRouter().tabs().map((t) => t.id);
    expect(currentRouter().activeId()).toBe(ids[2]);

    currentRouter().activateNextTab(); // wraps to first
    expect(currentRouter().activeId()).toBe(ids[0]);
    currentRouter().activatePrevTab(); // wraps back to last
    expect(currentRouter().activeId()).toBe(ids[2]);
    currentRouter().activatePrevTab();
    expect(currentRouter().activeId()).toBe(ids[1]);
  });
});


it.each([true, false])("a confirmed close checks which tab is active at confirmation (switch %s)", async switched => {
  const router = currentRouter();
  const first = router.activeId();
  router.openInNewTab({ kind: "page", name: "Pinned", pageKind: "page" }, true);
  const closing = router.activeId();
  router.togglePin(closing);
  let finish!: (confirmed: boolean) => void;
  vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  try {
    const pending = router.closeTab(closing);
    if (switched) router.setActiveTab(first);
    const intent = router.routeIntentRevision();
    const owner = focusedSurfaceOwner();
    expect(owner()).toBe(true);
    finish(true);
    await pending;
    expect(router.activeId()).toBe(first);
    expect(router.tabs()).toHaveLength(1);
    expect(owner()).toBe(switched);
    expect(router.routeIntentRevision()).toBe(intent + (switched ? 0 : 1));
  } finally { vi.restoreAllMocks(); }
});

it("owns a written request until a fresh request with the same spelling replaces it", () => {
  const router = currentRouter();
  router.openInNewTab({ kind: "written", text: "Al" }, true);
  const owner = focusedSurfaceOwner();
  expect(owner()).toBe(true);
  router.replaceActiveRoute({ kind: "written", text: "Al" });
  expect(owner()).toBe(false);
  expect(focusedSurfaceOwner()()).toBe(true);
});
