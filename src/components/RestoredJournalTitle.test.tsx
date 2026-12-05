import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { flushPage, resetStore } from "../document";
import type { PageMail } from "../document/host/protocol";
import { bindHost } from "../document/host/wiring";
import { applyConfigDerivedState } from "../graph";
import { setGraphMeta } from "../graphSession";
import { journalTitle, localDateFromDayKey, resyncCurrentDayForTest, setJournalFormats } from "../journal";
import { goAdjacentJournal } from "../keybindings";
import { mockBackend } from "../mock";
import { open, paneRouter, resetPaneLayoutToSingle, sameRoute } from "../navigation";
import { PaneContext } from "../paneContext";
import type { Route } from "../routeTypes";
import { applyParsedSession, buildPersistedSession, parsePersistedSession } from "../session";
import { maybeEditorIn } from "../tests/editorDriver";
import { setToasts } from "../toasts";
import { applySidebarSession, closeSettings, closeSwitcher, openSettings, openSwitcher, rightSidebar, setJournalConflicts, setRecentPages, setShowCarryButtons, showCarryButtons } from "../ui";
import { SurfaceContext } from "./Block";
import { PageView } from "./Page";
import { RightSidebar } from "./RightSidebar";
import { CalendarJump } from "./CalendarJump";
import { QuickSwitcher } from "./QuickSwitcher";
import { Sidebar } from "./Sidebar";
import { Settings } from "./Settings";
import { PageConflictResolution } from "./ConflictResolution";
import { ContextMenu } from "./ContextMenu";

afterEach(() => {
  applySidebarSession({ right: false, items: [] });
  resetPaneLayoutToSingle();
  resetStore();
  setGraphMeta(null);
  setJournalFormats(null, null);
  setRecentPages([]);
  closeSwitcher();
  vi.useRealTimers();
  resyncCurrentDayForTest();
  setToasts([]);
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

function mockVacantDays() {
  vi.spyOn(backend(), "journalContentDays").mockResolvedValue([]);
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
  return vi.spyOn(backend(), "journalDay").mockImplementation(async day => {
    const name = journalTitle(localDateFromDayKey(day));
    return {
      page: { name, title: name, id: `journals/${day}.md`, day, kind: "journal", proposed: true, rev: null, pre_block: null, blocks: [] },
      journal: { day, proposed: true, unreadable: null },
    };
  });
}

it("a written date link to a vacant day keeps Today controls and adjacent navigation", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 10, 9, 12));
  resyncCurrentDayForTest();
  const carry = showCarryButtons();
  setShowCarryButtons(true);
  const graph = mockBackend({ files: {
    "pages/Links.md": "- [[2026-11-09]] [[2026-11-03]]\n",
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(loaded.meta, null);
  vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
  const ask = mockVacantDays();
  const links = { kind: "page", name: "Links", pageKind: "page" } as const;
  const router = paneRouter("main");
  restore({ layout: savedPane("main", links) });
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <PageView />, root);
  const clickLink = async (label: string) => {
    const ref = await vi.waitFor(() => {
      const found = [...root.querySelectorAll<HTMLElement>(".page-ref")].find(el => el.textContent?.includes(label));
      expect(found).toBeDefined();
      return found!;
    });
    ref.click();
  };
  try {
    await clickLink("2026-11-09");
    await vi.waitFor(() => {
      expect(root.querySelector(".today-sections-customize")).toBeTruthy();
      expect(root.querySelector(".carry-btn-prev")).toBeTruthy();
      expect(root.querySelector(".page-trailing-block-target")).toBeTruthy();
    });
    goAdjacentJournal(1);
    await vi.waitFor(() => expect(router.route()).toMatchObject({ day: 20261110 }));
    router.openPageTarget(links, { inPlace: true });
    await clickLink("2026-11-03");
    await vi.waitFor(() => expect(root.querySelector(".carry-btn-push")).toBeTruthy());
    goAdjacentJournal(-1);
    await vi.waitFor(() => expect(router.route()).toMatchObject({ day: 20261102 }));
    expect(ask).toHaveBeenLastCalledWith(20261102);
  } finally { dispose(); setShowCarryButtons(carry); }
});

it.each(["Recent", "Quick Switcher"])("reopens a vacant calendar day from %s before and after session restore", async source => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 10, 9, 12));
  resyncCurrentDayForTest();
  vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  mockVacantDays();
  const other = { kind: "page", name: "Elsewhere", pageKind: "page" } as const;
  const router = paneRouter("main");
  const day = 20261112;
  const path = "journals/20261112.md";
  const name = journalTitle(localDateFromDayKey(day));
  restore({ layout: savedPane("main", other) });
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><CalendarJump /><Sidebar /><QuickSwitcher /><main><PageView /></main></>, root);
  const assertEditable = () => vi.waitFor(() => {
    expect(router.route()).toMatchObject({ day, path, proposed: true });
    expect(root.querySelector(`main .page-section[data-page-name="${name}"] .page-trailing-block-target`)).toBeTruthy();
  });
  try {
    root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!.click();
    [...root.querySelectorAll<HTMLButtonElement>(".dp-cell")]
      .find(button => button.textContent?.trim() === "12")!.click();
    await assertEditable();
    for (const restart of [false, true]) {
      router.openPageTarget(other, { inPlace: true });
      if (restart) {
        const saved = buildPersistedSession();
        resetStore();
        setRecentPages([]);
        restore(saved);
      }
      reopenRecent(root, source, name);
      await assertEditable();
    }
  } finally { dispose(); }
});

it("reopens a legacy journal Recent entry by its written name", async () => {
  const name = "2026-11-12";
  const other = { kind: "page", name: "Elsewhere", pageKind: "page" } as const;
  const read = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  restore({
    layout: savedPane("main", other),
    recentPages: [{ name, kind: "journal" }],
  });
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><Sidebar /><PageView /></>, root);
  try {
    root.querySelector<HTMLElement>("#sidebar-recent-list .nav-page")!.click();
    await vi.waitFor(() => expect(read).toHaveBeenCalledWith(name, "journal"));
    expect(paneRouter("main").route()).toMatchObject({ name, pageKind: "journal" });
    expect(paneRouter("main").route()).not.toHaveProperty("path");
  } finally { dispose(); }
});

function reopenRecent(root: HTMLElement, source: string, name: string) {
  if (source === "Quick Switcher") openSwitcher();
  const selector = source === "Recent" ? "#sidebar-recent-list .nav-page" : ".switcher-row";
  const row = [...root.querySelectorAll<HTMLElement>(selector)].find(el => el.textContent?.includes(name));
  expect(row).toBeDefined();
  if (source === "Recent") row!.click();
  else row!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
}

it.each(["Recent", "Quick Switcher"])("keeps a legacy duplicate-day file pinned in %s", async source => {
  const keeper = "journals/2026_11_12.md";
  const stray = "pages/2026-11-12.md";
  const graph = mockBackend({ files: {
    [keeper]: "- Canonical journal body\n",
    [stray]: "- Pinned duplicate body\n",
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(loaded.meta, null);
  const day = 20261112;
  const name = journalTitle(localDateFromDayKey(day));
  expect(await graph.journalDay(day)).toMatchObject({ page: { id: keeper, name } });
  expect(await graph.getPageByPath(stray)).toMatchObject({ id: stray, name });
  const exact = vi.spyOn(backend(), "getPageByPath").mockImplementation(graph.getPageByPath);
  vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
  const select = vi.spyOn(backend(), "journalDay").mockImplementation(graph.journalDay);
  restore({
    layout: savedPane("main", { kind: "page", name: "Elsewhere", pageKind: "page" }),
    recentPages: [{ name, kind: "journal", path: stray }],
  });
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><Sidebar /><QuickSwitcher /><main><PageView /></main></>, root);
  try {
    reopenRecent(root, source, name);
    await vi.waitFor(() => expect(root.querySelector("main")?.textContent).toContain("Pinned duplicate body"));
    expect(paneRouter("main").route()).toMatchObject({ name, path: stray });
    expect(exact).toHaveBeenCalledWith(stray, expect.any(Function));
    expect(select).not.toHaveBeenCalled();
  } finally { dispose(); }
});

describe("reopen_by_stored_path", () => {
  const surfaces = ["Recent", "Quick Switcher", "tab", "sidebar"] as const;
  const cases: { change: string; before: Record<string, string>; after: Record<string, string>; body?: string }[] = [
    { change: "alternate delivery", before: {}, after: { "journals/2026-11-12.md": "- Delivered under an alternate name\n" }, body: "Delivered under an alternate name" },
    { change: "filename format", before: {}, after: { "logseq/config.edn": '{:journal/file-name-format "yyyy-MM-dd"}' } },
    { change: "replacement file", before: { "journals/2026_11_12.md": "- Previous file\n" }, after: { "journals/2026-11-12.md": "- Replacement file\n" }, body: "Replacement file" },
  ];
  for (const { change, before, after, body } of cases) {
    it.each(surfaces)("follows the current day after " + change + " from %s", async source => {
      vi.useFakeTimers({ toFake: ["Date"] });
      vi.setSystemTime(new Date(2026, 10, 9, 12));
      resyncCurrentDayForTest();
      const day = 20261112;
      const initial = mockBackend({ files: before });
      const current = mockBackend({ files: after });
      const firstGraph = await initial.loadGraph("");
      const nextGraph = await current.loadGraph("");
      if (firstGraph.kind !== "loaded" || nextGraph.kind !== "loaded") throw new Error("Expected two loaded graphs");
      applyConfigDerivedState(firstGraph.meta, null);
      const initialAnswer = await initial.journalDay(day);
      const currentAnswer = await current.journalDay(day);
      expect(initialAnswer.page?.id).toBe("journals/2026_11_12.md");
      expect(currentAnswer.page?.id).toBe("journals/2026-11-12.md");
      const select = vi.spyOn(backend(), "journalDay").mockImplementation(initial.journalDay);
      const named = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
      const exact = vi.spyOn(backend(), "getPageByPath").mockImplementation(initial.getPageByPath);
      vi.spyOn(backend(), "journalContentDays").mockResolvedValue([]);

      const other = { kind: "page", name: "Elsewhere", pageKind: "page" } as const;
      const router = paneRouter("main");
      const name = journalTitle(localDateFromDayKey(day));
      restore({ layout: savedPane("main", other) });
      const root = document.body.appendChild(document.createElement("div"));
      const mount = () => render(() => <><CalendarJump /><Sidebar /><QuickSwitcher /><main><PageView /></main><RightSidebar /></>, root);
      let dispose = mount();
      const visibleDay = () => root.querySelector(source === "sidebar" ? ".rs-item-body" : `main [data-page-name="${name}"]`);
      try {
        root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!.click();
        const cell = [...root.querySelectorAll<HTMLButtonElement>(".dp-cell")]
          .find(button => button.textContent?.trim() === "12")!;
        cell.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: source === "sidebar" }));
        await vi.waitFor(() => expect(visibleDay()?.querySelector(".page-trailing-block-target")).toBeTruthy());
        if (source === "Recent" || source === "Quick Switcher") router.openPageTarget(other, { inPlace: true });
        const saved = buildPersistedSession();
        dispose();
        // A live launcher can have an old admitted page in the working set.
        // The restored tab and card also exercise a cold load.
        if (source === "tab" || source === "sidebar") resetStore();
        applyConfigDerivedState(nextGraph.meta, null);
        restore(saved);
        select.mockClear().mockImplementation(current.journalDay);
        named.mockClear();
        exact.mockClear().mockImplementation(current.getPageByPath);
        dispose = mount();
        if (source === "Recent" || source === "Quick Switcher") reopenRecent(root, source, name);
        const path = currentAnswer.page!.id;
        const proposed = currentAnswer.journal.proposed;
        await vi.waitFor(() => {
          expect(source === "sidebar" ? rightSidebar()[0] : router.route()).toMatchObject({ day, path, proposed });
          expect(visibleDay()?.querySelector(".page-trailing-block-target")).toBeTruthy();
          if (body) expect(visibleDay()?.textContent).toContain(body);
        });
        expect(select.mock.calls).toEqual([[day]]);
        if (source === "sidebar") {
          root.querySelector<HTMLButtonElement>(".rs-item .rs-actions-button")!.click();
          document.querySelector<HTMLButtonElement>('[data-right-sidebar-item-action="open-as-page"]')!.click();
          await vi.waitFor(() => {
            expect(router.route()).toMatchObject({ day, path, proposed });
            expect(root.querySelector("main .page-trailing-block-target")).toBeTruthy();
          });
          expect(select.mock.calls).toEqual([[day], [day]]);
        }
        expect(exact).not.toHaveBeenCalled();
        expect(named.mock.calls.some(([target]) => target === name)).toBe(false);
      } finally { dispose(); }
    });
  }
});

describe("reselect_exact_pick", () => {
  const day = 20261112;
  const keeper = "journals/2026_11_12.md";
  const path = "pages/2026-11-12.md";
  const elsewhere = { kind: "page", name: "Elsewhere", pageKind: "page" } as const;
  const authoredId = "23456789-1234-4234-8234-123456789abc";
  const reopenCases = [
    { source: "Settings", reopen: "tab" },
    { source: "conflicts", reopen: "tab" },
    { source: "route", reopen: "tab" },
    { source: "Recent", reopen: "tab" },
    { source: "Quick Switcher", reopen: "tab" },
    { source: "conflicts", reopen: "sidebar" },
    { source: "zoom", reopen: "position" },
    { source: "zoom", reopen: "authored ID" },
    { source: "Settings", reopen: "missing" },
  ];

  it.each(reopenCases)("keeps a file picked from $source after restart ($reopen)", async ({ source, reopen }) => {
    const zoom = source === "zoom";
    const graph = mockBackend({ files: {
      [keeper]: "- Sibling body\n",
      [path]: "- Picked body\n" + (reopen === "authored ID" ? `  id:: ${authoredId}\n` : ""),
    } });
    const loaded = await graph.loadGraph("");
    if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
    applyConfigDerivedState(loaded.meta, null);
    const picked = await graph.getPageByPath(path);
    if (!picked) throw new Error("Expected the duplicate file");
    const name = picked.name;
    expect(await graph.journalDay(day)).toMatchObject({ page: { id: keeper, name } });

    vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
    const exact = vi.spyOn(backend(), "getPageByPath").mockImplementation(graph.getPageByPath);
    const select = vi.spyOn(backend(), "journalDay").mockImplementation(graph.journalDay);
    vi.spyOn(backend(), "onPageMail").mockImplementation(callback => {
      hostMail = callback;
      return Promise.resolve(() => {});
    });
    vi.spyOn(backend(), "pageWindowReloaded").mockImplementation(graph.pageWindowReloaded);
    vi.spyOn(backend(), "pageOpen").mockImplementation(graph.pageOpen);
    vi.spyOn(backend(), "pageClose").mockImplementation(graph.pageClose);
    vi.spyOn(backend(), "pageSaveNow").mockImplementation(graph.pageSaveNow);
    vi.spyOn(backend(), "pageWait").mockImplementation(graph.pageWait);
    vi.spyOn(backend(), "pageSubmit").mockImplementation(graph.pageSubmit);
    await bindHost();
    if (!hostMail) throw new Error("Expected a bound page host");
    const unsubscribe = await graph.onPageMail(hostMail);

    const inventory = [{ title: name, day, files: [
      { name: keeper.split("/")[1], path: keeper, preview: "Sibling body", canonical: true },
      { name: path.split("/")[1], path, preview: "Picked body", canonical: false },
    ] }];
    vi.spyOn(backend(), "listJournalConflicts").mockResolvedValue(inventory);
    vi.spyOn(backend(), "duplicateJournalDiff").mockResolvedValue(null);
    vi.spyOn(backend(), "listBackups").mockResolvedValue([]);
    vi.spyOn(backend(), "getBackupKeep").mockResolvedValue(12);
    const pick = { kind: "page", name, pageKind: "journal", path } as const;
    const main = savedPane("main", elsewhere);
    const backgroundDay = { ...pick, day, proposed: false };
    const tabs = zoom ? main.tabs : [...main.tabs, { history: [backgroundDay], pos: 0, pinned: false }];
    restore({ layout: { ...main, tabs }, recentPages: [{ name, kind: "journal", path }] });
    const router = paneRouter("main");
    const root = document.body.appendChild(document.createElement("div"));
    const mount = () => render(() => <>
      <Sidebar /><QuickSwitcher /><Settings />
      <aside><PageConflictResolution conflict={{
        id: `journal:${keeper}`, source: "duplicate-journal", page_name: name, page_path: keeper,
        kind: "journal", sides: [{ role: "mine", label: keeper, path: keeper }, { role: "theirs", label: path, path }],
      }} /></aside>
      <main><PageView /></main><RightSidebar /><ContextMenu />
    </>, root);
    let dispose = mount();
    const body = () => root.querySelector(reopen === "sidebar" ? ".rs-item-body" : "main");
    const assertPicked = (scope = body) => vi.waitFor(() => {
      expect(scope()?.textContent).toContain("Picked body");
      expect(scope()?.textContent).not.toContain("Sibling body");
    });
    try {
      if (source === "Settings" || source === "conflicts") {
        if (source === "Settings") openSettings("backups");
        const scope = source === "Settings" ? ".settings-modal" : "aside";
        const button = await vi.waitFor(() => {
          const found = [...root.querySelectorAll<HTMLButtonElement>(`${scope} [data-journal-conflict="${path}"] button`)]
            .find(el => el.textContent?.trim() === "Open");
          expect(found).toBeDefined();
          return found!;
        });
        button.click();
      } else if (source === "Recent" || source === "Quick Switcher") {
        reopenRecent(root, source, name);
      } else {
        router.openPageTarget(pick);
      }

      if (!zoom) {
        expect(router.tabs()).toHaveLength(2);
        expect(router.activeId()).toBe(router.tabs()[1].id);
      }
      if (zoom) {
        await assertPicked();
        const block = root.querySelector<HTMLElement>("main .ls-block[data-block-id]")!;
        open(block.dataset.blockId!);
        await assertPicked(() => root.querySelector("main .zoomed-block"));
      }
      if (reopen === "sidebar") {
        await assertPicked(() => root.querySelector("main"));
        root.querySelector<HTMLButtonElement>("main [data-page-actions-trigger]")!.click();
        document.querySelector<HTMLButtonElement>('[data-page-action-id="open-sidebar"]')!.click();
        await assertPicked();
        router.openPageTarget(elsewhere, { inPlace: true });
      }

      const saved = buildPersistedSession();
      dispose();
      resetStore();
      restore(saved);
      await bindHost();
      exact.mockClear();
      select.mockClear();
      if (reopen === "missing") {
        const remaining = mockBackend({ files: { [keeper]: "- Sibling body\n" } });
        const reopened = await remaining.loadGraph("");
        if (reopened.kind !== "loaded") throw new Error("Expected the graph with the remaining journal");
        applyConfigDerivedState(reopened.meta, null);
        exact.mockImplementation(remaining.getPageByPath);
        select.mockImplementation(remaining.journalDay);
      }
      dispose = mount();
      if (reopen === "missing") {
        await vi.waitFor(() => expect(root.querySelector("main .page-load-error")?.textContent ?? "").toContain("no longer available at that path"));
        expect(body()?.textContent).not.toContain("Sibling body");
      } else {
        await assertPicked();
        if (zoom) expect(root.querySelector("main .zoomed-block")?.textContent).toContain("Picked body");
        const trailing = body()?.querySelector<HTMLButtonElement>(".page-trailing-block-target");
        expect(trailing).toBeTruthy();
        trailing!.click();
        const editor = await vi.waitFor(() => {
          const visible = maybeEditorIn(body()!);
          expect(visible).toBeTruthy();
          return visible!;
        });
        editor.input("Saved in the picked file");
        editor.element.blur();
        expect(await flushPage(name)).toBe(true);
        expect(JSON.stringify((await graph.getPageByPath(path))?.blocks)).toContain("Saved in the picked file");
        expect((await graph.getPageByPath(keeper))?.blocks[0].raw).toBe("Sibling body");
      }
      expect(exact.mock.calls.some(([requested]) => requested === path)).toBe(true);
      expect(select).not.toHaveBeenCalled();
    } finally { dispose(); unsubscribe(); closeSettings(); setJournalConflicts([]); }
  });
});

const fixtures = [
  { config: ':journal/page-title-format "MM-dd"', name: "11-02", ext: "md", alias: false },
  { config: ':date-formatter "dd MMM" :preferred-format :org', name: "02 Nov", ext: "org", alias: false },
  { config: ':journal/page-title-format "EEEE"', name: "Monday", ext: "md", alias: false },
  { config: ':journal/page-title-format "MM-dd"', name: "11-02", ext: "md", alias: true },
];
let hostMail: ((mail: PageMail) => void) | undefined;

const savedPane = (paneId: string, ...history: Route[]) => ({
  kind: "pane", paneId, activeIndex: 0,
  tabs: [{ history, pos: history.length - 1, pinned: false }],
});

function restore(raw: unknown) {
  const parsed = parsePersistedSession(JSON.stringify(raw));
  if (!parsed) throw new Error("Expected a valid session");
  applyParsedSession(parsed);
}

for (const surface of ["tab", "split", "sidebar"] as const) {
  it.each(fixtures)(`${surface} retires a restored yearless journal for $config (alias $alias)`, async ({ config, name, ext, alias }) => {
    const datedPath = `journals/2026_11_02.${ext}`;
    const graph = mockBackend({ files: {
      "logseq/config.edn": `{${config}}`,
      [datedPath]: ext === "org" ? "* Original dated entry\r\n" : "- Original dated entry\r\n",
      "pages/Elsewhere.md": "- Previous page\n",
      ...(alias ? { "pages/Archive.md": `alias:: ${name}\n- Ordinary alias owner\n` } : {}),
    } });
    const loaded = await graph.loadGraph("");
    if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
    applyConfigDerivedState(loaded.meta, null);
    const original = await graph.getPageByPath(datedPath);
    expect(original?.blocks[0].raw).toBe("Original dated entry");
    if (alias) expect((await graph.getPage(name, "page"))?.id).toBe("pages/Archive.md");

    const read = vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
    vi.spyOn(backend(), "getPageByPath").mockImplementation(graph.getPageByPath);
    vi.spyOn(backend(), "onPageMail").mockImplementation((callback) => {
      hostMail = callback;
      return Promise.resolve(() => {});
    });
    vi.spyOn(backend(), "pageWindowReloaded").mockImplementation(graph.pageWindowReloaded);
    vi.spyOn(backend(), "pageOpen").mockImplementation(graph.pageOpen);
    vi.spyOn(backend(), "pageClose").mockImplementation(graph.pageClose);
    vi.spyOn(backend(), "pageSaveNow").mockImplementation(graph.pageSaveNow);
    vi.spyOn(backend(), "pageWait").mockImplementation(graph.pageWait);
    const submit = vi.spyOn(backend(), "pageSubmit").mockImplementation(graph.pageSubmit);
    await bindHost();
    if (!hostMail) throw new Error("Expected a bound page host");
    const unsubscribe = await graph.onPageMail(hostMail);
    const journal = { kind: "page", name, pageKind: "journal" } as const;
    const previous = { kind: "page", name: "Elsewhere", pageKind: "page" } as const;
    const paneId = surface === "split" ? "split-journal" : "main";
    const main = savedPane("main", previous);
    restore(surface === "sidebar" ? {
      layout: main, rightSidebar: true, rightSidebarItems: [journal],
    } : {
      layout: surface === "split"
        ? { kind: "split", dir: "row", children: [main, savedPane(paneId, previous, journal)] }
        : savedPane(paneId, previous, journal),
      focusedPaneId: paneId,
    });

    const router = paneRouter(paneId);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => surface === "sidebar" ? <RightSidebar />
      : <PaneContext.Provider value={{ paneId, router }}>
          <SurfaceContext.Provider value={paneId === "main" ? "main" : `pane:${paneId}`}>
            <PageView />
          </SurfaceContext.Provider>
        </PaneContext.Provider>, root);
    const target = () => root.querySelector<HTMLButtonElement>(".page-trailing-block-target");
    const retired = () => surface === "sidebar" ? rightSidebar().length === 0 : sameRoute(router.route(), previous);
    try {
      await vi.waitFor(() => expect(retired() || target()).toBeTruthy());
      if (!retired()) {
        target()?.click();
        await vi.waitFor(() => expect(maybeEditorIn(root)).not.toBeNull());
        const editor = maybeEditorIn(root)!;
        editor.input("Text intended for the dated journal");
        editor.element.blur();
        await flushPage(name);
      }
    } finally { dispose(); unsubscribe(); }

    const reopened = buildPersistedSession();
    resetStore();
    restore(reopened);
    const proposed = `journals/${name}.${ext}`;
    expect(await graph.getPageByPath(proposed)).toBeNull();
    expect(await graph.getPageByPath(datedPath)).toEqual(original);
    expect(submit).not.toHaveBeenCalled();
    expect(read.mock.calls.filter(([target]) => target === name)).toEqual([[name, "journal"]]);
    if (surface === "sidebar") expect(rightSidebar()).toEqual([]);
    else {
      expect(paneRouter(paneId).route()).toMatchObject(previous);
      expect(paneRouter(paneId).canGoForward()).toBe(false);
    }
  });
}

it.each([
  { name: "11-02", pageKind: "journal", literal: true },
  { name: "2026-11-03", pageKind: "journal", literal: false },
  { name: "11-02", pageKind: "page", literal: false },
] as const)("keeps $pageKind $name editable on restore (literal file $literal)", async ({ name, pageKind, literal }) => {
  const graph = mockBackend({ files: {
    "logseq/config.edn": '{:journal/page-title-format "MM-dd"}',
    ...(literal ? { "journals/11-02.md": "- Literal journal file\n" } : {}),
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(loaded.meta, null);
  if (!literal) expect(await graph.getPage(name, pageKind)).toBeNull();
  vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
  const target = { kind: "page", name, pageKind } as const;
  restore({ layout: savedPane("main", target) });
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <PageView />, root);
  try {
    await vi.waitFor(() => expect(root.querySelector(".page-trailing-block-target")).not.toBeNull());
    expect(paneRouter("main").route()).toEqual(target);
    if (literal) expect(root.textContent).toContain("Literal journal file");
  } finally { dispose(); }
});
