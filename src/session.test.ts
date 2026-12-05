import { testPageTarget } from "./tests/pageTarget.test.support";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { buildPersistedSession, flushSession, hasRestoredSession, parsePersistedSession, restoreSession, scheduleSessionSave, type PersistedSession } from "./session";
import { setToasts, toasts, toUiText } from "./toasts";
import { renderEnglish } from "./i18n";
import { backend } from "./backend";
import { resetStore } from "./document";
import { resetPaneLayoutToSingle, restorePaneLayout, type LayoutNode } from "./navigation/panes";
import { mainRouter } from "./navigation/panes";
import { resetWorkspacesForTest } from "./workspaces";
import type { PaneSnapshot } from "./navigation/router";
import { applySidebarSession, favoritesSectionExpanded, recentSectionExpanded, rightSidebar, openBlockInSidebar, openPageInSidebar, recentPages, setRecentPages, setRightSidebar, setFavoritesSectionExpanded, setRecentSectionExpanded } from "./ui";

const journals = (): PaneSnapshot => ({
  tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }],
  activeIndex: 0,
  scrolls: [12],
});

const page = (name: string): PaneSnapshot => ({
  tabs: [{ history: [{ kind: "page", name, pageKind: "page" }], pos: 0, pinned: false }],
  activeIndex: 0,
  scrolls: [34],
});

beforeEach(() => {
  resetWorkspacesForTest();
  resetPaneLayoutToSingle(journals());
  applySidebarSession({});
});

describe("persisted split session", () => {
  it("keeps the selected tab, history entry and scroll beside a title-only journal", () => {
    const journal = { kind: "page", name: "2026-01", pageKind: "journal" };
    const a = { kind: "page", name: "A", pageKind: "page", path: "pages/A.md" };
    const b = { kind: "page", name: "B", pageKind: "page", path: "pages/B.md" };
    const raw = JSON.stringify({ layout: { kind: "pane", paneId: "main", activeIndex: 1, scrolls: [10, 20, 30], tabs: [
      { history: [journal], pos: 0 },
      { history: [journal, a, b], pos: 1 },
      { history: [b], pos: 0 },
    ] } });
    const snapshot = parsePersistedSession(raw)?.snapshots.get("main");
    expect(snapshot?.tabs).toHaveLength(3);
    expect(snapshot?.activeIndex).toBe(1);
    const active = snapshot?.tabs[snapshot.activeIndex];
    expect(active?.history[active.pos]).toEqual(a);
    expect(snapshot?.scrolls?.[snapshot.activeIndex]).toBe(20);
  });

  it.each([null, "invalid JSON"])("leaves home available without a readable session (%s)", async (raw) => {
    resetStore();
    vi.spyOn(backend(), "loadSession").mockResolvedValue(raw);
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({
      version: 1, activeId: "default", workspaces: [{ id: "default", name: "", blob: journals() }],
    }));
    try {
      await restoreSession();
      expect(hasRestoredSession()).toBe(false);
      expect(mainRouter().route()).toEqual({ kind: "journals" });
    } finally { vi.restoreAllMocks(); resetStore(); }
  });

  it("keeps a parked workspace's navigation when its session file is missing", async () => {
    resetStore();
    vi.spyOn(backend(), "loadSession").mockResolvedValue(null);
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({
      version: 1, activeId: "saved", workspaces: [{ id: "saved", name: "", blob: page("Paralg 2026") }],
    }));
    try {
      await restoreSession();
      expect(mainRouter().route()).toMatchObject({ kind: "page", name: "Paralg 2026" });
      expect(hasRestoredSession()).toBe(true);
    } finally { vi.restoreAllMocks(); resetStore(); }
  });

  it("restores pinned tabs, the last visited route, history, order and active tab", async () => {
    resetStore();
    const router = mainRouter();
    router.openPageTarget(testPageTarget({ name: "Index", pageKind: "page" }));
    router.togglePin(router.activeId());
    router.openPageTarget(testPageTarget({ name: "Tasks", pageKind: "page" }));
    router.togglePin(router.activeId());
    router.openInNewTab({ kind: "page", name: "Paralg 2026", pageKind: "page" });
    router.setActiveTab(router.tabs()[2].id);
    router.openPageTarget(testPageTarget({ name: "Courses/Paralg 2026", pageKind: "page" }));
    const saved = JSON.stringify(buildPersistedSession());
    const expected = router.snapshot();
    resetStore();
    resetPaneLayoutToSingle(journals());
    vi.spyOn(backend(), "loadSession").mockResolvedValue(saved);
    try {
      await restoreSession();
      expect(mainRouter().snapshot()).toEqual(expected);
      expect(hasRestoredSession()).toBe(true);
      // A repeated startup probe must retain the evidence, even though the
      // already-restored tabs are no longer the pristine default.
      await restoreSession();
      expect(hasRestoredSession()).toBe(true);
      resetStore();
      expect(hasRestoredSession()).toBe(false);
    } finally { vi.restoreAllMocks(); }
  });

  it("recognizes a saved single Journals tab as a session too", async () => {
    resetStore();
    const saved = JSON.stringify(buildPersistedSession());
    vi.spyOn(backend(), "loadSession").mockResolvedValue(saved);
    try {
      await restoreSession();
      expect(mainRouter().route()).toEqual({ kind: "journals" });
      expect(hasRestoredSession()).toBe(true);
    } finally { vi.restoreAllMocks(); resetStore(); }
  });
  it("coalesces repeated session write failures and offers retry", async () => {
    setToasts([]);
    const save = vi.spyOn(backend(), "saveSession").mockRejectedValue(new Error("permission denied"));
    try {
      await expect(flushSession()).rejects.toThrow("permission denied");
      await expect(flushSession()).rejects.toThrow("permission denied");
      expect(toasts().filter((toast) => toast.message.includes("Could not save session"))).toHaveLength(1);
      expect(renderEnglish(toUiText(toasts()[0].action!.label))).toBe("Retry");
      expect(toasts()[0].message).toContain("permission denied");
      save.mockResolvedValue();
      toasts()[0].action?.run();
      await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(3));
    } finally { setToasts([]); vi.restoreAllMocks(); }
  });
  it("a window with no graph bound yet writes no session and raises no error toast (OG-TOAST)", async () => {
    setToasts([]);
    vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(0);
    const save = vi.spyOn(backend(), "saveSession").mockRejectedValue(new Error("no graph loaded for window main"));
    try {
      scheduleSessionSave();
      await flushSession();
      await new Promise((resolve) => setTimeout(resolve, 200));
      expect(save).not.toHaveBeenCalled();
      expect(toasts()).toEqual([]);
    } finally { setToasts([]); vi.restoreAllMocks(); }
  });
  it("does not apply a session read from an old graph after rebinding", async () => {
    let finish!: (raw: string) => void;
    const old = { ...buildPersistedSession(), recentPages: [{ name: "Old graph", kind: "page" as const }] };
    vi.spyOn(backend(), "loadSession").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const pending = restoreSession();
    resetStore();
    setRecentPages([{ name: "New graph", kind: "page" }]);
    finish(JSON.stringify(old));
    await pending;
    expect(recentPages()).toEqual([{ name: "New graph", kind: "page" }]);
    vi.restoreAllMocks();
  });

  it("does not overwrite live sidebar or recent changes when startup restore finishes late", async () => {
    let finish!: (raw: string) => void;
    const old = { ...buildPersistedSession(), recentPages: [{ name: "Saved", kind: "page" as const }], rightSidebar: true };
    vi.spyOn(backend(), "loadSession").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const pending = restoreSession();
    setRecentPages([{ name: "Live", kind: "page" }]);
    finish(JSON.stringify(old));
    await pending;
    expect(recentPages()).toEqual([{ name: "Live", kind: "page" }]);
    vi.restoreAllMocks();
  });

  it("refuses a late restore after a route changes away and back to identical state", async () => {
    let finish!: (raw: string) => void;
    const saved = { ...buildPersistedSession(), recentPages: [{ name: "Saved", kind: "page" as const }] };
    vi.spyOn(backend(), "loadSession").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const initial = JSON.stringify(buildPersistedSession());
    const pending = restoreSession();
    mainRouter().openPageTarget(testPageTarget({ name: "Temporary", pageKind: "page" }));
    resetPaneLayoutToSingle(journals());
    setRecentPages(JSON.parse(initial).recentPages);
    expect(JSON.stringify(buildPersistedSession())).toBe(initial);
    finish(JSON.stringify(saved));
    await pending;
    expect(recentPages()).not.toEqual(saved.recentPages);
    vi.restoreAllMocks();
  });

  it("copies only bounded route fields while retaining exact page ownership", () => {
    const path = "pages/client-b/Twin.md";
    const raw = JSON.stringify({
      tabs: [{
        history: [{
          kind: "page", name: "Twin", pageKind: "page", path,
          block: "11111111-1111-4111-8111-111111111111", injected: { unsafe: true },
        }],
        pos: 0,
        pinned: false,
      }],
      activeIndex: 0,
    });

    expect(parsePersistedSession(raw)?.snapshots.get("main")?.tabs[0].history[0]).toEqual({
      kind: "page", name: "Twin", pageKind: "page", path,
      block: "11111111-1111-4111-8111-111111111111",
    });
  });

  it("round-trips a two-pane layout with pane tabs and scrolls", () => {
    const root: LayoutNode = {
      kind: "split" as const,
      dir: "row" as const,
      ratio: 0.4,
      children: [
        { kind: "pane" as const, paneId: "main" },
        { kind: "pane" as const, paneId: "pane-2" },
      ],
    };
    restorePaneLayout(root, new Map([["main", journals()], ["pane-2", page("Side")]]), "pane-2");

    const raw = JSON.stringify(buildPersistedSession());
    const parsed = parsePersistedSession(raw)!;

    expect(parsed.layout).toEqual(root);
    expect(parsed.focusedPaneId).toBe("pane-2");
    expect(parsed.snapshots.get("main")?.tabs[0].history[0]).toEqual({ kind: "journals" });
    expect(parsed.snapshots.get("pane-2")?.tabs[0].history[0]).toEqual({
      kind: "page",
      name: "Side",
      pageKind: "page",
    });
    expect(parsed.snapshots.get("pane-2")?.scrolls).toEqual([34]);
  });

  it("parses a legacy flat session as a single main pane", () => {
    const legacy: PersistedSession = {
      tabs: [{ history: [{ kind: "page", name: "Legacy", pageKind: "page" }], pos: 0, pinned: true }],
      activeIndex: 0,
      scrolls: [99],
    };

    const parsed = parsePersistedSession(JSON.stringify(legacy))!;

    expect(parsed.layout).toEqual({ kind: "pane", paneId: "main" });
    expect(parsed.snapshots.get("main")?.tabs[0]).toMatchObject({
      history: [{ kind: "page", name: "Legacy", pageKind: "page" }],
      pinned: true,
    });
    expect(parsed.snapshots.get("main")?.scrolls).toEqual([99]);
  });

  it("round-trips a bounded virtual query workspace without persisting results", () => {
    const raw = JSON.stringify({
      tabs: [{
        history: [{
          kind: "query",
          id: "query-1",
          sourceKind: "search",
          source: "alpha -draft",
          presentation: "search",
          pageMatchScope: "content",
          pagePresentation: "table",
          blockPresentation: "list",
          pageDisplay: { columns: ["prop:owner"] },
          blockDisplay: {},
        }],
        pos: 0,
        pinned: true,
      }],
      activeIndex: 0,
    });

    const parsed = parsePersistedSession(raw)!;
    expect(parsed.snapshots.get("main")?.tabs[0]).toMatchObject({
      pinned: true,
      history: [{
        kind: "query",
        id: "query-1",
        sourceKind: "search",
        source: "alpha -draft",
        presentation: "search",
        pageMatchScope: "content",
        pagePresentation: "table",
        blockPresentation: "list",
        pageDisplay: { columns: ["prop:owner"] },
        blockDisplay: {},
      }],
    });
    expect(JSON.stringify(parsed)).not.toContain("results");
  });

  it("keeps a Pages-and-blocks query workspace's result kinds across a restart, and drops an unreadable value only", () => {
    const entry = (resultKinds: unknown) => JSON.stringify({
      tabs: [{ history: [{ kind: "query", id: "query-2", sourceKind: "dsl", source: "{{tine-query @block}}", presentation: "list", resultKinds }], pos: 0 }],
      activeIndex: 0,
    });
    expect(parsePersistedSession(entry("pages-and-blocks"))!.snapshots.get("main")?.tabs[0].history[0])
      .toMatchObject({ kind: "query", id: "query-2", resultKinds: "pages-and-blocks" });
    const bad = parsePersistedSession(entry("everything"))!.snapshots.get("main")?.tabs[0].history[0];
    expect(bad).toMatchObject({ kind: "query", id: "query-2", source: "{{tine-query @block}}" });
    expect(bad).not.toHaveProperty("resultKinds");
  });

  it("restores the shallow panes of a hostile deep or wide layout instead of discarding the session (og C, I-22)", () => {
    const pane = (paneId: string) => JSON.stringify({ kind: "pane", paneId, ...page(paneId) });
    // A 10,000-level children[0] split chain, built as text so the fixture itself never recurses.
    const levels = 10_000;
    const deep = '{"kind":"split","dir":"row","children":['.repeat(levels) + pane("bottom")
      + Array.from({ length: levels }, (_, i) => `,${pane(`p${levels - 1 - i}`)}]}`).join("");
    const parsed = parsePersistedSession(JSON.stringify({ tabs: [] }).replace("}", `,"layout":${deep}}`));
    expect(parsed).not.toBeNull();
    expect(parsed!.snapshots.has("p0")).toBe(true);
    expect(parsed!.snapshots.has("bottom")).toBe(false);
    expect(parsed!.snapshots.size).toBeLessThanOrEqual(64);

    // A balanced layout with 256 panes is cut to the node budget (a full 64-pane tree)
    // before parsing more snapshots.
    let next = 0;
    const wide = (depth: number): string => depth === 0 ? pane(`w${next++}`)
      : `{"kind":"split","dir":"col","children":[${wide(depth - 1)},${wide(depth - 1)}]}`;
    const many = parsePersistedSession(`{"layout":${wide(8)}}`)!;
    expect(many.snapshots.size).toBeLessThanOrEqual(64);
    expect(many.snapshots.has("w0")).toBe(true);
    // A full 64-pane layout is within the budget and restores whole.
    next = 0;
    expect(parsePersistedSession(`{"layout":${wide(6)}}`)!.snapshots.size).toBe(64);
  });

  it("drops only a malformed optional field and keeps the query tab (og E, master P5C)", () => {
    const restore = (fields: Record<string, unknown>) => parsePersistedSession(JSON.stringify({
      tabs: [{
        history: [{ kind: "query", id: "query-1", sourceKind: "search", source: "alpha", presentation: "table", ...fields }],
        pos: 0, pinned: true,
      }],
      activeIndex: 0,
    }))!.snapshots.get("main")!.tabs[0];
    const bare = { kind: "query", id: "query-1", sourceKind: "search", source: "alpha", presentation: "table" };
    for (const bad of [
      { columns: ["bad;name"] }, { sort: [["priority", "sideways"]] }, { sample: -1 },
      { group_by: "status" }, { aggregates: [["", "avg"]] }, "not-an-object", 3, null, [],
    ]) {
      for (const key of ["pageDisplay", "blockDisplay"]) {
        const tab = restore({ [key]: bad });
        expect(tab.pinned).toBe(true);
        expect(tab.history[0], JSON.stringify(bad)).toEqual(bare);
      }
    }
    // A bad membership mode is dropped, never widened to another mode, and the good
    // siblings around it are kept.
    const tab = restore({
      pagePresentation: "gallery", pageDisplay: { columns: ["bad;field"] }, blockPresentation: "list",
      blockDisplay: { columns: ["prop:owner"] }, pageMatchScope: "both-and-more",
    });
    expect(tab.history[0]).toEqual({ ...bare, blockPresentation: "list", blockDisplay: { columns: ["prop:owner"] } });
    expect(tab.pinned).toBe(true);
    // A malformed REQUIRED field still refuses the route.
    expect(parsePersistedSession(JSON.stringify({
      tabs: [{ history: [{ ...bare, presentation: "gallery" }], pos: 0, pinned: false }], activeIndex: 0,
    }))).toBeNull();
  });

  it("round-trips independent empty query routes in split panes with the chosen focused owner", () => {
    const empty = (id: string, source: string, presentation: "search" | "table"): PaneSnapshot => ({
      tabs: [{ history: [{ kind: "query", id, sourceKind: "search", source, presentation }], pos: 0, pinned: false }],
      activeIndex: 0,
    });
    const root: LayoutNode = {
      kind: "split", dir: "row", ratio: 0.5,
      children: [{ kind: "pane", paneId: "main" }, { kind: "pane", paneId: "pane-2" }],
    };
    restorePaneLayout(root, new Map([["main", empty("query-empty", "", "search")], ["pane-2", empty("query-alpha", "alpha", "table")]]), "pane-2");
    const parsed = parsePersistedSession(JSON.stringify(buildPersistedSession()))!;
    expect(parsed.focusedPaneId).toBe("pane-2");
    expect(parsed.snapshots.get("main")?.tabs[0].history[0]).toEqual({ kind: "query", id: "query-empty", sourceKind: "search", source: "", presentation: "search" });
    expect(parsed.snapshots.get("pane-2")?.tabs[0].history[0]).toEqual({ kind: "query", id: "query-alpha", sourceKind: "search", source: "alpha", presentation: "table" });
    expect(JSON.stringify(parsed)).not.toContain("results");
  });

  it("round-trips graph-scoped Favorites and Recent disclosure state and defaults legacy sessions open", () => {
    setRecentPages([{ name: "Twin", kind: "page", path: "pages/client-b/Twin.md" }]);
    setFavoritesSectionExpanded(false);
    setRecentSectionExpanded(true);
    const persisted = buildPersistedSession();
    expect(persisted.favoritesSectionExpanded).toBe(false);
    expect(persisted.recentSectionExpanded).toBe(true);
    expect(persisted.recentPages).toEqual([{ name: "Twin", kind: "page", path: "pages/client-b/Twin.md" }]);

    const parsed = parsePersistedSession(JSON.stringify(persisted))!;
    setFavoritesSectionExpanded(true);
    setRecentSectionExpanded(false);
    applySidebarSession(parsed.sidebar);
    setRecentPages(parsed.recent);
    expect(favoritesSectionExpanded()).toBe(false);
    expect(recentSectionExpanded()).toBe(true);
    expect(recentPages()).toEqual([{ name: "Twin", kind: "page", path: "pages/client-b/Twin.md" }]);

    applySidebarSession({});
    expect(favoritesSectionExpanded()).toBe(true);
    expect(recentSectionExpanded()).toBe(true);
  });

  it("round-trips each right-sidebar item's graph-local disclosure state", () => {
    setRightSidebar([
      { kind: "page", name: "Expanded", pageKind: "page", path: "pages/duplicates/Expanded.md", collapsed: false },
      { kind: "block", uuid: "stable-block", page: "Source", pageKind: "page", path: "pages/duplicates/Source.md", collapsed: true },
    ]);
    const persisted = buildPersistedSession();
    expect(persisted.rightSidebarItems?.map((item) => item.collapsed)).toEqual([false, true]);

    const parsed = parsePersistedSession(JSON.stringify(persisted))!;
    setRightSidebar([]);
    applySidebarSession(parsed.sidebar);
    expect(rightSidebar()).toEqual(persisted.rightSidebarItems);

    applySidebarSession({ items: [{ kind: "page", name: "Legacy", pageKind: "page" }] });
    expect(rightSidebar()[0].collapsed).toBeUndefined();
  });

  it("accepts legacy pathless items and round-trips new exact paths", () => {
    applySidebarSession({ items: [
      { kind: "page", name: "Legacy", pageKind: "page" },
      { kind: "block", uuid: "legacy-id", page: "Legacy", pageKind: "page" },
    ] });
    expect(rightSidebar()).toEqual([
      { kind: "page", name: "Legacy", pageKind: "page" },
      { kind: "block", uuid: "legacy-id", page: "Legacy", pageKind: "page" },
    ]);

    const pathful = [
      { kind: "page" as const, name: "Twin", pageKind: "page" as const, path: "pages/noncanonical/Twin.md" },
      { kind: "block" as const, uuid: "twin-id", page: "Twin", pageKind: "page" as const, path: "pages/noncanonical/Twin.md" },
    ];
    applySidebarSession({ items: pathful });
    expect(rightSidebar()).toEqual(pathful);
  });

  it("replaces an incompatible same-name physical sidebar owner", () => {
    setRightSidebar([
      { kind: "page", name: "Twin", pageKind: "page", path: "pages/Twin.md" },
      { kind: "block", uuid: "canonical-block", page: "Twin", pageKind: "page", path: "pages/Twin.md" },
    ]);

    openPageInSidebar(testPageTarget({ name: "Twin", pageKind: "page", path: "pages/duplicates/Twin.md" }));
    expect(rightSidebar()).toEqual([
      { kind: "page", name: "Twin", pageKind: "page", path: "pages/duplicates/Twin.md", collapsed: false },
    ]);

    openBlockInSidebar({
      uuid: "third-owner-block",
      page: "Twin",
      pageKind: "page",
      path: "pages/third/Twin.md",
    });
    expect(rightSidebar()).toEqual([{
      kind: "block",
      uuid: "third-owner-block",
      page: "Twin",
      pageKind: "page",
      path: "pages/third/Twin.md",
    }]);
  });

  it("evicts an old same-name owner when an existing block UUID moves to an exact path", () => {
    setRightSidebar([
      { kind: "page", name: "Twin", pageKind: "page", path: "pages/Twin.md" },
      { kind: "block", uuid: "shared-block", page: "Twin", pageKind: "page", path: "pages/Twin.md" },
    ]);

    openBlockInSidebar({
      uuid: "shared-block",
      page: "Twin",
      pageKind: "page",
      path: "pages/duplicates/Twin.md",
    });

    expect(rightSidebar()).toEqual([{
      kind: "block",
      uuid: "shared-block",
      page: "Twin",
      pageKind: "page",
      path: "pages/duplicates/Twin.md",
      collapsed: false,
    }]);
  });

  it("rewrites duplicate restored journals panes to a previous page route", () => {
    const raw = JSON.stringify({
      tabs: journals().tabs,
      activeIndex: 0,
      layout: {
        kind: "split",
        dir: "row",
        ratio: 0.5,
        children: [
          { kind: "pane", paneId: "main", ...journals() },
          {
            kind: "pane",
            paneId: "pane-2",
            tabs: [
              {
                history: [
                  { kind: "page", name: "Previous", pageKind: "page" },
                  { kind: "journals" },
                ],
                pos: 1,
                pinned: false,
              },
            ],
            activeIndex: 0,
          },
        ],
      },
    });

    const parsed = parsePersistedSession(raw)!;

    expect(parsed.layout).toEqual({
      kind: "split",
      dir: "row",
      ratio: 0.5,
      children: [
        { kind: "pane", paneId: "main" },
        { kind: "pane", paneId: "pane-2" },
      ],
    });
    expect(parsed.snapshots.get("main")?.tabs[0].history[0]).toEqual({ kind: "journals" });
    expect(parsed.snapshots.get("pane-2")?.tabs[0].history[1]).toEqual({
      kind: "page",
      name: "Previous",
      pageKind: "page",
    });
  });
});


it("reports current session read failure without replacing live session state", async () => {
  setToasts([]);
  const before = buildPersistedSession();
  const read = vi.spyOn(backend(), "loadSession").mockRejectedValue(new Error("io:PermissionDenied"));
  await restoreSession();
  expect(buildPersistedSession()).toEqual(before);
  expect(toasts().some((t) => t.kind === "error" && t.message.includes("saved session"))).toBe(true);
  read.mockRestore();
  setToasts([]);
});
