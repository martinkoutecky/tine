import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { maybeEditorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { feedNames, loadedPage, resetStore, setRaw, setPageProperty, flushPage, isDirty, beginPageHeaderEdit, ensurePageLoaded } from "../document";
import { pageToDto } from "../document/convert";
import { type FeedPage, type Node as StoreNode, doc, setDoc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { journalTitle } from "../journal";
import { fromFile } from "../names";
import type { GraphMeta, JournalFeedPage, PageDto, PageRead } from "../types";
import { PageView, reloadJournalsFeedFromStart } from "../render/Page";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { clearRecent, closeAllRightSidebarItems, openSidebarTarget, recentPages, renamePageInNavigation, rightSidebar, setRecentPages, sidebarCard, sidebarSurface } from "../ui";
import { graphEpoch, setGraphMeta } from "../graphSession";
import { installKeybindings } from "../actions/keybindings";
import { setToasts, toasts } from "../toasts";
import { acceptPageMoves, bindTestHost, submittedPages } from "../document/host/wiring.test.support";
import { STALE_VERSION } from "../document/host/protocol";

beforeAll(async () => { await initParser(); });
afterEach(() => {
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  endEdit("blur");
  resetStore();
  setGraphMeta(null);
  setToasts([]);
  clearRecent();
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
function node(id: string, raw: string, pageName: string): StoreNode {
  return { id, raw, collapsed: false, parent: null, page: pageName, children: [], ...blockNow() };
}
function journalDto(name: string, raw = name): PageDto {
  return { name, kind: "journal", title: name, pre_block: null,
    blocks: [{ id: `${name}-id`, raw, collapsed: false, children: [] }] };
}
function localDay() {
  const now = new Date();
  return now.getFullYear() * 10_000 + (now.getMonth() + 1) * 100 + now.getDate();
}
function feedResponse(pages: PageDto[]): JournalFeedPage {
  return { upcoming: [], pages: pages as PageRead[], next_before_day: null, done: true, view_rev: "1", as_of_day: localDay() };
}

describe("batch 11e page identity and journal continuity", () => {
  it("keeps the selected text and caret after a keyboard move to another journal day", async () => {
    const uninstallKeys = installKeybindings();
    vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
    const today = journalTitle(new Date());
    const older = "August 21st, 2026";
    const first = journalDto(today, "Visible today");
    const second = journalDto(older, "Move me");
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([first, second]));
    const mounted = mount(() => <PageView />);
    try {
      const id = second.blocks[0].id;
      await vi.waitFor(() => expect(mounted.root.querySelector(`[data-block-id="${id}"]`)).not.toBeNull());
      // A move between pages runs through the page host, which the app binds at startup.
      await bindTestHost();
      acceptPageMoves();
      startEditing(id, 2);
      await vi.waitFor(() => expect(maybeEditorIn(mounted.root.querySelector<HTMLElement>(`[data-block-id="${id}"]`)!)).not.toBeNull());
      const editor = maybeEditorIn(mounted.root.querySelector<HTMLElement>(`[data-block-id="${id}"]`)!)!;
      editor.element.focus();
      editor.select(2, 5, "forward");
      editor.keydown(new KeyboardEvent("keydown", { key: "ArrowUp", code: "ArrowUp", altKey: true, shiftKey: true, bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(doc.byId[id].page).toBe(today));
      await vi.waitFor(() => {
        const moved = maybeEditorIn(mounted.root.querySelector<HTMLElement>(`[data-block-id="${id}"]`)!)!;
        expect(moved.value()).toBe("Move me");
        expect(document.activeElement).toBe(moved?.element);
        expect([moved.selection()[0], moved.selection()[1], moved.direction()]).toEqual([2, 5, "forward"]);
      });
    } finally { mounted.dispose(); uninstallKeys(); vi.unstubAllGlobals(); }
  });

  // GH #811: a failed template step never withholds the feed; it is surfaced
  // via toast while the journals render immediately and retried on next trigger.
  it("shows the feed, surfaces a template read failure and retries the template", async () => {
    setGraphMeta({ root: "/tmp/template-read-failure", default_journal_template: "Daily" } as GraphMeta);
    setDoc({ byId: { old: node("old", "Old feed", "Yesterday") }, pages: [page("Yesterday", "journal", ["old"])], feed: ["Yesterday"] });
    const failure = new Error("template page unreadable");
    const day = localDay();
    const dayRead = vi.spyOn(backend(), "journalDay").mockRejectedValueOnce(failure).mockResolvedValue({
      source: null, page: { ...journalDto("Today"), blocks: [], id: "journals/today.md", day, proposed: true },
      journal: { day, proposed: true, unreadable: null },
    });
    vi.spyOn(backend(), "listTemplates").mockResolvedValue([{
      name: "Daily", page: "Templates", kind: "page",
      blocks: [{ id: "tpl", raw: "Daily row", collapsed: false, children: [] }],
    }]);
    const feedRead = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feedResponse([journalDto("Today", "New feed")]));
    const owner = { graphEpoch: graphEpoch(), isLive: () => true };
    await reloadJournalsFeedFromStart(owner);
    expect(feedRead).toHaveBeenCalledTimes(1);
    expect(feedNames()).toContain("Today");
    await vi.waitFor(() => expect(toasts().some((toast) => toast.kind === "error"
      && toast.message.includes("Couldn't add the journal template") && toast.message.includes("template page unreadable"))).toBe(true));
    await reloadJournalsFeedFromStart(owner);
    await vi.waitFor(() => expect(dayRead).toHaveBeenCalledTimes(2));
    expect(feedRead).toHaveBeenCalledTimes(2);
    expect(feedNames()).toContain("Today");
  });

  it("rekeys its own title property save before the old route can be revisited", async () => {
    const id = "pages/Physical.md";
    setDoc({ byId: { body: node("body", "Body", "Physical") },
      pages: [{ ...page("Physical", "page", ["body"], "title:: Physical"), id }], feed: ["Physical"], loaded: true });
    setRecentPages([{ name: "Physical", kind: "page", path: id }]);
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Physical", pageKind: "page", path: id });
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async () => ({ name: save.mock.calls.length ? "Effective" : "Physical",
      kind: "page", title: save.mock.calls.length ? "Effective" : "Physical", id,
      rev: save.mock.calls.length ? "effective-rev" : "physical-rev",
      pre_block: save.mock.calls.length ? "title:: Effective" : "title:: Physical",
      blocks: [{ id: "body", raw: "Body", children: [], collapsed: false }] }));
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Body"));
      setPageProperty("Physical", "title", "Effective");
      expect(pageToDto("Physical")?.pre_block).toContain("title:: Effective");
      expect(await flushPage("Physical")).toBe(true);
      expect(save).toHaveBeenCalled();
      expect(submittedPages(save)[0].pre_block).toContain("title:: Effective");
      expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Effective", path: id });
      expect(recentPages()).toContainEqual({ name: "Effective", kind: "page", path: id });
      expect(loadedPage("Effective")?.id).toBe(id);
      expect(loadedPage("Physical")).toBeUndefined();
      expect(doc.byId.body?.page).toBe("Effective");
      setRaw("body", "Saved after title change", { timetracking: false });
      expect(isDirty("Effective")).toBe(true);
      expect(await flushPage("Effective")).toBe(true);
      expect(save).toHaveBeenCalledTimes(2);
      // The later edit goes to the same file on the version the title save
      // produced (not stale): the host key is the file, the version is the answer's.
      const [first, second] = save.mock.calls;
      expect(second[2]).toBe(id);
      expect(submittedPages(save)[1]).toMatchObject({ name: "Effective" });
      expect(second[4]).toBeGreaterThan(first[4]);
      expect(second[4]).not.toBe(STALE_VERSION);
    } finally { mounted.dispose(); clearRecent(); }
  });

  it("rekeys to the physical name when its own title property is removed", async () => {
    const id = "pages/Physical.md";
    setDoc({ byId: { body: node("body", "Body", "Effective") },
      pages: [{ ...page("Effective", "page", ["body"], "title:: Effective"), id }], feed: ["Effective"], loaded: true });
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Effective", pageKind: "page", path: id });
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async () => ({ name: save.mock.calls.length ? "Physical" : "Effective",
      kind: "page", title: save.mock.calls.length ? "Physical" : "Effective", id,
      pre_block: save.mock.calls.length ? null : "title:: Effective",
      blocks: [{ id: "body", raw: "Body", children: [], collapsed: false }] }));
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Body"));
      setPageProperty("Effective", "title", null);
      expect(await flushPage("Effective")).toBe(true);
      // The file's effective name is read once the host published the edit.
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Physical", path: id }));
      expect(loadedPage("Physical")?.id).toBe(id);
      expect(loadedPage("Effective")).toBeUndefined();
    } finally { mounted.dispose(); }
  });

  /** The routed page "Old" with its file, read once, its properties open. */
  async function titled(roots: StoreNode[], preBlock: string | null, path: boolean) {
    const id = "pages/Physical.md";
    setDoc({ byId: Object.fromEntries(roots.map((root) => [root.id, root])),
      pages: [{ ...page("Old", "page", roots.map((root) => root.id), preBlock), id }], feed: [], loaded: true });
    const dto: PageRead = { name: "Old", title: "Old", kind: "page", id, pre_block: preBlock,
      blocks: roots.map((root) => ({ id: root.id, raw: root.raw, children: [], collapsed: false })) };
    const byPath = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    const byName = vi.spyOn(backend(), "getPage").mockResolvedValue(dto);
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Old", pageKind: "page", ...(path ? { path: id } : {}) });
    await bindTestHost();
    const mounted = mount(() => <PageView />);
    await vi.waitFor(() => expect(mounted.root.querySelector(".page-blocks")).not.toBeNull());
    // Reads of this page's file, by its path or by a name it has had.
    const reads = () => byPath.mock.calls.length + byName.mock.calls.filter(([name]) => name !== "Tine").length;
    const save = async (block: string, raw: string) => {
      setRaw(block, raw, { timetracking: false });
      expect(await flushPage(doc.byId[block].page)).toBe(true);
      await new Promise((resolve) => setTimeout(resolve, 0));
    };
    return { id, mounted, reads, byName, save };
  }

  it.each([["pathless", false], ["pinned", true]])(
    "keeps the editor and reads nothing while a save renames the shown %s page", async (_, pinned) => {
      const { id, mounted, reads, save } = await titled([node("body", "Body", "Old")], "title:: Old", pinned);
      try {
        const header = beginPageHeaderEdit("Old")!;
        startEditing(header, 0);
        const editor = () => maybeEditorIn(mounted.root.querySelector<HTMLElement>(`[data-block-id="${header}"]`)!);
        await vi.waitFor(() => expect(editor()).not.toBeNull());
        const element = editor()!.element;
        const before = reads();
        for (const name of ["Project", "Project Plan"]) {
          await save(header, `title:: ${name}`);
          expect(mainPaneRouter.route()).toMatchObject({ name, path: id });
          expect(editingId()).toBe(header);
          expect(editor()!.element).toBe(element);
          expect(reads()).toBe(before);
          // A query row of the page under its new name finds the loaded copy.
          expect(ensurePageLoaded({ name, title: name, kind: "page", id, pre_block: `title:: ${name}`, blocks: [] })).toBeNull();
          expect(doc.pages.filter((p) => p.id === id)).toHaveLength(1);
        }
        // Another file that has the same name is another page: the edit ends.
        mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Project Plan", pageKind: "page", path: "pages/Other.md" });
        expect(editingId()).toBeNull();
      } finally { mounted.dispose(); }
    });

  it("has favorites and home follow a new title only once the file holds it", async () => {
    const { id, mounted } = await titled([node("body", "Body", "Old")], "title:: Old", false);
    try {
      let publish!: () => void;
      const published = new Promise<void>((resolve) => { publish = resolve; });
      const real = backend().pageWait.bind(backend());
      vi.spyOn(backend(), "pageWait").mockImplementation(async (...args) => { await published; return real(...args); });
      const follow = vi.spyOn(backend(), "followPageIdentity");
      setPageProperty("Old", "title", "New");
      const flushed = flushPage("Old");
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ name: "New" }));
      await new Promise((resolve) => setTimeout(resolve, 0));
      // The core reads the page's name from the file: before the write it finds the old one and changes nothing.
      expect(follow).not.toHaveBeenCalled();
      publish();
      await flushed;
      await vi.waitFor(() => expect(follow).toHaveBeenCalledExactlyOnceWith(id, "Old"));
    } finally { mounted.dispose(); }
  });

  it("loads the page asked for by a name the shown page no longer has", async () => {
    const { mounted, byName, save } = await titled([node("body", "Body", "Old")], "title:: Old", false);
    try {
      const header = beginPageHeaderEdit("Old")!;
      startEditing(header, 0);
      await save(header, "title:: New");
      byName.mockResolvedValue({ name: "Old", title: "Old", kind: "page", id: "pages/Old.md", pre_block: null,
        blocks: [{ id: "other", raw: "The other page", children: [], collapsed: false }] });
      mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Old", pageKind: "page" });
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("The other page"));
      expect(editingId()).toBeNull();
    } finally { mounted.dispose(); }
  });

  it("renames for a title pasted whole into an empty first block, keeping the editor", async () => {
    const { mounted, save } = await titled([node("first", "", "Old")], null, false);
    try {
      startEditing("first", 0);
      await save("first", "title:: Project Plan");
      expect(mainPaneRouter.route()).toMatchObject({ name: "Project Plan" });
      expect(editingId()).toBe("first");
    } finally { mounted.dispose(); }
  });

  it("takes no title from a first bullet below a preamble", async () => {
    const { mounted, save } = await titled([node("first", "title:: Dune", "Old"), node("body", "Body", "Old")], "type:: list", false);
    try {
      startEditing("body", 0);
      await save("body", "Body typed");
      expect(mainPaneRouter.route()).toMatchObject({ name: "Old" });
      expect(loadedPage("Old")).toBeDefined();
      expect(editingId()).toBe("body");
    } finally { mounted.dispose(); }
  });

  it("keeps a sidebar card and its surface while its page is renamed", () => {
    closeAllRightSidebarItems();
    openSidebarTarget(fromFile("pages/Physical.md", "Old", "page"));
    const card = rightSidebar()[0];
    renamePageInNavigation({ name: "Old", pageKind: "page", path: "pages/Physical.md" },
      { name: "New", pageKind: "page", path: "pages/Physical.md" });
    expect(rightSidebar()[0]).toMatchObject({ name: "New" });
    expect(sidebarCard(rightSidebar()[0])).toBe(card);
    expect(sidebarSurface(rightSidebar()[0])).toBe(sidebarSurface(card));
    closeAllRightSidebarItems();
  });

  it("rekeys a live pinned title identity by its unchanged physical path", async () => {
    const id = "pages/Physical.md";
    setDoc({ byId: { body: node("body", "Keep edit", "Physical") },
      pages: [{ ...page("Physical", "page", ["body"]), id }], feed: ["Physical"], loaded: true });
    const dto: PageRead = { name: "Effective", title: "Effective", kind: "page", id,
      pre_block: "title:: Effective", blocks: [{ id: "body", raw: "Keep edit", children: [], collapsed: false }] };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dto);
    setRecentPages([{ name: "Physical", kind: "page", path: id }]);
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Physical", pageKind: "page", path: id });
    const { root, dispose } = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Effective", path: id }));
      expect(loadedPage("Effective")?.id).toBe(id);
      expect(loadedPage("Physical")).toBeUndefined();
      expect(recentPages()).toContainEqual({ name: "Effective", kind: "page", path: id });
      expect(root.textContent).toContain("Keep edit");
    } finally { dispose(); clearRecent(); }
  });

  it("reads a pathless tab's stale title as a name", async () => {
    const id = "pages/Physical.md";
    setDoc({ byId: { body: node("body", "Existing body", "Physical") },
      pages: [{ ...page("Physical", "page", ["body"]), id }], feed: [], loaded: true });
    const byPath = vi.spyOn(backend(), "getPageByPath");
    const byName = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Physical", pageKind: "page" });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".page-blocks")).not.toBeNull());
      expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Physical" });
      expect(byName).toHaveBeenCalledExactlyOnceWith("Physical", "page");
      expect(byPath).not.toHaveBeenCalled();
      expect(loadedPage("Physical")?.id).toBeUndefined();
      expect(mounted.root.textContent).not.toContain("Existing body");
    } finally { mounted.dispose(); }
  });
});


it("reports a failed journal feed append while retaining the loaded feed", async () => {
  let intersect!: IntersectionObserverCallback;
  vi.stubGlobal("IntersectionObserver", class {
    constructor(callback: IntersectionObserverCallback) { intersect = callback; }
    observe() {} unobserve() {} disconnect() {}
  });
  const today = journalTitle(new Date());
  const api = vi.spyOn(backend(), "journalFeedPage")
    .mockResolvedValueOnce({ ...feedResponse([journalDto(today, "Keep this journal")]), next_before_day: localDay(), done: false })
    .mockRejectedValueOnce(new Error("io:PermissionDenied"));
  const mounted = mount(() => <PageView />);
  await vi.waitFor(() => expect(mounted.root.textContent).toContain("Keep this journal"));
  intersect([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver);
  await vi.waitFor(() => expect(api).toHaveBeenCalledTimes(2));
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(mounted.root.textContent).toContain("Keep this journal");
  expect(toasts().some((t) => t.kind === "error" && t.message.includes("journals"))).toBe(true);
  mounted.dispose();
});
