import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { backend } from "../interface/backend";
import { invalidateBinding } from "../binding";
import { advanceChangeKey } from "../changeKeys";
import { isConflicted, loadedPage, node as docNode, flushPage, resetStore, setRaw, tryFreezeGraphRewrite, undo } from "../document";
import { endEdit, editingId, startEditing } from "../document/editorController";
import { installDailyJournalTemplate } from "../graph";
import { graphEpoch, setGraphMeta } from "../graphSession";
import { journalClock, journalTitle, localDayKey, setCurrentDayKeyForTest } from "../journal";
import { createPaneRouter, mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { PaneContext } from "../navigation/paneContext";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import type { GraphMeta, JournalDayAnswer, JournalFeedPage, PageRead, TemplateDto } from "../types";
import { PageView, reloadJournalsFeedFromStart } from "../render/Page";
import { bindFileHost } from "./fileHost.test.support";

function makeDeferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

function meta(template: string | null = "Daily"): GraphMeta {
  return {
    root: "/tmp/template-ready-graph",
    default_journal_template: template,
    journal_page_title_format: "MMM do, yyyy",
    journal_file_name_format: "yyyy_MM_dd",
    preferred_format: "md",
  } as GraphMeta;
}

function templateDto(name: string, raw: string): TemplateDto {
  return { name, page: "Templates", kind: "page", blocks: [{ id: "t1", raw, collapsed: false, children: [] }] };
}

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

async function setupStatefulDisk(options: {
  templateSetting?: string | null;
  initialToday?: PageRead | null;
  olderPages?: PageRead[];
  holdReady?: boolean;
  initialTemplates?: TemplateDto[];
  meta?: Partial<GraphMeta>;
} = {}) {
  const day = localDayKey();
  const todayName = journalTitle(journalClock.now());
  const todayPath = `journals/${day}.md`;
  const { host, files, submit } = await bindFileHost((_key, n) => `rev-${n}`);
  if (options.initialToday) {
    files.set(options.initialToday.id ?? todayPath, { dto: options.initialToday, rev: options.initialToday.rev ?? "rev-0" });
  }
  const older = options.olderPages ?? [];
  for (const p of older) {
    if (p.id) files.set(p.id, { dto: p, rev: p.rev ?? "rev-older" });
  }
  let readyGate = options.holdReady ? makeDeferred<void>() : null;
  let diskTemplates = options.initialTemplates ?? [templateDto("Daily", "TPL-SENTINEL-1")];
  let feedViewRev: string | null = options.holdReady ? null : "1";

  const journalDay = vi.spyOn(backend(), "journalDay").mockImplementation(async (requestedDay: number): Promise<JournalDayAnswer> => {
    const reqPath = `journals/${requestedDay}.md`;
    const reqName = requestedDay === day ? todayName : journalTitle(new Date(
      Math.floor(requestedDay / 10_000), Math.floor((requestedDay % 10_000) / 100) - 1, requestedDay % 100,
    ));
    const stored = files.get(reqPath);
    if (stored) {
      return {
        source: null,
        page: { ...stored.dto, id: reqPath, rev: stored.rev, day: requestedDay },
        journal: { day: requestedDay, proposed: false, unreadable: null },
      };
    }
    return {
      source: null,
      page: { id: reqPath, name: reqName, title: reqName, kind: "journal", pre_block: null, blocks: [], day: requestedDay, proposed: true },
      journal: { day: requestedDay, proposed: true, unreadable: null },
    };
  });

  const listTemplates = vi.spyOn(backend(), "listTemplates").mockImplementation(async (name?: string) => {
    if (readyGate) await readyGate.promise;
    return name ? diskTemplates.filter((t) => t.name === name) : [...diskTemplates];
  });

  const journalFeedPage = vi.spyOn(backend(), "journalFeedPage").mockImplementation(async (_limit, _before, waitForRefs): Promise<JournalFeedPage> => {
    if (waitForRefs && readyGate) await readyGate.promise;
    const currentDay = localDayKey();
    const currentPath = `journals/${currentDay}.md`;
    const currentName = journalTitle(journalClock.now());
    const stored = files.get(currentPath);
    const today: PageRead = stored
      ? { ...stored.dto, id: currentPath, rev: stored.rev, day: currentDay }
      : { id: currentPath, name: currentName, title: currentName, kind: "journal", pre_block: null, blocks: [], day: currentDay, proposed: true };
    return {
      upcoming: [],
      today,
      pages: older,
      next_before_day: null,
      done: true,
      view_rev: waitForRefs ? "1" : feedViewRev,
      as_of_day: currentDay,
    };
  });

  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => ({
    id: `pages/${name}.md`, name, title: name, kind: "page", pre_block: null,
    blocks: [{ id: `${name}-b`, raw: `Page ${name}`, collapsed: false, children: [] }],
  }));

  setGraphMeta({ ...meta(options.templateSetting === undefined ? "Daily" : options.templateSetting), ...options.meta } as GraphMeta);
  const disposeOwner = installDailyJournalTemplate();
  return {
    day,
    todayName,
    todayPath,
    host,
    files,
    submit,
    journalDay,
    listTemplates,
    journalFeedPage,
    setTemplates(next: TemplateDto[]) { diskTemplates = next; },
    failReady() { readyGate?.reject(new Error("template read failed")); },
    releaseReady() {
      feedViewRev = "1";
      const gate = readyGate;
      readyGate = null;
      gate?.resolve();
    },
    disposeOwner,
  };
}

beforeAll(async () => { await initParser(); });
afterEach(async () => {
  endEdit("blur");
  setGraphMeta(null);
  invalidateBinding();
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
  resetStore();
  document.body.innerHTML = "";
  resetTabsToJournals();
  setToasts([]);
});

// Logseq: create-today-journal! starts with (state/enable-journals? repo).
describe("daily template with journals turned off", () => {
  it.each([false, true])("opening the graph with journals enabled = %s", async (enable_journals) => {
    const ctx = await setupStatefulDisk({ meta: { enable_journals, default_home_page: "Home" } as Partial<GraphMeta> });
    try {
      if (enable_journals) await vi.waitFor(() => expect(ctx.files.has(ctx.todayPath)).toBe(true));
      else {
        await new Promise((resolve) => setTimeout(resolve, 300));
        expect({ files: [...ctx.files.keys()], writes: ctx.submit.mock.calls.length }).toEqual({ files: [], writes: 0 });
      }
    } finally { ctx.disposeOwner(); }
  });

  it.each([false, true])("today's page has the template's line with journals enabled = %s", async (enable_journals) => {
    const ctx = await setupStatefulDisk({ holdReady: true, meta: { enable_journals } as Partial<GraphMeta> });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(loadedPage(ctx.todayName)?.roots.length).toBeGreaterThan(0));
      await vi.waitFor(() => expect(mounted.root.querySelector(".page-blocks")).not.toBeNull());
      expect(!!mounted.root.querySelector(".journal-template-pending")).toBe(enable_journals);
    } finally { mounted.dispose(); ctx.disposeOwner(); }
  });
});

describe("daily journal template Ready ownership and timing", () => {
  it("Hold 1 F1: paints Journals immediately while Ready is held, then applies template once at Ready", async () => {
    const ctx = await setupStatefulDisk({ holdReady: true });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      expect(ctx.submit).not.toHaveBeenCalled();
      expect(ctx.files.has(ctx.todayPath)).toBe(false);
      ctx.releaseReady();
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-SENTINEL-1"));
      expect(toasts()).toEqual([]);
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("Hold 2 F1: replacing the Journals surface before Ready never drops the template", async () => {
    const ctx = await setupStatefulDisk({ holdReady: true });
    const first = mount(() => <PageView />);
    await vi.waitFor(() => expect(first.root.querySelector(".journal-title")).not.toBeNull());
    first.dispose();
    const replacement = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(replacement.root.querySelector(".journal-title")).not.toBeNull());
      ctx.releaseReady();
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(replacement.root.textContent).toContain("TPL-SENTINEL-1"));
      expect(toasts()).toEqual([]);
    } finally {
      replacement.dispose();
      ctx.disposeOwner();
    }
  });

  it("Hold 2 F1: navigating away and back before Ready still applies template once", async () => {
    const ctx = await setupStatefulDisk({ holdReady: true });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Other", pageKind: "page" });
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Page Other"));
      mainPaneRouter.replaceActiveRoute({ kind: "journals" });
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      ctx.releaseReady();
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-SENTINEL-1"));
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("Hold 2 F1 (C21): applies template when Ready lands while away from Journals", async () => {
    const ctx = await setupStatefulDisk({ holdReady: true });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Notes", pageKind: "page" });
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Page Notes"));
      ctx.releaseReady();
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      expect(ctx.files.get(ctx.todayPath)?.dto.blocks[0]?.raw).toBe("TPL-SENTINEL-1");
      mainPaneRouter.replaceActiveRoute({ kind: "journals" });
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-SENTINEL-1"));
      expect(ctx.submit).toHaveBeenCalledTimes(1);
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("Hold 2 F1 (C22): closing the first Journals split pane before Ready still applies to the second", async () => {
    const ctx = await setupStatefulDisk({ holdReady: true });
    const routerA = createPaneRouter("pane-a");
    const routerB = createPaneRouter("pane-b");
    const paneA = mount(() => <PaneContext.Provider value={{ paneId: "pane-a", router: routerA }}><PageView /></PaneContext.Provider>);
    const paneB = mount(() => <PaneContext.Provider value={{ paneId: "pane-b", router: routerB }}><PageView /></PaneContext.Provider>);
    try {
      await vi.waitFor(() => expect(paneA.root.querySelector(".journal-title")).not.toBeNull());
      await vi.waitFor(() => expect(paneB.root.querySelector(".journal-title")).not.toBeNull());
      paneA.dispose();
      ctx.releaseReady();
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(paneB.root.textContent).toContain("TPL-SENTINEL-1"));
    } finally {
      paneB.dispose();
      ctx.disposeOwner();
    }
  });

  /** Today painted, its empty block being edited, the lookup held unless asked otherwise. */
  async function early(options: Parameters<typeof setupStatefulDisk>[0] = {}) {
    const ctx = await setupStatefulDisk({ holdReady: true, ...options });
    const mounted = mount(() => <PageView />);
    await vi.waitFor(() => expect(loadedPage(ctx.todayName)?.roots.length).toBeGreaterThan(0));
    const root = loadedPage(ctx.todayName)!.roots[0];
    startEditing(root, 0);
    return {
      ...ctx, root,
      type: (raw: string) => setRaw(root, raw, { timetracking: false }),
      text: () => loadedPage(ctx.todayName)!.roots.map((id) => docNode(id)?.raw),
      saved: () => ctx.files.get(ctx.todayPath)?.dto.blocks.map((b) => b.raw),
      line: () => mounted.root.querySelector(".journal-template-pending")?.textContent ?? "",
      dispose() { mounted.dispose(); ctx.disposeOwner(); },
    };
  }
  /** Let every pending read, answer and effect run, then see that nothing was added. */
  const quiet = () => new Promise((r) => setTimeout(r, 30));

  it.each([false, true])("Hold 2 F2 (C23): early typing stays and the template lands once beneath it (saved first: %s)", async (saved) => {
    const t = await early();
    try {
      expect(t.line()).toBe("");
      const calls = () => [t.listTemplates, t.journalDay, t.journalFeedPage, t.submit].map((m) => m.mock.calls.length);
      const before = calls();
      t.type("My early");
      t.type("My early note");
      expect(t.line()).toContain("daily template may appear here");
      expect(calls()).toEqual(before);
      if (saved) await flushPage(t.todayName);
      const reads = t.journalDay.mock.calls.length;
      t.releaseReady();
      await vi.waitFor(() => expect(t.text()).toEqual(["My early note", "TPL-SENTINEL-1"]));
      expect(t.journalDay).toHaveBeenCalledTimes(reads + 1);
      expect(t.line()).toBe("");
      expect(editingId()).toBe(t.root);
      expect(toasts()).toEqual([]);
      endEdit("blur");
      await flushPage(t.todayName);
      expect(t.saved()).toEqual(["My early note", "TPL-SENTINEL-1"]);
      // One Undo takes the template alone, and it does not come back.
      expect(undo()).toBe(true);
      advanceChangeKey("templates", 8n);
      await quiet();
      await flushPage(t.todayName);
      expect(t.text()).toEqual(["My early note"]);
      expect(t.saved()).toEqual(["My early note"]);
    } finally { t.dispose(); }
  });

  it("an erased first letter keeps the line and the template", async () => {
    const t = await early();
    try {
      t.type("x");
      t.type("");
      expect(t.line()).not.toBe("");
      t.type("My note");
      t.releaseReady();
      await vi.waitFor(() => expect(t.text()).toEqual(["My note", "TPL-SENTINEL-1"]));
    } finally { t.dispose(); }
  });

  it.each(["before", "after"])("typing, erasing and leaving the block %s Ready fills the page", async (when) => {
    const t = await early();
    try {
      t.type("x");
      t.type("");
      if (when === "before") endEdit("blur");
      t.releaseReady();
      await quiet();
      if (when === "after") { expect(t.text()).toEqual([""]); endEdit("blur"); }
      await flushPage(t.todayName);
      await vi.waitFor(() => expect(t.text()).toEqual(["TPL-SENTINEL-1"]));
    } finally { t.dispose(); }
  });

  it.each(["published", "written, not yet answered"])("the user's own save during the final read (%s) keeps the template", async (state) => {
    const t = await early();
    const read = t.journalDay.getMockImplementation()!;
    const answer = makeDeferred<void>();
    const submit = t.submit.getMockImplementation()!;
    let raced = false;
    if (state !== "published") t.submit.mockImplementationOnce(async (...args) => {
      const deliver = t.host.deliver.bind(t.host);
      const held = vi.spyOn(t.host, "deliver").mockImplementation((mail) => { void answer.promise.then(() => deliver(mail)); });
      try { return await submit(...args); } finally { void answer.promise.then(() => held.mockRestore()); }
    });
    t.journalDay.mockImplementation(async (day: number) => {
      if (state !== "published" || raced) return read(day);
      raced = true;
      const before = await read(day);
      t.type("My note, longer");
      await flushPage(t.todayName);
      return before;
    });
    try {
      t.type("My note");
      const sent = state === "published" ? null : flushPage(t.todayName);
      if (sent) await vi.waitFor(() => expect(t.saved()).toEqual(["My note"]));
      t.releaseReady();
      await quiet();
      answer.resolve();
      await sent;
      const mine = state === "published" ? "My note, longer" : "My note";
      await vi.waitFor(() => expect(t.text()).toEqual([mine, "TPL-SENTINEL-1"]));
      await flushPage(t.todayName);
      expect(t.saved()).toEqual([mine, "TPL-SENTINEL-1"]);
    } finally { t.dispose(); }
  });

  it.each([true, false])("an outside revision of today never gets the template appended (own text saved first: %s)", async (saved) => {
    const t = await early();
    try {
      t.type("My note");
      if (saved) await flushPage(t.todayName);
      // The host refuses a save on a stale base and reports the conflict.
      else {
        t.submit.mockImplementation(async (_session, id, key) => {
          queueMicrotask(() => t.host.deliver({
            key, answer: { id, version: 9, took: true, outcome: { kind: "applied" } }, notice: { conflictReported: true },
            page: { version: 9, conflict: true, risk: false, disk: { kind: "file", rev: "outside" }, text: { kind: "unchanged" } },
          }));
          return null;
        });
        vi.spyOn(backend(), "pageWait").mockResolvedValue({ refused: [t.todayPath] } as never);
      }
      t.files.set(t.todayPath, {
        dto: { name: t.todayName, title: t.todayName, kind: "journal", pre_block: null, blocks: [{ id: "o", raw: "From the phone", collapsed: false, children: [] }] },
        rev: "outside",
      });
      t.releaseReady();
      await quiet();
      expect(t.text()).toEqual(["My note"]);
      expect(t.saved()).toEqual(["From the phone"]);
      expect(isConflicted(t.todayName)).toBe(!saved);
      expect(t.line()).toBe("");
    } finally { t.dispose(); }
  });

  it.each(["missing", "failed", "missing, typed after Ready"])("a lookup without a template (%s) adds nothing later to written notes", async (why) => {
    const t = await early(why === "failed" ? {} : { initialTemplates: [] });
    try {
      if (why === "missing, typed after Ready") { t.releaseReady(); await quiet(); }
      t.type("My note");
      if (why === "failed") t.failReady(); else t.releaseReady();
      await quiet();
      expect(t.line()).toBe("");
      expect(toasts().length > 0).toBe(why === "failed");
      t.type("My note, hours later");
      t.setTemplates([templateDto("Daily", "TPL-ADDED-LATER")]);
      t.releaseReady();
      advanceChangeKey("templates", 3n);
      await quiet();
      expect(t.text()).toEqual(["My note, hours later"]);
    } finally { t.dispose(); }
  });

  it.each(["setting off", "graph switch", "midnight"])("the pending line goes at once: %s", async (event) => {
    const t = await early();
    try {
      t.type("My note");
      expect(t.line()).not.toBe("");
      if (event === "setting off") setGraphMeta(meta(null));
      else if (event === "graph switch") invalidateBinding();
      else {
        vi.useFakeTimers({ toFake: ["Date"] });
        vi.setSystemTime(new Date(Date.now() + 86_400_000));
        setCurrentDayKeyForTest(localDayKey());
      }
      await vi.waitFor(() => expect(t.line()).toBe(""));
      t.releaseReady();
      await quiet();
      expect(t.text()).toEqual(["My note"]);
    } finally { t.dispose(); }
  });

  it("a rename that refuses the insertion leaves one more try, then the user's text alone", async () => {
    const t = await early();
    let release: (() => void) | null = null;
    try {
      t.type("My note");
      await flushPage(t.todayName);
      release = tryFreezeGraphRewrite();
      expect(release).toBeTruthy();
      t.releaseReady();
      await vi.waitFor(() => expect(t.listTemplates.mock.calls.filter(([name]) => name === "Daily")).toHaveLength(2));
      await quiet();
      expect(t.text()).toEqual(["My note"]);
      expect(toasts()).toEqual([]);
    } finally { release?.(); t.dispose(); }
  });

  it("C24: focusing empty today before Ready defers, then blurring without typing applies once", async () => {
    const ctx = await setupStatefulDisk({ holdReady: true });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(loadedPage(ctx.todayName)?.roots.length).toBeGreaterThan(0));
      const rootId = loadedPage(ctx.todayName)!.roots[0];
      startEditing(rootId, 0);
      ctx.releaseReady();
      await new Promise((r) => setTimeout(r, 30));
      expect(ctx.submit).not.toHaveBeenCalled();
      endEdit("blur");
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-SENTINEL-1"));
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("C25: editing yesterday at Ready does not block today's template", async () => {
    const yesterday: PageRead = {
      id: "journals/2026_01_01.md", name: "Jan 1st, 2026", title: "Jan 1st, 2026", kind: "journal",
      pre_block: null, blocks: [{ id: "y-b1", raw: "Yesterday note", collapsed: false, children: [] }],
    };
    const ctx = await setupStatefulDisk({ holdReady: true, olderPages: [yesterday] });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(loadedPage("Jan 1st, 2026")?.roots.length).toBeGreaterThan(0));
      const yesterdayRoot = loadedPage("Jan 1st, 2026")!.roots[0];
      startEditing(yesterdayRoot, 0);
      ctx.releaseReady();
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-SENTINEL-1"));
      expect(editingId()).not.toBeNull();
      expect(docNode(editingId()!)?.page).toBe("Jan 1st, 2026");
      expect(docNode(editingId()!)?.raw).toBe("Yesterday note");
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("C26: clearing today after template applies never re-applies in the same session", async () => {
    const ctx = await setupStatefulDisk({ holdReady: false });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-SENTINEL-1"));
      const rootId = loadedPage(ctx.todayName)!.roots[0];
      setRaw(rootId, "", { timetracking: false });
      ctx.files.set(ctx.todayPath, {
        dto: { name: ctx.todayName, title: ctx.todayName, kind: "journal", pre_block: null, blocks: [{ id: rootId, raw: "", collapsed: false, children: [] }] },
        rev: "rev-cleared",
      });
      await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
      await new Promise((r) => setTimeout(r, 20));
      expect(ctx.submit).toHaveBeenCalledTimes(1);
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("C27: externally adding the configured template after Ready applies once to an empty today", async () => {
    const ctx = await setupStatefulDisk({ holdReady: false, initialTemplates: [] });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      await new Promise((r) => setTimeout(r, 20));
      expect(ctx.submit).not.toHaveBeenCalled();
      ctx.setTemplates([templateDto("Daily", "TPL-ADDED-LATER")]);
      advanceChangeKey("templates", 2n);
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-ADDED-LATER"));
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("C29: external edit of the template mid-flight retries with the newer disk template", async () => {
    const ctx = await setupStatefulDisk({ holdReady: false, initialTemplates: [templateDto("Daily", "TPL-SENTINEL-1")] });
    let bumped = false;
    const origJournalDay = ctx.journalDay.getMockImplementation()!;
    ctx.journalDay.mockImplementation(async (requestedDay: number) => {
      if (!bumped) {
        bumped = true;
        ctx.setTemplates([templateDto("Daily", "TPL-SENTINEL-2")]);
        advanceChangeKey("templates", 5n);
      }
      return origJournalDay(requestedDay);
    });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      expect(ctx.files.get(ctx.todayPath)?.dto.blocks[0]?.raw).toBe("TPL-SENTINEL-2");
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("C30: external write to today during Ready wait is observed at Ready and preserved silently", async () => {
    const ctx = await setupStatefulDisk({ holdReady: true });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      ctx.files.set(ctx.todayPath, {
        dto: {
          name: ctx.todayName, title: ctx.todayName, kind: "journal", pre_block: null,
          blocks: [{ id: "sync-1", raw: "Synced from phone", collapsed: false, children: [] }],
        },
        rev: "rev-sync",
      });
      ctx.releaseReady();
      await new Promise((r) => setTimeout(r, 30));
      expect(ctx.submit).not.toHaveBeenCalled();
      expect(ctx.files.get(ctx.todayPath)?.dto.blocks[0]?.raw).toBe("Synced from phone");
      expect(toasts()).toEqual([]);
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("R2: stale-token create when another device fills an existing whitespace today before open settles cleanly without conflict", async () => {
    const day = localDayKey();
    const todayName = journalTitle(journalClock.now());
    const todayPath = `journals/${day}.md`;
    const whitespaceToday: PageRead = {
      id: todayPath, rev: "rev-0", name: todayName, title: todayName, kind: "journal",
      pre_block: "title:: Custom", blocks: [{ id: "empty-1", raw: "  ", collapsed: false, children: [] }],
    };
    const ctx = await setupStatefulDisk({ holdReady: true, initialToday: whitespaceToday });
    const origJournalDay = ctx.journalDay.getMockImplementation()!;
    let raced = false;
    ctx.journalDay.mockImplementation(async (requestedDay: number) => {
      const answer = await origJournalDay(requestedDay);
      if (!raced) {
        raced = true;
        // Another device writes real content to today right after journalDay read rev-0.
        ctx.files.set(todayPath, {
          dto: {
            name: todayName, title: todayName, kind: "journal", pre_block: "title:: Custom",
            blocks: [{ id: "sync-2", raw: "From other device", collapsed: false, children: [] }],
          },
          rev: "rev-other-device",
        });
      }
      return answer;
    });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      ctx.releaseReady();
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("From other device"));
      expect(ctx.submit).not.toHaveBeenCalled();
      expect(ctx.files.get(todayPath)?.dto.blocks[0]?.raw).toBe("From other device");
      expect(isConflicted(todayName)).toBe(false);
      expect(toasts()).toEqual([]);
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("R2: conflict during template submit stays for the user to settle (review 84e0efda5 F1)", async () => {
    const day = localDayKey();
    const todayName = journalTitle(journalClock.now());
    const todayPath = `journals/${day}.md`;
    const whitespaceToday: PageRead = {
      id: todayPath, rev: "rev-0", name: todayName, title: todayName, kind: "journal",
      pre_block: "title:: Custom", blocks: [{ id: "empty-1", raw: "  ", collapsed: false, children: [] }],
    };
    const ctx = await setupStatefulDisk({ holdReady: true, initialToday: whitespaceToday });
    const remoteDto = {
      name: todayName, title: todayName, kind: "journal" as const, pre_block: "title:: Custom",
      blocks: [{ id: "sync-3", raw: "Synced mid-submit", collapsed: false, children: [] }],
    };
    ctx.submit.mockImplementationOnce(async (_session, id, key) => {
      ctx.files.set(todayPath, { dto: remoteDto, rev: "rev-remote" });
      queueMicrotask(() => ctx.host.deliver({
        key,
        answer: { id, version: 9, took: true, outcome: { kind: "applied" } },
        notice: { conflictReported: true },
        page: { version: 9, conflict: true, risk: false, disk: { kind: "file", rev: "rev-remote" }, text: { kind: "unchanged" } },
      }));
      return null;
    });
    vi.spyOn(backend(), "pageWait").mockResolvedValueOnce({ refused: [todayPath] } as never);
    const discard = vi.spyOn(backend(), "pageDiscard").mockImplementationOnce(async (_session, id, key) => {
      queueMicrotask(() => ctx.host.deliver({
        key,
        answer: { id, version: 10, took: false, outcome: { kind: "applied" } },
        page: { version: 10, conflict: false, risk: false, disk: { kind: "file", rev: "rev-remote" }, text: { kind: "page", dto: { ...remoteDto, rev: "rev-remote" } } },
      }));
      return null;
    });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      ctx.releaseReady();
      await vi.waitFor(() => expect(ctx.journalDay).toHaveBeenCalledTimes(2));
      expect(isConflicted(todayName)).toBe(true);
      expect(discard).not.toHaveBeenCalled();
      expect(toasts()).toEqual([]);
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("C31: midnight rollover applies the template for the new day even with no Journals surface mounted", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2030, 6, 15, 23, 59, 59));
    setCurrentDayKeyForTest(20300715);
    const ctx = await setupStatefulDisk({ holdReady: false });
    try {
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      expect(ctx.files.has("journals/20300715.md")).toBe(true);
      vi.setSystemTime(new Date(2030, 6, 16, 0, 0, 1));
      setCurrentDayKeyForTest(20300716);
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(2));
      expect(ctx.files.has("journals/20300716.md")).toBe(true);
    } finally {
      ctx.disposeOwner();
    }
  });

  it("after midnight, leaving the new day's empty block brings the template although the old day was settled", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2030, 6, 15, 23, 59, 59));
    setCurrentDayKeyForTest(20300715);
    const ctx = await setupStatefulDisk();
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-SENTINEL-1"));
      const gate = makeDeferred<void>();
      const lookup = ctx.listTemplates.getMockImplementation()!;
      ctx.listTemplates.mockImplementation(async (name) => { await gate.promise; return lookup(name); });
      vi.setSystemTime(new Date(2030, 6, 16, 0, 0, 1));
      setCurrentDayKeyForTest(20300716);
      const name = journalTitle(journalClock.now());
      await vi.waitFor(() => expect(loadedPage(name)?.roots.length).toBeGreaterThan(0));
      startEditing(loadedPage(name)!.roots[0], 0);
      gate.resolve();
      await new Promise((r) => setTimeout(r, 30));
      expect(ctx.files.has("journals/20300716.md")).toBe(false);
      endEdit("blur");
      await vi.waitFor(() => expect(ctx.files.get("journals/20300716.md")?.dto.blocks[0]?.raw).toBe("TPL-SENTINEL-1"));
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("C32: setting default_journal_template from null to Daily applies once to an empty today", async () => {
    const ctx = await setupStatefulDisk({ holdReady: false, templateSetting: null });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      expect(ctx.submit).not.toHaveBeenCalled();
      setGraphMeta(meta("Daily"));
      await vi.waitFor(() => expect(ctx.submit).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("TPL-SENTINEL-1"));
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });

  it("GH #811: listTemplates error leaves Journals visible and shows localized toast", async () => {
    const ctx = await setupStatefulDisk({ holdReady: false, templateSetting: null });
    ctx.listTemplates.mockRejectedValueOnce(new Error("disk read failed"));
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      setGraphMeta(meta("Daily"));
      await vi.waitFor(() => expect(toasts()).toEqual([expect.objectContaining({
        kind: "error",
        message: expect.stringContaining("Couldn't add the journal template"),
      })]));
    } finally {
      mounted.dispose();
      ctx.disposeOwner();
    }
  });
});
