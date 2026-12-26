import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { maybeEditorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { feedNames, loadedPage, resetStore, setRaw, setPageProperty, flushPage, isDirty, beginPageHeaderEdit, finishPageHeaderEdit } from "../document";
import { pageToDto } from "../document/convert";
import { type FeedPage, type Node as StoreNode, doc, setDoc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { journalTitle } from "../journal";
import type { GraphMeta, JournalFeedPage, PageDto, PageRead } from "../types";
import { PageView, reloadJournalsFeedFromStart } from "../render/Page";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { clearRecent, recentPages, setRecentPages } from "../ui";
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

  it.each([
    ["typed", "title:: Old", "title:: Project Plan", "Project Plan"],
    ["removed", "title:: Old", "x:: y", "Physical"],
    ["emptied", "title:: Old", "", "Physical"],
  ])("renames for a %s title once, when the properties are left", async (_, before, after, result) => {
    const id = "pages/Physical.md";
    setDoc({ byId: { body: node("body", "Body", "Old") },
      pages: [{ ...page("Old", "page", ["body"], before), id }], feed: ["Old"], loaded: true });
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Old", pageKind: "page", path: id });
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async () => ({ name: save.mock.calls.length ? "Physical" : "Old",
      kind: "page", title: "Old", id, pre_block: null, blocks: [] }));
    const header = beginPageHeaderEdit("Old")!;
    startEditing(header, 0);
    // The automatic save of a half typed title, and of one naming nothing yet.
    for (const half of ["title:: Proj", "title:: ", after]) {
      setRaw(header, half, { timetracking: false });
      expect(await flushPage("Old")).toBe(true);
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(loadedPage("Old")?.id).toBe(id);
      expect(editingId()).toBe(header);
      expect(mainPaneRouter.route()).toMatchObject({ name: "Old" });
    }
    finishPageHeaderEdit(header);
    endEdit("blur");
    await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: result, path: id }));
    expect(loadedPage(result)?.id).toBe(id);
    expect(loadedPage("Old")).toBeUndefined();
  });

  it("renames for a set title only once the file holds it", async () => {
    const id = "pages/Physical.md";
    setDoc({ byId: { body: node("body", "Body", "Old") },
      pages: [{ ...page("Old", "page", ["body"], "title:: Old"), id }], feed: ["Old"], loaded: true });
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Old", pageKind: "page", path: id });
    await bindTestHost();
    let publish!: () => void;
    const published = new Promise<void>((resolve) => { publish = resolve; });
    const real = backend().pageWait.bind(backend());
    const wait = vi.spyOn(backend(), "pageWait").mockImplementation(async (...args) => { await published; return real(...args); });
    const save = vi.spyOn(backend(), "pageSubmit");
    setPageProperty("Old", "title", "New");
    const flushed = flushPage("Old");
    await vi.waitFor(() => expect(save).toHaveBeenCalled());
    await vi.waitFor(() => expect(wait).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 0));
    // A read of the file would still answer "Old" and take the rename back.
    expect(mainPaneRouter.route()).toMatchObject({ name: "Old" });
    publish();
    await flushed;
    await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ name: "New", path: id }));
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
