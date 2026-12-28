import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { afterEach, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { backend } from "../interface/backend";
import { doc, setDoc } from "./model";
import { deletePage, resetStore } from "./workingSet";
import { activatePageInstance } from "./instance";
import { createPage } from "./host/wiring";
import { bindTestHost } from "./host/wiring.test.support";
import { setRaw } from "./edits/blocks";
import { pasteClipboardPayload } from "./edits/paste";
import { moveBlocksRelative, moveItem } from "./edits/moves";
import { installRenameRefreshHandler, renamePageOnDisk } from "./graphRewrite";
import { graphRewriteFrozen } from "./graphRewriteState";
import { bumpGraphEpoch, graphMeta, setGraphMeta } from "../graphSession";
import { invalidateBinding } from "../binding";
import type { GraphMeta } from "../types";
import { setToasts, toasts } from "../toasts";

afterEach(() => {
  vi.restoreAllMocks();
  resetStore();
});

it("refuses typing, paste, and move while rename IPC is in flight", async () => {
  setDoc({ byId: {
    a: { id: "a", raw: "first", collapsed: false, parent: null, page: "A", children: [], ...blockNow() },
    b: { id: "b", raw: "second", collapsed: false, parent: null, page: "A", children: [], ...blockNow() },
  }, pages: [{ name: "A", id: "pages/A.md", kind: "page", title: "A", preBlock: null, roots: ["a", "b"], format: "md", readOnly: false, guide: false, ...pageNow() }], feed: ["A"], loaded: true });
  activatePageInstance("A");
  let finish!: () => void;
  // The renamed page moved, so it leaves the working set under its old name.
  const rename = vi.spyOn(backend(), "renamePage").mockImplementationOnce(() => new Promise((resolve) => { finish = () => resolve({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "A", to: "B", path: "pages/A.md" }], touched: [{ path: "pages/A.md", moved: true }] }); }));
  installRenameRefreshHandler(() => expect(doc.pages).toHaveLength(0));
  const pending = renamePageOnDisk("A", "B");
  await vi.waitFor(() => expect(rename).toHaveBeenCalledTimes(1));
  setRaw("a", "typed", { timetracking: false });
  moveItem("a", 1);
  await moveBlocksRelative(["a"], "b", "after");
  expect(doc.byId.a.raw).toBe("first");
  expect(doc.pages[0].roots).toEqual(["a", "b"]);
  // The paste intent shares blockWritable with typing and moves.
  expect(await pasteClipboardPayload("a", { op: "copy", generation: 1, graph: "", text: "pasted", sourcePages: [], blocks: [{ raw: "pasted", sourceFormat: "md", children: [], marks: blockNow() }] })).toBeNull();
  await expect(createPage("New", { name: "New", kind: "page", title: "New", pre_block: null, blocks: [] })).rejects.toMatchObject({ reason: "graph-rewrite" });
  expect(await deletePage("A", "page")).toBe(false);
  finish();
  expect(await pending).toBe("renamed");
  expect(doc.pages).toHaveLength(0);
});

it("routes both rename controls through the document intent", () => {
  for (const file of ["src/render/Page.tsx", "src/actions/ContextMenu.tsx"]) {
    const source = readFileSync(file, "utf8");
    expect(source).toContain("renameOrMergePage(");
    expect(source).not.toContain("backend().renamePage(");
  }
  // The one app-layer rename entry resolves the collision, then uses the intent.
  expect(readFileSync("src/graph.ts", "utf8")).toContain("renamePageOnDisk(from, name, target, into, onRefreshed, saveFirst)");
});

it("reports a durable rename failure after the graph owner retires", async () => {
  setToasts([]);
  let rejectRename!: (error: Error) => void;
  const rename = vi.spyOn(backend(), "renamePage").mockImplementationOnce(() =>
    new Promise((_resolve, reject) => { rejectRename = reject; }));
  const pending = renamePageOnDisk("A", "B");
  await vi.waitFor(() => expect(rename).toHaveBeenCalledOnce());
  // The graph owner is the binding (R4): a graph switch/restore retires it.
  invalidateBinding();
  const failure = new Error("rename rollback incomplete");
  rejectRename(failure);
  await expect(pending).rejects.toBe(failure);
  expect(toasts().at(-1)?.message).toContain("rename rollback incomplete");
  setToasts([]);
});

it("refuses a page creation that started before the rename freeze", async () => {
  resetStore();
  await bindTestHost();
  // The create's Open (the host resolving and reading the new page) is still in flight.
  let finishOpen!: () => void;
  const open = vi.spyOn(backend(), "pageOpen");
  const original = open.getMockImplementation() ?? backend().pageOpen.bind(backend());
  open.mockImplementationOnce((...args) => new Promise((done) => { finishOpen = () => done(original(...args)); }));
  const save = vi.spyOn(backend(), "pageSubmit");
  const creating = createPage("New", { name: "New", kind: "page", title: "New", pre_block: null, blocks: [] });
  await vi.waitFor(() => expect(open).toHaveBeenCalledTimes(1));
  let finishRename!: () => void;
  const rename = vi.spyOn(backend(), "renamePage").mockImplementationOnce(() => new Promise((done) => { finishRename = () => done({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "A", to: "B", path: null }], touched: [] }); }));
  installRenameRefreshHandler(() => {});
  const renaming = renamePageOnDisk("A", "B");
  // The freeze is taken before the rename's first await (its drain).
  expect(graphRewriteFrozen()).toBe(true);
  try {
    finishOpen();
    await expect(creating).rejects.toMatchObject({ reason: "graph-rewrite" });
    expect(save).not.toHaveBeenCalled();
  } finally {
    // Let the rename finish either way, so its freeze does not outlive this test.
    await vi.waitFor(() => expect(rename).toHaveBeenCalledTimes(1));
    finishRename();
    expect(await renaming).toBe("renamed");
  }
});

it("names the referrers a rename left untouched because they are mid-merge (og 21a, master a8fd4230d)", async () => {
  setToasts([]);
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ home_page: null, site_exceptions: [], outcome: "renamed", renamed: [{ from: "A", to: "B", path: null }], touched: [],
    skipped_conflicted_referrers: ["pages/Conflicted.md"] });
  installRenameRefreshHandler(() => {});
  expect(await renamePageOnDisk("A", "B")).toBe("renamed");
  const note = toasts().find((toast) => toast.message.includes("pages/Conflicted.md"));
  expect(note).toMatchObject({ kind: "warn", sticky: true });
  expect(note!.message).toContain("“A”");
  setToasts([]);
});

// Model r6 O7: "the report lists every site it could not spell (left as it
// was) and every property key it respelled, each with its typed location".
it("names the files where a rename left sites unchanged or respelled a property key (model r6 O7)", async () => {
  setToasts([]);
  // An admitted rename that changed no page bytes is still `renamed`
  // (review round 2, finding 2).
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ home_page: null, skipped_conflicted_referrers: [], outcome: "renamed", renamed: [], touched: [],
    site_exceptions: [
      { path: "pages/r.org", start: 11, end: 14, kind: "tag", disposition: "unspellable" },
      { path: "pages/r.org", start: 30, end: 33, kind: "tag", disposition: "unspellable" },
      { path: "pages/k.md", start: 2, end: 5, kind: "propertyKey", disposition: "normalizedKey" },
    ] });
  installRenameRefreshHandler(() => {});
  expect(await renamePageOnDisk("Old", "two words")).toBe("renamed");
  const left = toasts().find((toast) => toast.message.includes("pages/r.org"));
  expect(left).toMatchObject({ kind: "warn", sticky: true });
  expect(left!.message).toContain("2");
  expect(left!.message).toContain("“Old”");
  expect(left!.message.match(/pages\/r\.org/g)).toHaveLength(1);
  const keys = toasts().find((toast) => toast.message.includes("pages/k.md"));
  expect(keys!.message).toContain("key spelling");
  setToasts([]);
});

// Review round 2 follow-up: a site may name a page under the source (`A/x`
// in a rename of `A`), so the message names the rename and claims no
// per-site old or new name.
it("names the rename, not a per-site name, for a site under the renamed page", async () => {
  setToasts([]);
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ home_page: null, skipped_conflicted_referrers: [], outcome: "renamed", renamed: [{ from: "A", to: "B", path: "pages/A.md" }], touched: [{ path: "pages/A.md", moved: true }],
    site_exceptions: [
      { path: "pages/k.md", start: 2, end: 5, kind: "propertyKey", disposition: "normalizedKey" },
      { path: "pages/t.org", start: 4, end: 9, kind: "tag", disposition: "unspellable" },
    ] });
  installRenameRefreshHandler(() => {});
  expect(await renamePageOnDisk("A", "B")).toBe("renamed");
  for (const file of ["pages/k.md", "pages/t.org"]) {
    const note = toasts().find((toast) => toast.message.includes(file));
    expect(note!.message).toContain("“A”");
    expect(note!.message).not.toContain("“B”");
  }
  setToasts([]);
});

it("says the rename happened when only the config.edn step failed after the page files moved", async () => {
  // The app's rename command answers this case with the applied report and the
  // cause in `config_skipped` (`RenameReport::with_config_failure`), not with an error.
  setToasts([]);
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "A", to: "B", path: "pages/A.md" }], touched: [{ path: "pages/A.md", moved: true }],
    config_skipped: "Permission denied (os error 13)" });
  const refreshed = vi.fn();
  installRenameRefreshHandler(refreshed);
  expect(await renamePageOnDisk("A", "B")).toBe("renamed");
  expect(refreshed).toHaveBeenCalledOnce();
  const note = toasts().at(-1)!;
  expect(note).toMatchObject({ kind: "warn", sticky: true });
  expect(note.message).toContain("was renamed");
  expect(note.message).toContain("Permission denied");
  expect(note.message).toContain("home page and favorites");
  expect(toasts().some((toast) => toast.message.includes("Rename failed"))).toBe(false);
  setToasts([]);
});

it("takes in the home page a rename moved with it (og 22b, OG rename-page-aux)", async () => {
  setGraphMeta({ root: "/g", default_home: "Start" } as GraphMeta);
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Start", to: "Begin", path: null }], touched: [], home_page: "Begin" });
  installRenameRefreshHandler(() => {});
  expect(await renamePageOnDisk("Start", "Begin")).toBe("renamed");
  expect(graphMeta()?.default_home).toBe("Begin");
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Other", to: "Kit", path: null }], touched: [], home_page: null });
  expect(await renamePageOnDisk("Other", "Kit")).toBe("renamed");
  expect(graphMeta()?.default_home).toBe("Begin");
  setGraphMeta(null);
});

it("keeps rewritten referrers frozen until their disk reload lands (OG-P10C)", async () => {
  setDoc({ byId: { ref: { id: "ref", raw: "[[Old]]", collapsed: false, parent: null, page: "Ref", children: [], ...blockNow() } },
    pages: [{ name: "Ref", id: "pages/Ref.md", kind: "page", title: "Ref", preBlock: null, roots: ["ref"], format: "md", readOnly: false, guide: false, ...pageNow() }], feed: [], loaded: true });
  activatePageInstance("Ref");
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Old", to: "New", path: null }], touched: [{ path: "pages/Ref.md", moved: false }] });
  let finish!: (value: null) => void;
  const reload = vi.spyOn(backend(), "getPageByPath").mockImplementationOnce(() => new Promise((done) => { finish = done; }));
  installRenameRefreshHandler(() => bumpGraphEpoch());
  const refreshed = vi.fn();
  let completed = false;
  const pending = renamePageOnDisk("Old", "New", undefined, undefined, refreshed).then((value) => { completed = true; return value; });
  await vi.waitFor(() => expect(reload).toHaveBeenCalledOnce());
  expect(refreshed).toHaveBeenCalledOnce(); expect(completed).toBe(false);
  setRaw("ref", "typed during reload", { timetracking: false });
  expect(doc.byId.ref.raw).toBe("[[Old]]");
  finish(null); expect(await pending).toBe("renamed");
  expect(doc.pages).toHaveLength(0);
});

it("GH #623 refresh matches each loaded page once across a large touched set", async () => {
  const loaded = Array.from({ length: 100 }, (_, i) => ({ name: `Ref${i}`, id: `pages/Ref${i}.md`, kind: "page" as const,
    title: `Ref${i}`, preBlock: null, roots: [], format: "md" as const, readOnly: false, guide: false, ...pageNow() }));
  const loadedCount = loaded.length;
  setDoc({ byId: {}, pages: loaded, feed: [], loaded: true });
  const touched = Array.from({ length: 200 }, (_, i) => ({ path: `pages/Ref${i}.md`, moved: false }));
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Old", to: "New", path: null }], touched });
  const reload = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
  installRenameRefreshHandler(() => {});
  // Count visits at the literal intent, before unreadable reloads drop pages.
  let visits = 0;
  const originalFind = doc.pages.find;
  const find = vi.spyOn(doc.pages, "find").mockImplementation((predicate, thisArg) =>
    originalFind.call(doc.pages, (page, index, array) => { visits++; return predicate.call(thisArg, page, index, array); }));
  expect(await renamePageOnDisk("Old", "New")).toBe("renamed");
  expect(reload).toHaveBeenCalledTimes(100);
  expect(doc.pages).toHaveLength(0);
  find.mockRestore();
  expect(visits).toBeLessThanOrEqual(loadedCount + touched.length);
});

it("does not reload a moved page reported again in the touched set", async () => {
  setDoc({ byId: {}, pages: [{ name: "Old", id: "pages/Old.md", kind: "page", title: "Old",
    preBlock: null, roots: [], format: "md", readOnly: false, guide: false, ...pageNow() }], feed: [], loaded: true });
  vi.spyOn(backend(), "renamePage").mockResolvedValueOnce({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Old", to: "New", path: "pages/Old.md" }],
    touched: [{ path: "pages/Old.md", moved: true }, { path: "pages/Old.md", moved: false }] });
  const reload = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
  installRenameRefreshHandler(() => {});
  expect(await renamePageOnDisk("Old", "New")).toBe("renamed");
  expect(doc.pages).toHaveLength(0);
  expect(reload).not.toHaveBeenCalled();
});
