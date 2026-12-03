import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { installMobileDrawerMode } from "../mobileDrawers";
import { resetTabsToJournals } from "../navigation/router";
import type { LoadGraphPathOutcome } from "../graph";
import type { PageEntry, PageInventoryEntry, PageRead } from "../types";
import { withOrdinaryParent } from "../namespaceInventory.test.support";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { activeDrawer, closeContextMenu, contextMenu, favorites, closeExportModal, closeSwitcher, completeActiveLeftNavigation, exportModal, resetLeftSidebarSections, setFavorites, setLeftSidebarOpen, setRecentPages, setRightSidebar, setRightSidebarOpen, sidebarOpen } from "../ui";
import { Sidebar, type GraphNavigationActions } from "./Sidebar";
import { current as currentRouter } from "../navigation";
import { ContextMenu } from "./ContextMenu";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { loadBrowserCore } from "../browserCore";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { setNavReuseTabs } from "../navSettings";
import { TabBar } from "./TabBar";
import { PageView } from "./Page";
import { setJournalFormats } from "../journal";

type MutableMedia = MediaQueryList & { matches: boolean; emit(): void };

function mobileMedia(): MutableMedia {
  const listeners = new Set<(event: MediaQueryListEvent) => void>();
  const media = {
    matches: true,
    media: "(max-width: 639px)",
    onchange: null,
    addEventListener: (_type: string, listener: EventListenerOrEventListenerObject) => {
      if (typeof listener === "function") listeners.add(listener as (event: MediaQueryListEvent) => void);
    },
    removeEventListener: (_type: string, listener: EventListenerOrEventListenerObject) => {
      if (typeof listener === "function") listeners.delete(listener as (event: MediaQueryListEvent) => void);
    },
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => true,
    emit() {
      const event = { matches: media.matches, media: media.media } as MediaQueryListEvent;
      listeners.forEach((listener) => listener(event));
    },
  } as MutableMedia;
  return media;
}

function page(name: string, path = `pages/${name.replaceAll("/", "___")}.md`): PageEntry {
  return { name, path, kind: "page", date_key: null };
}

function findText(root: ParentNode, selector: string, text: string): HTMLElement {
  const found = [...root.querySelectorAll<HTMLElement>(selector)]
    .find((element) => element.textContent?.trim() === text || element.textContent?.includes(text));
  if (!found) throw new Error(`Missing ${selector} containing ${JSON.stringify(text)}`);
  return found;
}

function dispatch(element: Element, type = "click", init: MouseEventInit = {}) {
  element.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, ...init }));
}

afterEach(() => {
  closeContextMenu();
  closeSwitcher();
  resetPageIndex();
  setFavorites([]);
  setRecentPages([]);
  setRightSidebar([]);
  setRightSidebarOpen(false);
  setLeftSidebarOpen(false);
  resetLeftSidebarSections();
  resetTabsToJournals();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

it.each([
  { kind: "page", path: "pages/Real.md" },
  { kind: "journal", path: "journals/2026_11_02.md" },
] as const)("acts on the $kind alias owner the favorite's click reads, from its menu", async ({ kind, path }) => {
  const { BrowserGraph } = await loadBrowserCore();
  const graph = new BrowserGraph([path], [new TextEncoder().encode("alias:: Nick\n\n- Owner body")]);
  const owner = JSON.parse(graph.get_page_by_path_json(path)).page as PageRead;
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
  await refreshPageIndex();
  const read = vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) =>
    JSON.parse(graph.get_page_json(name, kind === "journal")) as PageRead | null);
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue([]);
  vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue([]);
  loadSingle(owner);
  setFavorites([{ name: "Nick", kind: "page" }]);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "all-pages" }], pos: 0, pinned: false }], activeIndex: 0 });
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><Sidebar /><ContextMenu /><PageView /></>, root);
  try {
    const row = findText(root, "#sidebar-favorites-list .nav-page", "Nick");
    dispatch(row, "contextmenu", { button: 2 });
    await vi.waitFor(() => expect(contextMenu()).toMatchObject({ name: owner.name, pageKind: kind }));
    expect(read).toHaveBeenCalledWith("Nick", kind);
    document.querySelector<HTMLButtonElement>('[data-page-action-id="copy-export"]')!.click();
    expect(exportModal()).toEqual({ ids: [owner.blocks[0].id] });
    closeExportModal();
    // Favorite membership stays on the row the menu was opened on.
    dispatch(row, "contextmenu", { button: 2 });
    await vi.waitFor(() => expect(contextMenu()).toMatchObject({ name: owner.name, pageKind: kind }));
    const toggle = document.querySelector<HTMLButtonElement>('[data-page-action-id="favorite-toggle"]')!;
    expect(toggle.textContent).toContain("Remove");
    toggle.click();
    expect(favorites()).toEqual([]);
    setFavorites([{ name: "Nick", kind: "page" }]);
    const again = findText(root, "#sidebar-favorites-list .nav-page", "Nick");
    dispatch(again);
    await vi.waitFor(() => {
      expect(root.querySelector(".page-blocks")?.textContent).toContain("Owner body");
      expect(currentRouter().route()).toMatchObject({ name: owner.name, pageKind: kind, path });
    });
    expect(read).toHaveBeenCalledWith("Nick", kind);
    expect(again.classList.contains("active")).toBe(false);
  } finally { dispose(); graph.free(); closeExportModal(); resetStore(); }
});

it("still offers Rename for an unopened ordinary favorite after its menu read", async () => {
  const { BrowserGraph } = await loadBrowserCore();
  const graph = new BrowserGraph(["pages/Real.md"], [new TextEncoder().encode("- Real body")]);
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
  await refreshPageIndex();
  vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) =>
    JSON.parse(graph.get_page_json(name, kind === "journal")) as PageRead | null);
  setFavorites([{ name: "Real", kind: "page" }]);
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><Sidebar /><ContextMenu /></>, root);
  try {
    dispatch(findText(root, "#sidebar-favorites-list .nav-page", "Real"), "contextmenu", { button: 2 });
    await vi.waitFor(() => expect(contextMenu()).toMatchObject({ name: "Real", path: "pages/Real.md" }));
    expect(document.querySelector('[data-page-action-id="rename-page"]')).not.toBeNull();
  } finally { dispose(); graph.free(); }
});

it("opens the file its click reads from a date favorite's menu under overlapping journal formats", async () => {
  const { BrowserGraph } = await loadBrowserCore();
  const encode = (text: string) => new TextEncoder().encode(text);
  // yyyy-dd-MM files with yyyy-MM-dd titles: the string "2026-11-02" names one day as a title, another as a file stem.
  const files: Array<[string, string]> = [
    ["logseq/config.edn", '{:journal/page-title-format "yyyy-MM-dd" :journal/file-name-format "yyyy-dd-MM"}'],
    ["journals/2026-02-11.md", "- November second"],
    ["journals/2026-11-02.md", "- February eleventh"],
  ];
  const graph = new BrowserGraph(files.map(([path]) => path), files.map(([, text]) => encode(text)));
  setJournalFormats("yyyy-MM-dd", "yyyy-dd-MM");
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
  await refreshPageIndex();
  vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) =>
    JSON.parse(graph.get_page_json(name, kind === "journal")) as PageRead | null);
  const clickRead = JSON.parse(graph.get_page_json("2026-11-02", true)) as PageRead;
  setFavorites([{ name: "2026-11-02", kind: "journal" }]);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "all-pages" }], pos: 0, pinned: false }], activeIndex: 0 });
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><Sidebar /><ContextMenu /></>, root);
  try {
    dispatch(findText(root, "#sidebar-favorites-list .nav-page", "2026-11-02"), "contextmenu", { button: 2 });
    await vi.waitFor(() => expect(contextMenu()).toMatchObject({ path: clickRead.id }));
    document.querySelector<HTMLButtonElement>('[data-page-action-id="open"]')!.click();
    expect(currentRouter().route()).toMatchObject({ kind: "page", path: clickRead.id });
  } finally { dispose(); graph.free(); setJournalFormats(null, null); }
});

describe("typed journal favorite with an ordinary alias of the same name", () => {
  const journal = { kind: "page", name: "Launch Day", pageKind: "journal", path: "journals/Launch Day.md" } as const;
  const ordinary = { kind: "page", name: "Owner", pageKind: "page", path: "pages/Owner.md" } as const;

  async function publishFavorite(withJournal = true) {
    const { BrowserGraph } = await loadBrowserCore();
    const files = [[journal.path, "- Journal body"], [ordinary.path, "alias:: Launch Day\n\n- Ordinary body"]]
      .slice(withJournal ? 0 : 1);
    const graph = new BrowserGraph(
      files.map(([path]) => path),
      files.map(([, text]) => new TextEncoder().encode(text)),
    );
    try {
      vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
      await refreshPageIndex();
    } finally { graph.free(); }
    setFavorites([{ name: journal.name, kind: journal.pageKind }]);
  }

  function favorite(root: ParentNode) {
    return findText(root, "#sidebar-favorites-list .nav-page", journal.name);
  }

  it("focuses the open journal file for the typed journal favorite", async () => {
    await publishFavorite();
    setNavReuseTabs(true);
    resetPaneLayoutToSingle({ tabs: [
      { history: [{ kind: "journals" }], pos: 0, pinned: false },
      { history: [ordinary], pos: 0, pinned: false },
      { history: [journal], pos: 0, pinned: false },
    ], activeIndex: 0 });
    const router = currentRouter();
    const [source, , journalTab] = router.tabs();
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <Sidebar />, root);
    try {
      dispatch(favorite(root));
      expect(router.activeId()).toBe(journalTab.id);
      expect(router.tabRoute(source)).toEqual({ kind: "journals" });
      expect(favorite(root).classList.contains("active")).toBe(true);
      router.setActiveTab(router.tabs()[1].id);
      expect(favorite(root).classList.contains("active")).toBe(false);
    } finally { dispose(); }
  });

  it("never takes the ordinary alias owner for a favorite whose journal file is gone", async () => {
    await publishFavorite(false);
    setNavReuseTabs(true);
    resetPaneLayoutToSingle({ tabs: [
      { history: [{ kind: "journals" }], pos: 0, pinned: false },
      { history: [ordinary], pos: 0, pinned: false },
    ], activeIndex: 0 });
    const router = currentRouter();
    const [source, owner] = router.tabs();
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <><Sidebar /><TabBar router={router} /></>, root);
    try {
      dispatch(favorite(root), "auxclick", { button: 1 });
      const background = router.tabs().find(tab => tab.id !== source.id && tab.id !== owner.id)!;
      expect(root.querySelector(`[data-tab-id="${background.id}"] .tab-title`)?.textContent).toBe(journal.name);
      dispatch(favorite(root));
      expect(router.activeId()).not.toBe(owner.id);
      expect(router.route()).toMatchObject({ name: journal.name, pageKind: "journal" });
    } finally { dispose(); }
  });

  it("exports the journal from the favorite's context menu", async () => {
    await publishFavorite();
    for (const route of [journal, ordinary]) {
      loadSingle({ name: route.name, title: route.name, id: route.path, kind: route.pageKind, pre_block: null,
        blocks: [{ id: route.pageKind + "-favorite-block", raw: route.name, children: [], collapsed: false }] });
    }
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <><Sidebar /><ContextMenu /></>, root);
    try {
      dispatch(favorite(root), "contextmenu", { button: 2 });
      (await vi.waitFor(() => document.querySelector<HTMLButtonElement>('[data-page-action-id="copy-export"]')!)).click();
      expect(exportModal()).toEqual({ ids: ["journal-favorite-block"] });
    } finally { dispose(); closeExportModal(); resetStore(); }
  });

  it("titles the background tab with the journal's name before reading", async () => {
    await publishFavorite();
    resetPaneLayoutToSingle({ tabs: [{ history: [ordinary], pos: 0, pinned: false }], activeIndex: 0 });
    const router = currentRouter();
    const source = router.activeId();
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <><Sidebar /><TabBar router={router} /></>, root);
    try {
      dispatch(favorite(root), "auxclick", { button: 1 });
      expect(router.activeId()).toBe(source);
      const background = router.tabs().find(tab => tab.id !== source)!;
      expect(router.tabRoute(background)).toMatchObject({ name: journal.name, pageKind: "journal" });
      expect(root.querySelector(`[data-tab-id="${background.id}"] .tab-title`)?.textContent).toBe(journal.name);
    } finally { dispose(); }
  });
});

describe("GH #161 successful left-navigation boundary", () => {
  it("closes and focuses only after a mounted active in-window destination succeeds", async () => {
    const media = mobileMedia();
    vi.stubGlobal("matchMedia", vi.fn(() => media));
    const uninstallMode = installMobileDrawerMode();

    const pages = [
      page("A path target", "pages/nested/a-path-target.md"),
      page("Namespace"),
      page("Namespace/Child"),
      ...Array.from({ length: 303 }, (_, index) => page(`Filler ${String(index).padStart(3, "0")}`)),
    ];
    // Each row carries the tree parent the store answers.
    const entries: PageInventoryEntry[] = pages.map((row) => withOrdinaryParent({
      key: row.name.toLowerCase(),
      name: row.name,
      is_journal: false,
      day: null,
      target: { kind: "existing", id: row.path, others: [] },
    }));
    vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", entries });
    vi.spyOn(backend(), "listKnownGraphs").mockResolvedValue([
      { name: "Known graph", path: "/graphs/known" },
    ]);
    await refreshPageIndex();

    let knownOutcome: LoadGraphPathOutcome = { kind: "aborted" };
    let pickedOutcome: LoadGraphPathOutcome = { kind: "aborted" };
    let createdOutcome: LoadGraphPathOutcome = { kind: "aborted" };
    let knownFailure: unknown;
    let pickedFailure: unknown;
    let createdFailure: unknown;
    const actions: GraphNavigationActions = {
      openKnown: vi.fn(async () => {
        if (knownFailure) throw knownFailure;
        return knownOutcome;
      }),
      openPicked: vi.fn(async () => {
        if (pickedFailure) throw pickedFailure;
        return pickedOutcome;
      }),
      createNew: vi.fn(async () => {
        if (createdFailure) throw createdFailure;
        return createdOutcome;
      }),
    };

    setFavorites([{ name: "Favorite same page", kind: "page" }]);
    setRecentPages([{ name: "Recent destination", kind: "page" }]);
    const completion = vi.fn(completeActiveLeftNavigation);
    const root = document.createElement("div");
    const main = document.createElement("main");
    main.className = "main-content";
    main.tabIndex = -1;
    document.body.append(root, main);
    const dispose = render(() => (
      <Sidebar onActiveNavigationComplete={completion} graphActions={actions} />
    ), root);

    const armLeft = () => {
      setRightSidebarOpen(false);
      setLeftSidebarOpen(true);
      expect(activeDrawer()).toBe("left");
    };
    const expectCompleted = async (before: number) => {
      await vi.waitFor(() => expect(completion).toHaveBeenCalledTimes(before + 1));
      expect(sidebarOpen()).toBe(false);
      expect(document.activeElement).toBe(main);
    };
    const expectNotCompleted = async (before: number) => {
      await Promise.resolve();
      await Promise.resolve();
      expect(completion).toHaveBeenCalledTimes(before);
    };
    const graphMenu = async () => {
      dispatch(root.querySelector(".graph-switch-btn")!);
      return vi.waitFor(() => {
        const menu = root.querySelector<HTMLElement>(".graph-switch-menu");
        expect(menu).not.toBeNull();
        return menu!;
      });
    };

    try {
      // Positive synchronous destinations, including same-page navigation and
      // the full All pages view, close through the shared callback.
      currentRouter().openPageTarget({ name: "Before journals", pageKind: "page" });
      armLeft();
      let before = completion.mock.calls.length;
      dispatch(findText(root, ".nav-item", "Journals"));
      await expectCompleted(before);
      expect(currentRouter().route().kind).toBe("journals");

      currentRouter().openPageTarget({ name: "Favorite same page", pageKind: "page" });
      armLeft();
      before = completion.mock.calls.length;
      dispatch(findText(root, "#sidebar-favorites-list .nav-page", "Favorite same page"));
      await expectCompleted(before);
      expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Favorite same page" });

      armLeft();
      before = completion.mock.calls.length;
      dispatch(findText(root, "#sidebar-recent-list .nav-page", "Recent destination"));
      await expectCompleted(before);
      expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Recent destination" });

      armLeft();
      before = completion.mock.calls.length;
      dispatch(findText(root, ".nav-section-header", "All pages"));
      await expectCompleted(before);
      expect(currentRouter().route()).toMatchObject({ kind: "all-pages" });
      expect(root.textContent).not.toContain("A path target");

      armLeft();
      before = completion.mock.calls.length;
      dispatch(findText(root, ".nav-section-header", "Namespaces"));
      await expectNotCompleted(before);
      expect(sidebarOpen()).toBe(true);
      const namespace = await vi.waitFor(() => findText(root, ".ns-node-label", "Namespace"));
      dispatch(namespace);
      await expectCompleted(before);
      expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Namespace" });

      // Disclosures are not navigation completion. Namespace-node
      // disclosure is exercised separately from its adjacent page label.
      armLeft();
      before = completion.mock.calls.length;
      dispatch(root.querySelector('[data-sidebar-section="favorites"]')!);
      dispatch(root.querySelector('[data-sidebar-section="recent"]')!);
      dispatch(findText(root, ".nav-section-header", "Namespaces"));
      await expectNotCompleted(before);
      expect(sidebarOpen()).toBe(true);

      // Namespace disclosure remains independent of All pages navigation.
      dispatch(findText(root, ".nav-section-header", "Namespaces"));
      const namespaceToggle = await vi.waitFor(() => root.querySelector<HTMLElement>(".ns-node-toggle")!);
      dispatch(namespaceToggle);
      await expectNotCompleted(before);

      // Modified rows preserve the semantic surface they opened: Shift replaces
      // the left drawer with the right drawer; middle/new-tab and context menu
      // leave the left drawer active. None reports active left navigation.
      resetLeftSidebarSections();
      armLeft();
      before = completion.mock.calls.length;
      dispatch(findText(root, "#sidebar-favorites-list .nav-page", "Favorite same page"), "click", { shiftKey: true });
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("right");

      armLeft();
      before = completion.mock.calls.length;
      dispatch(findText(root, "#sidebar-favorites-list .nav-page", "Favorite same page"), "auxclick", { button: 1 });
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("left");

      dispatch(findText(root, "#sidebar-favorites-list .nav-page", "Favorite same page"), "contextmenu", { clientX: 10, clientY: 20 });
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("left");
      closeContextMenu();

      // Known graph: loaded/already-current are the only in-place outcomes that
      // complete. Shift/peer, focused-existing, aborted, and rejection retain the
      // drawer even though the graph menu itself closes immediately.
      knownOutcome = { kind: "loaded", root: "/graphs/known" };
      before = completion.mock.calls.length;
      let menu = await graphMenu();
      dispatch(findText(menu, ".graph-switch-row", "Known graph"));
      await expectCompleted(before);
      expect(root.querySelector(".graph-switch-menu")).toBeNull();

      armLeft();
      knownOutcome = { kind: "loaded", root: "/graphs/known" };
      before = completion.mock.calls.length;
      menu = await graphMenu();
      dispatch(findText(menu, ".graph-switch-row", "Known graph"), "click", { shiftKey: true });
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("left");

      for (const outcome of [
        { kind: "aborted" } as const,
        { kind: "focused_existing" } as const,
      ]) {
        knownOutcome = outcome;
        before = completion.mock.calls.length;
        menu = await graphMenu();
        dispatch(findText(menu, ".graph-switch-row", "Known graph"));
        await expectNotCompleted(before);
        expect(activeDrawer()).toBe("left");
      }

      knownFailure = new Error("load failed");
      before = completion.mock.calls.length;
      menu = await graphMenu();
      dispatch(findText(menu, ".graph-switch-row", "Known graph"));
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("left");
      knownFailure = undefined;

      // Picker cancel/failed load are negative. already_current and a completed
      // new-graph load are positive awaited outcomes.
      pickedOutcome = { kind: "aborted" };
      before = completion.mock.calls.length;
      menu = await graphMenu();
      dispatch(findText(menu, ".ctx-item", "Open graph…"));
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("left");

      pickedFailure = new Error("picker load failed");
      before = completion.mock.calls.length;
      menu = await graphMenu();
      dispatch(findText(menu, ".ctx-item", "Open graph…"));
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("left");
      pickedFailure = undefined;

      pickedOutcome = { kind: "already_current", root: "/graphs/known" };
      before = completion.mock.calls.length;
      menu = await graphMenu();
      dispatch(findText(menu, ".ctx-item", "Open graph…"));
      await expectCompleted(before);

      armLeft();
      createdOutcome = { kind: "loaded", root: "/graphs/new" };
      before = completion.mock.calls.length;
      menu = await graphMenu();
      dispatch(findText(menu, ".ctx-item", "New graph…"));
      await expectCompleted(before);

      armLeft();
      createdOutcome = { kind: "aborted" };
      before = completion.mock.calls.length;
      menu = await graphMenu();
      dispatch(findText(menu, ".ctx-item", "New graph…"));
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("left");

      createdFailure = new Error("create failed");
      before = completion.mock.calls.length;
      menu = await graphMenu();
      dispatch(findText(menu, ".ctx-item", "New graph…"));
      await expectNotCompleted(before);
      expect(activeDrawer()).toBe("left");

      // The same completion callback is deliberately a no-op at the 640+
      // persistent-sidebar boundary: navigation still succeeds, but it neither
      // closes the sidebar nor steals focus from an ordinary desktop target.
      media.matches = false;
      media.emit();
      setLeftSidebarOpen(true);
      const desktopFocus = document.createElement("button");
      document.body.appendChild(desktopFocus);
      desktopFocus.focus();
      before = completion.mock.calls.length;
      dispatch(findText(root, "#sidebar-favorites-list .nav-page", "Favorite same page"));
      await vi.waitFor(() => expect(completion).toHaveBeenCalledTimes(before + 1));
      expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Favorite same page" });
      expect(sidebarOpen()).toBe(true);
      expect(document.activeElement).toBe(desktopFocus);
      expect(completion.mock.results.at(-1)?.value).toBe(false);
    } finally {
      dispose();
      media.matches = false;
      media.emit();
      uninstallMode();
    }
  });
});
