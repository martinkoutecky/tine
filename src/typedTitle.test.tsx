// A title typed in a page's properties renames the page once, when they are left, through the title bar's own rename
// (docs/storage-contract.md). The core is a small stand-in here: what the window sends it and shows after it is under test.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "./interface/backend";
import { initParser } from "./text/parse";
import { beginPageHeaderEdit, ensurePageLoaded, flushAll, flushPage, isConflicted, loadedPage, moveBlocksRelative, redo, resetStore, resolveConflict, setPageProperty, setRaw, startTitles, undo } from "./document";
import { beginDrag } from "./actions/blockGestures";
import { editorClipboard, type EditorClipboardAdapter } from "./editor/editorClipboard";
import { tryFreezeGraphRewrite } from "./document/graphRewriteState";
import { doc, setDoc, type Node } from "./document/model";
import { untakenTexts } from "./document/workingSet";
import { editingId, endEdit, startEditing } from "./document/editorController";
import { renameToTitle } from "./graph";
import "./shell/installPageActions";
import { ContextMenu } from "./actions/ContextMenu";
import { fileTitle } from "./document/convert";
import { fileNow, setBaseRev, liveConflictDraft } from "./document/host/wiring";
import { bindTestHost, acceptPageMoves, mailPage, submittedPages } from "./document/host/wiring.test.support";
import { PageView } from "./render/Page";
import { PageProps } from "./render/PageProps";
import { mainPaneRouter, resetTabsToJournals } from "./navigation/router";
import { fromFile } from "./names";
import { closePageProps, openPageContextMenu, openPageProps } from "./ui";
import { resetPageIndex } from "./pageIndex";
import { setGraphMeta } from "./graphSession";
import { setToasts, toasts } from "./toasts";
import { blockNow, pageNow } from "./tests/shownNow.test.support";
import type { RenameOffer } from "./interface/ipc.gen";
import type { Format, PageRead } from "./types";

const OLD = "pages/Old.md";
let dispose = () => {};
beforeAll(async () => { await initParser(); });
afterEach(() => {
  endEdit("blur");
  dispose();
  dispose = () => {};
  closePageProps();
  resetStore();
  resetPageIndex();
  vi.restoreAllMocks();
  setGraphMeta(null);
  setToasts([]);
  document.body.innerHTML = "";
  resetTabsToJournals();
});

interface Setup { path?: string; file?: Partial<PageRead>; pre?: string | null; blocks?: string[]; format?: Format; offer?: (to: string) => RenameOffer; confirm?: boolean }
/** Page "Old" open in the main pane, over a core that renames as asked. */
async function open({ pre = "x:: y", blocks = ["Body", "More"], format = "md", offer = () => ({ kind: "rename" }), confirm = false, file, path }: Setup = {}) {
  const id = path ?? (format === "org" ? "pages/Old.org" : OLD);
  const roots = blocks.map((raw, i): Node => ({ id: `b${i}`, raw, collapsed: false, parent: null, page: "Old", children: [], ...blockNow() }));
  const read: PageRead = { name: "Old", title: "Old", kind: "page", id, format, pre_block: pre,
    rev: "r0", blocks: roots.map(({ id, raw }) => ({ id, raw, collapsed: false, children: [] })), ...file };
  setDoc({ byId: Object.fromEntries(roots.map((root) => [root.id, root])), feed: [], loaded: true,
    pages: [{ name: "Old", kind: "page", title: "Old", preBlock: pre, roots: roots.map((root) => root.id), format, readOnly: false, guide: false, id, filed: fileTitle(read), ...pageNow() }] });
  const files = new Map<string, PageRead>([[id, read]]);
  const byName = (name: string) => [...files.values()].find((page) => page.name === name) ?? null;
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => files.get(path) ?? null);
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => byName(name));
  const asked = vi.spyOn(backend(), "renameOffer").mockImplementation(async (_from, to) => to.trim() ? offer(to) : { kind: "untitled", name: "Old" });
  const confirmed = vi.spyOn(backend(), "confirm").mockResolvedValue(confirm);
  setBaseRev("Old", read.rev ?? null);
  if (!vi.isMockFunction(backend().setAppString)) drafts(); // no title of an earlier test
  const host = await bindTestHost();
  await startTitles(renameToTitle);
  const store = backend().pageSubmit.bind(backend());
  const submit = vi.spyOn(backend(), "pageSubmit");
  const sent = () => submittedPages(submit);
  const renamed = vi.spyOn(backend(), "renamePage").mockImplementation(async (from, to, _kind, _path, into) => {
    const text = sent().at(-1) ?? read, path = into ?? `pages/${to}.${format}`;
    files.delete(id);
    files.set(path, { ...text, name: to, title: to, id: path, pre_block: text.pre_block?.replace(/(title:+ ).*/, `$1${to}`) ?? null,
      blocks: text.blocks.map((block, i) => ({ ...block, id: `n${i}`, raw: block.raw.replace(/^(title:: ).*/, `$1${to}`) })) });
    await store(0, 9999, path, files.get(path)!, 1, null, ["replace-page"]); // the host reads the new file
    return { outcome: into ? "merged" : "renamed", home_page: null, skipped_conflicted_referrers: [], site_exceptions: [],
      renamed: [{ from, to, path: id }], touched: [{ path: id, moved: path !== id }] };
  });
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Old", pageKind: "page" });
  const root = document.createElement("div");
  document.body.appendChild(root);
  dispose = render(() => <><PageView /><PageProps /></>, root);
  await soon(() => expect(root.querySelector(".page-blocks"), root.innerHTML).not.toBeNull());
  const type = async (block: string, raw: string) => {
    setRaw(block, raw, { timetracking: false });
    expect(await flushPage("Old")).toBe(true);
  };
  const shows = (name: string) => soon(() => {
    expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name });
    expect(loadedPage(name)?.id).toBeDefined();
  });
  return { host, store, id, read, files, asked, confirmed, submit, sent, renamed, root, type, shows };
}
/** The header as a block being edited, with a caret in it. */
function header() {
  const id = beginPageHeaderEdit("Old")!;
  startEditing(id, 0);
  return id;
}
const taken = (to: string): RenameOffer => ({ kind: "merge", into: "pages/New.md", name: to, journal: false, tags: null });
/** What the device keeps from now on. */
const drafts = (kept = new Map<string, string>()) => {
  vi.spyOn(backend(), "setAppString").mockImplementation(async (key, value) => { kept.set(key, value ?? ""); });
  vi.spyOn(backend(), "getAppString").mockImplementation(async (key, fallback) => kept.get(key) ?? fallback);
  return kept;
};
/** After a save's delay and the pause a rename waits for. */
const soon = <T,>(check: () => T) => vi.waitFor(check, { timeout: 5000 });
const quiet = () => new Promise((resolve) => setTimeout(resolve, 1000));
const messages = () => toasts().map((toast) => toast.message);

describe("a title typed in the properties", () => {
  it("asks nothing and writes the old name while it is being typed, however often it is saved", async () => {
    const { asked, renamed, sent, type } = await open();
    const id = header();
    for (const title of ["Pro", "Project", "Project Plan"]) {
      await type(id, `x:: y\ntitle:: ${title}`);
      expect(sent().at(-1)!.pre_block).toBe("x:: y");
      expect(doc.byId[id].raw).toBe(`x:: y\ntitle:: ${title}`);
    }
    await quiet();
    expect(asked).not.toHaveBeenCalled();
    expect(renamed).not.toHaveBeenCalled();
    expect(mainPaneRouter.route()).toMatchObject({ name: "Old" });
    expect(editingId()).toBe(id);
  });

  it.each([["left at once", false], ["left after a save", true]])("renames once from the first name to the last, %s", async (_, saved) => {
    const { asked, renamed, id, type, shows, root } = await open();
    const block = header();
    if (saved) await type(block, "x:: y\ntitle:: Proj");
    setRaw(block, "x:: y\ntitle:: Project Plan", { timetracking: false });
    endEdit("blur");
    await shows("Project Plan");
    expect(asked.mock.calls).toEqual([["Old", "Project Plan", id]]);
    expect(renamed.mock.calls).toEqual([["Old", "Project Plan", "rename-page", id, undefined, [], undefined, []]]);
    await quiet();
    expect(renamed).toHaveBeenCalledTimes(1);
    expect(loadedPage("Old")).toBeUndefined();
    await soon(() => expect(root.textContent).toContain("Body"));
  });

  it("keeps the caret in the block that is typed in after the properties", async () => {
    const { type, shows } = await open();
    await type(header(), "x:: y\ntitle:: New");
    startEditing("b1", 2);
    setRaw("b1", "More typed", { timetracking: false });
    await shows("New");
    await soon(() => expect(doc.byId[editingId() ?? ""]?.raw).toBe("More typed"));
  });

  it.each<[string, Setup, string]>([
    ["as the page's first bullet", { pre: null, blocks: ["", "Body"] }, "b0"],
    ["above a bullet's children", { pre: null, blocks: ["x:: y", "Body"] }, "b0"],
  ])("renames for a title %s", async (_, setup, block) => {
    const { renamed, sent, type, shows } = await open(setup);
    startEditing(block, 0);
    await type(block, "title:: New");
    expect(sent().at(-1)!.pre_block).toBeNull();
    endEdit("blur");
    await shows("New");
    expect(renamed).toHaveBeenCalledTimes(1);
  });

  it.each<[Format, string]>([["org", "#+x: y"], ["md", "x:: y"]])("waits for the panel to close (%s)", async (format, pre) => {
    const { renamed, shows } = await open({ format, pre });
    openPageProps("Old", 0, 0);
    setPageProperty("Old", "title", "New");
    expect(await flushPage("Old")).toBe(true);
    await quiet();
    expect(renamed).not.toHaveBeenCalled();
    closePageProps();
    await shows("New");
    expect(renamed).toHaveBeenCalledTimes(1);
  });

  it("keeps the title line and every other edit as they were when the taken name is declined", async () => {
    for (const [pre, back] of [["x:: y", "x:: z"], ["title:: Old\nx:: y", "title:: Old\nx:: z"]]) {
      const { confirmed, renamed, sent, type } = await open({ pre, offer: taken });
      await type(header(), `title:: New\nx:: z`);
      endEdit("blur");
      await soon(() => expect(confirmed).toHaveBeenCalledTimes(1));
      await soon(() => expect(sent().at(-1)!.pre_block).toBe(back));
      await quiet();
      expect(confirmed).toHaveBeenCalledTimes(1);
      expect(renamed).not.toHaveBeenCalled();
      expect(loadedPage("Old")).toBeDefined();
      expect(untakenTexts()).toEqual([]);
      dispose(); resetStore(); vi.restoreAllMocks();
    }
  });

  it("merges into the page that has the name after a yes", async () => {
    const { renamed, type, shows, id } = await open({ confirm: true, offer: (to) => ({ kind: "merge", into: "pages/New.md", name: to, journal: false, tags: null }) });
    await type(header(), "x:: y\ntitle:: New");
    endEdit("blur");
    await shows("New");
    expect(renamed.mock.calls).toEqual([["Old", "New", "rename-page", id, "pages/New.md", [], undefined, []]]);
  });

  it("says why it could not rename, and the same title can be typed again", async () => {
    const { renamed, type, shows, sent } = await open();
    renamed.mockRejectedValueOnce(new Error("pages/Linking.md is in conflict"));
    const block = header();
    await type(block, "x:: y\ntitle:: New");
    endEdit("blur");
    await soon(() => expect(messages().join()).toContain("pages/Linking.md is in conflict"));
    await soon(() => expect(sent().at(-1)!.pre_block).toBe("x:: y"));
    expect(mainPaneRouter.route()).toMatchObject({ name: "Old" });
    await type(header(), "x:: y\ntitle:: New");
    endEdit("blur");
    await shows("New");
  });

  it("writes other capitals without asking, and the page takes them", async () => {
    const { asked, sent, type, shows } = await open({ pre: "title:: Old" });
    await type(header(), "title:: OLD");
    expect(sent().at(-1)!.pre_block).toBe("title:: OLD");
    endEdit("blur");
    await shows("OLD");
    expect(asked).not.toHaveBeenCalled();
  });

  it("goes back to the file's name when the title is removed, asking for no rename where that is the page's name", async () => {
    const { asked, renamed, sent, type } = await open({ pre: "title:: Old\nx:: y" });
    await type(header(), "x:: y");
    expect(sent().at(-1)!.pre_block).toBe("title:: Old\nx:: y");
    endEdit("blur");
    await soon(() => expect(sent().at(-1)!.pre_block).toBe("x:: y"));
    expect(asked.mock.calls).toEqual([["Old", "", OLD]]);
    expect(renamed).not.toHaveBeenCalled();
  });

  it("renames to the file's name, and the line stays removed, where the title had given another", async () => {
    const { asked, renamed, sent, type, shows, files } = await open({ pre: "title:: Old\nx:: y", path: "pages/File.md" });
    asked.mockImplementation(async (_from, to) => to ? { kind: "rename" } : { kind: "untitled", name: "File" });
    await type(header(), "x:: y");
    endEdit("blur");
    await shows("File");
    expect(renamed.mock.calls[0].slice(0, 2)).toEqual(["Old", "File"]);
    expect([...files.values()][0].pre_block).toBe("title:: File\nx:: y");
    await soon(() => expect(sent().at(-1)).toMatchObject({ name: "File", pre_block: "x:: y" }));
    await quiet();
    expect(sent().at(-1)).toMatchObject({ name: "File", pre_block: "x:: y" });
    expect(doc.pages.filter((page) => page.id === "pages/File.md").map((page) => page.name)).toEqual(["File"]);
    expect(asked).toHaveBeenCalledTimes(2);
  });

  it("asks nothing when the properties are left with the title they had", async () => {
    const { asked, renamed, type } = await open({ pre: "title:: Old\nx:: y" });
    await type(header(), "title:: Old\nx:: z");
    await type(editingId()!, "title:: Olde\nx:: z");
    await type(editingId()!, "title:: Old\nx:: z");
    endEdit("blur");
    await quiet();
    expect(asked).not.toHaveBeenCalled();
    expect(renamed).not.toHaveBeenCalled();
  });

  it("asks nothing for a title the file had when it was read, whatever the page is called", async () => {
    const { asked, type } = await open({ pre: "title:: [[Old]]" });
    await type("b0", "Body typed");
    await quiet();
    expect(asked).not.toHaveBeenCalled();
  });

  it("is begun by no flush, and is no unsaved text: the device has it", async () => {
    const { asked, renamed, type, shows } = await open();
    const kept = drafts();
    openPageProps("Old", 0, 0);
    setPageProperty("Old", "title", "Half");
    expect(await flushAll()).toBe(true);
    expect(asked).not.toHaveBeenCalled();
    expect(untakenTexts()).toEqual([]);
    expect([...kept.values()].join()).toContain("Half");
    closePageProps();
    await type(header(), "x:: y\ntitle:: Whole");
    endEdit("graph-switch");
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    expect(await flushAll()).toBe(true);
    await quiet();
    expect(asked, "nobody is there to answer").not.toHaveBeenCalled();
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
    await shows("Whole");
    expect(renamed).toHaveBeenCalledTimes(1);
  });

  it("is unsaved text when the device could not keep it", async () => {
    const { type } = await open();
    vi.spyOn(backend(), "setAppString").mockRejectedValue(new Error("disk full"));
    await type(header(), "x:: y\ntitle:: New");
    await soon(() => expect(untakenTexts()).toMatchObject([{ page: "Old", text: "title:: New" }]));
    expect(await flushAll()).toBe(false);
  });

  it("waits for no block below the properties", async () => {
    const { shows } = await open();
    openPageProps("Old", 0, 0);
    setPageProperty("Old", "title", "New");
    closePageProps();
    startEditing("b0", 0);
    await shows("New");
  });

  it("touches no other title line, neither in a save nor after a No", async () => {
    const pre = "title:: Earlier\nx:: y\ntitle:: Old";
    const { type, sent, confirmed } = await open({ pre, offer: taken });
    await type(header(), "title:: Earlier\nx:: z\ntitle:: New");
    expect(sent().at(-1)!.pre_block).toBe("title:: Earlier\nx:: z\ntitle:: Old");
    endEdit("blur");
    await soon(() => expect(confirmed).toHaveBeenCalled());
    await soon(() => expect(loadedPage("Old")!.roots.map((id) => doc.byId[id].raw)[0]).toBe("title:: Earlier\nx:: z\ntitle:: Old"));
  });

  it("leaves no title line that a save met while the title was begun: an empty one, or the page's own name", async () => {
    for (const [begun, confirm] of [["", false], ["", true], ["Old", false], ["Old", true]] as const) {
      const { type, sent, confirmed, renamed } = await open({ offer: taken, confirm });
      const id = header();
      await type(id, `x:: y\ntitle:: ${begun}`);
      expect(sent().at(-1)!.pre_block).toBe(`x:: y\ntitle:: ${begun}`);
      await type(id, "x:: y\ntitle:: New");
      expect(sent().at(-1)!.pre_block).toBe("x:: y");
      endEdit("blur");
      await soon(() => expect(confirmed).toHaveBeenCalled());
      if (confirm) await soon(() => expect(renamed).toHaveBeenCalled());
      else await soon(() => expect(loadedPage("Old")!.preBlock ?? doc.byId[loadedPage("Old")!.roots[0]].raw).toBe("x:: y"));
      expect(sent().at(-1)!.pre_block).toBe("x:: y");
      dispose(); resetStore(); resetPageIndex(); vi.restoreAllMocks();
    }
  });

  it("renames to the title that stands after the questions, not to the one asked about", async () => {
    let answer = (_: boolean) => {};
    const { confirmed, renamed, shows, type } = await open({ offer: (to) => to === "New" ? taken(to) : { kind: "rename" } });
    confirmed.mockImplementation(() => new Promise((resolve) => { answer = resolve; }));
    for (const yes of [true, false]) {
      confirmed.mockClear();
      await type(header(), "x:: y\ntitle:: New");
      endEdit("blur");
      await soon(() => expect(confirmed).toHaveBeenCalled());
      setRaw(header(), "x:: y\ntitle:: Final", { timetracking: false });
      answer(yes);
      await quiet();
      expect(renamed).not.toHaveBeenCalled();
      expect(doc.byId[editingId()!].raw).toBe("x:: y\ntitle:: Final");
    }
    endEdit("blur");
    await shows("Final");
    expect(renamed.mock.calls.map((call) => call.slice(0, 2))).toEqual([["Old", "Final"]]);
  });

  it("leaves the title of the page that a removed title merged into", async () => {
    const { asked, files, submit, type, renamed, store } = await open({ pre: "title:: Old\nx:: y", confirm: true });
    const other: PageRead = { name: "File", title: "File", kind: "page", id: "pages/Other.md", format: "md", rev: "o1", pre_block: "title:: File", blocks: [] };
    asked.mockImplementation(async (_from, to) => to ? { kind: "merge", into: other.id!, name: to, journal: false, tags: null } : { kind: "untitled", name: "File" });
    renamed.mockImplementation(async (from, to) => {
      files.clear(); files.set(other.id!, other);
      await store(0, 9999, other.id!, other, 1, null, ["replace-page"]);
      return { outcome: "merged", home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], renamed: [{ from, to, path: OLD }], touched: [{ path: OLD, moved: true }] };
    });
    await type(header(), "x:: y");
    submit.mockClear();
    endEdit("blur");
    await soon(() => expect(loadedPage("File")?.id).toBe("pages/Other.md"));
    await quiet();
    expect(loadedPage("File")!.preBlock).toBe("title:: File");
    expect(submittedPages(submit, "File")).toEqual([]);
  });

  it("takes the title's letters back on Undo while it is typed, and repeats them on Redo", async () => {
    const { type, asked } = await open();
    const block = header();
    await type(block, "x:: y\ntitle:: New");
    expect(await undo()).not.toBe(false);
    expect(doc.byId[block].raw).toBe("x:: y");
    expect(await redo()).not.toBe(false);
    expect(doc.byId[block].raw).toBe("x:: y\ntitle:: New");
    expect(asked).not.toHaveBeenCalled();
  });
});

describe("a title typed while something else is under way", () => {
  /** A page beside "Old", with one line. */
  const beside = () => {
    ensurePageLoaded({ name: "Other", title: "Other", kind: "page", id: "pages/Other.md", pre_block: null, rev: "o1",
      blocks: [{ id: "other", raw: "other", collapsed: false, children: [] }] });
    return loadedPage("Other")!.roots[0];
  };

  it("says that Undo has no step for the renamed page, before it takes one back on another", async () => {
    const { type, shows } = await open();
    const other = beside();
    setRaw(other, "other typed", { timetracking: false });
    await type(header(), "x:: y\ntitle:: New");
    endEdit("blur");
    await shows("New");
    setToasts([]);
    expect(undo()).toBe(false);
    expect(doc.byId[other].raw).toBe("other typed");
    expect(messages().join()).toMatch(/Undo history for this page was discarded/);
  });

  it("waits for a block being dragged", async () => {
    const { type, renamed, shows } = await open();
    await type(header(), "x:: y\ntitle:: New");
    const mouse = (type: string, clientY: number) => new MouseEvent(type, { bubbles: true, clientX: 0, clientY });
    Object.defineProperty(document, "elementFromPoint", { configurable: true, value: () => null });
    beginDrag("b1", mouse("mousedown", 0));
    document.dispatchEvent(mouse("mousemove", 20));
    await quiet();
    expect(renamed).not.toHaveBeenCalled();
    document.dispatchEvent(mouse("mouseup", 20));
    await shows("New");
  });

  it("says that a block was not moved while the rename runs", async () => {
    await open();
    const other = beside(), release = tryFreezeGraphRewrite()!;
    try { expect(await moveBlocksRelative(["b1"], other, "after")).toBe(false); } finally { release(); }
    expect(doc.byId.b1.page).toBe("Old");
    expect(messages().join()).toMatch(/still finishing another change/);
  });

  it("says that an outline was not pasted when the page was renamed while its ids were looked up", async () => {
    const { shows } = await open();
    let answer = (_: null[]) => {};
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(() => new Promise((resolve) => { answer = resolve; }));
    const adapter = { id: "b1", format: () => "md", sheet: false, hide: () => ({}), current: () => true, composing: () => false, literal: () => false,
      ready: () => !!doc.byId.b1, stage: (text: string) => ({ text }), snapshot: () => ({ text: "More", from: 4, to: 4, hasFocus: true }),
      unchanged: () => true, assets: { pasteFiles: () => false, takeFiles: () => false } } as unknown as EditorClipboardAdapter;
    const text = "- a\n  id:: 66666666-6666-4666-8666-666666666666\n- b";
    const paste = Object.assign(new Event("paste", { cancelable: true }), { clipboardData: { getData: (type: string) => type === "text/plain" ? text : "", files: [], items: [], types: ["text/plain"] } });
    editorClipboard(adapter).paste(paste as unknown as ClipboardEvent);
    setPageProperty("Old", "title", "New");
    await shows("New");
    answer([null]);
    await soon(() => expect(messages()).toContain("Pasted outline was refused"));
    expect(Object.values(doc.byId).map((node) => node.raw).join()).not.toContain("66666666");
  });

  it.each([["typed", "x:: y", "x:: y\ntitle:: New", "New"], ["removed", "title:: Old\nx:: y", "x:: y", "Old"]])("renames once for a title %s while an earlier save is under way", async (_, pre, to, name) => {
    const { store, submit, renamed, sent, shows } = await open({ pre });
    let go = () => {};
    const gate = new Promise<void>((resolve) => { go = resolve; });
    submit.mockImplementationOnce(async (...args) => { await gate; return store(...args); });
    setRaw("b0", "Body typed", { timetracking: false });
    const saved = flushPage("Old");
    await soon(() => expect(submit).toHaveBeenCalled());
    setRaw(header(), to, { timetracking: false });
    endEdit("blur");
    await quiet();
    expect(renamed).not.toHaveBeenCalled();
    go();
    expect(await saved).toBe(true);
    await shows(name);
    await soon(() => expect(sent().at(-1)!.pre_block).toBe("x:: y"));
    expect(renamed).toHaveBeenCalledTimes(name === "Old" ? 0 : 1);
  });

  const conflict = (host: Awaited<ReturnType<typeof open>>["host"], id: string) => {
    host.notice(id, { conflictReported: true }, { version: 9, conflict: true, risk: true, disk: { kind: "file", rev: "ext" } });
    return soon(() => expect(isConflicted("Old")).toBe(true));
  };

  it("is the user's version in a conflict, and Keep mine keeps it", async () => {
    const { host, id, type, shows, submit, renamed } = await open();
    const block = header();
    await type(block, "x:: y\ntitle:: New");
    await conflict(host, id);
    expect(liveConflictDraft("Old")!.page.pre_block).toBe("x:: y\ntitle:: New");
    submit.mockImplementationOnce(async (_session, answer, key, dto) => {
      queueMicrotask(() => host.deliver({ key, page: { ...mailPage(10, null), text: { kind: "unchanged", rev: "mine" }, disk: { kind: "file", rev: "ext" } },
        answer: { id: answer, version: 10, took: true, outcome: { kind: "applied" } } }));
      expect(dto.pre_block).toBe("x:: y");
      return null;
    });
    expect(await resolveConflict("Old", "mine")).toBe(true);
    expect(doc.byId[loadedPage("Old")!.roots[0]]?.raw ?? loadedPage("Old")!.preBlock).toContain("title:: New");
    expect(renamed).not.toHaveBeenCalled();
    endEdit("blur");
    await shows("New");
  });

  it.each([["not sent", "endpoint"], ["refused by the host", "answer"]])("stays typed when a block could not be moved: %s", async (_, how) => {
    const { host, type, renamed } = await open();
    await type(header(), "x:: y\ntitle:: New");
    const other = beside();
    vi.spyOn(backend(), "pageMove").mockImplementation(async (_session, answer, [source, a], [receiver, b]) => {
      expect(a.pre_block).toBe("x:: y");
      if (how === "endpoint") return { reason: "failed", message: "no" };
      queueMicrotask(() => {
        for (const [key, dto, blocks] of [[source, a, ["b0", "b1"]], [receiver, b, [other]]] as const) host.deliver({ key,
          page: mailPage(20, { ...dto, rev: `back-${key}`, blocks: blocks.map((id) => ({ id, raw: { b0: "Body", b1: "More", [other]: "other" }[id]!, collapsed: false, children: [] })) }),
          answer: { id: answer, version: 20, took: false, outcome: { kind: "refused", reason: "stale" } } });
      });
      return null;
    });
    openPageProps("Old", 0, 0);
    await moveBlocksRelative(["b1"], other, "after");
    const text = () => [loadedPage("Old")!.preBlock, ...loadedPage("Old")!.roots.map((id) => doc.byId[id].raw)].join("\n");
    await soon(() => expect(text()).toBe("x:: y\ntitle:: New\nBody\nMore"));
    expect(renamed).not.toHaveBeenCalled();
  });

  it("is kept when a block that names the page is moved to its top", async () => {
    await open({ pre: null, blocks: ["Body", "title:: New"] });
    const other = beside(), kept = drafts();
    acceptPageMoves();
    openPageProps("Other", 0, 0);
    expect(await moveBlocksRelative(["b1"], other, "before")).not.toBe(false);
    await soon(() => expect(vi.mocked(backend().pageMove)).toHaveBeenCalled());
    const [, , , receiver] = vi.mocked(backend().pageMove).mock.calls[0];
    expect(receiver[1].pre_block).toBeNull();
    expect(receiver[1].blocks.map((block) => block.raw)).toEqual(["other"]);
    expect(JSON.parse([...kept.values()].join())).toMatchObject([["Other", "New", "pages/Other.md", expect.anything()]]);
    expect(doc.byId[loadedPage("Other")!.roots[0]].raw).toBe("title:: New");
  });

  it("leaves the caret where it was on the page it is merged into", async () => {
    const { store, renamed, files, type, root } = await open({ confirm: true, offer: taken });
    const block = (id: string, raw: string) => ({ id, raw, collapsed: false, children: [] });
    const into: PageRead = { name: "New", title: "New", kind: "page", id: "pages/New.md", format: "md", rev: "n1", pre_block: null, blocks: [block("s0", "first"), block("s1", "last")] };
    files.set(into.id!, into);
    await store(0, 9998, into.id!, into, 1, null, ["replace-page"]);
    ensurePageLoaded(into);
    renamed.mockImplementation(async (from, to) => {
      const merged = { ...into, rev: "n2", blocks: [block("m0", "first"), block("m1", "last"), block("m2", "Body"), block("m3", "More")] };
      files.delete(OLD); files.set(into.id!, merged);
      await store(0, 9999, into.id!, merged, 1, null, ["replace-page"]);
      return { outcome: "merged", home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], renamed: [{ from, to, path: OLD }], touched: [{ path: OLD, moved: true }, { path: into.id!, moved: false }] };
    });
    await type(header(), "x:: y\ntitle:: New");
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "New", pageKind: "page" });
    await soon(() => expect(root.textContent).toContain("last"));
    startEditing("s1", 2);
    await soon(() => expect(renamed).toHaveBeenCalled());
    await soon(() => expect(doc.byId[editingId() ?? ""]?.raw).toBe("last"));
  });

  it("waits while the page is in conflict; the file's version then has the name the file gives it", async () => {
    const { host, id, read, renamed, asked, type, root } = await open();
    const block = header();
    await type(block, "x:: y\ntitle:: New");
    host.notice(id, { conflictReported: true }, { version: 9, conflict: true, risk: true, disk: { kind: "file", rev: "ext" } });
    await soon(() => expect(isConflicted("Old")).toBe(true));
    endEdit("blur");
    await quiet();
    expect(asked).not.toHaveBeenCalled();
    expect(renamed).not.toHaveBeenCalled();
    const disk = { ...read, pre_block: "x:: theirs", rev: "ext" };
    vi.spyOn(backend(), "pageDiscard").mockImplementation(async (_session, answer, key) => {
      queueMicrotask(() => host.deliver({ key, page: mailPage(10, disk), answer: { id: answer, version: 10, took: false, outcome: { kind: "applied" } } }));
      return null;
    });
    expect(await resolveConflict("Old", "disk")).toBe(true);
    await soon(() => expect(loadedPage("Old")?.preBlock).toBe("x:: theirs"));
    await quiet();
    expect(renamed).not.toHaveBeenCalled();
    expect(untakenTexts()).toEqual([]);
    expect(mainPaneRouter.route()).toMatchObject({ name: "Old" });
    expect(root.textContent).toContain("Body");
  });
});

describe("a title that a kill cuts off", () => {
  /** The process is gone, nothing of the window ran on; the same file and device are there at the next start. */
  async function restart(kept: Map<string, string>, setup: Setup) {
    dispose(); resetStore(); resetPageIndex(); vi.restoreAllMocks(); setToasts([]);
    const app = await open(setup);
    drafts(kept);
    return app;
  }
  const kept = (map: Map<string, string>) => JSON.parse([...map.values()].join() || "[]") as unknown[][];
  it.each<[string, string, string, string]>([["typed", "x:: y", "x:: y\ntitle:: New", "New"], ["removed", "title:: Old\nx:: y", "x:: y", "File"]])("is in its page again after the start, %s", async (_, pre, to, name) => {
    let app = await open({ pre });
    const device = drafts();
    await app.type(header(), to);
    expect(kept(device)).toMatchObject([["Old", name === "New" ? "New" : "", OLD, expect.anything()]]);
    expect(app.sent().at(-1)!.pre_block).toBe(pre);
    app = await restart(device, { pre, file: { rev: fileNow("Old").revs.at(-1) } });
    app.asked.mockImplementation(async (_from, to) => to ? { kind: "rename" } : { kind: "untitled", name: "File" });
    await startTitles(renameToTitle);
    await app.shows(name);
    expect(app.renamed).toHaveBeenCalledTimes(1);
    await soon(() => expect([...device.values()]).toEqual([""]));
  });

  it("is given up when it was typed back before", async () => {
    const app = await open();
    const device = drafts(), block = header();
    await app.type(block, "x:: y\ntitle:: New");
    expect(kept(device)).toHaveLength(1);
    await app.type(block, "x:: y");
    await soon(() => expect([...device.values()]).toEqual([""]));
  });

  it.each([["is another file", { rev: "other" }], ["is gone", null]])("goes into no other page when its own %s, and the user is told", async (_, file) => {
    const { files, asked, submit } = await open({ file: file ?? {} });
    const device = drafts(new Map());
    vi.spyOn(backend(), "getAppString").mockResolvedValue(JSON.stringify([["Old", "New", file ? OLD : "pages/Moved.md", ["r0"]]]));
    await startTitles(renameToTitle);
    await soon(() => expect(messages().join()).toContain("New"));
    await quiet();
    expect(asked).not.toHaveBeenCalled();
    expect(submit).not.toHaveBeenCalled();
    expect(files.get(OLD)!.pre_block).toBe("x:: y");
    expect([...device.values()]).toEqual([""]);
  });

  it("is still kept while another page's title is put back", async () => {
    const { asked } = await open();
    const device = drafts();
    vi.spyOn(backend(), "getAppString").mockResolvedValue(JSON.stringify([["Old", "New", OLD, ["r0"]], ["Two", "Second", "pages/Two.md", ["t0"]]]));
    const read = vi.mocked(backend().getPageByPath).getMockImplementation()!;
    vi.spyOn(backend(), "getPageByPath").mockImplementation((path) => path === "pages/Two.md" ? new Promise(() => {}) : read(path));
    openPageProps("Old", 0, 0);
    await startTitles(renameToTitle);
    await soon(() => expect(loadedPage("Old")!.preBlock).toContain("title:: New"));
    await flushPage("Old");
    await quiet();
    expect(kept(device).map((entry) => entry.slice(0, 2))).toEqual([["Old", "New"], ["Two", "Second"]]);
    expect(asked).not.toHaveBeenCalled();
  });

  it("is not typed again where the rename was done", async () => {
    const { renamed, asked } = await open();
    const device = drafts();
    vi.spyOn(backend(), "getAppString").mockResolvedValue(JSON.stringify([["Older", "Old", "pages/Older.md", ["r0"]]]));
    await startTitles(renameToTitle);
    await quiet();
    expect(asked).not.toHaveBeenCalled();
    expect(renamed).not.toHaveBeenCalled();
    expect(messages()).toEqual([]);
    await soon(() => expect([...device.values()]).toEqual([""]));
  });
});

describe("one rename, whoever begins it", () => {
  const put = (input: HTMLInputElement, value: string) => {
    input.value = value;
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  };
  const field = (selector: string) => soon(() => {
    const input = document.querySelector<HTMLInputElement>(selector);
    expect(input).not.toBeNull();
    return input!;
  });
  type Setting = Awaited<ReturnType<typeof open>>;
  const ways: Record<string, (app: Setting, to: string) => Promise<void>> = {
    "title bar": async ({ root }, to) => {
      root.querySelector(".page-title")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      put(await field(".page-title-input"), to);
    },
    menu: async ({ id, root }, to) => {
      const stop = render(() => <ContextMenu />, root);
      openPageContextMenu(0, 0, fromFile(id, "Old", "page"));
      const item = await soon(() => [...document.querySelectorAll<HTMLElement>(".ctx-item, button")].find((el) => el.textContent?.trim().startsWith("Rename"))!);
      item.click();
      put(await field(".ctx-rename-name"), to);
      await soon(() => expect(document.querySelector(".ctx-rename-name")).toBeNull());
      stop();
    },
    "typed title": async (_, to) => { setPageProperty("Old", "title", to); },
  };
  const merge: Setup["offer"] = (to) => ({ kind: "merge", into: "pages/New.md", name: to, journal: false, tags: null });
  it.each<[string, string, Setup]>([
    ["a free name", "New", {}], ["a page below", "A/B", {}], ["a name no file can carry", "Zlý: název?", {}], ["a long name", "x".repeat(300), {}],
    ["a taken name, yes", "New", { offer: merge, confirm: true }], ["a taken name, no", "New", { offer: merge }],
    ["a name refused", "New", { offer: () => ({ kind: "refused", reason: { kind: "alias_of_other", alias: "New", page: "Else" }, message: "no" }) as never }],
  ])("asks the core the same from the title bar, the menu and a typed title: %s", async (_, to, setup) => {
    const asked = [];
    for (const way of Object.values(ways)) {
      const app = await open(setup);
      await way(app, to);
      await soon(() => expect(app.asked).toHaveBeenCalled());
      await quiet();
      asked.push([app.asked.mock.calls, app.confirmed.mock.calls, app.renamed.mock.calls]);
      endEdit("blur"); dispose(); resetStore(); resetPageIndex(); vi.restoreAllMocks(); resetTabsToJournals();
    }
    expect(asked[0][0]).toHaveLength(1);
    expect(asked[1]).toEqual(asked[0]);
    expect(asked[2]).toEqual(asked[0]);
  });
});
