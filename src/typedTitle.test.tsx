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
import { bindTestHost, mailPage, submittedPages } from "./document/host/wiring.test.support";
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

interface Setup { pre?: string | null; blocks?: string[]; format?: Format; offer?: (to: string) => RenameOffer; confirm?: boolean }
/** Page "Old" open in the main pane, over a core that renames as asked. */
async function open({ pre = "x:: y", blocks = ["Body", "More"], format = "md", offer = () => ({ kind: "rename" }), confirm = false }: Setup = {}) {
  const id = format === "org" ? "pages/Old.org" : OLD;
  const roots = blocks.map((raw, i): Node => ({ id: `b${i}`, raw, collapsed: false, parent: null, page: "Old", children: [], ...blockNow() }));
  const read: PageRead = { name: "Old", title: "Old", kind: "page", id, format, pre_block: pre,
    blocks: roots.map(({ id, raw }) => ({ id, raw, collapsed: false, children: [] })) };
  const title = pre?.match(/title:+ (.*)/)?.[1];
  setDoc({ byId: Object.fromEntries(roots.map((root) => [root.id, root])), feed: [], loaded: true,
    pages: [{ name: "Old", kind: "page", title: "Old", preBlock: pre, roots: roots.map((root) => root.id), format, readOnly: false, guide: false, id, titled: title ?? "", ...pageNow() }] });
  const files = new Map<string, PageRead>([[id, read]]);
  const byName = (name: string) => [...files.values()].find((page) => page.name === name) ?? null;
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => files.get(path) ?? null);
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => byName(name));
  const asked = vi.spyOn(backend(), "renameOffer").mockImplementation(async (_from, to) => to.trim() ? offer(to) : { kind: "untitled", name: "Old" });
  const confirmed = vi.spyOn(backend(), "confirm").mockResolvedValue(confirm);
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
      renamed: [{ from, to, path: id }], touched: [{ path: id, moved: true }] };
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
      expect(sent().at(-1)!.pre_block).toBe("x:: y\ntitle:: Old");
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
    expect(sent().at(-1)!.pre_block).toBe("title:: Old");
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
    const taken: Setup["offer"] = (to) => ({ kind: "merge", into: "pages/New.md", name: to, journal: false, tags: null });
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
    const { asked, renamed, sent, type, shows, files } = await open({ pre: "title:: Old\nx:: y" });
    asked.mockImplementation(async (_from, to) => to ? { kind: "rename" } : { kind: "untitled", name: "File" });
    await type(header(), "x:: y");
    endEdit("blur");
    await shows("File");
    expect(renamed.mock.calls[0].slice(0, 2)).toEqual(["Old", "File"]);
    expect([...files.values()][0].pre_block).toBe("title:: File\nx:: y");
    await soon(() => expect(sent().at(-1)).toMatchObject({ name: "File", pre_block: "x:: y" }));
    await quiet();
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

  it("renames before the last save of a window that closes", async () => {
    const { renamed, type } = await open();
    await type(header(), "x:: y\ntitle:: New");
    expect(untakenTexts(), "typing on is no unsaved work").toEqual([]);
    endEdit("graph-switch");
    expect(untakenTexts()).toMatchObject([{ page: "Old", text: "title:: New" }]);
    expect(await flushAll()).toBe(true);
    expect(renamed).toHaveBeenCalledTimes(1);
    expect(untakenTexts()).toEqual([]);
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
    await soon(() => expect(sent().at(-1)!.pre_block).toBe(name === "Old" ? "x:: y" : "x:: y\ntitle:: Old"));
    expect(renamed).toHaveBeenCalledTimes(name === "Old" ? 0 : 1);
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
  const drafts = () => {
    const kept = new Map<string, string>();
    vi.spyOn(backend(), "setAppString").mockImplementation(async (key, value) => { kept.set(key, value ?? ""); });
    vi.spyOn(backend(), "getAppString").mockImplementation(async (key, fallback) => kept.get(key) ?? fallback);
    return kept;
  };
  it.each<[string, string, string, string]>([["typed", "x:: y", "x:: y\ntitle:: New", "New"], ["removed", "title:: Old\nx:: y", "x:: y", "File"]])("is in its page again after the start, %s", async (_, pre, to, name) => {
    let app = await open({ pre });
    const kept = drafts();
    await app.type(header(), to);
    expect(JSON.parse([...kept.values()].join())).toEqual([["Old", name === "New" ? "New" : ""]]);
    expect(app.sent().at(-1)!.pre_block).toBe(name === "New" ? "x:: y\ntitle:: Old" : pre);
    // The process is gone: nothing of the window ran on.
    dispose(); resetStore(); resetPageIndex(); vi.restoreAllMocks();
    app = await open({ pre });
    app.asked.mockImplementation(async (_from, to) => to ? { kind: "rename" } : { kind: "untitled", name: "File" });
    vi.spyOn(backend(), "setAppString").mockImplementation(async (key, value) => { kept.set(key, value ?? ""); });
    vi.spyOn(backend(), "getAppString").mockImplementation(async (key, fallback) => kept.get(key) ?? fallback);
    await startTitles(renameToTitle);
    await app.shows(name);
    expect(app.renamed).toHaveBeenCalledTimes(1);
    await soon(() => expect([...kept.values()]).toEqual([""]));
  });

  it("is not typed again where the rename was done", async () => {
    const { renamed, asked } = await open();
    const kept = drafts();
    vi.spyOn(backend(), "getAppString").mockResolvedValue(JSON.stringify([["Older", "Old"]]));
    await startTitles(renameToTitle);
    await quiet();
    expect(asked).not.toHaveBeenCalled();
    expect(renamed).not.toHaveBeenCalled();
    expect([...kept.values()]).toEqual([""]);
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
