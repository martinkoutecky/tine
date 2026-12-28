import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { fromRow } from "../names";
import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { openCommentThread } from "../tests/commentEntry";
import { OPENING_CONTROL_CASES, OPENING_DRAWER_CASES, OPENING_SHAPE_SURFACE_CASES, expectOpeningShape, pointerClick, shownLines } from "../tests/openingClickCases";
import { resetNearObserverForTests } from "../lazyObserve";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Show, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { PUBLISHED_META_NAME } from "../interface/publishedFlags";
import { invalidateBinding } from "../binding";
import { initParser } from "../text/parse";
import { ensureEmptyBlock, installExternalChangeUiHandler, loadedPage, readPageProperty, resetStore, resolveBlockRef, setRaw, extendFeedForScroll, flushPage, isDirty, undo, redo, moveBlockFeed, moveBlocksRelative, finishPageHeaderEdit, indentBlock } from "../document";
import { selectedIds, deleteSelection, indentSelection, selectBlock } from "../actions";
import { installKeybindings } from "../actions/keybindings";
import { setBlockMoving } from "../document/edits/moves";
import { pageToDto } from "../document/convert";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { doc, setDoc } from "../document/model";
import { loadSingle, pinPageWhileDrafting, reloadPageIfStillSafe } from "../document/workingSet";
import { editingId, editingOwner, activeSurface, endEdit, startEditing } from "../document/editorController";
import { journalTitle, localDayKey, parseJournalTitle, resyncCurrentDayForTest, setBackendClock, setCurrentDayKeyForTest } from "../journal";
import type { JournalFeedPage, PageDto, PageRead } from "../types";
import type { RefGroup } from "../interface/ipc.gen";
import { TagPageTable, TagTableToggle } from "../render/Page";
import { PageView, reloadJournalsFeedFromStart } from "../render/Page";
import { ContextMenu } from "../actions/ContextMenu";
import { openPageContextMenu } from "../ui";
import { installDiskHost } from "../diskHost.test.support";
import { loadRoutedPage } from "../document/workingSet";
import { emptyPage } from "../document/convert";
import { mainPaneRouter, resetTabsToJournals, tabRoute } from "../navigation/router";
import { layoutPaneIds } from "../navigation/panes";
import { bindTestHost, submittedPages } from "../document/host/wiring.test.support";
import { isSaving } from "../document/host/wiring";
import { flushChangeKeys, pendingDataRevision } from "../changeKeys";
import { conflictedInHost, openAsLoaded } from "./hostConflict.test.support";
import { clearRecent, closeContextMenu, contextMenu, recentPages, rightSidebar, setRecentPages, setRightSidebar } from "../ui";
import { closeShareDialog, shareTarget } from "../shareState";
import { bumpGraphEpoch, graphEpoch, setGraphMeta } from "../graphSession";
import { applyChangeSummary } from "../changeSummary";
import { installReferenceChangeCounter, setToasts, toasts } from "../toasts";
import { captureBlockReferenceCount } from "../references/blockRefCounts";
import { favorites, isFavorite, seedFavorites } from "../favorites";
import type { GraphMeta } from "../types";
import { current as currentRouter, open } from "../navigation";

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  // The shared day signal (journal.ts) owns a local-midnight timeout. Clear
  // any fake timer a failed/early-disposed render left behind before handing
  // control back to the next render test (otherwise `tick()` can inherit fake
  // timers and never resolve), then re-arm the day timer on the real clock.
  vi.clearAllTimers();
  vi.useRealTimers();
  resyncCurrentDayForTest();
  vi.restoreAllMocks();
  // A stubbed IntersectionObserver left by one test kept later bodies deferred.
  vi.unstubAllGlobals();
  endEdit("blur");
  closeContextMenu();
  resetStore();
  setGraphMeta(null);
  document.body.innerHTML = "";
  resetTabsToJournals();
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(node, root);
  return { root, dispose };
}

function page(name: string, kind: "page" | "journal", roots: string[], preBlock: string | null = null): FeedPage {
  return { name, kind, title: name, preBlock, roots, format: "md", readOnly: false, guide: false, ...pageNow() };
}

function node(id: string, raw: string, pageName: string, parent: string | null = null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: pageName, children, ...blockNow() };
}

function tick(): Promise<void> {
  // Keep general render settling independent of timer virtualization. Focused
  // fake-clock cases drive their own timers explicitly below.
  return new Promise((resolve) => queueMicrotask(resolve));
}

async function flushMicrotasks() {
  for (let hop = 0; hop < 8; hop++) await Promise.resolve();
}

function localDay() {
  const now = new Date();
  return now.getFullYear() * 10_000 + (now.getMonth() + 1) * 100 + now.getDate();
}

function journalDto(name: string, raw = name): PageDto & { day?: number } {
  const date = parseJournalTitle(name);
  return {
    name, kind: "journal", title: name, pre_block: null,
    blocks: [{ id: `${name}-id`, raw, collapsed: false, children: [] }],
    ...(date ? { day: localDayKey(date) } : {}),
  };
}

/** A backend read without a file id. These fixtures predate `PageRead.id`
 *  (B15b); a page that has no id is saved via `resolvePage`, and an id-less
 *  read matches an id-less loaded page exactly as a path-less one did. */
function unpinned(dto: PageDto): PageRead {
  return dto as PageRead;
}

function feedResponse(pages: PageDto[], patch: Partial<JournalFeedPage> = {}): JournalFeedPage {
  const day = localDay();
  const name = journalTitle(new Date());
  const today = pages.some(page => unpinned(page).day === day || page.name === name)
    ? undefined : { name, title: name, kind: "journal" as const, id: `journals/${day}.md`, day,
      proposed: true, rev: null, pre_block: null, blocks: [] };
  return { upcoming: [], pages: pages.map(unpinned), today, next_before_day: null, done: true, view_rev: "1", as_of_day: day, ...patch };
}

describe("F2 merge hidden rows on routed pages and journals", () => {
  for (const kind of ["page", "journal"] as const) {
    for (const format of ["md", "org"] as const) {
      it.each(["Backspace", "Delete"])("%s drops absorbed state but keeps its clock times and a referenced ID: " + kind + "/" + format, async (key) => {
        const name = kind === "journal" ? journalTitle(new Date()) : "Merge hidden rows";
        const uuid = "aaaaaaaa-0000-4000-8000-000000000001";
        const properties = format === "md"
          ? `heading:: true\ncard-repeats:: 5\nid:: ${uuid}`
          : `:PROPERTIES:\n:heading: true\n:card-repeats: 5\n:id: ${uuid}\n:END:`;
        const clocks = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 09:00:00]\n:END:";
        const gone = `two\n${properties}\n${clocks}`;
        const dto: PageDto = { name, title: name, kind, pre_block: null, format, blocks: [
          { id: "f2-keep", raw: "one", children: [], collapsed: false },
          { id: "f2-gone", raw: gone, children: [], collapsed: false },
        ] };
        installReferenceChangeCounter(() => 2); // ref and embed on other graph pages
        if (kind === "journal") vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([dto]));
        else {
          vi.spyOn(backend(), "getPage").mockResolvedValue(dto as PageRead);
          mainPaneRouter.replaceActiveRoute({ kind: "page", name, pageKind: kind });
        }
        const mounted = mount(() => <PageView />);
        try {
          await vi.waitFor(() => expect(doc.byId["f2-gone"]?.raw).toBe(gone));
          const ref = { uuid, page: name, pageKind: kind };
          expect(resolveBlockRef(ref)).toBe("f2-gone");
          startEditing(key === "Backspace" ? "f2-gone" : "f2-keep", key === "Backspace" ? 0 : 3);
          await vi.waitFor(() => expect(maybeEditorIn(mounted.root)).not.toBeNull());
          const editor = maybeEditorIn(mounted.root)!;
          editor.focus();
          editor.select(key === "Backspace" ? 0 : 3, key === "Backspace" ? 0 : 3);
          editor.keydown({ key, bubbles: true, cancelable: true });
          expect(doc.byId["f2-gone"]).toBeUndefined();
          expect(doc.byId["f2-keep"].raw).toBe(format === "md"
            ? `onetwo\nid:: ${uuid}\n${clocks}`
            : `onetwo\n:PROPERTIES:\n:id: ${uuid}\n:END:\n${clocks}`);
          expect(resolveBlockRef(ref)).toBe("f2-keep");
          undo();
          expect(doc.byId["f2-gone"].raw).toBe(gone);
          expect(doc.byId["f2-keep"].raw).toBe("one");
          expect(resolveBlockRef(ref)).toBe("f2-gone");
        } finally {
          mounted.dispose();
          installReferenceChangeCounter(captureBlockReferenceCount);
          setToasts([]);
        }
      });
    }
  }
});

it.each([
  ["page", "md"], ["journal", "md"], ["page", "org"], ["journal", "org"],
] as const)("highlights survive the %s %s view boundary (GH #243)", async (kind, format) => {
  const name = kind === "journal" ? journalTitle(new Date()) : "Highlights";
  const dto: PageDto = { name, title: name, kind, pre_block: null, format,
    blocks: [{ id: "highlights", raw: format === "md" ? "a ==one== b ^^two^^ c" : "a ^^one^^ b ^^two^^ c", children: [], collapsed: false }] };
  if (kind === "journal") {
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([dto]));
  } else {
    vi.spyOn(backend(), "getPage").mockResolvedValue(dto as PageRead);
    mainPaneRouter.replaceActiveRoute({ kind: "page", name, pageKind: kind });
  }
  const mounted = mount(() => <PageView />);
  try {
    await vi.waitFor(() => expect([...mounted.root.querySelectorAll(".block-content mark")].map(el => el.textContent)).toEqual(["one", "two"]));
    expect(maybeEditorIn(mounted.root)).toBeNull();
  } finally { mounted.dispose(); }
});

describe("Journals feed generation lifecycle", () => {
  it("refreshes directly routed Upcoming for day evidence, full and gaps only", async () => {
    bumpGraphEpoch();
    let rev = 0;
    const publish = (days = false, full = false) => {
      applyChangeSummary({ rev: String(++rev), pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full, days });
      flushChangeKeys(true);
    };
    publish();
    const today = journalDto(journalTitle(new Date()));
    const section: PageDto = { name: "S5 sections", title: "S5 sections", kind: "page", pre_block: "tine/journal-sections:: true",
      blocks: [{ id: "upcoming-section", raw: "{{upcoming}}", collapsed: false, children: [] }] };
    vi.spyOn(backend(), "getPage").mockImplementation(async name => unpinned(name === section.name ? section : today));
    vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({
      rev: String(rev), answer: { anchor: "page", pages: [{ name: section.name }] },
    } as unknown as Awaited<ReturnType<ReturnType<typeof backend>["queryRun"]>>));
    const api = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([], { upcoming: [unpinned(journalDto("Future day"))] }));
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: today.name, pageKind: "journal" });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-upcoming")).not.toBeNull());
      api.mockClear();
      publish(); await flushMicrotasks();
      expect(api).not.toHaveBeenCalled();
      for (const reason of ["related", "full", "gap"]) {
        if (reason === "gap") rev += 2;
        publish(reason === "related", reason === "full");
        await vi.waitFor(() => expect(api).toHaveBeenCalledWith(1, null, true));
        await flushMicrotasks(); api.mockClear();
      }
    } finally { mounted.dispose(); }
  });

  it("refreshes the feed for day evidence, full and gaps, leaving unrelated saves alone", async () => {
    bumpGraphEpoch();
    let rev = 0;
    const publish = (days = false, full = false) => {
      applyChangeSummary({ rev: String(++rev), pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full, days });
      flushChangeKeys(true);
    };
    publish();
    const api = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([journalDto("Keyed day")]));
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(doc.feed).toContain("Keyed day"));
      api.mockClear();
      publish(); await flushMicrotasks();
      expect(api).not.toHaveBeenCalled();
      for (const reason of ["related", "full", "gap"]) {
        if (reason === "gap") rev += 2;
        publish(reason === "related", reason === "full");
        await vi.waitFor(() => expect(api).toHaveBeenCalled());
        await flushMicrotasks(); api.mockClear();
      }
    } finally { mounted.dispose(); }
  });
  it.each([false, true])("adds a new day around an active editor (dirty: %s)", async (dirty) => {
    vi.stubGlobal("IntersectionObserver", class {
      observe() {}
      unobserve() {}
      disconnect() {}
    });
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2030, 6, 15, 22));
    const previous = journalTitle(new Date());
    const old = journalDto(previous, "Existing notes stay here");
    vi.spyOn(backend(), "journalFeedPage").mockImplementation(async () => feedResponse([old]));
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Existing notes stay here"));
      startEditing(old.blocks[0].id, 5);
      await flushMicrotasks();
      const editor = maybeEditorIn(mounted.root)!;
      expect(editor).not.toBeNull();
      if (dirty) {
        editor.input("Existing notes with unsaved overnight text", undefined, { inputType: "insertText", data: "text" });
      }
      editor.element.focus();
      editor.select(3, 12, "backward");
      const text = editor.value();
      const owner = editingOwner();
      const surface = activeSurface();
      const oldPage = loadedPage(previous);
      const oldNode = doc.byId[old.blocks[0].id];
      vi.setSystemTime(new Date(2030, 6, 16, 8));
      const today = journalTitle(new Date());
      await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
      await flushMicrotasks();
      expect(doc.feed[0]).toBe(today);
      expect(doc.feed).toContain(previous);
      expect(loadedPage(previous)).toBe(oldPage);
      expect(doc.byId[old.blocks[0].id]).toBe(oldNode);
      expect(maybeEditorIn(mounted.root)?.element).toBe(editor.element);
      expect(editor.value()).toBe(text);
      expect([editor.selection()[0], editor.selection()[1], editor.direction()]).toEqual([3, 12, "backward"]);
      expect(document.activeElement).toBe(editor?.element);
      expect(editingId()).toBe(old.blocks[0].id);
      expect(editingOwner()).toBe(owner);
      expect(activeSurface()).toBe(surface);
      expect(isDirty(previous)).toBe(dirty);
    } finally {
      mounted.dispose();
      vi.unstubAllGlobals();
    }
  });

  it("retains an editor acquired while a new-day feed read is in flight", async () => {
    vi.stubGlobal("IntersectionObserver", class {
      observe() {}
      unobserve() {}
      disconnect() {}
    });
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2030, 6, 15, 22));
    const yesterday = journalTitle(new Date());
    const old = journalDto(yesterday, "Keep this node");
    let finishRead!: (value: JournalFeedPage) => void;
    vi.spyOn(backend(), "journalFeedPage")
      .mockResolvedValueOnce(feedResponse([old]))
      .mockImplementationOnce(() => new Promise((resolve) => { finishRead = resolve; }));
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Keep this node"));
      vi.setSystemTime(new Date(2030, 6, 16, 8));
      const refresh = reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
      startEditing(old.blocks[0].id, 4);
      await flushMicrotasks();
      const editor = maybeEditorIn(mounted.root)!;
      editor.element.focus();
      editor.select(2, 8, "backward");
      const owner = editingOwner();
      const oldNode = doc.byId[old.blocks[0].id];
      finishRead(feedResponse([old]));
      await refresh;
      await flushMicrotasks();
      expect(doc.feed[0]).toBe(journalTitle(new Date()));
      expect(doc.byId[old.blocks[0].id]).toBe(oldNode);
      expect(maybeEditorIn(mounted.root)?.element).toBe(editor.element);
      expect([editor.selection()[0], editor.selection()[1], editor.direction()]).toEqual([2, 8, "backward"]);
      expect(document.activeElement).toBe(editor?.element);
      expect(editingOwner()).toBe(owner);
    } finally {
      mounted.dispose();
      vi.unstubAllGlobals();
    }
  });

  it("moves an edited block between loaded journal days without replacing its model node", async () => {
    vi.stubGlobal("IntersectionObserver", class {
      observe() {}
      unobserve() {}
      disconnect() {}
    });
    const today = journalTitle(new Date());
    const older = "August 21st, 2026";
    const first = journalDto(today, "Visible today");
    const second = journalDto(older, "Move me");
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([first, second]));
    await bindTestHost(); // a block moving between pages needs the page host (L2-14)
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(`[data-block-id="${second.blocks[0].id}"]`)).not.toBeNull());
      startEditing(second.blocks[0].id, 3);
      await vi.waitFor(() => expect(maybeEditorIn(mounted.root)).not.toBeNull());
      const editor = maybeEditorIn(mounted.root)!;
      editor.element.focus();
      editor.select(2, 2);
      const original = doc.byId[second.blocks[0].id];
      expect(await moveBlockFeed(second.blocks[0].id, -1)).toBe("crossed");
      expect(doc.byId[second.blocks[0].id]).toBe(original);
      expect(doc.byId[second.blocks[0].id].page).toBe(today);
      expect(editingId()).toBe(second.blocks[0].id);
      await vi.waitFor(() => expect(maybeEditorIn(mounted.root.querySelector<HTMLElement>(`[data-block-id="${second.blocks[0].id}"]`)!)).not.toBeNull());
      const movedEditor = maybeEditorIn(mounted.root.querySelector<HTMLElement>(`[data-block-id="${second.blocks[0].id}"]`)!)!;
      expect(movedEditor.value()).toBe("Move me");
      expect(document.activeElement).toBe(movedEditor?.element);
    } finally {
      mounted.dispose();
      vi.unstubAllGlobals();
    }
  });

  it("reads the feed immediately and applies a configured template for each new local day", async () => {
    await bindTestHost();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2030, 6, 15, 12));
    setGraphMeta({
      root: "/tmp/journal-midnight", default_journal_template: "Daily",
      journal_page_title_format: "MMM do, yyyy", journal_file_name_format: "yyyy_MM_dd",
    } as GraphMeta);
    const savedDays: number[] = [];
    const feedDays: number[] = [];
    vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    vi.spyOn(backend(), "listTemplates").mockResolvedValue([{
      name: "Daily", page: "Templates", kind: "page",
      blocks: [{ id: "template", raw: "Template body", collapsed: false, children: [] }],
    }]);
    vi.spyOn(backend(), "resolvePage").mockImplementation(async () => ({ kind: "absent", id: `journals/${localDay()}.md` }));
    const submit = backend().pageSubmit.bind(backend());
    vi.spyOn(backend(), "pageSubmit").mockImplementation(async (...args) => {
      savedDays.push(localDay());
      return submit(...args);
    });
    vi.spyOn(backend(), "journalFeedPage").mockImplementation(async () => {
      feedDays.push(localDay());
      return feedResponse([]);
    });
    const owner = { graphEpoch: graphEpoch(), isLive: () => true };
    await reloadJournalsFeedFromStart(owner);
    await vi.waitFor(() => expect(savedDays).toEqual([20300715]));
    vi.setSystemTime(new Date(2030, 6, 16, 0, 0, 1));
    await reloadJournalsFeedFromStart(owner);
    await vi.waitFor(() => expect(savedDays).toEqual([20300715, 20300716]));
    expect(feedDays).toEqual([20300715, 20300716]);
  });
  it("keeps a startup route pending when its feed read is superseded during publication", async () => {
    vi.stubGlobal("IntersectionObserver", class {
      observe() {}
      unobserve() {}
      disconnect() {}
    });
    let resolveFirst!: (value: JournalFeedPage) => void;
    let resolveSecond!: (value: JournalFeedPage) => void;
    const api = vi.spyOn(backend(), "journalFeedPage")
      .mockImplementationOnce(() => new Promise((resolve) => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolveSecond = resolve; }));
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      // A second live surface or watcher asks while the first native read waits
      // for the store's initial snapshot publication.
      const newer = reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
      expect(api).toHaveBeenCalledTimes(2);
      // Another page load can fill the shared working-set feed first, while
      // the Journals route still needs its own feed response.
      loadSingle({ ...journalDto("ordinary page"), kind: "page" }, { endEdit: false });
      resolveFirst(feedResponse([journalDto("superseded")]));
      await flushMicrotasks();
      expect(mounted.root.textContent).not.toContain("Journal feed read failed");
      expect(mounted.root.querySelector(".page-loading"),
        "OG-09B: a superseded startup feed read must wait for the winning feed; exemplar PageView in src/render/Page.tsx"
      ).not.toBeNull();
      resolveSecond(feedResponse([journalDto("published")]));
      await newer;
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("published"));
      expect(mounted.root.textContent).not.toContain("Couldn't open this page");
    } finally {
      mounted.dispose();
      vi.unstubAllGlobals();
    }
  });

  it("retries the visible Journals route when the superseding owner disappears", async () => {
    vi.stubGlobal("IntersectionObserver", class {
      observe() {}
      unobserve() {}
      disconnect() {}
    });
    let resolveFirst!: (value: JournalFeedPage) => void;
    let resolveSecond!: (value: JournalFeedPage) => void;
    const api = vi.spyOn(backend(), "journalFeedPage")
      .mockImplementationOnce(() => new Promise((resolve) => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolveSecond = resolve; }))
      .mockResolvedValueOnce(feedResponse([journalDto("recovered")]));
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      let ownerLive = true;
      const newer = reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => ownerLive });
      ownerLive = false;
      resolveFirst(feedResponse([journalDto("superseded")]));
      await flushMicrotasks();
      resolveSecond(feedResponse([journalDto("orphaned")]));
      await newer;
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("recovered"));
      expect(api,
        "OG-09B: a visible Journals route must retry when its superseding owner disappears; exemplar PageView in src/render/Page.tsx"
      ).toHaveBeenCalledTimes(3);
      expect(mounted.root.textContent).not.toContain("Couldn't open this page");
    } finally {
      mounted.dispose();
      vi.unstubAllGlobals();
    }
  });

  it("settles an initial Journals route load without reacting to its own feed replacement", async () => {
    const api = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([journalDto("settled")]));
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      await new Promise<void>((resolve) => setTimeout(resolve, 0));
      await flushMicrotasks();
      expect(api).toHaveBeenCalledTimes(1);
      expect(api).toHaveBeenLastCalledWith(3, null);
    } finally {
      mounted.dispose();
    }
  });

  it("uses a real route/graph owner and discards an out-of-order older restart", async () => {
    let resolveOld!: (value: JournalFeedPage) => void;
    let resolveNew!: (value: JournalFeedPage) => void;
    let calls = 0;
    vi.spyOn(backend(), "journalFeedPage").mockImplementation(() => {
      calls += 1;
      return new Promise((resolve) => {
        if (calls === 1) resolveOld = resolve;
        else resolveNew = resolve;
      });
    });
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      const owner = { graphEpoch: graphEpoch(), isLive: () => true };
      const winning = reloadJournalsFeedFromStart(owner);
      await flushMicrotasks();
      resolveNew(feedResponse([journalDto("newer")], { next_before_day: 20300714, done: false }));
      await winning;
      expect(doc.feed).toContain("newer");
      resolveOld(feedResponse([journalDto("older")]));
      await flushMicrotasks();
      expect(doc.feed).toContain("newer");
      expect(doc.feed).not.toContain("older");

      const beforeInactive = calls;
      await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => false });
      expect(calls).toBe(beforeInactive);
    } finally {
      mounted.dispose();
    }
  });

  it("refreshes at local midnight through the shared day timer and stops when the Journals surface disposes", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2030, 6, 15, 23, 59, 59, 990));
    resyncCurrentDayForTest();
    const call = vi.spyOn(backend(), "journalFeedPage").mockImplementation(async () =>
      feedResponse([journalDto("timer-day")])
    );
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      expect(call).toHaveBeenCalledTimes(1);
      vi.advanceTimersByTime(34);
      await flushMicrotasks();
      expect(call).toHaveBeenCalledTimes(1);
      // 10 ms to local midnight plus the intentional 25 ms post-midnight
      // margin: this is the timer, not the old loader self-loop.
      vi.advanceTimersByTime(1);
      await flushMicrotasks();
      expect(call).toHaveBeenCalledTimes(2);
      expect(call.mock.calls).toEqual([[3, null], [3, null]]);
      expect(vi.getTimerCount()).toBeGreaterThan(0);
    } finally {
      mounted.dispose();
    }
    const afterDispose = call.mock.calls.length;
    vi.advanceTimersByTime(24 * 60 * 60 * 1000);
    expect(call.mock.calls.length).toBe(afterDispose);
  });

  it("rolls the Journals list over through the shared day signal: a resume only the clock sample notices (hB3Lv8)", async () => {
    // One owner of the date change (journal.ts journalClock): the feed has no
    // timer of its own, so a resume no focus or visibility event announces is
    // caught by the ten-minute backend clock sample, as query blocks are.
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2030, 6, 15, 23, 0));
    setCurrentDayKeyForTest(localDayKey());
    const api = vi.spyOn(backend(), "journalFeedPage").mockImplementation(async () =>
      feedResponse([journalDto(`day-${localDayKey()}`)], { as_of_day: localDayKey() })
    );
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(doc.feed).toContain("day-20300715"));
      expect(api).toHaveBeenCalledTimes(1);
      vi.setSystemTime(new Date(2030, 6, 16, 8, 0));
      const now = Date.now();
      setBackendClock({ offset_minutes: -new Date(now).getTimezoneOffset(), unix_ms: now });
      await vi.waitFor(() => expect(doc.feed).toContain("day-20300716"));
      expect(api).toHaveBeenCalledTimes(2);
    } finally {
      mounted.dispose();
    }
  });

  it("does not let an unrelated sidebar/page editor defer the visible feed refresh", async () => {
    const today = journalTitle(new Date());
    setDoc({
      byId: {
        feed: node("feed", "feed", today),
        sidebar: node("sidebar", "sidebar", "Unrelated"),
      },
      pages: [page(today, "journal", ["feed"]), page("Unrelated", "page", ["sidebar"])],
      feed: [today], loaded: true,
    });
    startEditing("sidebar", 0);
    const call = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([journalDto("fresh")]));
    await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
    expect(call).toHaveBeenCalledTimes(1);
    expect(doc.feed).toContain("fresh");
  });

  it("defers a visible dirty edit without replacing its working-set object", async () => {
    const today = journalTitle(new Date());
    setDoc({
      byId: { feed: node("feed", "unsaved", today) },
      pages: [page(today, "journal", ["feed"])], feed: [today], loaded: true,
    });
    const before = loadedPage(today);
    setRaw("feed", "unsaved changed");
    const call = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([journalDto("would-clobber")]));
    await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
    expect(call).not.toHaveBeenCalled();
    expect(loadedPage(today)).toBe(before);
    expect(doc.feed).toEqual([today]);
  });

  // Master ba80a151e (family 8, Concord lifecycle): a Journals refresh that
  // lands while something holds today's journal must neither drop today from the
  // feed nor install over it, and must replay the moment the hold releases, so
  // a resolved conflict on today shows its result in place. og's hold is the
  // draft pin (it has no page mutation lock); the replay is the declined feed
  // page's deferred reload.
  it("keeps today in place when a hold owns it while a journal refresh is in flight, then replays", async () => {
    invalidateBinding(); // no deferred reload from an earlier test
    const today = journalTitle(new Date());
    const older = "August 21st, 2026";
    setDoc({
      byId: { today: node("today", "visible today", today), older: node("older", "visible older", older) },
      pages: [page(today, "journal", ["today"]), page(older, "journal", ["older"])],
      feed: [today, older],
      loaded: true,
    });
    // Every feed read stays in flight until the hold is taken.
    const lands: ((response: JournalFeedPage) => void)[] = [];
    const api = vi.spyOn(backend(), "journalFeedPage").mockImplementation(() => new Promise((resolve) => { lands.push(resolve); }));
    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue({ ...journalDto(today, "fresh today"), id: `journals/${today}.md` });
    installExternalChangeUiHandler(() => ({ pageOpen: () => false, journalsOpen: true, bothVersions: () => {}, leaveRemovedPage() {}, restartJournalFeed() {} }));
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      expect(api).toHaveBeenCalled();
      const release = pinPageWhileDrafting(() => today);
      for (const land of lands) land(feedResponse([journalDto(today, "response today"), journalDto(older, "response older")]));
      await flushMicrotasks();
      await flushMicrotasks();
      expect(doc.feed).toEqual([today, older]);
      expect(loadedPage(today)?.roots.map((id) => doc.byId[id].raw)).toEqual(["visible today"]);

      release();
      await vi.waitFor(() => expect(loadedPage(today)?.roots.map((id) => doc.byId[id].raw)).toEqual(["fresh today"]));
      expect(doc.feed).toEqual([today, older]);
      expect(getPage).toHaveBeenCalledWith(today, "journal");
    } finally {
      installExternalChangeUiHandler(() => ({ pageOpen: () => false, journalsOpen: false, bothVersions: () => {}, leaveRemovedPage() {}, restartJournalFeed() {} }));
      mounted.dispose();
    }
  });

  it("rejects a false owner before generation acquisition so its live request still lands", async () => {
    let resolveLive!: (value: JournalFeedPage) => void;
    const api = vi.spyOn(backend(), "journalFeedPage").mockImplementation(() => new Promise((resolve) => { resolveLive = resolve; }));
    const live = reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
    await flushMicrotasks();
    await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => false });
    expect(api).toHaveBeenCalledTimes(1);
    resolveLive(feedResponse([journalDto("live-response")]));
    await live;
    expect(doc.feed).toContain("live-response");
    expect(api).toHaveBeenCalledTimes(1);
  });

  it("drops an unresolved response after its Journals surface is disposed", async () => {
    let resolve!: (value: JournalFeedPage) => void;
    vi.spyOn(backend(), "journalFeedPage").mockImplementation(() => new Promise((done) => { resolve = done; }));
    const mounted = mount(() => <PageView />);
    await flushMicrotasks();
    expect(doc.feed).toEqual([]);
    mounted.dispose();
    resolve(feedResponse([journalDto("must-not-land")]));
    await flushMicrotasks();
    expect(doc.feed).toEqual([]);
    await expect(extendFeedForScroll()).resolves.toBe(false);
  });

  it.each(["active edit", "dirty", "saving", "conflict", "moving"] as const)("defers a %s feed gate then retries on its real release", async (gate) => {
    const host = await bindTestHost();
    const api = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([journalDto("initial")]))
    const mounted = mount(() => <PageView />);
    await flushMicrotasks();
    api.mockClear();
    const today = journalTitle(new Date());
    const key = `journals/${today}.md`;
    setDoc({
      byId: { feed: node("feed", "original", today) },
      pages: [page(today, "journal", ["feed"])], feed: [today], loaded: true,
    });
    const oldPage = loadedPage(today);
    api.mockResolvedValue(feedResponse([journalDto(`released-${gate}`)]));
    // The host read the file the window shows (the mock graph has no such day).
    openAsLoaded(host);
    if (gate === "conflict") await conflictedInHost(host, today, key);
    if (gate === "active edit") startEditing("feed", 0);
    let saved: Promise<boolean> | null = null;
    let releaseSave: (() => void) | null = null;
    if (gate === "saving") {
      // The host admits the submit only on release: the page is in flight.
      const submit = backend().pageSubmit.bind(backend());
      vi.spyOn(backend(), "pageSubmit").mockImplementation(async (...args) => {
        releaseSave = () => { void submit(...args); };
        return null;
      });
    }
    if (gate === "dirty" || gate === "saving") setRaw("feed", "dirty");
    if (gate === "moving") setBlockMoving(true, today);
    if (gate === "saving") {
      saved = flushPage(today);
      await vi.waitFor(() => expect(releaseSave).not.toBeNull());
      expect(isSaving(today)).toBe(true);
    }
    try {
      await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
      await flushMicrotasks();
      expect(api).not.toHaveBeenCalled();
      expect(loadedPage(today)).toBe(oldPage);
      expect(doc.feed).toEqual([today]);
      if (gate === "active edit") endEdit("blur");
      // Saving is the real dirty release and bumps dataRev after the host
      // publishes it; the PageView retry effect consumes that event.
      if (gate === "dirty") await flushPage(today);
      if (gate === "saving") {
        releaseSave!();
        await saved!;
      }
      if (gate === "conflict") host.deliver({ key, answer: null,
        page: { version: 3, conflict: false, risk: false, disk: { kind: "file", rev: "disk-2" }, text: { kind: "unchanged" } } });
      if (gate === "moving") setBlockMoving(false);
      // The window now holds a saved page until the host publishes it (J6),
      // so its close lands after the retry's read began: that read can be
      // superseded and retried once the close is admitted. The release
      // still retries, lands the released feed, and then stops.
      await vi.waitFor(() => expect(api).toHaveBeenCalled(), { timeout: 2000 });
      await vi.waitFor(() => expect(doc.feed).toContain(`released-${gate}`));
      // GH #481: the coalesced host publication also refreshes fileless-day
      // membership. Only measure quiescence after that real publication lands.
      await vi.waitFor(() => expect(pendingDataRevision()).toBe(false), { timeout: 2000 });
      await flushMicrotasks();
      const reads = api.mock.calls.length;
      await new Promise((done) => setTimeout(done, 1000));
      expect(api).toHaveBeenCalledTimes(reads);
    } finally {
      mounted.dispose();
    }
  });

  it.each(["dirty", "saving"] as const)("keeps a startup Journals route pending, not failed, while a feed page is %s (GH #671 startup race)", async (gate) => {
    vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
    const host = await bindTestHost();
    const api = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([journalDto("released-startup")]));
    const today = journalTitle(new Date());
    setDoc({
      byId: { feed: node("feed", "original", today) },
      pages: [page(today, "journal", ["feed"])], feed: [today], loaded: true,
    });
    openAsLoaded(host);
    let releaseSave: (() => void) | null = null;
    let saved: Promise<boolean> | null = null;
    if (gate === "saving") {
      const submit = backend().pageSubmit.bind(backend());
      vi.spyOn(backend(), "pageSubmit").mockImplementation(async (...args) => {
        releaseSave = () => { void submit(...args); };
        return null;
      });
    }
    setRaw("feed", "dirty");
    if (gate === "saving") {
      saved = flushPage(today);
      await vi.waitFor(() => expect(releaseSave).not.toBeNull());
      expect(isSaving(today)).toBe(true);
    }
    // The template-created today page is still being saved when the route first loads.
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks(); await tick(); await flushMicrotasks();
      expect(api).not.toHaveBeenCalled();
      expect(mounted.root.textContent).not.toContain("Couldn't open this page");
      expect(mounted.root.textContent).not.toContain("Journal feed read failed");
      if (gate === "saving") { releaseSave!(); await saved; } else await flushPage(today);
      await vi.waitFor(() => expect(doc.feed).toContain("released-startup"), { timeout: 3000 });
      expect(mounted.root.textContent).not.toContain("Couldn't open this page");
    } finally {
      mounted.dispose();
      vi.unstubAllGlobals();
    }
  });

  it("reports no feed failure before the window binds its graph, then loads (og 12e P2)", async () => {
    vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
    const binding = vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(0);
    const api = vi.spyOn(backend(), "journalFeedPage").mockImplementation(async () => {
      if (backend().graphBindingGeneration() === 0) throw new Error("missing-graph-binding");
      return feedResponse([journalDto("bound-day", "bound content")]);
    });
    setToasts([]);
    const mounted = mount(() => <PageView />);
    try {
      await flushMicrotasks(); await tick(); await flushMicrotasks();
      window.dispatchEvent(new Event("focus"));
      await flushMicrotasks(); await tick(); await flushMicrotasks();
      expect(toasts().map((t) => t.message)).not.toContain("Could not load journal feed. It will retry when the view refreshes.");
      expect(mounted.root.textContent).not.toContain("Journal feed read failed");
      binding.mockReturnValue(1);
      bumpGraphEpoch();
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("bound content"));
      expect(toasts().filter((t) => t.kind === "error")).toEqual([]);
      expect(api).toHaveBeenCalled();
    } finally {
      mounted.dispose();
    }
  });

  it("retains the old feed after a current-generation error and retries it", async () => {
    const today = journalTitle(new Date());
    setDoc({
      byId: { old: node("old", "old visible content", today) },
      pages: [page(today, "journal", ["old"])], feed: [today], loaded: true,
    });
    const api = vi.spyOn(backend(), "journalFeedPage")
      .mockRejectedValueOnce(new Error("temporary backend error"))
      .mockResolvedValueOnce(feedResponse([journalDto("retried", "fresh content")]));
    const owner = { graphEpoch: graphEpoch(), isLive: () => true };
    await reloadJournalsFeedFromStart(owner);
    expect(doc.feed).toEqual([today]);
    await reloadJournalsFeedFromStart(owner);
    expect(api).toHaveBeenCalledTimes(2);
    expect(doc.feed).toContain("retried");
  });

  it("makes at most one immediate retry when native and browser local days disagree", async () => {
    const api = vi.spyOn(backend(), "journalFeedPage")
      .mockResolvedValueOnce(feedResponse([journalDto("wrong-day")], { as_of_day: 19990101 }))
      .mockResolvedValueOnce(feedResponse([journalDto("matched-day")]));
    await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
    expect(api).toHaveBeenCalledTimes(2);
    expect(doc.feed).toContain("matched-day");
  });

  it("revalidates on focus and visible rollover, but bounds a second clock mismatch", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2030, 6, 15, 12));
    const api = vi.spyOn(backend(), "journalFeedPage")
      .mockResolvedValueOnce(feedResponse([journalDto("day-one")]))
      .mockResolvedValueOnce(feedResponse([journalDto("wrong-one")], { as_of_day: 19990101 }))
      .mockResolvedValueOnce(feedResponse([journalDto("wrong-two")], { as_of_day: 19990101 }))
      .mockResolvedValueOnce(feedResponse([journalDto("day-two")], { as_of_day: 20300716 }));
    const mounted = mount(() => <PageView />);
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(api).toHaveBeenCalledTimes(1);
      vi.setSystemTime(new Date(2030, 6, 16, 12));
      window.dispatchEvent(new Event("focus"));
      await vi.advanceTimersByTimeAsync(0);
      expect(api).toHaveBeenCalledTimes(3);
      await vi.advanceTimersByTimeAsync(0);
      expect(api).toHaveBeenCalledTimes(3);
      Object.defineProperty(document, "hidden", { configurable: true, value: false });
      document.dispatchEvent(new Event("visibilitychange"));
      await vi.advanceTimersByTimeAsync(0);
      expect(api).toHaveBeenCalledTimes(4);
      expect(doc.feed).toContain("day-two");
    } finally {
      mounted.dispose();
    }
  });

  it("discards a stale append after a newer restart owns the cursor", async () => {
    let resolveAppend!: (value: JournalFeedPage) => void;
    let resolveRestart!: (value: JournalFeedPage) => void;
    const api = vi.spyOn(backend(), "journalFeedPage");
    // A prior failed refresh intentionally leaves a retry pending. Establish a
    // completed generation first, as a real Journals route would, so this test
    // isolates append ownership instead of inheriting another test's retry.
    api.mockResolvedValueOnce(feedResponse([journalDto("baseline")]));
    await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
    api.mockReset()
      .mockResolvedValueOnce(feedResponse([journalDto("initial")], { next_before_day: 20300714, done: false }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolveAppend = resolve; }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolveRestart = resolve; }));
    const mounted = mount(() => <PageView />);
    try {
      await tick(); await tick();
      const append = extendFeedForScroll();
      await flushMicrotasks();
      const restart = reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
      await flushMicrotasks();
      resolveAppend(feedResponse([journalDto("stale-append")], { next_before_day: null, done: true }));
      await append;
      // The old append's finally must not clear the newer restart's loading
      // marker: a second intersection is blocked until that restart resolves.
      await extendFeedForScroll();
      expect(api).toHaveBeenCalledTimes(3);
      resolveRestart(feedResponse([journalDto("restart-winner")], { next_before_day: null, done: true }));
      await restart;
      expect(api).toHaveBeenCalledTimes(3);
      expect(api.mock.calls).toEqual([[3, null], [3, 20300714, true], [3, null]]);
      expect(doc.feed).toContain("restart-winner");
      expect(doc.feed).not.toContain("stale-append");
    } finally {
      mounted.dispose();
    }
  });

  it("keeps the owner's real Today or loads its blank proposal", async () => {
    const today = journalTitle(new Date());
    const real = { ...journalDto(today, "real today content"), id: "journals/today.md", rev: "real" };
    const feed = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([real]));
    const owner = { graphEpoch: graphEpoch(), isLive: () => true };
    await reloadJournalsFeedFromStart(owner);
    expect(loadedPage(today)?.id).toBe(real.id);
    expect(doc.byId[loadedPage(today)!.roots[0]].raw).toBe("real today content");
    feed.mockResolvedValue(feedResponse([journalDto("older")]));
    await reloadJournalsFeedFromStart(owner);
    expect(doc.feed[0]).toBe(today);
    expect(loadedPage(today)!.roots).toEqual([]); // no body until the feed shows it
    ensureEmptyBlock(today, { afterProperties: true }); // the view's seed
    expect(doc.byId[loadedPage(today)!.roots[0]].raw).toBe("");
  });
});

describe("tag-page table", () => {
  it("toggles a query-sourced table and adds new rows to today's journal", async () => {
    // The host read the journal the window shows (the mock graph has no such day).
    openAsLoaded(await bindTestHost());
    const todayName = journalTitle(new Date());
    setDoc({
      byId: {
        existing: node("existing", "existing", todayName),
        row: node("row", "TODO Tagged row #Tag\nowner:: Martin", "Source"),
      },
      pages: [
        page("Tag", "page", []),
        page("Source", "page", ["row"]),
        page(todayName, "journal", ["existing"]),
      ],
      feed: ["Tag"],
      loaded: true,
    });
    const groups: RefGroup[] = [
      {
        page: "Source",
        kind: "page",
        blocks: [
          {
            id: "row",
            raw: doc.byId.row.raw,
            collapsed: false,
            children: [],
            breadcrumb: [],
            marker: "TODO",
            tags: ["Tag"],
            properties: [["owner", "Martin"]],
          },
        ],
      },
    ];
    vi.spyOn(backend(), "tagTableAvailable").mockResolvedValue(true);
    vi.spyOn(backend(), "parseQuery").mockResolvedValue({
      query: { anchor: "block", filter: { kind: "true" }, source: { kind: "og", original: '(tag "Tag")', og_options: "" } },
      view: {},
    });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: {
      anchor: "block", groups, diagnostics: [],
      report: { ran: ["tag"], ignored: [], supported: true }, total: 1, exceeded: false,
    } });

    const tagPage = loadedPage("Tag")!;
    const { root, dispose } = mount(() => (
      <>
        <TagTableToggle page={tagPage} />
        <Show when={readPageProperty("Tag", "tine.tag-table") === "true"}>
          <TagPageTable pageName="Tag" />
        </Show>
      </>
    ));

    const toggle = await vi.waitFor(() => {
      const found = root.querySelector<HTMLButtonElement>(".tag-table-toggle");
      if (!found) throw new Error("tag table toggle has not loaded");
      return found;
    });
    toggle.click();
    expect(readPageProperty("Tag", "tine.tag-table")).toBe("true");

    await vi.waitFor(() => expect(root.textContent).toContain("Tagged row"));
    expect(root.textContent).toContain("Martin");

    // Midnight passes while the row is being saved: the caret still goes to the row.
    vi.useFakeTimers({ toFake: ["Date"] });
    const submit = backend().pageSubmit.bind(backend());
    vi.spyOn(backend(), "pageSubmit").mockImplementation(async (...args) => {
      vi.setSystemTime(Date.now() + 86_400_000);
      return submit(...args);
    });
    (root.querySelector(".sheet-add-row-ghost") as HTMLButtonElement).click();
    await flushMicrotasks();
    await flushMicrotasks();

    const today = loadedPage(todayName)!;
    const newId = today.roots[today.roots.length - 1];
    expect(doc.byId[newId].raw).toMatch(/^#Tag\s*$/);
    await vi.waitFor(() => expect(editingId()).toBe(newId));

    vi.useRealTimers();

    dispose();
  });

  // Master GH #549 sibling: a published export has no query engine behind
  // `queryRun` and cannot save the property the toggle writes. It must neither
  // ask (a refusal counted as a reason to show the button) nor offer the toggle.
  it("asks no query and offers no tag-table toggle in a published export", async () => {
    setDoc({ byId: {}, pages: [page("Tag", "page", [])], feed: ["Tag"] });
    const meta = document.createElement("meta");
    meta.name = PUBLISHED_META_NAME;
    meta.content = "snapshot.json";
    document.head.append(meta);
    try {
      const parse = vi.spyOn(backend(), "parseQuery");
      const run = vi.spyOn(backend(), "queryRun");
      const availability = vi.spyOn(backend(), "tagTableAvailable");
      const { root, dispose } = mount(() => <TagTableToggle page={page("Tag", "page", [])} />);
      await new Promise((resolve) => setTimeout(resolve, 50));
      await tick();
      expect(root.querySelector(".tag-table-toggle")).toBeNull();
      expect(parse).not.toHaveBeenCalled();
      expect(run).not.toHaveBeenCalled();
      expect(availability).not.toHaveBeenCalled();
      dispose();
    } finally {
      meta.remove();
    }
  });
});

describe("routed page loading", () => {
  it("does not subscribe its loader to the loaded page it publishes", async () => {
    const dto: PageRead = {
      name: "Loaded once", kind: "page", title: "Loaded once", pre_block: null,
      id: "pages/Loaded once.md",
      blocks: [{ id: "once", raw: "One load", collapsed: false, children: [] }],
    };
    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue(dto);
    const getPageByPath = vi.spyOn(backend(), "getPageByPath").mockRejectedValue(new Error("unexpected reload"));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }));
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("One load"));
      await flushMicrotasks();
      expect(getPage).toHaveBeenCalledTimes(1);
      expect(getPageByPath).not.toHaveBeenCalled();
    } finally { mounted.dispose(); }
  });
});

describe("zoomed block view", () => {
  it("resolves a durable zoom route to the current transient live node", async () => {
    const uuid = "12345678-1234-4234-8234-123456789abc";
    const transient = "bfresh-zoom";
    const raw = `Fresh zoom target\nid:: ${uuid}`;
    const dto = {
      name: "Fresh zoom",
      kind: "page" as const,
      title: "Fresh zoom",
      pre_block: null,
      id: "pages/Fresh zoom.md",
      blocks: [{ id: uuid, raw, collapsed: false, children: [] }],
    };
    setDoc({
      byId: { [transient]: node(transient, raw, dto.name) },
      pages: [{ ...page(dto.name, "page", [transient]), id: dto.id }],
      feed: [dto.name],
      loaded: true,
    });
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    mainPaneRouter.replaceActiveRoute({
      kind: "page",
      name: dto.name,
      pageKind: dto.kind,
      path: dto.id,
      block: uuid,
    });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      expect(root.querySelector(".zoomed-page")).not.toBeNull();
      expect(root.querySelector(`[data-block-id="${transient}"]`)).not.toBeNull();
      expect(root.textContent).toContain("Fresh zoom target");
    } finally {
      dispose();
    }
  });

  it("zooms to the unique authored ID rather than a sibling's matching runtime locator (GH #373)", async () => {
    const claimed = "12345678-1234-8234-8234-123456789abc";
    const intendedRuntime = "87654321-4321-8321-8321-cba987654321";
    const pageName = "Preserved zoom identity";
    const path = "pages/Preserved zoom identity.md";
    setDoc({
      byId: {
        [claimed]: node(claimed, "Wrong structural sibling", pageName),
        [intendedRuntime]: node(intendedRuntime, `Intended preserved block\nid:: ${claimed}`, pageName),
      },
      pages: [{ ...page(pageName, "page", [claimed, intendedRuntime]), id: path }],
      feed: [],
      loaded: true,
    });
    // og's routed-page door re-reads the path owner (master reuses the loaded
    // one); serve the same blocks so the assertion stays on identity.
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue({
      name: pageName, kind: "page", title: pageName, pre_block: null, id: path,
      blocks: [
        { id: claimed, raw: "Wrong structural sibling", collapsed: false, children: [] },
        { id: intendedRuntime, raw: `Intended preserved block\nid:: ${claimed}`, collapsed: false, children: [] },
      ],
    });
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: pageName, pageKind: "page", path, block: claimed });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      expect(root.querySelector(".zoomed-page")).not.toBeNull();
      expect(root.querySelector(`[data-block-id="${intendedRuntime}"]`)).not.toBeNull();
      expect(root.querySelector(`[data-block-id="${claimed}"]`)).toBeNull();
      expect(root.textContent).toContain("Intended preserved block");
      expect(root.textContent).not.toContain("Wrong structural sibling");
    } finally {
      dispose();
    }
  });

  it("reveals a collapsed root's children without changing its stored collapse state", async () => {
    const parent = "11111111-1111-4111-8111-111111111111";
    const child = "22222222-2222-4222-8222-222222222222";
    const dto = {
      name: "Outline",
      kind: "page" as const,
      title: "Outline",
      pre_block: null,
      blocks: [{
        id: parent,
        raw: "Collapsed section\ncollapsed:: true\nid:: 11111111-1111-4111-8111-111111111111",
        collapsed: true,
        children: [{ id: child, raw: "Hidden child", collapsed: false, children: [] }],
      }],
    };
    setDoc({
      byId: {
        [parent]: { ...node(parent, dto.blocks[0].raw, dto.name, null, [child]), collapsed: true },
        [child]: node(child, "Hidden child", dto.name, parent),
      },
      pages: [page(dto.name, "page", [parent])],
      feed: [dto.name],
      loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    open(parent, "here", { router: currentRouter() });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(root.querySelector(`[data-block-id="${child}"]`)).not.toBeNull());
      expect(doc.byId[parent].collapsed).toBe(true);
    } finally {
      dispose();
    }
  });

  it("zooming into a commented block keeps its thread and replies reachable through its chip", async () => {
    const dto = {
      name: "Comment zoom", kind: "page" as const, title: "Comment zoom", pre_block: null,
      blocks: [{
        id: "passage", raw: "A passage to discuss.", collapsed: false,
        children: [{
          id: "comment", raw: "A comment.\ntine.quote:: passage", collapsed: false,
          properties: [["tine.quote", "passage"]] as [string, string][],
          children: [{ id: "reply", raw: "A reply.", collapsed: false, children: [] }],
        }],
      }],
    };
    loadSingle(dto);
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    open("passage", "here", { router: currentRouter() });
    // Highlights render with the block body; an earlier test's near-viewport
    // observer must not leave this body deferred.
    resetNearObserverForTests();
    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".zoomed-page")).not.toBeNull());
      const zoom = root.querySelector(".zoomed-block")!;
      expect(zoom.querySelector('[data-block-id="comment"].comment-card')).toBeNull();
      // The zoom re-renders once its page load answers: tap the live highlight.
      await vi.waitFor(() => {
        openCommentThread(root.querySelector(".zoomed-block")!);
        expect(document.querySelector(".comment-thread-popup")).not.toBeNull();
      });
      expect(document.querySelector('.comment-thread-popup [data-block-id="comment"].comment-card')).not.toBeNull();
      expect(document.querySelector('.comment-thread-popup [data-block-id="reply"]')?.textContent).toContain("A reply.");
      expect(root.querySelector(".margin-column")).toBeNull();
      // D-20261108-MC8: the highlight is the entry point; no count on the block.
      expect(root.querySelector(".margin-marker")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("Enter at a collapsed zoom root creates and focuses a rendered child, not an outside sibling", async () => {
    const parent = "11111111-1111-4111-8111-111111111111";
    const oldChild = "22222222-2222-4222-8222-222222222222";
    const outside = "33333333-3333-4333-8333-333333333333";
    const dto = {
      name: "Outline",
      kind: "page" as const,
      title: "Outline",
      pre_block: null,
      id: "pages/Outline.md",
      blocks: [
        { id: parent, raw: "Root\ncollapsed:: true", collapsed: true, children: [{ id: oldChild, raw: "Old", collapsed: false, children: [] }] },
        { id: outside, raw: "Outside", collapsed: false, children: [] },
      ],
    };
    setDoc({
      byId: {
        [parent]: { ...node(parent, dto.blocks[0].raw, dto.name, null, [oldChild]), collapsed: true },
        [oldChild]: node(oldChild, "Old", dto.name, parent),
        [outside]: node(outside, "Outside", dto.name),
      },
      pages: [{ ...page(dto.name, "page", [parent, outside]), id: dto.id }], feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    open(parent, "here", { router: currentRouter() });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".zoomed-page")).not.toBeNull());
      startEditing(parent, 0);
      await tick();
      const textarea = maybeEditorIn(root) as EditorDriver;
      textarea.select(0, textarea.selection()[1]);
      textarea.select(textarea.selection()[0], 0);
      textarea.keydown(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      await tick();
      const created = doc.byId[parent].children[0];
      expect(created).not.toBe(oldChild);
      expect(editingId()).toBe(created);
      expect(maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${created}"]`)!)).not.toBeNull();
      expect(doc.pages[0].roots).toEqual([parent, outside]);
      expect(doc.byId[parent].collapsed).toBe(true);
    } finally {
      dispose();
    }
  });
});

describe("trailing page block target", () => {
  it("creates one focused root, accepts immediate input, then adds another empty root on the next click", async () => {
    const dto = {
      name: "Continue",
      kind: "page" as const,
      title: "Continue",
      pre_block: null,
      blocks: [{ id: "last", raw: "Last text", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { last: node("last", "Last text", "Continue") },
      pages: [page("Continue", "page", ["last"])], feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: "Continue", pageKind: "page" }));
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      const target = root.querySelector(".page-trailing-block-target") as HTMLButtonElement;
      target.click();
      await tick();
      expect(doc.pages[0].roots).toHaveLength(2);
      const created = doc.pages[0].roots[1];
      expect(editingId()).toBe(created);
      const textarea = maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${created}"]`)!) as EditorDriver | null;
      expect(textarea).not.toBeNull();
      expect(document.activeElement).toBe(textarea?.element);
      expect(textarea?.selection()[0]).toBe(0);
      expect(textarea?.selection()[1]).toBe(0);
      textarea!.input("typed immediately", undefined, { eventKind: "plain" });
      expect(doc.byId[created].raw).toBe("typed immediately");
      textarea!.input("", undefined, { eventKind: "plain" });
      endEdit("blur");
      target.click();
      await tick();
      // GH #158: the trailing target always adds a NEW root the user can write in
      // (stacking empty last blocks is allowed) rather than silently reusing the
      // previous empty one — so a user whose last block is empty (and possibly
      // indented) can always get a fresh unindented block below it.
      expect(doc.pages[0].roots).toHaveLength(3);
      const second = doc.pages[0].roots[2];
      expect(second).not.toBe(created);
      expect(doc.byId[second].parent).toBeNull();
      expect(editingId()).toBe(second);
    } finally { dispose(); }
  });

  it("adds a new unindented root when the last visible block is an empty indented child (GH #158)", async () => {
    const dto = {
      name: "Indented tail",
      kind: "page" as const,
      title: "Indented tail",
      pre_block: null,
      blocks: [{
        id: "parent",
        raw: "Parent text",
        collapsed: false,
        children: [{ id: "kid", raw: "", collapsed: false, children: [] }],
      }],
    };
    setDoc({
      byId: {
        parent: node("parent", "Parent text", dto.name, null, ["kid"]),
        kid: node("kid", "", dto.name, "parent"),
      },
      pages: [page(dto.name, "page", ["parent"])], feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }));
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      (root.querySelector(".page-trailing-block-target") as HTMLButtonElement).click();
      await tick();
      // Must NOT reuse the indented empty child; must create a fresh root-level block.
      expect(editingId()).not.toBe("kid");
      expect(doc.pages[0].roots).toHaveLength(2);
      const created = doc.pages[0].roots[1];
      expect(doc.byId[created].parent).toBeNull();
      expect(editingId()).toBe(created);
      expect(maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${created}"]`)!)).not.toBeNull();
    } finally { dispose(); }
  });

  it("keeps creation as one structural Undo entry when no text edit intervenes", async () => {
    const dto = {
      name: "Undo tail", kind: "page" as const, title: "Undo tail", pre_block: null,
      blocks: [{ id: "last", raw: "Last text", collapsed: false, children: [] }],
    };
    setDoc({ byId: { last: node("last", "Last text", dto.name) }, pages: [page(dto.name, "page", ["last"])], feed: [], loaded: true });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }));
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      (root.querySelector(".page-trailing-block-target") as HTMLButtonElement).click();
      await tick();
      endEdit("blur");
      undo();
      expect(doc.pages[0].roots).toEqual(["last"]);
    } finally { dispose(); }
  });

  it("adds a zoom-root child and hides the target on read-only pages", async () => {
    // A loaded page carries its file id, as every backend read does. (An
    // id-less fixture here would acquire one from its first save and then no
    // longer match the id-less reread.)
    const dto: PageRead = {
      name: "Zoom",
      kind: "page" as const,
      title: "Zoom",
      pre_block: null,
      id: "pages/Zoom.md",
      blocks: [{ id: "zoom", raw: "Root", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { zoom: node("zoom", "Root", "Zoom") },
      pages: [{ ...page("Zoom", "page", ["zoom"]), id: dto.id }], feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(dto);
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    open("zoom", "here", { router: currentRouter() });
    const mounted = mount(() => <PageView />);
    await vi.waitFor(() => expect(mounted.root.querySelector(".page-trailing-block-target")).not.toBeNull());
    (mounted.root.querySelector(".page-trailing-block-target") as HTMLButtonElement).click();
    await tick();
    expect(doc.byId.zoom.children).toHaveLength(1);
    expect(doc.byId[doc.byId.zoom.children[0]].parent).toBe("zoom");
    mounted.dispose();

    setDoc("pages", 0, "readOnly", true);
    const readonly = mount(() => <PageView />);
    await tick();
    expect(readonly.root.querySelector(".page-trailing-block-target")).toBeNull();
    readonly.dispose();
  });
});

describe("page actions entry point", () => {
  // The browser mock refuses the rename probe (ADR 0081): these title renames
  // fake the plain-rename offer the old mock gave.
  beforeEach(() => { vi.spyOn(backend(), "renameOffer").mockResolvedValue({ kind: "rename" }); });
  it.each(["title", "menu"])("protects a key-only draft through the %s rename and retries after saving", async (entry) => {
    const dto: PageRead = { name: "Old", kind: "page", title: "Old", pre_block: null,
      id: "pages/Old.md", blocks: [{ id: "old", raw: "Body", collapsed: false, children: [] }] };
    loadRoutedPage(dto);
    loadRoutedPage(emptyPage("Draft", "page"));
    ensureEmptyBlock("Draft", { afterProperties: true });
    const draft = loadedPage("Draft")!.roots[0];
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    vi.spyOn(backend(), "resolvePage").mockImplementation(async (name) => name === "Old"
      ? { kind: "existing", id: dto.id!, others: [] } : { kind: "absent", id: `pages/${name}.md` });
    const written: string[] = [];
    const disk = installDiskHost(await bindTestHost(), {
      read: () => null,
      write: (_key, page) => { written.push(page.blocks[0].raw); return "saved"; },
    });
    const submit = disk.submit.getMockImplementation()!;
    let blocked = true;
    disk.submit.mockImplementation(async (...args) => blocked ? { reason: "failed", message: "disk full" } : submit(...args));
    vi.spyOn(backend(), "renameWouldChange").mockImplementation(async (_from, _to, texts) => texts.map(() => false));
    const rename = vi.spyOn(backend(), "renamePage")
      .mockRejectedValueOnce({ refused: { kind: "pageWriteUnsaved", page: "DRAFT" } })
      .mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed",
        touched: [{ path: dto.id!, moved: true }], renamed: [{ from: "Old", to: "New", path: dto.id! }] });
    mainPaneRouter.openPageTarget(fromRow({ name: "Old", pageKind: "page", path: dto.id }), { inPlace: true });
    const { root, dispose } = mount(() => <><PageView /><ContextMenu /></>);
    const ask = async () => {
      if (entry === "title") {
        root.querySelector<HTMLElement>(".page-title")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      } else {
        openPageContextMenu(10, 10, "Old", "page", true);
        await vi.waitFor(() => expect(document.querySelector('[data-page-action-id="rename-page"]')).not.toBeNull());
        document.querySelector<HTMLButtonElement>('[data-page-action-id="rename-page"]')!.click();
      }
      await tick();
      const input = document.querySelector<HTMLInputElement>(entry === "title" ? ".page-title-input" : ".ctx-rename-name")!;
      input.value = "New";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    };
    try {
      await vi.waitFor(() => expect(root.querySelector(".page-title")).not.toBeNull());
      setRaw(draft, "unsent", { timetracking: false });
      await vi.waitFor(() => expect(disk.submit).toHaveBeenCalled());
      await ask();
      await vi.waitFor(() => expect(toasts().map(t => t.message)).toContain("“DRAFT” has changes Tine could not save. Save or discard them, then try the rename again."));
      expect(rename.mock.calls[0].slice(5)).toEqual([[], undefined, ["pages/Draft.md"]]);
      expect(mainPaneRouter.route()).toMatchObject({ name: "Old" });
      expect(written).toEqual([]);
      blocked = false;
      setRaw(draft, "unsent edits", { timetracking: false });
      await flushPage("Draft");
      expect(written).toEqual(["unsent edits"]);
      await ask();
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ name: "New" }));
      expect(rename.mock.calls[1].slice(5)).toEqual([[], undefined, []]);
    } finally { dispose(); setToasts([]); }
  });
  it("discards the first A read after navigating A to B to A", async () => {
    let finishOld!: (page: PageRead | null) => void;
    let finishNew!: (page: PageRead | null) => void;
    const read = vi.spyOn(backend(), "getPage")
      .mockImplementationOnce(() => new Promise((resolve) => { finishOld = resolve; }))
      .mockResolvedValueOnce(null)
      .mockImplementationOnce(() => new Promise((resolve) => { finishNew = resolve; }));
    mainPaneRouter.openPageTarget(fromRow({ name: "A", pageKind: "page" }), { inPlace: true });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      mainPaneRouter.openPageTarget(fromRow({ name: "B", pageKind: "page" }), { inPlace: true });
      await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      mainPaneRouter.openPageTarget(fromRow({ name: "A", pageKind: "page" }), { inPlace: true });
      await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(3));
      finishOld({ name: "A", kind: "page", title: "A", pre_block: null,
        id: "pages/A.md", blocks: [{ id: "a-root", raw: "old", collapsed: false, children: [] }] });
      await flushMicrotasks();
      finishNew({ name: "A", kind: "page", title: "A", pre_block: null,
        id: "pages/A.md", blocks: [{ id: "a-root", raw: "new", collapsed: false, children: [] }] });
      await flushMicrotasks();
      expect(loadedPage("A")?.roots.map((id) => doc.byId[id]?.raw)).toEqual(["new"]);
    } finally { mounted.dispose(); }
  });
  it("keeps the current tab when an older page read returns a canonical name", async () => {
    let finish!: (page: PageRead | null) => void;
    const read = vi.spyOn(backend(), "getPage")
      .mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }))
      .mockResolvedValue(null);
    mainPaneRouter.openPageTarget(fromRow({ name: "case variant", pageKind: "page" }), { inPlace: true });
    const { dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(read).toHaveBeenCalledWith("case variant", "page"));
      mainPaneRouter.openPageTarget(fromRow({ name: "Elsewhere", pageKind: "page" }), { inPlace: true });
      finish({ name: "Case Variant", kind: "page", title: "Case Variant", pre_block: null, blocks: [], id: "pages/Case Variant.md" });
      await flushMicrotasks();
      expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Elsewhere" });
    } finally {
      dispose();
    }
  });

  it.each(["Elsewhere", "journals"])("keeps the current tab when a rename completes after navigating to %s", async (destination) => {
    const dto: PageRead = { name: "Rename away", kind: "page", title: "Rename away", pre_block: null,
      id: "pages/Rename away.md", blocks: [{ id: "rename-away-root", raw: "Body", collapsed: false, children: [] }] };
    setDoc({ byId: { "rename-away-root": node("rename-away-root", "Body", dto.name) },
      pages: [{ ...page(dto.name, "page", ["rename-away-root"]), id: dto.id }], feed: [], loaded: true });
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    let finish!: () => void;
    const rename = vi.spyOn(backend(), "renamePage").mockImplementationOnce(() => new Promise((resolve) => { finish = () => resolve({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Rename away", to: "Renamed away", path: "pages/Rename away.md" }], touched: [] }); }));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page", path: dto.id }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      root.querySelector<HTMLElement>(".page-title")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      await tick();
      const input = root.querySelector<HTMLInputElement>(".page-title-input")!;
      input.value = "Renamed away";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      input.dispatchEvent(new FocusEvent("blur"));
      await vi.waitFor(() => expect(rename).toHaveBeenCalledOnce());
      if (destination === "journals") mainPaneRouter.openRoute({ kind: "journals" }, { inPlace: true });
      else mainPaneRouter.openPageTarget(fromRow({ name: destination, pageKind: "page" }), { inPlace: true });
      finish();
      await flushMicrotasks();
      if (destination === "journals") expect(mainPaneRouter.route()).toMatchObject({ kind: "journals" });
      else expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: destination });
    } finally {
      dispose();
    }
  });


  it.each(["Previous page", "journals"])("reads only the final route after title rename from %s (OG-P10C)", async (previous) => {
    const dto: PageRead = { name: "Reached rename", kind: "page", title: "Reached rename", pre_block: null,
      id: "pages/Reached rename.md", blocks: [{ id: "reached-root", raw: "Body", collapsed: false, children: [] }] };
    setDoc({ byId: { "reached-root": node("reached-root", "Body", dto.name) },
      pages: [{ ...page(dto.name, "page", ["reached-root"]), id: dto.id }], feed: [], loaded: true });
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    const reads = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    const feed = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([]));
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Reached rename", to: "Reached renamed", path: "pages/Reached rename.md" }], touched: [] });
    if (previous === "journals") resetTabsToJournals();
    else mainPaneRouter.openPageTarget(fromRow({ name: previous, pageKind: "page" }), { inPlace: true });
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page", path: dto.id }));
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      reads.mockClear(); feed.mockClear();
      root.querySelector<HTMLElement>(".page-title")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      await tick();
      const input = root.querySelector<HTMLInputElement>(".page-title-input")!;
      input.value = "Reached renamed";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      input.dispatchEvent(new FocusEvent("blur"));
      await vi.waitFor(() => expect(rename).toHaveBeenCalledOnce());
      await flushMicrotasks();
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Reached renamed" }));
      expect(reads.mock.calls.map(([name]) => name)).toEqual(["Reached renamed"]);
      expect(feed).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it.each(["blur", "Enter"])("leaves an unchanged title silent on %s (REG-HOST-RESPELL-NOOP)", async (submit) => {
    const dto: PageRead = {
      name: "My Note", kind: "page", title: "My Note", pre_block: null,
      id: "pages/my note.md", blocks: [],
    };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    const resolve = vi.spyOn(backend(), "resolvePage");
    const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "unchanged", renamed: [], touched: [] });
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page", path: dto.id }), { inPlace: true });
    setToasts([]);
    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".page-title")).not.toBeNull());
      root.querySelector<HTMLElement>(".page-title")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      await tick();
      const input = root.querySelector<HTMLInputElement>(".page-title-input")!;
      expect(input.value).toBe(dto.name);
      resolve.mockClear();
      if (submit === "Enter") input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      input.dispatchEvent(new FocusEvent("blur", { bubbles: false }));
      await flushMicrotasks();
      expect(resolve).not.toHaveBeenCalled();
      expect(rename).not.toHaveBeenCalled();
      expect(toasts()).toEqual([]);
      expect(root.querySelector(".page-title-input")).toBeNull();
    } finally { dispose(); }
  });

  it("shows the conflicting files and recovery instruction when a routed page rename is refused (GH #774)", async () => {
    const dto: PageRead = { name: "Marketing Box", kind: "page", title: "Marketing Box", pre_block: null,
      id: "pages/Marketing Box.md", blocks: [{ id: "duplicate-root", raw: "Body", collapsed: false, children: [] }] };
    setDoc({ byId: { "duplicate-root": node("duplicate-root", "Body", dto.name) },
      pages: [{ ...page(dto.name, "page", ["duplicate-root"]), id: dto.id }], feed: [], loaded: true });
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    const message = "Multiple files share this page identity:\n\n“pages/Marketing Box.md”\n“pages/copy/Marketing Box.md”\n\nTo resolve this, merge one file into the other or remove one, then try again.";
    vi.spyOn(backend(), "renamePage").mockRejectedValue(message);
    const alert = vi.spyOn(window, "alert").mockImplementation(() => {});
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page", path: dto.id }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".page-title")).not.toBeNull());
      root.querySelector<HTMLElement>(".page-title")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      await tick();
      const input = root.querySelector<HTMLInputElement>(".page-title-input")!;
      input.value = "Internal Tools";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await vi.waitFor(() => expect(alert).toHaveBeenCalledWith(`Rename failed: ${message}`));
      expect(mainPaneRouter.route()).toMatchObject({ name: "Marketing Box" });
      expect(doc.byId["duplicate-root"].raw).toBe("Body");
    } finally { dispose(); }
  });

  it("commits title rename once from blur or Enter and lets Escape cancel (GH #233)", async () => {
    const dto: PageRead = {
      name: "Rename me",
      kind: "page",
      title: "Rename me",
      pre_block: null,
      id: "pages/Rename me.md",
      blocks: [{ id: "rename-root", raw: "Body", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { "rename-root": node("rename-root", "Body", dto.name) },
      pages: [{ ...page(dto.name, "page", ["rename-root"]), id: dto.id }],
      feed: [],
      loaded: true,
    });
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    let finishFirstRename!: () => void;
    const rename = vi.spyOn(backend(), "renamePage")
      .mockImplementationOnce((from, to) => new Promise((resolve) => { finishFirstRename = () => resolve({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", touched: [], renamed: [{ from, to, path: dto.id }] }); }))
      .mockImplementation(async (from, to) => ({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", touched: [], renamed: [{ from, to, path: dto.id }] }));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page", path: dto.id }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    const begin = async (next: string) => {
      await tick();
      await tick();
      root.querySelector<HTMLElement>(".page-title")!.dispatchEvent(
        new MouseEvent("dblclick", { bubbles: true })
      );
      await tick();
      const input = root.querySelector<HTMLInputElement>(".page-title-input")!;
      input.value = next;
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      return input;
    };

    try {
      const blurred = await begin("Blurred name");
      blurred.dispatchEvent(new FocusEvent("blur", { bubbles: false }));
      await flushMicrotasks();
      expect(rename).toHaveBeenCalledTimes(1);
      expect(rename).toHaveBeenLastCalledWith("Rename me", "Blurred name", "rename-page", dto.id, undefined, [], undefined, []);
      setRaw("rename-root", "typed during rename", { timetracking: false });
      expect(doc.byId["rename-root"].raw).toBe("Body");
      finishFirstRename();
      await flushMicrotasks();

      rename.mockClear();
      const entered = await begin("Entered name");
      entered.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      entered.dispatchEvent(new FocusEvent("blur", { bubbles: false }));
      await flushMicrotasks();
      expect(rename).toHaveBeenCalledTimes(1);
      // The rename first asks whether the new name is taken (merge, GH #327).
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Entered name" }));

      rename.mockClear();
      const escaped = await begin("Cancelled name");
      escaped.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      escaped.dispatchEvent(new FocusEvent("blur", { bubbles: false }));
      await flushMicrotasks();
      expect(rename).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("keeps a path-bearing title owner through sidebar, new-tab, and menu gestures", async () => {
    const path = "pages/client-b/Twin.md";
    const dto: PageRead = {
      name: "Twin", kind: "page", title: "Twin", pre_block: null, id: path,
      blocks: [{ id: "twin-b", raw: "Client B", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { "twin-b": node("twin-b", "Client B", "Twin") },
      pages: [{ ...page("Twin", "page", ["twin-b"]), id: path }], feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    mainPaneRouter.openPageTarget(fromRow({ name: "Twin", pageKind: "page", path: path }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      const title = root.querySelector<HTMLElement>(".page-title")!;
      title.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
      expect(rightSidebar()[0]).toMatchObject({ kind: "page", name: "Twin", path });

      title.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, button: 1 }));
      expect(mainPaneRouter.tabs().some((tab) => {
        const route = tabRoute(tab);
        return route.kind === "page" && route.name === "Twin" && route.path === path;
      })).toBe(true);

      title.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
      expect(contextMenu()).toMatchObject({ kind: "page", name: "Twin", pageKind: "page", path });
    } finally {
      setRightSidebar([]);
      dispose();
    }
  });

  it("exposes expanded state only on the trigger that owns the open page menu", async () => {
    const dto: PageDto = {
      name: "Duplicate actions",
      kind: "page",
      title: "Duplicate actions",
      pre_block: null,
      blocks: [{ id: "duplicate-actions-root", raw: "Body", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { "duplicate-actions-root": node("duplicate-actions-root", "Body", dto.name) },
      pages: [page(dto.name, "page", ["duplicate-actions-root"])],
      feed: [],
      loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });

    const { root, dispose } = mount(() => <><PageView /><PageView /></>);
    try {
      await tick();
      await tick();
      const triggers = [...root.querySelectorAll<HTMLButtonElement>("[data-page-actions-trigger]")];
      expect(triggers).toHaveLength(2);
      expect(triggers.map((trigger) => trigger.getAttribute("aria-expanded"))).toEqual(["false", "false"]);

      triggers[0].click();
      await tick();
      expect(triggers.map((trigger) => trigger.getAttribute("aria-expanded"))).toEqual(["true", "false"]);

      triggers[1].click();
      await tick();
      expect(triggers.map((trigger) => trigger.getAttribute("aria-expanded"))).toEqual(["false", "true"]);

      closeContextMenu();
      await tick();
      expect(triggers.map((trigger) => trigger.getAttribute("aria-expanded"))).toEqual(["false", "false"]);
      const titles = [...root.querySelectorAll<HTMLElement>(".page-title")];
      titles[0].dispatchEvent(new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 10,
        clientY: 10,
      }));
      await tick();
      expect(triggers.map((trigger) => trigger.getAttribute("aria-expanded"))).toEqual(["false", "false"]);
    } finally {
      dispose();
    }
  });

  it.each(["Exports", "Renamed exports"])("opens sharing and Re-share all on the marked page %s, and hides the exports marker", async name => {
    vi.spyOn(backend(), "quickShareList").mockResolvedValue({ connectionTestAvailable: false, error: null, account: null, shares: [] });
    const dto: PageDto = {
      name,
      kind: "page",
      title: name,
      pre_block: "tine/exports:: true\npublic:: false",
      blocks: [{ id: "exports-root", raw: "Body", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { "exports-root": node("exports-root", "Body", dto.name) },
      pages: [page(dto.name, "page", ["exports-root"], dto.pre_block)],
      feed: [],
      loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      const button = root.querySelector<HTMLButtonElement>(".page-title-actions .page-share-btn")!;
      expect(button).not.toBeNull();
      expect(button.getAttribute("aria-label")).toBe("Share this page");
      expect(root.querySelector(".quick-share-all")?.textContent).toBe("Update all");
      button.click();
      expect(shareTarget()).toEqual({ page: name });
      // The marker is machinery, not a property to edit; an ordinary property still shows.
      expect(root.textContent).not.toContain("tine/exports");
    } finally {
      closeShareDialog();
      dispose();
    }
  });

  it("offers no title-row share button in a published export or quick-share viewer", async () => {
    const dto: PageDto = { name: "Shown", kind: "page", title: "Shown", pre_block: null,
      blocks: [{ id: "shown-root", raw: "Body", collapsed: false, children: [] }] };
    setDoc({ byId: { "shown-root": node("shown-root", "Body", dto.name) }, pages: [page(dto.name, "page", ["shown-root"])], feed: [], loaded: true });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    const meta = document.createElement("meta");
    meta.name = PUBLISHED_META_NAME;
    meta.content = "snapshot.json";
    document.head.append(meta);
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      expect(root.querySelector(".page-title-actions")).not.toBeNull();
      expect(root.querySelector(".page-share-btn")).toBeNull();
    } finally {
      dispose();
      meta.remove();
    }
  });

  it("exposes a named page actions ellipsis as a real menu button", async () => {
    const dto: PageDto = {
      name: "Actions",
      kind: "page",
      title: "Actions",
      pre_block: null,
      blocks: [{ id: "actions-root", raw: "Body", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { "actions-root": node("actions-root", "Body", dto.name) },
      pages: [page(dto.name, "page", ["actions-root"])],
      feed: [],
      loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      const trigger = root.querySelector<HTMLButtonElement>("[data-page-actions-trigger]");
      expect(trigger).not.toBeNull();
      expect(trigger?.textContent?.trim()).toBe("⋯");
      expect(trigger?.getAttribute("aria-label")).toBe("Page actions");
      expect(trigger?.getAttribute("aria-haspopup")).toBe("menu");
      expect(trigger?.getAttribute("aria-expanded")).toBe("false");
      // GH #1025: the title's actions are one group and the menu is its last button, after Share and the star.
      const group = root.querySelector<HTMLElement>(".page-title-actions")!;
      expect(group.lastElementChild).toBe(trigger);
      expect([...group.children].map(el => el.className)).toEqual(["page-share-btn", "fav-star", "page-actions-trigger"]);
      trigger!.click();
      await tick();
      expect(trigger?.getAttribute("aria-expanded")).toBe("true");
      closeContextMenu();
      await tick();
      expect(trigger?.getAttribute("aria-expanded")).toBe("false");
    } finally {
      dispose();
    }
  });

  it("keeps the trigger on read-only pages and journals but excludes bundled Guides", async () => {
    const dto: PageDto = {
      name: "Action matrix",
      kind: "page",
      title: "Action matrix",
      pre_block: null,
      blocks: [{ id: "matrix-root", raw: "Body", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { "matrix-root": node("matrix-root", "Body", dto.name) },
      pages: [{ ...page(dto.name, "page", ["matrix-root"]), readOnly: true }],
      feed: [],
      loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(root.querySelector("[data-page-actions-trigger]")).not.toBeNull());

      setDoc("pages", 0, "kind", "journal");
      mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "journal" }), { inPlace: true });
      await vi.waitFor(() => expect(root.querySelector("[data-page-actions-trigger]")).not.toBeNull());

      setDoc("pages", 0, "guide", true);
      await tick();
      expect(root.querySelector("[data-page-actions-trigger]")).toBeNull();
    } finally {
      dispose();
    }
  });
});

describe("a Guide page's title", () => {
  it.each([["Shift", { shiftKey: true }], ["Ctrl", { ctrlKey: true }], ["Alt", { altKey: true }]] as const)(
    "opens here on %s-click: a Guide title allows no other destination", async (_label, init) => {
      const dto: PageDto = { name: "Guide title", kind: "page", title: "Guide title", pre_block: null,
        blocks: [{ id: "guide-root", raw: "Body", collapsed: false, children: [] }] };
      setDoc({ byId: { "guide-root": node("guide-root", "Body", dto.name) },
        pages: [{ ...page(dto.name, "page", ["guide-root"]), guide: true }], feed: [], loaded: true });
      vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
      mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
      const { root, dispose } = mount(() => <PageView />);
      try {
        const title = await vi.waitFor(() => {
          const element = root.querySelector<HTMLElement>(".page-title");
          expect(element).not.toBeNull();
          return element!;
        });
        title.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ...init }));
        expect(mainPaneRouter.tabs()).toHaveLength(1);
        expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: dto.name });
        expect(rightSidebar()).toEqual([]);
        expect(layoutPaneIds()).toEqual(["main"]);
      } finally {
        dispose();
      }
    });
});

describe("page route loading", () => {
  it("keeps a visible readiness status while the requested page is still loading", async () => {
    // master 51185bbe3 (GH #299): the loading fallback was an empty box.
    const dto: PageRead = {
      id: "pages/Patient page.md",
      name: "Patient page",
      kind: "page",
      title: "Patient page",
      pre_block: null,
      blocks: [{ id: "patient-page", raw: "Loaded body", collapsed: false, children: [] }],
    };
    let resolvePage!: (value: PageRead) => void;
    vi.spyOn(backend(), "getPage").mockImplementation(() => new Promise((resolve) => {
      resolvePage = resolve;
    }));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: dto.kind }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      const loading = root.querySelector<HTMLElement>(".page-loading");
      expect(loading?.getAttribute("role")).toBe("status");
      expect(loading?.getAttribute("aria-live")).toBe("polite");
      expect(loading?.textContent).toContain("Loading page");

      resolvePage(dto);
      await vi.waitFor(() => expect(root.querySelector(".page-loading")).toBeNull());
      expect(root.textContent).toContain("Loaded body");
    } finally {
      dispose();
    }
  });

  it("rekeys a pinned page route and Recent entry to the disk spelling", async () => {
    const dto: PageRead = {
      name: "contents", title: "contents", kind: "page", id: "pages/contents.md",
      pre_block: null,
      blocks: [{ id: "contents-root", raw: "Table of contents", children: [], collapsed: false }],
    };
    const read = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    setRecentPages([{ name: "Contents", kind: "page", path: "pages/Contents.md" }]);
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Contents", pageKind: "page", path: "pages/Contents.md" });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "contents", path: "pages/contents.md" }));
      expect(read).toHaveBeenCalledWith("pages/Contents.md", expect.any(Function));
      expect(root.textContent).toContain("Table of contents");
      expect(recentPages().filter((r) => r.path === "pages/Contents.md")).toEqual([]);
    } finally {
      dispose();
      clearRecent();
    }
  });

  it("fails closed when a shared zoom UUID is loaded from a different exact owner", async () => {
    const sharedId = "77777777-7777-4777-8777-777777777777";
    const sharedRaw = "Same copied UUID and content";
    const pathA = "pages/client-a/Twin.md";
    const pathB = "pages/client-b/Twin.md";
    const dto: PageRead = {
      name: "Twin",
      kind: "page",
      title: "Twin",
      id: pathB,
      pre_block: null,
      blocks: [{ id: sharedId, raw: sharedRaw, collapsed: false, children: [] }],
    };
    setDoc({
      byId: { [sharedId]: node(sharedId, sharedRaw, dto.name) },
      pages: [{ ...page(dto.name, "page", [sharedId]), id: pathB }],
      feed: [],
      loaded: true,
    });
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: dto.kind, path: pathB }), { inPlace: true });
    open(sharedId, "here", { router: currentRouter() });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".zoomed-page")).not.toBeNull());
      expect(root.textContent).toContain(sharedRaw);

      // The name-keyed working-set slot is replaced by A. Its copied UUID/raw
      // must not satisfy a zoom route that still claims exact owner B.
      setDoc({
        byId: { [sharedId]: node(sharedId, sharedRaw, dto.name) },
        pages: [{ ...page(dto.name, "page", [sharedId]), id: pathA }],
        feed: [],
        loaded: true,
      });
      await tick();

      expect(root.querySelector(".zoomed-page")).toBeNull();
      expect(root.querySelector(".zoom-breadcrumb")).toBeNull();
      expect(root.querySelector(".block-content")).toBeNull();
      expect(root.textContent).not.toContain(sharedRaw);
    } finally {
      dispose();
    }
  });

  it("adopts the existing page's canonical case for a mixed-case page route", async () => {
    clearRecent();
    const dto: PageDto = {
      name: "page1",
      kind: "page",
      title: "page1",
      pre_block: null,
      blocks: [{ id: "canonical-page", raw: "canonical page content", collapsed: false, children: [] }],
    };
    const api = vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: "Page1", pageKind: "page" }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      await flushMicrotasks();
      expect(api).toHaveBeenNthCalledWith(1, "Page1", "page");
      expect(mainPaneRouter.route()).toEqual({ kind: "page", name: "page1", pageKind: "page" });
      expect(recentPages()[0]).toMatchObject({ name: "page1", kind: "page" });
      expect(root.textContent).toContain("canonical page content");
      expect(root.querySelector(".page-trailing-block-target")).not.toBeNull();
    } finally {
      dispose();
      clearRecent();
    }
  });

  it("opening an alias re-points the view to its owner but never rewrites the favorites config (I-9)", async () => {
    clearRecent();
    seedFavorites(["Nickname"]);
    const write = vi.spyOn(backend(), "changeFavorites").mockImplementation(async () => favorites().map((f) => f.name));
    const owner: PageDto = {
      name: "Real Page", kind: "page", title: "Real Page", pre_block: null,
      blocks: [{ id: "owner-block", raw: "owner content", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(owner));
    mainPaneRouter.openPageTarget(fromRow({ name: "Nickname", pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await flushMicrotasks();
      await flushMicrotasks();
      expect(mainPaneRouter.route()).toEqual({ kind: "page", name: "Real Page", pageKind: "page" });
      expect(root.textContent).toContain("owner content");
      await flushMicrotasks();
      expect(write).not.toHaveBeenCalled();
      expect(favorites().map((f) => f.name)).toEqual(["Nickname"]);
    } finally {
      dispose();
      clearRecent();
      seedFavorites([]);
    }
  });

  it("adopting a saved path's disk spelling never rewrites the favorites config (OG-C5 D11)", async () => {
    clearRecent();
    seedFavorites(["Page1"]);
    const write = vi.spyOn(backend(), "changeFavorites").mockImplementation(async () => favorites().map((f) => f.name));
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue({
      name: "page1", kind: "page", title: "page1", pre_block: null, id: "pages/page1.md",
      blocks: [{ id: "path-block", raw: "path content", collapsed: false, children: [] }],
    });
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Page1", pageKind: "page", path: "pages/Page1.md" });
    const { dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ name: "page1", path: "pages/page1.md" }));
      await flushMicrotasks();
      expect(write).not.toHaveBeenCalled();
      expect(favorites().map((f) => f.name)).toEqual(["Page1"]);
    } finally {
      dispose();
      clearRecent();
      seedFavorites([]);
    }
  });

  it("opening a case variant of a favorite never rewrites the favorites config (OG-C5 D11)", async () => {
    clearRecent();
    seedFavorites(["Page1"]);
    const write = vi.spyOn(backend(), "changeFavorites").mockImplementation(async () => favorites().map((f) => f.name));
    const dto: PageDto = {
      name: "page1", kind: "page", title: "page1", pre_block: null,
      blocks: [{ id: "case-block", raw: "case content", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: "Page1", pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("case content"));
      expect(recentPages()[0]).toMatchObject({ name: "page1", kind: "page" }); // views follow
      await flushMicrotasks();
      expect(write).not.toHaveBeenCalled();
      expect(favorites().map((f) => f.name)).toEqual(["Page1"]);
      expect(isFavorite("page1")).toBe(true); // one favorite identity, either spelling
    } finally {
      dispose();
      clearRecent();
      seedFavorites([]);
    }
  });

  it("ignores an obsolete load failure after a newer route has loaded", async () => {
    const fastId = "11111111-1111-4111-8111-111111111111";
    const fast = {
      name: "Fast page",
      kind: "page" as const,
      title: "Fast page",
      pre_block: null,
      blocks: [{ id: fastId, raw: "new route content", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({
      upcoming: [], pages: [], next_before_day: null, done: true,
      view_rev: "1", as_of_day: new Date().getFullYear() * 10000 + (new Date().getMonth() + 1) * 100 + new Date().getDate(),
    });
    let rejectSlow!: (reason: Error) => void;
    let resolveFast!: (value: typeof fast) => void;
    vi.spyOn(backend(), "getPage").mockImplementation((name) => {
      if (name === "Slow page") {
        return new Promise((_, reject) => { rejectSlow = reject; });
      }
      return new Promise((resolve) => { resolveFast = (value) => resolve(unpinned(value)); });
    });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      mainPaneRouter.openPageTarget(fromRow({ name: "Slow page", pageKind: "page" }), { inPlace: true });
      await tick();
      mainPaneRouter.openPageTarget(fromRow({ name: fast.name, pageKind: "page" }), { inPlace: true });
      await tick();
      resolveFast(fast);
      await tick();
      await tick();
      expect(root.textContent).toContain("new route content");

      rejectSlow(new Error("obsolete slow-page failure"));
      await tick();
      await tick();
      expect(root.textContent).toContain("new route content");
      expect(root.textContent).not.toContain("obsolete slow-page failure");
    } finally {
      dispose();
    }
  });

  it("does not select a collapsed final root's hidden empty descendant", async () => {
    const dto = {
      name: "Collapsed tail",
      kind: "page" as const,
      title: "Collapsed tail",
      pre_block: null,
      blocks: [{
        id: "lead",
        raw: "Lead",
        collapsed: false,
        children: [],
      }, {
        id: "parent",
        raw: "collapsed:: true\nid:: parent",
        collapsed: true,
        children: [{ id: "hidden", raw: "", collapsed: false, children: [] }],
      }],
    };
    setDoc({
      byId: {
        lead: node("lead", "Lead", dto.name),
        parent: { ...node("parent", dto.blocks[1].raw, dto.name, null, ["hidden"]), collapsed: true },
        hidden: node("hidden", "", dto.name, "parent"),
      },
      pages: [page(dto.name, "page", ["lead", "parent"])], feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }));
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      (root.querySelector(".page-trailing-block-target") as HTMLButtonElement).click();
      await tick();
      expect(editingId()).not.toBe("hidden");
      expect(doc.pages[0].roots).toHaveLength(3);
      const created = doc.pages[0].roots[2];
      expect(maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${created}"]`)!)).not.toBeNull();
    } finally {
      dispose();
    }
  });

  it("does not select storage children of a blank-looking opaque Sheet tail", async () => {
    const dto = {
      name: "Opaque tail",
      kind: "page" as const,
      title: "Opaque tail",
      pre_block: null,
      blocks: [{
        id: "lead",
        raw: "Lead",
        collapsed: false,
        children: [],
      }, {
        id: "grid",
        raw: "tine.view:: grid",
        collapsed: false,
        children: [{ id: "storage", raw: "", collapsed: false, children: [] }],
      }],
    };
    setDoc({
      byId: {
        lead: node("lead", "Lead", dto.name),
        grid: node("grid", dto.blocks[1].raw, dto.name, null, ["storage"]),
        storage: node("storage", "", dto.name, "grid"),
      },
      pages: [page(dto.name, "page", ["lead", "grid"])], feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }));
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      (root.querySelector(".page-trailing-block-target") as HTMLButtonElement).click();
      await tick();
      expect(editingId()).not.toBe("storage");
      expect(doc.pages[0].roots).toHaveLength(3);
      const created = doc.pages[0].roots[2];
      expect(maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${created}"]`)!)).not.toBeNull();
    } finally {
      dispose();
    }
  });
});

describe("page properties", () => {
  it.each(["md", "org"] as const)("GH #730: %s pre-block filters follow live updates without changing the source", async (format) => {
    const preBlock = format === "md" ? "FILTERS:: {}\nowner:: Reader" : "#+FILTERS: {}\n#+owner: Reader";
    const dto: PageDto = { name: "Filter preamble", title: "Filter preamble", kind: "page", format,
      pre_block: preBlock, blocks: [{ id: "body", raw: "Body", collapsed: false, children: [] }] };
    setDoc({ byId: { body: node("body", "Body", dto.name) },
      pages: [{ ...page(dto.name, "page", ["body"], preBlock), format }], feed: [dto.name], loaded: true });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      const keys = () => [...root.querySelectorAll(".page-properties .prop-key")].map(el => el.textContent);
      expect(keys()).toEqual(["owner"]);
      const updated = format === "md" ? "filters:: {:tag true}\nowner:: Updated" : "#+filters: {:tag true}\n#+owner: Updated";
      setDoc("pages", 0, "preBlock", updated);
      expect(keys()).toEqual(["owner"]);
      expect(root.querySelector(".page-properties")?.textContent).toContain("Updated");
      expect(doc.pages[0].preBlock).toBe(updated);
      setDoc("pages", 0, "preBlock", format === "md" ? "filters:: {}" : "#+filters: {}");
      expect(root.querySelector(".page-properties")).toBeNull();
    } finally { dispose(); }
  });
  it.each(["{:tag true}", "{}", ""])("GH #730: hides page filters %j while retaining raw editing", async (value) => {
    const propsId = "11111111-1111-4111-8111-111111111111";
    const raw = `filters:: ${value}\nowner:: Reader`;
    const dto = { name: "Filtered", kind: "page" as const, title: "Filtered", pre_block: null,
      blocks: [{ id: propsId, raw, collapsed: false, children: [] },
        { id: "body", raw: "Body\nfilters:: ordinary", properties: [["filters", "ordinary"]] as [string, string][], collapsed: false, children: [] }] };
    setDoc({ byId: { [propsId]: node(propsId, raw, dto.name), body: node("body", dto.blocks[1].raw, dto.name) },
      pages: [page(dto.name, "page", [propsId, "body"])], feed: [dto.name], loaded: true });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      expect([...root.querySelectorAll(".page-properties .prop-key")].map(el => el.textContent)).toEqual(["owner"]);
      (root.querySelector(".page-properties .prop-row") as HTMLElement).click();
      await tick();
      expect(maybeEditorIn(root)?.value()).toContain(`filters:: ${value}`);
      expect(doc.byId[propsId].raw).toBe(raw);
    } finally { dispose(); }
  });
  it.each(["tine.icon"])("GH #346: keeps %s:: visible in the properties list and editable beside the title icon", async (key) => {
    const propsId = "11111111-1111-4111-8111-111111111111";
    const dto = { name: "Flag", kind: "page" as const, title: "Flag", pre_block: null,
      blocks: [{ id: propsId, raw: `${key}:: 🚩`, collapsed: false, children: [] }] };
    setDoc({ byId: { [propsId]: node(propsId, dto.blocks[0].raw, dto.name) },
      pages: [page(dto.name, "page", [propsId])], feed: [dto.name], loaded: true });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      expect(root.querySelector(".page-properties")?.textContent).toContain(key);
      (root.querySelector(".page-properties .prop-row") as HTMLElement).click();
      await tick();
      expect(editingId()).toBe(propsId);
      expect(maybeEditorIn(root)?.value()).toContain(`${key}:: 🚩`);
    } finally { dispose(); }
  });
  it("keeps a first-bullet alias editor mounted while the property is being typed (GH #62)", async () => {
    const propsId = "11111111-1111-4111-8111-111111111111";
    const dto = {
      name: "Books",
      kind: "page" as const,
      title: "Books",
      pre_block: null,
      blocks: [{ id: propsId, raw: "", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { [propsId]: node(propsId, "", dto.name) },
      pages: [page(dto.name, "page", [propsId])],
      feed: [dto.name],
      loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      startEditing(propsId, 0);
      await tick();
      setDoc("byId", propsId, "raw", "alias::");
      await tick();
      expect(editingId()).toBe(propsId);
      expect(maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${propsId}"]`)!)).not.toBeNull();

      setDoc("byId", propsId, "raw", "alias:: book");
      await tick();
      expect(maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${propsId}"]`)!)).not.toBeNull();

      endEdit("blur");
      await tick();
      expect(root.querySelector(`[data-block-id="${propsId}"]`)).toBeNull();
      expect(root.querySelector(".page-aliases")?.textContent).toContain("book");
    } finally {
      dispose();
    }
  });

  it("renders a properties-only first block as page properties (GH #86)", async () => {
    const propsId = "11111111-1111-4111-8111-111111111111";
    const bodyId = "22222222-2222-4222-8222-222222222222";
    const dto = {
      name: "Books",
      kind: "page" as const,
      title: "Books",
      pre_block: null,
      blocks: [
        { id: propsId, raw: "alias:: book\ntags:: blah", collapsed: false, children: [] },
        { id: bodyId, raw: "Reading list", collapsed: false, children: [] },
      ],
    };
    setDoc({
      byId: {
        [propsId]: node(propsId, dto.blocks[0].raw, dto.name),
        [bodyId]: node(bodyId, dto.blocks[1].raw, dto.name),
      },
      pages: [page(dto.name, "page", [propsId, bodyId])],
      feed: [dto.name],
      loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      expect(root.querySelector(".page-aliases")?.textContent).toContain("book");
      expect(root.querySelector(".page-properties")?.textContent).toContain("blah");
      expect(root.querySelector(`[data-block-id="${propsId}"]`)).toBeNull();
      expect(root.querySelector(`[data-block-id="${bodyId}"]`)).not.toBeNull();
    } finally {
      dispose();
    }
  });

  it("links bare alias and tag values but leaves ordinary bare properties as text (GH #139)", async () => {
    const propsId = "11111111-1111-4111-8111-111111111111";
    const bodyId = "22222222-2222-4222-8222-222222222222";
    const raw = [
      "aliases:: Book shelf，Reading",
      "tags:: books, [[Knowledge work]]",
      "owner:: Martin",
      "reviewer:: [[Jane Doe]]",
      'status:: "Draft, Private"',
    ].join("\n");
    const dto = {
      name: "Books",
      kind: "page" as const,
      title: "Books",
      pre_block: null,
      blocks: [
        { id: propsId, raw, collapsed: false, children: [] },
        { id: bodyId, raw: "Reading list", collapsed: false, children: [] },
      ],
    };
    setDoc({
      byId: {
        [propsId]: node(propsId, raw, dto.name),
        [bodyId]: node(bodyId, dto.blocks[1].raw, dto.name),
      },
      pages: [page(dto.name, "page", [propsId, bodyId])], feed: [dto.name], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect([...root.querySelectorAll(".prop-key")].map(key => key.textContent)).toContain("tags"));
      const rows = [...root.querySelectorAll<HTMLElement>(".prop-row")];
      const row = (key: string) => rows.find((candidate) => candidate.querySelector(".prop-key")?.textContent === key)!;
      expect([...row("tags").querySelectorAll(".prop-value .page-ref")].map((link) => link.textContent)).toEqual(["books", "Knowledge work"]);
      expect([...row("aliases").querySelectorAll(".prop-value .page-ref")].map((link) => link.textContent)).toEqual(["Book shelf", "Reading"]);
      expect(row("owner").querySelector(".prop-value .page-ref")).toBeNull();
      // Explicit custom-property refs keep the app's ordinary dimmed [[bracket]]
      // styling; only the newly inferred bare built-ins need a plain label.
      expect([...row("reviewer").querySelectorAll(".prop-value .page-ref")].map((link) => link.textContent)).toEqual(["[[Jane Doe]]"]);
      expect(row("status").querySelector(".prop-value .page-ref")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("keeps an editable blank body after hiding an only properties block", async () => {
    const propsId = "11111111-1111-4111-8111-111111111111";
    const dto = {
      name: "Only properties",
      kind: "page" as const,
      title: "Only properties",
      pre_block: null,
      blocks: [{ id: propsId, raw: "alias:: property-only", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { [propsId]: node(propsId, dto.blocks[0].raw, dto.name) },
      pages: [page(dto.name, "page", [propsId])], feed: [dto.name], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      const visibleRoots = loadedPage(dto.name)!.roots.filter((id) => id !== propsId);
      expect(visibleRoots).toHaveLength(1);
      expect(doc.byId[visibleRoots[0]].raw).toBe("");
      expect(root.querySelector(`[data-block-id="${visibleRoots[0]}"]`)).not.toBeNull();
    } finally {
      dispose();
    }
  });
});

describe("Markdown preamble content", () => {
  it.each(["delete", "outdent", "move"])("repairs a marked header's child through ordinary %s editing (GH #638)", async (repair) => {
    const header = "header-638", child = "child-638", body = "body-638";
    const properties = "tags:: books\nalias:: Book";
    const childRaw = repair === "delete" ? "" : "Keep this child";
    const bodyRaw = "Unrelated body  \nsecond line";
    const dto: PageDto = {
      name: "Repair header", kind: "page", title: "Repair header", pre_block: null, format: "md",
      blocks: [
        { id: header, raw: properties, collapsed: false, children: [{ id: child, raw: childRaw, collapsed: false, children: [] }] },
        { id: body, raw: bodyRaw, collapsed: false, children: [] },
      ],
    };
    loadSingle(dto);
    setToasts([]);
    // The reporter's transient topology; a file DTO does not carry this flag.
    setDoc("byId", header, "originatedFromPageHeader", true);
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    vi.spyOn(backend(), "resolvePage").mockResolvedValue({ kind: "absent", id: "pages/Repair header.md" });
    openAsLoaded(await bindTestHost());
    const save = vi.spyOn(backend(), "pageSubmit");
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const disposeKeys = installKeybindings();
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      expect(pageToDto(dto.name)).toBeNull();
      finishPageHeaderEdit(header);
      expect(toasts().map((toast) => toast.message)).toEqual(["Page properties can't be saved yet: the properties block has child blocks. Outdent or delete them."]);
      const face = root.querySelector<HTMLElement>(`[data-block-id="${child}"] .block-content-wrapper`);
      expect(face).not.toBeNull();
      face!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, cancelable: true }));
      document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
      await tick();
      expect(editingId()).toBe(child);
      const editor = maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${child}"]`)!)!;
      if (repair === "delete" || repair === "move") {
        editor.keydown(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
        expect(selectedIds()).toEqual([child]);
        if (repair === "delete") deleteSelection();
        else expect(await moveBlocksRelative([child], header, "after")).toBe(true);
      } else {
        editor.keydown(new KeyboardEvent("keydown", { key: "Tab", shiftKey: true, bubbles: true, cancelable: true }));
        expect(doc.byId[child].parent).toBeNull();
      }
      await tick();
      expect(doc.byId[header].raw).toBe(properties);
      expect(pageToDto(dto.name)).toMatchObject({
        pre_block: properties,
        blocks: repair === "delete" ? [{ raw: bodyRaw }] : [{ raw: childRaw }, { raw: bodyRaw }],
      });
      const repaired = pageToDto(dto.name)!;
      await flushPage(dto.name);
      expect(save).toHaveBeenCalledTimes(1);
      expect(submittedPages(save)[0]).toEqual(repaired);
      expect(isDirty(dto.name)).toBe(false);
      undo();
      await tick();
      expect(doc.byId[header].children).toEqual([child]);
      expect(doc.byId[child].raw).toBe(childRaw);
      expect(pageToDto(dto.name)).toBeNull();
      expect(isDirty(dto.name)).toBe(true);
      expect(root.querySelector(`[data-block-id="${child}"]`)).not.toBeNull();
      await flushPage(dto.name);
      expect(save).toHaveBeenCalledTimes(1); // Undo's invalid draft stays local.
      redo();
      expect(pageToDto(dto.name)?.pre_block).toBe(properties);
    } finally { dispose(); disposeKeys(); }
  });

  it.each(["import", "external reload"])("keeps a properties-only root's subtree reachable after %s without reinterpreting the file (GH #638)", async (source) => {
    const dto: PageDto = {
      name: "Imported child", kind: "page", title: "Imported child", pre_block: null, format: "md",
      blocks: [{ id: "import-header", raw: "tags:: books\nalias:: Book", collapsed: false,
        children: [{ id: "import-child", raw: "", collapsed: false, children: [] }] },
        { id: "import-body", raw: "Unrelated body", collapsed: false, children: [] }],
    };
    if (source === "import") loadSingle(dto);
    else {
      loadSingle({ ...dto, blocks: dto.blocks.map((block) => ({ ...block, children: [] })) });
      expect(reloadPageIfStillSafe(dto.name, dto)).toBe(true);
    }
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      expect(root.querySelector('[data-block-id="import-child"]')).not.toBeNull();
      expect(pageToDto(dto.name)?.blocks).toEqual(dto.blocks);
      expect(readPageProperty(dto.name, "tags")).toBe("books");
    } finally { dispose(); }
  });

  it.each(["editor", "selection"])("does not Tab-indent a body into a transient page header via %s (GH #638)", async (mode) => {
    const dto: PageDto = { name: "Tab header", kind: "page", title: "Tab header", pre_block: null, format: "md",
      blocks: [{ id: "tab-header", raw: "tags:: books", collapsed: false, children: [] },
        { id: "tab-body", raw: "Body", collapsed: false, children: [] }] };
    loadSingle(dto);
    setDoc("byId", "tab-header", "originatedFromPageHeader", true);
    if (mode === "editor") indentBlock("tab-body", 0);
    else { selectBlock("tab-body"); indentSelection(); }
    expect(doc.byId["tab-body"].parent).toBeNull();
    expect(doc.byId["tab-header"].children).toEqual([]);
    expect(pageToDto(dto.name)?.pre_block).toBe("tags:: books");
  });

  it("opens canonical page-header properties in the ordinary editor without dirtying on entry", async () => {
    const bodyId = "33333333-3333-4333-8333-333333333333";
    const dto = {
      name: "Header",
      kind: "page" as const,
      title: "Header",
      // One property node: OG reads a property after a blank line as opening text.
      pre_block: "klíč:: hodnota\nalias:: Book",
      blocks: [{ id: bodyId, raw: "First body", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { [bodyId]: node(bodyId, "First body", dto.name) },
      pages: [page(dto.name, "page", [bodyId], dto.pre_block)],
      feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick(); await tick();
      (root.querySelector(".page-properties .prop-row") as HTMLElement).click();
      await tick();
      const headerId = loadedPage(dto.name)!.roots[0];
      const editor = maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${headerId}"]`)!) as EditorDriver;
      expect(editor.value()).toBe(dto.pre_block);
      expect(doc.byId[headerId].originatedFromPageHeader).toBe(true);
      expect(isDirty(dto.name)).toBe(false);
      expect(pageToDto(dto.name)?.pre_block).toBe(dto.pre_block);

      editor.input("klíč:: změněno\nalias:: Book", undefined, { eventKind: "plain" });
      expect(isDirty(dto.name)).toBe(true);
      expect(pageToDto(dto.name)?.pre_block).toBe("klíč:: změněno\nalias:: Book");
      expect(pageToDto(dto.name)?.blocks.map((block) => block.raw)).toEqual(["First body"]);
      endEdit("blur");
      await tick();
      expect(root.querySelector(".page-properties")?.textContent).toContain("změněno");
      expect(maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${headerId}"]`)!)).toBeNull();
    } finally {
      dispose();
    }
  });

  it("renders text before the first bullet and promotes it only when edited (GH #85)", async () => {
    const bodyId = "22222222-2222-4222-8222-222222222222";
    const dto = {
      name: "Imported",
      kind: "page" as const,
      title: "Imported",
      pre_block: "Intro before the outline",
      blocks: [{ id: bodyId, raw: "First marked block", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { [bodyId]: node(bodyId, dto.blocks[0].raw, dto.name) },
      pages: [page(dto.name, "page", [bodyId], dto.pre_block)],
      feed: [dto.name],
      loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });

    const { root, dispose } = mount(() => <PageView />);
    try {
      await tick();
      await tick();
      const preamble = root.querySelector(".preamble-block .block-content-wrapper") as HTMLElement | null;
      expect(preamble?.textContent).toContain("Intro before the outline");
      expect(loadedPage(dto.name)?.preBlock).toBe(dto.pre_block);

      preamble!.click();
      await tick();
      const promoted = loadedPage(dto.name)!.roots[0];
      expect(doc.byId[promoted].raw).toBe("Intro before the outline");
      expect(loadedPage(dto.name)?.preBlock).toBeNull();
      expect(editingId()).toBe(promoted);
      expect(maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${promoted}"]`)!)).not.toBeNull();
    } finally {
      dispose();
    }
  });

  // REG-CM-HEADER-TEXT-HIDDEN (review F1): every line of a Markdown pre-block is shown, either
  // as a page property or in the opening-text row, and the properties stay editable.
  for (const [preBlock, header, prose] of [
    ["Intro [[X]]\nalias:: y", null, "Intro [[X]]\nalias:: y"],
    ["k:: x\n#+b: [[X]]", "k:: x", "#+b: [[X]]"],
    // REG-CM-MD-DIRECTIVE-LINK, REG-CM-MD-PAGE-READ-AS-ORG: a `#+` line is opening text.
    ["#+b: [[X]]", null, "#+b: [[X]]"],
    ["[[X]]\n#+b: y", null, "[[X]]\n#+b: y"],
  ] as const) {
    it(`shows every line of ${JSON.stringify(preBlock)} as header or opening text`, async () => {
      const bodyId = "44444444-4444-4444-8444-444444444444";
      const dto = {
        name: "Opening",
        kind: "page" as const,
        title: "Opening",
        pre_block: preBlock,
        blocks: [{ id: bodyId, raw: "b", collapsed: false, children: [] }],
      };
      setDoc({
        byId: { [bodyId]: node(bodyId, "b", dto.name) },
        pages: [page(dto.name, "page", [bodyId], dto.pre_block)],
        feed: [], loaded: true,
      });
      vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
      mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
      const { root, dispose } = mount(() => <PageView />);
      try {
        await tick(); await tick();
        const shown = root.querySelector(".preamble-block .block-content-wrapper")?.textContent ?? "";
        // The opening-text row renders the prose as a block (its property lines as block properties).
        expect(shown).toContain(prose.split("\n")[0]);
        const row = root.querySelector(".page-properties .prop-row") as HTMLElement | null;
        if (header === null) {
          expect(row).toBeNull();
          return;
        }
        row!.click();
        await tick();
        const headerId = loadedPage(dto.name)!.roots[0];
        const editor = maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${headerId}"]`)!) as EditorDriver;
        expect(editor.value()).toBe(header);
        expect(pageToDto(dto.name)?.pre_block).toBe(preBlock);
      } finally {
        dispose();
      }
    });
  }

  // REG-CM-OPENING-PROPERTY-GROUPS (D-20261119-PG): a Markdown page's header is its first property
  // group; later groups are opening text, shown as written, and a header edit neither re-reads
  // them as a header nor changes a byte of them on save.
  it("shows later property groups as opening text, also while the header is edited", async () => {
    const bodyId = "55555555-5555-4555-8555-555555555555";
    const header = "alias:: Record\nai-prompt:: [[Prompt-Test]]";
    const opening = "page-level:: [[Level-Two]]\nlayout:: wide\n\ntimestamp:: 2025\n--:: --\nmethods:: [[Method-A]]";
    const preBlock = `${header}\n\n${opening}`;
    const dto = {
      name: "Groups",
      kind: "page" as const,
      title: "Groups",
      pre_block: preBlock,
      blocks: [{ id: bodyId, raw: "b", collapsed: false, children: [] }],
    };
    setDoc({
      byId: { [bodyId]: node(bodyId, "b", dto.name) },
      pages: [page(dto.name, "page", [bodyId], dto.pre_block)],
      feed: [], loaded: true,
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
    mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
    const { root, dispose } = mount(() => <PageView />);
    const shownOpening = () => root.querySelector(".preamble-block .block-content-wrapper")?.textContent ?? "";
    const propertyKeys = () => [...root.querySelectorAll(".page-properties .prop-key")].map((k) => k.textContent?.trim());
    try {
      await tick(); await tick();
      for (const line of opening.split("\n")) expect(shownOpening()).toContain(line);
      expect(propertyKeys()).toContain("ai-prompt");
      expect(propertyKeys()).not.toContain("page-level");
      expect(propertyKeys()).not.toContain("timestamp");

      ([...root.querySelectorAll<HTMLElement>(".page-properties .prop-row")]
        .find((row) => row.querySelector(".prop-key")?.textContent?.trim() === "ai-prompt"))!.click();
      await tick();
      const headerId = loadedPage(dto.name)!.roots[0];
      const editor = maybeEditorIn(root.querySelector<HTMLElement>(`[data-block-id="${headerId}"]`)!) as EditorDriver;
      expect(editor.value()).toBe(header);
      for (const line of opening.split("\n")) expect(shownOpening()).toContain(line);
      // The header editor stays above the opening text, as the file has them.
      const headerRow = root.querySelector(`[data-block-id="${headerId}"]`)!;
      expect(headerRow.compareDocumentPosition(root.querySelector(".preamble-block")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      expect(propertyKeys()).not.toContain("page-level");
      expect(propertyKeys()).not.toContain("timestamp");

      editor.input(header.replace("Prompt-Test", "Prompt-Edited"), undefined, { eventKind: "plain" });
      await tick();
      expect(pageToDto(dto.name)?.pre_block).toBe(preBlock.replace("Prompt-Test", "Prompt-Edited"));
      for (const line of opening.split("\n")) expect(shownOpening()).toContain(line);
    } finally {
      dispose();
    }
  });

  // REG-CM-ORG-TEXT-BETWEEN-DIRECTIVES: Org text between opening directives is shown as the
  // opening-text row, and editing it promotes exactly that text, keeping the directives on
  // both sides of it in the header.
  for (const [preBlock, prose, header] of [
    ["#+TITLE: Direct\n[[X]] text\n#+ALIAS: y", "[[X]] text", "#+TITLE: Direct\n#+ALIAS: y"],
    ["Intro [[X]]\n#+ALIAS: y", "Intro [[X]]", "#+ALIAS: y"],
    ["#+ALIAS: y\n\nIntro [[X]]", "Intro [[X]]", "#+ALIAS: y\n\n"],
  ] as const) {
    it(`shows and promotes the Org opening text of ${JSON.stringify(preBlock)}`, async () => {
      const bodyId = "55555555-5555-4555-8555-555555555555";
      const dto = {
        name: "Direct",
        kind: "page" as const,
        title: "Direct",
        pre_block: preBlock,
        format: "org" as const,
        blocks: [{ id: bodyId, raw: "Head", collapsed: false, children: [] }],
      };
      setDoc({
        byId: { [bodyId]: node(bodyId, "Head", dto.name) },
        pages: [{ ...page(dto.name, "page", [bodyId], dto.pre_block), format: "org" }],
        feed: [], loaded: true,
      });
      vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
      mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
      const { root, dispose } = mount(() => <PageView />);
      try {
        await tick(); await tick();
        const preamble = root.querySelector(".preamble-block .block-content-wrapper") as HTMLElement | null;
        expect(preamble?.textContent).toContain(prose);
        preamble!.click();
        await tick();
        const promoted = loadedPage(dto.name)!.roots[0];
        expect(doc.byId[promoted].raw).toBe(prose);
        expect(loadedPage(dto.name)?.preBlock).toBe(header);
        expect(editingId()).toBe(promoted);
      } finally {
        dispose();
      }
    });
  }

  // UI-CM-OPENING-PROPERTY-GROUPS, review fe3946dc9 F1: the opening row enters editing by the
  // ordinary block predicate, so a link, disclosure or media control keeps its click and the
  // page is untouched; a click on the text itself still opens the editor.
  for (const [opening, format, target] of OPENING_CONTROL_CASES) {
    it(`keeps a ${target} click in the ${format} opening text ${JSON.stringify(opening)} its own`, async () => {
      const bodyId = "77777777-7777-4777-8777-777777777777";
      const dto = {
        name: "Controls", kind: "page" as const, title: "Controls", pre_block: opening, format,
        blocks: [{ id: bodyId, raw: "Head", collapsed: false, children: [] }],
      };
      setDoc({
        byId: { [bodyId]: node(bodyId, "Head", dto.name) },
        pages: [{ ...page(dto.name, "page", [bodyId], dto.pre_block), format }],
        feed: [], loaded: true,
      });
      vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
      vi.spyOn(window, "open").mockImplementation(() => null);
      mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
      const { root, dispose } = mount(() => <PageView />);
      try {
        await tick(); await tick();
        const control = root.querySelector<HTMLElement>(`.preamble-block .block-content ${target}`);
        expect(control).not.toBeNull();
        control!.addEventListener("click", (e) => e.preventDefault());
        pointerClick(control!);
        await tick();
        expect(loadedPage(dto.name)!.roots).toEqual([bodyId]);
        expect(loadedPage(dto.name)!.preBlock).toBe(opening);
        expect(isDirty(dto.name)).toBe(false);
        expect(editingId()).toBeNull();

        pointerClick(root.querySelector(".preamble-block .block-content")!);
        await tick();
        const promoted = loadedPage(dto.name)!.roots[0];
        expect(promoted).not.toBe(bodyId);
        expect(doc.byId[promoted].raw).toBe(opening);
        expect(editingId()).toBe(promoted);
      } finally {
        dispose();
      }
    });
  }

  // Review 0e6bd6530 F1: groups and pieces from one untitled parse, on the page row.
  for (const c of OPENING_SHAPE_SURFACE_CASES) {
    it(`shows the groups of the ${c[1]} opening text ${JSON.stringify(c[0])} on the page`, async () => {
      const bodyId = "77777777-7777-4777-8777-777777777779";
      const dto = {
        name: "Shapes", kind: "page" as const, title: "Shapes", pre_block: c[0], format: c[1],
        blocks: [{ id: bodyId, raw: "Head", collapsed: false, children: [] }],
      };
      setDoc({
        byId: { [bodyId]: node(bodyId, "Head", dto.name) },
        pages: [{ ...page(dto.name, "page", [bodyId], dto.pre_block), format: c[1] }],
        feed: [], loaded: true,
      });
      vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
      mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
      const { root, dispose } = mount(() => <PageView />);
      try {
        await tick(); await tick();
        const row = root.querySelector(".preamble-block .block-content");
        expect(row).not.toBeNull();
        expectOpeningShape(row!, c, expect);
      } finally {
        dispose();
      }
    });
  }

  // Review e852e1b58 F2: opening text has no block header, so a task word or
  // priority line, a drawer and the next line show as the two lines written.
  for (const [opening, format, lines] of OPENING_DRAWER_CASES) {
    it(`shows the ${format} opening text ${JSON.stringify(opening)} line for line`, async () => {
      const bodyId = "77777777-7777-4777-8777-777777777778";
      const dto = {
        name: "Drawers", kind: "page" as const, title: "Drawers", pre_block: opening, format,
        blocks: [{ id: bodyId, raw: "Head", collapsed: false, children: [] }],
      };
      setDoc({
        byId: { [bodyId]: node(bodyId, "Head", dto.name) },
        pages: [{ ...page(dto.name, "page", [bodyId], dto.pre_block), format }],
        feed: [], loaded: true,
      });
      vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
      mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
      const { root, dispose } = mount(() => <PageView />);
      try {
        await tick(); await tick();
        const row = root.querySelector(".preamble-block .block-content");
        expect(row).not.toBeNull();
        expect(shownLines(row!)).toEqual(lines);
        expect(row!.querySelector(".block-marker, .block-priority, input[type=checkbox]")).toBeNull();
      } finally {
        dispose();
      }
    });
  }

  // UI-CM-OPENING-PROPERTY-GROUPS, review 28d081755 F3: a checklist in opening text has no
  // block to tick, so its checkbox is inert and a click on it opens the opening row's editor,
  // leaving the text exactly as written. Markdown and Org list kinds, also inside quote and note.
  for (const [opening, format] of [
    ["Intro\n\n1. [ ] item", "md"], ["Intro\n\n1. [x] item", "md"],
    ["Intro\n\n+ [ ] item", "md"], ["Intro\n\n* [ ] item", "md"],
    ["Intro\n\n> 1. [ ] quoted", "md"], ["Intro\n\n#+BEGIN_NOTE\n+ [x] noted\n#+END_NOTE", "md"],
    ["Intro\n\n1. [ ] item", "org"], ["Intro\n\n+ [X] item", "org"], ["Intro\n\n- [ ] item", "org"],
    ["Intro\n\n#+BEGIN_QUOTE\n1. [ ] quoted\n#+END_QUOTE", "org"], ["Intro\n\n#+BEGIN_NOTE\n- [X] noted\n#+END_NOTE", "org"],
  ] as const) {
    it(`opens the editor on a checkbox click in the ${format} opening text ${JSON.stringify(opening)}`, async () => {
      const bodyId = "66666666-6666-4666-8666-666666666666";
      const dto = {
        name: "Checklist",
        kind: "page" as const,
        title: "Checklist",
        pre_block: opening,
        format,
        blocks: [{ id: bodyId, raw: "Head", collapsed: false, children: [] }],
      };
      setDoc({
        byId: { [bodyId]: node(bodyId, "Head", dto.name) },
        pages: [{ ...page(dto.name, "page", [bodyId], dto.pre_block), format }],
        feed: [], loaded: true,
      });
      vi.spyOn(backend(), "getPage").mockResolvedValue(unpinned(dto));
      mainPaneRouter.openPageTarget(fromRow({ name: dto.name, pageKind: "page" }), { inPlace: true });
      const { root, dispose } = mount(() => <PageView />);
      try {
        await tick(); await tick();
        const box = root.querySelector<HTMLElement>(".preamble-block .block-checkbox");
        expect(box?.getAttribute("aria-disabled")).toBe("true");
        box!.click();
        await tick();
        const promoted = loadedPage(dto.name)!.roots[0];
        expect(promoted).not.toBe(bodyId);
        expect(doc.byId[promoted].raw).toBe(opening);
        expect(editingId()).toBe(promoted);
      } finally {
        dispose();
      }
    });
  }
});

describe("theme API 0.2 presentation on the journal title row", () => {
  it("marks only today's journal and shows its compact task summary while the style theme selects it", async () => {
    // master 1488588b8 / 670cf75bb (ADR 0059).
    vi.stubGlobal("IntersectionObserver", class {
      observe() {}
      unobserve() {}
      disconnect() {}
    });
    const { applyTheme } = await import("../prefs/themeGallery");
    const { installThemePackage, uninstallThemePackage } = await import("../prefs/themes/manager");
    const { journalClock, localDateFromDayKey } = await import("../journal");
    const todayDate = localDateFromDayKey(journalClock.shown());
    const today = journalTitle(todayDate);
    const yesterday = journalTitle(new Date(todayDate.getFullYear(), todayDate.getMonth(), todayDate.getDate() - 1));
    // The backend ships each block's marker facet (BlockDto); seed it as it would.
    const todayDto = journalDto(today, "DOING Draft the summary");
    todayDto.blocks[0].marker = "DOING";
    const yesterdayDto = journalDto(yesterday, "TODO Older task");
    yesterdayDto.blocks[0].marker = "TODO";
    vi.spyOn(backend(), "journalFeedPage").mockImplementation(async () => feedResponse([todayDto, yesterdayDto]));
    const installed = await installThemePackage({
      schemaVersion: 1,
      id: "page.tine.theme.page-summary",
      name: "Page summary",
      version: "1.0.0",
      apiVersion: "0.2",
      description: "A bounded presentation fixture.",
      author: "Tine",
      license: "MIT",
      source: "https://example.invalid/theme",
      modes: { light: { "--ls-primary-background-color": "#fefefe" } },
      presentation: { journalHeader: "editorial", todayTaskSummary: "compact" },
      screenshots: [],
    });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Older task"));
      const sections = () => Array.from(mounted.root.querySelectorAll<HTMLElement>(".page-section"));
      const sectionFor = (name: string) => sections().find((section) =>
        section.querySelector(".page-title")?.textContent?.includes(name))!;
      expect(sectionFor(today).querySelector(".page-title-row.journal-today")).not.toBeNull();
      expect(sectionFor(yesterday).querySelector(".journal-today")).toBeNull();
      expect(mounted.root.querySelector(".today-task-summary")).toBeNull();

      applyTheme(installed.key);
      await tick();
      const summary = sectionFor(today).querySelector(".today-task-summary");
      expect(summary?.textContent).toBe("1 task today, 1 in progress");
      expect(sectionFor(yesterday).querySelector(".today-task-summary")).toBeNull();
      expect(sectionFor(today).querySelector(".page-title-main .page-title")).not.toBeNull();
      expect(sectionFor(today).querySelector(".page-title-actions .fav-star")).not.toBeNull();

      applyTheme("");
      await tick();
      expect(mounted.root.querySelector(".today-task-summary")).toBeNull();
    } finally {
      mounted.dispose();
      applyTheme("");
      await uninstallThemePackage(installed.key);
      vi.unstubAllGlobals();
    }
  });
});
