import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { maybeEditorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { feedNames, loadedPage, resetStore, setRaw, setPageProperty, flushPage, isDirty, beginPageHeaderEdit, ensurePageLoaded, admitPageFile, ensureEmptyBlock, rekeyPageIdentityByPath } from "../document";
import { forgetPage } from "../document/workingSet";
import { pageToDto } from "../document/convert";
import { type FeedPage, type Node as StoreNode, doc, setDoc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { journalTitle } from "../journal";
import { fromFile, fromRow } from "../names";
import { bindingOwner } from "../owned";
import { hydrateVisibleQueryPages } from "../sheet/queryHydration";
import { RightSidebar } from "../shell/RightSidebar";
import type { GraphMeta, JournalFeedPage, PageDto, PageRead, RefGroup } from "../types";
import { PageView, reloadJournalsFeedFromStart } from "../render/Page";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { clearRecent, closeAllRightSidebarItems, openSidebarTarget, recentPages, rightSidebar, setRecentPages, setRightSidebar, sidebarSurface } from "../ui";
import { graphEpoch, setGraphMeta } from "../graphSession";
import { installKeybindings } from "../actions/keybindings";
import { setToasts, toasts } from "../toasts";
import { acceptPageMoves, bindTestHost, mailPage, submittedPages } from "../document/host/wiring.test.support";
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

  /** The page "Old" got the title "New"; its file still says "Old" until `publish`. */
  async function halfRenamed() {
    const page = await titled([node("body", "Body", "Old")], "title:: Old", false);
    let publish!: () => void, held = true;
    const published = new Promise<void>((resolve) => { publish = () => { held = false; resolve(); }; });
    const real = backend().pageWait.bind(backend());
    vi.spyOn(backend(), "pageWait").mockImplementation(async (...args) => { await published; return real(...args); });
    const now = (): PageRead => ({ name: held ? "Old" : "New", title: held ? "Old" : "New", kind: "page", id: page.id,
      pre_block: held ? "title:: Old" : "title:: New", blocks: [{ id: "body", raw: "Body", children: [], collapsed: false }] });
    vi.mocked(backend().getPageByPath).mockImplementation(async () => now());
    page.byName.mockImplementation(async (name) => name === now().name ? now() : null);
    setPageProperty("Old", "title", "New");
    void flushPage("Old");
    await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ name: "New" }));
    const copies = () => doc.pages.filter((p) => p.id === page.id).map((p) => p.name);
    return { ...page, publish, copies };
  }
  const settled = () => new Promise((resolve) => setTimeout(resolve, 20));
  const errors = () => toasts().filter((toast) => toast.kind === "error");

  it.each<[string, (id: string) => unknown]>([
    ["a query row that still has the old name", () => hydrateVisibleQueryPages([{ id: "body", page: "Old" }],
      [{ page: "Old", kind: "page", blocks: [{ id: "body", raw: "Body", collapsed: false, children: [] }] }] as unknown as RefGroup[])],
    ["a sidebar card opened by the old name", () => openSidebarTarget(fromRow({ name: "Old", pageKind: "page" }))],
    ["a sidebar card opened by the file under the old name", (id) => openSidebarTarget(fromFile(id, "Old", "page"))],
    ["a write to the old name", () => admitPageFile("Old", "page", bindingOwner(), { ...journalDto("Old"), kind: "page" })],
  ])("loads a file whose new title is not written yet only once: %s", async (_, open) => {
    const { id, mounted, publish, copies } = await halfRenamed();
    const sidebar = mount(() => <RightSidebar />);
    try {
      const done = open(id);
      await settled();
      expect(copies()).toEqual(["New"]);
      publish();
      await done;
      await settled();
      expect(copies()).toEqual(["New"]);
      expect(errors()).toEqual([]);
      expect(sidebar.root.querySelector(".rs-item-loading")?.textContent ?? "").toBe("");
      expect(mounted.root.textContent).toContain("Body");
    } finally { sidebar.dispose(); mounted.dispose(); closeAllRightSidebarItems(); }
  });

  it("shows the loaded page in a pane that opens it by its new name before the file has it", async () => {
    const { id, mounted, publish, copies } = await halfRenamed();
    try {
      mainPaneRouter.openRoute({ kind: "all-pages" }, { inPlace: true });
      await settled();
      mainPaneRouter.openPageTarget(fromFile(id, "New", "page"), { inPlace: true });
      await settled();
      publish();
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Body"));
      expect(mounted.root.querySelector(".page-load-error")).toBeNull();
      expect(copies()).toEqual(["New"]);
    } finally { mounted.dispose(); }
  });

  it.each([["a write", "write"], ["a query row", "row"]])(
    "gives the loaded page the new name another program wrote, when %s reads it first, and keeps the editor", async (_, by) => {
      const { id, mounted, byName } = await titled([node("body", "Body", "Old")], "title:: Old", false);
      try {
        const dto: PageRead = { name: "New", title: "New", kind: "page", id, pre_block: "title:: New", rev: "2",
          blocks: [{ id: "body", raw: "Body", children: [], collapsed: false }] };
        // The page host opens the page with the file's text, as the native one does.
        const host = await bindTestHost();
        vi.spyOn(backend(), "pageOpen").mockImplementation(async (_session, request, { path }) => {
          queueMicrotask(() => host.deliver({ key: path!, page: mailPage(9000, dto),
            answer: { id: request, version: 9000, took: false, outcome: { kind: "applied" } } }));
          return { key: path!, path: path!, baselineEntry: true };
        });
        startEditing("body", 2);
        await settled();
        expect(loadedPage("Old")).toBeDefined();
        byName.mockImplementation(async (name) => name === "New" ? dto : null);
        vi.mocked(backend().getPageByPath).mockResolvedValue(dto);
        if (by === "row") await hydrateVisibleQueryPages([{ id: "body", page: "New" }],
          [{ page: "New", kind: "page", blocks: [{ id: "body", raw: "Body", collapsed: false, children: [] }] }] as unknown as RefGroup[]);
        else await admitPageFile("New", "page", bindingOwner(), { ...journalDto("New"), kind: "page" });
        expect(doc.pages.filter((p) => p.id === id).map((p) => p.name)).toEqual(["New"]);
        expect(mainPaneRouter.route()).toMatchObject({ name: "New", path: id });
        expect(editingId()).toBe("body");
        expect(doc.byId.body).toMatchObject({ raw: "Body", page: "New" });
        expect(errors()).toEqual([]);
      } finally { mounted.dispose(); }
    });

  it("opens a name that the page being edited could not take while another file had it", async () => {
    const { id, mounted, byName } = await titled([node("body", "Body", "Old")], "title:: Old", false);
    try {
      ensurePageLoaded({ name: "Project", title: "Project", kind: "page", id: "pages/Project.md", rev: "1", pre_block: null,
        blocks: [{ id: "other", raw: "The other page", children: [], collapsed: false }] } as PageRead);
      const header = beginPageHeaderEdit("Old")!;
      startEditing(header, 0);
      setRaw(header, "title:: Project", { timetracking: false });
      // The save goes on its own time, and nobody asks whether it arrived.
      await vi.waitFor(() => expect(errors()).toHaveLength(1), { timeout: 5000 });
      expect(loadedPage("Old")?.id).toBe(id);
      byName.mockImplementation(async (name) => name === "Project" ? { name, title: name, kind: "page", id, pre_block: "title:: Project",
        blocks: [{ id: "body", raw: "Body", children: [], collapsed: false }] } : null);
      const admitted = await admitPageFile("Project", "page", bindingOwner(), { ...journalDto("Project"), kind: "page" });
      expect(admitted).toEqual({ kind: "admitted", target: { name: "Project", file: id } });
      expect(doc.pages.filter((p) => p.id === id).map((p) => p.name)).toEqual(["Project"]);
      expect(mainPaneRouter.route()).toMatchObject({ name: "Project", path: id });
    } finally { mounted.dispose(); }
  });

  it("goes Back from an empty page with the old name to the renamed page", async () => {
    const { id, mounted, byName, save } = await titled([node("body", "Body", "Old")], "title:: Old", false);
    try {
      const header = beginPageHeaderEdit("Old")!;
      startEditing(header, 0);
      await save(header, "title:: New");
      const dto: PageRead = { name: "New", title: "New", kind: "page", id, pre_block: "title:: New",
        blocks: [{ id: "body", raw: "Body", children: [], collapsed: false }] };
      vi.mocked(backend().getPageByPath).mockResolvedValue(dto);
      byName.mockResolvedValue(null);
      mainPaneRouter.openPageTarget(fromRow({ name: "Old", pageKind: "page" }), { inPlace: true });
      await vi.waitFor(() => expect(loadedPage("Old")).toBeDefined());
      await vi.waitFor(() => expect(mounted.root.querySelector(".page-blocks")).not.toBeNull());
      expect(mounted.root.textContent).not.toContain("Body");
      startEditing(ensureEmptyBlock("Old")!, 0);
      forgetPage("New");
      mainPaneRouter.goBack();
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Body"));
      expect(editingId()).toBeNull();
      expect(mainPaneRouter.route()).toMatchObject({ name: "New", path: id });
    } finally { mounted.dispose(); }
  });

  it("goes Back between two files that were both called Inbox", async () => {
    const files: Record<string, string> = { "pages/1.md": "Inbox", "pages/2.md": "Inbox" };
    const dto = (id: string): PageRead => ({ name: files[id], title: files[id], kind: "page", id, pre_block: null,
      blocks: [{ id: `b${id}`, raw: `Text of ${id}`, children: [], collapsed: false }] });
    let inbox = "pages/1.md";
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async (id) => dto(id));
    vi.spyOn(backend(), "getPage").mockImplementation(async (name) => name === "Inbox" ? dto(inbox) : null);
    await bindTestHost();
    const mounted = mount(() => <PageView />);
    try {
      for (const [id, name] of [["pages/1.md", "First"], ["pages/2.md", "Second"]]) {
        inbox = id;
        mainPaneRouter.openPageTarget(fromRow({ name: "Inbox", pageKind: "page" }), { inPlace: true });
        await vi.waitFor(() => expect(mounted.root.textContent).toContain(`Text of ${id}`));
        files[id] = name;
        expect(rekeyPageIdentityByPath(id, name)).toBe(true);
      }
      forgetPage("First");
      mainPaneRouter.goBack();
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Text of pages/1.md"));
      expect(mounted.root.textContent).not.toContain("Text of pages/2.md");
    } finally { mounted.dispose(); }
  });

  it.each([["pathless", false], ["pinned", true]])(
    "keeps the editor of a %s sidebar card while a save renames its page", async (_, pinned) => {
      const { id, mounted, save } = await titled([node("first", "x:: y", "Old"), node("body", "Body", "Old")], null, false);
      openSidebarTarget(pinned ? fromFile(id, "Old", "page") : fromRow({ name: "Old", pageKind: "page" }));
      const sidebar = mount(() => <RightSidebar />);
      try {
        const surface = sidebarSurface(rightSidebar()[0]);
        await vi.waitFor(() => expect(sidebar.root.querySelector('[data-block-id="first"]')).not.toBeNull());
        startEditing("first", 0, null, surface);
        const editor = () => maybeEditorIn(sidebar.root.querySelector<HTMLElement>('[data-block-id="first"]')!);
        await vi.waitFor(() => expect(editor()).not.toBeNull());
        const element = editor()!.element;
        for (const name of ["Project", "Project Plan"]) {
          await save("first", `x:: y\ntitle:: ${name}`);
          expect(rightSidebar()[0]).toMatchObject({ name, path: id });
          expect(editor()!.element).toBe(element);
          expect(editingId()).toBe("first");
          expect(sidebarSurface(rightSidebar()[0])).toBe(surface);
        }
      } finally { sidebar.dispose(); mounted.dispose(); closeAllRightSidebarItems(); }
    });

  it("gives the renamed page's card and a new card with its old name two addresses, and folds with the focus kept", async () => {
    const { mounted, byName, save } = await titled([node("first", "x:: y", "Old")], null, false);
    openSidebarTarget(fromRow({ name: "Old", pageKind: "page" }));
    const sidebar = mount(() => <RightSidebar />);
    try {
      await save("first", "x:: y\ntitle:: New");
      byName.mockResolvedValue(null);
      openSidebarTarget(fromRow({ name: "Old", pageKind: "page" }));
      expect(rightSidebar().map((item) => item.kind === "page" && item.name)).toEqual(["Old", "New"]);
      const cards = () => [...sidebar.root.querySelectorAll<HTMLElement>("[data-sidebar-surface]")];
      expect(new Set(cards().map((card) => card.dataset.sidebarSurface)).size).toBe(2);
      for (const folded of [true, false]) {
        const button = cards()[1].querySelector<HTMLButtonElement>("[data-right-sidebar-item-toggle]")!;
        button.focus();
        button.click();
        await settled();
        expect(rightSidebar()[1].collapsed).toBe(folded);
        expect(document.activeElement).toBe(cards()[1].querySelector("[data-right-sidebar-item-toggle]"));
      }
    } finally { sidebar.dispose(); mounted.dispose(); closeAllRightSidebarItems(); }
  });

  it("keeps the card being typed in when its page takes the name of another card", async () => {
    const { mounted, save } = await titled([node("first", "x:: y", "Old")], null, false);
    openSidebarTarget(fromRow({ name: "Old", pageKind: "page" }));
    setRightSidebar([{ kind: "page", name: "Project", pageKind: "page", collapsed: true }, ...rightSidebar()]);
    const surface = sidebarSurface(rightSidebar()[1]);
    try {
      await save("first", "x:: y\ntitle:: Project");
      expect(rightSidebar().map(sidebarSurface)).toEqual([surface]);
    } finally { mounted.dispose(); closeAllRightSidebarItems(); }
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
