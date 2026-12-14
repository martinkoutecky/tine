import { pageTarget } from "./routeTypes";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "./backend";
import { renameOrMergePage } from "./graph";
import { ensurePageLoaded, flushAll, pageByName, resetStore, setPageProperty, setRaw } from "./document";
import { loadSingle } from "./document/workingSet";
import { doc } from "./document/model";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost, type FakeDisk } from "./diskHost.test.support";
import { initParser } from "./render/parse";
import { setGraphMeta } from "./graphSession";
import { setToasts, toasts } from "./toasts";
import { aliasDialogRequest, type AliasDialogAnswer } from "./renameAliasDialog";
import { renderEnglish } from "./i18n";
import type { AliasDialogOffer, GraphMeta, PageDto } from "./types";
import type { RenameOffer } from "./ipc.gen";

// The rename helpers (D-20261115-HELP, D-20261116-TAGH): the window performs
// the backend's offered edits as ordinary page edits through the page host's
// guarded save, then the one request; when the request does not happen, the
// edits are put back. Assertions read the fake disk: what reaches the files.

/** Page files on "disk": header line and body, with a revision. */
let files: Map<string, { pre: string | null; body: string; rev: number }>;
let saveFails = false;
/** Runs inside the next file write (then cleared): a graph switch or typing
 *  while a helper's save is in flight. */
let onWrite: (() => void) | null = null;
const dto = (name: string): PageDto | null => {
  const file = files.get(name);
  return file ? { name, kind: "page", title: name, id: `pages/${name}.md`, rev: `r${file.rev}`, pre_block: file.pre,
    blocks: [{ id: `${name}-b`, raw: file.body, collapsed: false, children: [] }], format: "md" } as PageDto : null;
};
const disk: FakeDisk = {
  read: (_key, name) => dto(name),
  write: (_key, page) => {
    const during = onWrite;
    onWrite = null;
    during?.();
    if (saveFails) throw new Error("disk full");
    const file = files.get(page.name)!;
    files.set(page.name, { pre: page.pre_block ?? null, body: page.blocks[0]?.raw ?? "", rev: file.rev + 1 });
    return `r${file.rev + 1}`;
  },
};
const page = (name: string, pre: string | null, body: string) => {
  files.set(name, { pre, body, rev: 1 });
  loadSingle(dto(name)!);
};
/** A page's header as its file has it. */
const header = (name: string) => files.get(name)?.pre ?? null;
const offer = (value: RenameOffer) => vi.spyOn(backend(), "renameOffer").mockResolvedValue(value);
const errors = () => toasts().filter((toast) => toast.kind === "error").map((toast) => renderEnglish(toast.text));

beforeAll(() => initParser());
beforeEach(async () => {
  resetStore();
  files = new Map();
  saveFails = false;
  onWrite = null;
  setGraphMeta({ root: "/g", pages_dir: "pages", journals_dir: "journals", assets_dir: "assets", preferred_format: "md" } as unknown as GraphMeta);
  installDiskHost(await bindTestHost(), disk);
});
afterEach(() => { vi.restoreAllMocks(); resetStore(); setGraphMeta(null); setToasts([]); });

const tagged = { kind: "merge", into: "pages/New.md", name: "New", journal: false, tags: { survivor: "b, c", source: "a, b", united: "b, c, a" } } as const;

it("a merge of two tagged pages names the united tags and writes them before the merge", async () => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  const rename = vi.spyOn(backend(), "renamePage").mockImplementation(async () => {
    // The request sees the helper's edits already made.
    expect(header("New")).toBe("tags:: b, c, a");
    expect(header("Old")).toBeNull();
    return { home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "merged", renamed: [{ from: "Old", to: "New", path: "pages/Old.md" }], touched: [] };
  });
  expect(await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).toBe("merged");
  expect(confirm.mock.calls[0][0]).toContain("the remaining page's tags become: b, c, a");
  expect(rename).toHaveBeenCalledOnce();
});

it("a refused merge puts the tag edits back", async () => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  vi.spyOn(backend(), "renamePage").mockRejectedValue(new Error("disk full"));
  await expect(renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).rejects.toThrow("disk full");
  expect(header("New")).toBe("tags:: b, c");
  expect(header("Old")).toBe("tags:: a, b");
});

it("a busy rewrite leaves no tag edit behind", async () => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  const rename = vi.spyOn(backend(), "renamePage");
  const { tryFreezeGraphRewrite } = await import("./document/graphRewriteState");
  const release = tryFreezeGraphRewrite()!;
  const outcome = await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }));
  release();
  expect(["busy", "cancelled"]).toContain(outcome);
  expect(rename).not.toHaveBeenCalled();
  expect(header("New")).toBe("tags:: b, c");
  expect(header("Old")).toBe("tags:: a, b");
});

it("a page changed since the plan is not edited and nothing is renamed", async () => {
  page("New", "tags:: b, z", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  const rename = vi.spyOn(backend(), "renamePage");
  expect(await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).toBe("cancelled");
  expect(rename).not.toHaveBeenCalled();
  expect(header("New")).toBe("tags:: b, z");
  expect(header("Old")).toBe("tags:: a, b");
  expect(errors().some((text) => text.includes("“New” changed since the rename was planned"))).toBe(true);
});

const dialog = (over: Partial<AliasDialogOffer> = {}): AliasDialogOffer => ({
  kind: "alias",
  reason: { kind: "aliasHeld", alias: "ML", page: "Machine Learning", path: "pages/Machine Learning.md" },
  message: "",
  opens: { name: "Machine Learning", path: "pages/Machine Learning.md", journal: false, aliases: ["AI", "ML"] },
  component: [{ name: "Machine Learning", path: "pages/Machine Learning.md", journal: false, aliases: ["AI", "ML"] }],
  source: { name: "ML notes", path: "pages/ML notes.md", journal: false, aliases: [] },
  merges: [{ into: "pages/Machine Learning.md", name: "Machine Learning", journal: false, tags: null, effect: { pages: ["ML notes", "Machine Learning", "q"], pageCount: 3, retargeted: [] } }],
  mergesRefused: [],
  own: {
    edits: [{ page: "Machine Learning", path: "pages/Machine Learning.md", journal: false, key: "alias", before: "AI, ML", after: "AI" }],
    effect: { pages: ["Machine Learning", "ML notes"], pageCount: 2, retargeted: [{ name: "ML", before: "Machine Learning", after: "ML", pages: ["q"], pageCount: 1 }] },
  },
  ownRefused: null,
  ...over,
});
const answer = async (choice: AliasDialogAnswer) => {
  await vi.waitFor(() => expect(aliasDialogRequest()).not.toBeNull());
  aliasDialogRequest()!.finish(choice);
};

it("use the name for this page removes the alias, then renames to the typed name", async () => {
  page("Machine Learning", "alias:: AI, ML", "- ml body");
  page("ML notes", null, "- notes");
  offer(dialog());
  const confirm = vi.spyOn(backend(), "confirm");
  const rename = vi.spyOn(backend(), "renamePage").mockImplementation(async () => {
    expect(header("Machine Learning")).toBe("alias:: AI");
    return { home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "ML notes", to: "ML", path: "pages/ML notes.md" }], touched: [] };
  });
  const done = renameOrMergePage("ML notes", "ML", pageTarget({ name: "ML notes", pageKind: "page", path: "pages/ML notes.md" }));
  await answer("own");
  expect(await done).toBe("renamed");
  expect(rename).toHaveBeenCalledWith("ML notes", "ML", "rename-page", "pages/ML notes.md", undefined, [], undefined, []);
  // The dialog's button is the decision: no second native question.
  expect(confirm).not.toHaveBeenCalled();
});

it("the dialog's merge is the ordinary merge into the page the name opens, with no second question", async () => {
  offer(dialog());
  const confirm = vi.spyOn(backend(), "confirm");
  const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "merged", renamed: [{ from: "ML notes", to: "Machine Learning", path: "pages/ML notes.md" }], touched: [] });
  const done = renameOrMergePage("ML notes", "ML", pageTarget({ name: "ML notes", pageKind: "page", path: "pages/ML notes.md" }));
  await answer({ merge: "pages/Machine Learning.md" });
  expect(await done).toBe("merged");
  expect(rename).toHaveBeenCalledWith("ML notes", "Machine Learning", "rename-page", "pages/ML notes.md", "pages/Machine Learning.md", [], undefined, []);
  expect(confirm).not.toHaveBeenCalled();
});

it("cancelling the dialog writes nothing", async () => {
  page("Machine Learning", "alias:: AI, ML", "- ml body");
  offer(dialog());
  const rename = vi.spyOn(backend(), "renamePage");
  const done = renameOrMergePage("ML notes", "ML");
  await answer(null);
  expect(await done).toBe("cancelled");
  expect(rename).not.toHaveBeenCalled();
  expect(header("Machine Learning")).toBe("alias:: AI, ML");
});

it("a choice the backend did not offer cannot be answered", async () => {
  offer(dialog({ own: null, ownRefused: { kind: "aliasLine", page: "Machine Learning", path: "pages/Machine Learning.md" } }));
  const rename = vi.spyOn(backend(), "renamePage");
  const done = renameOrMergePage("ML notes", "ML");
  await answer("own");
  expect(aliasDialogRequest()).not.toBeNull();
  aliasDialogRequest()!.finish(null);
  expect(await done).toBe("cancelled");
  expect(rename).not.toHaveBeenCalled();
});

it("a refused rename after the alias edit puts the alias line back", async () => {
  page("Machine Learning", "alias:: AI, ML", "- ml body");
  offer(dialog());
  vi.spyOn(backend(), "renamePage").mockRejectedValue(new Error("refused"));
  const done = renameOrMergePage("ML notes", "ML");
  await answer("own");
  await expect(done).rejects.toThrow("refused");
  expect(header("Machine Learning")).toBe("alias:: AI, ML");
});

it("a helper edit whose save fails is put back and nothing is renamed", async () => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  const rename = vi.spyOn(backend(), "renamePage");
  saveFails = true;
  expect(await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).toBe("cancelled");
  expect(rename).not.toHaveBeenCalled();
  saveFails = false;
  expect(header("New")).toBe("tags:: b, c");
  expect(header("Old")).toBe("tags:: a, b");
  // Every save fails, the put-back's too: the window says it could not save
  // the restored text (finding 5), not that the edit was put back.
  expect(errors().some((text) => text.includes("could not save the restored text"))).toBe(true);
});

it("a helper edit whose save fails is put back, and the put-back saved says so", async () => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  const rename = vi.spyOn(backend(), "renamePage");
  // Only the first helper save fails; the put-back's saves succeed.
  saveFails = true;
  onWrite = () => { onWrite = () => { saveFails = false; }; };
  expect(await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).toBe("cancelled");
  expect(rename).not.toHaveBeenCalled();
  expect(header("New")).toBe("tags:: b, c");
  expect(header("Old")).toBe("tags:: a, b");
  expect(errors().some((text) => text.includes("could not be saved, so it was put back"))).toBe(true);
});

/** The page's header and first block as the window holds them. */
const held = (name: string) => {
  const found = pageByName(name);
  return found ? { pre: found.preBlock ?? null, body: doc.byId[found.roots[0]]?.raw ?? null } : null;
};

it("a graph switch during a helper's save puts nothing into the new graph", async () => {
  page("New", "tags:: b, c", "- OLD GRAPH kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  const rename = vi.spyOn(backend(), "renamePage");
  onWrite = () => {
    // The user switches graphs; the new graph also has a page "New".
    resetStore();
    files = new Map();
    page("New", null, "- NEW GRAPH kept");
    saveFails = true;
  };
  expect(await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).toBe("cancelled");
  saveFails = false;
  expect(rename).not.toHaveBeenCalled();
  expect(held("New")).toEqual({ pre: null, body: "- NEW GRAPH kept" });
  expect(files.get("New")).toMatchObject({ pre: null, body: "- NEW GRAPH kept" });
});

it("typing admitted during the helper's saves survives the put-back", async () => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  vi.spyOn(backend(), "renamePage").mockRejectedValue(new Error("disk full"));
  onWrite = () => setRaw("New-b", "- kept, typed meanwhile");
  await expect(renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).rejects.toThrow("disk full");
  expect(held("New")).toEqual({ pre: "tags:: b, c", body: "- kept, typed meanwhile" });
  expect(header("Old")).toBe("tags:: a, b");
});

it("a property changed while a later page loads is not written over", async () => {
  page("New", "tags:: b, c", "- kept");
  files.set("Old", { pre: "tags:: a, b", body: "- gone", rev: 1 });
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  vi.spyOn(backend(), "getPage").mockImplementation(async () => {
    setPageProperty("New", "tags", "b, z");
    return { ...dto("Old")!, id: "pages/Old.md" };
  });
  const rename = vi.spyOn(backend(), "renamePage");
  expect(await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).toBe("cancelled");
  expect(rename).not.toHaveBeenCalled();
  expect(held("New")?.pre).toBe("tags:: b, z");
  expect(header("Old")).toBe("tags:: a, b");
});

/** Load `count` unrelated pages, as browsing or the request's own loads do:
 *  more than the working set holds (80), so unpinned pages are evicted. */
const browse = (count: number) => {
  for (let i = 0; i < count; i++) {
    files.set(`Filler ${i}`, { pre: null, body: "- filler", rev: 1 });
    ensurePageLoaded(dto(`Filler ${i}`)!);
  }
};

it("eviction during the request does not skip the tag put-back", async () => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  vi.spyOn(backend(), "renamePage").mockImplementation(async () => { browse(90); throw new Error("disk full"); });
  await expect(renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).rejects.toThrow("disk full");
  expect(header("New")).toBe("tags:: b, c");
  expect(header("Old")).toBe("tags:: a, b");
  expect(errors()).toEqual([]);
});

it("eviction during the request does not skip the alias put-back", async () => {
  page("Machine Learning", "alias:: AI, ML", "- ml body");
  page("ML notes", null, "- notes");
  offer(dialog());
  vi.spyOn(backend(), "renamePage").mockImplementation(async () => { browse(90); throw new Error("refused"); });
  const done = renameOrMergePage("ML notes", "ML", pageTarget({ name: "ML notes", pageKind: "page", path: "pages/ML notes.md" }));
  await answer("own");
  await expect(done).rejects.toThrow("refused");
  expect(header("Machine Learning")).toBe("alias:: AI, ML");
  expect(errors()).toEqual([]);
});

it.each([81, 82, 120])("%i declaring pages not loaded are all edited, then renamed", async (count) => {
  const names = Array.from({ length: count }, (_, i) => `Declarer ${i}`);
  for (const name of names) files.set(name, { pre: "alias:: AI, ML", body: "- body", rev: 1 });
  const edits = names.map((page) => ({ page, path: `pages/${page}.md`, journal: false, key: "alias", before: "AI, ML", after: "AI" }));
  offer(dialog({ own: { edits, effect: { pages: names, pageCount: count, retargeted: [] } } }));
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => ({ ...dto(name)!, id: `pages/${name}.md` }));
  const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "ML notes", to: "ML", path: "pages/ML notes.md" }], touched: [] });
  const done = renameOrMergePage("ML notes", "ML", pageTarget({ name: "ML notes", pageKind: "page", path: "pages/ML notes.md" }));
  await answer("own");
  expect(await done).toBe("renamed");
  expect(rename).toHaveBeenCalledOnce();
  expect(errors()).toEqual([]);
  expect(names.filter((name) => header(name) !== "alias:: AI")).toEqual([]);
});

it.each([
  ["a merge", () => vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "merged", renamed: [{ from: "Old", to: "New", path: "pages/Old.md" }], touched: [] }), "merged"],
  ["a refused request", () => vi.spyOn(backend(), "renamePage").mockRejectedValue(new Error("disk full")), "error"],
  ["a page changed since the plan", () => { files.set("New", { pre: "tags:: b, z", body: "- kept", rev: 2 }); ensurePageLoaded(dto("New")!); }, "cancelled"],
] as const)("after %s the helper's pages can be evicted again", async (_, arrange, expected) => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  arrange();
  const outcome = await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" })).catch(() => "error");
  expect(outcome).toBe(expected);
  browse(90);
  expect(pageByName("New")).toBeFalsy();
});

it("a failed put-back after a failed helper save says the edit was not restored", async () => {
  page("New", "tags:: b, c", "- kept");
  page("Old", "tags:: a, b", "- gone");
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  const rename = vi.spyOn(backend(), "renamePage");
  // The first helper save succeeds; the second fails, and so does every save
  // after it (the put-back).
  onWrite = () => { onWrite = () => { saveFails = true; }; };
  expect(await renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).toBe("cancelled");
  expect(rename).not.toHaveBeenCalled();
  expect(errors().some((text) => text.includes("could not save the restored text"))).toBe(true);
  expect(errors().some((text) => text.includes("so it was put back"))).toBe(false);
});

it("after a failed page read the helper's pages can be evicted again", async () => {
  files.set("New", { pre: "tags:: b, c", body: "- kept", rev: 1 });
  ensurePageLoaded(dto("New")!); // loaded, not the feed's page
  files.set("Old", { pre: "tags:: a, b", body: "- gone", rev: 1 });
  offer(tagged);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  vi.spyOn(backend(), "getPage").mockRejectedValue(new Error("io"));
  await expect(renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))).rejects.toThrow("io");
  expect(pageByName("New")).toBeTruthy();
  browse(90);
  expect(pageByName("New")).toBeFalsy();
});

// Review of 8c2bfe7fc, finding 1 (DS-12): while the first helper page saves,
// the user sets a later page's property to the very value the helper offered.
// The later page's check refuses; the put-back covers only the pages the
// helper edited, so the user's value stays and the first page is restored.
// Controls: a different value typed there survives too.
const ownEdits = (first: "Machine Learning" | "Models") => {
  const ml = { page: "Machine Learning", path: "pages/Machine Learning.md", journal: false, key: "alias", before: "AI, ML", after: "AI" };
  const models = { page: "Models", path: "pages/Models.md", journal: false, key: "alias", before: "ML", after: null };
  return dialog({ own: { edits: first === "Models" ? [models, ml] : [ml, models], effect: { pages: ["Machine Learning", "Models", "ML notes"], pageCount: 3, retargeted: [] } } });
};
it.each([
  ...[false, true].flatMap((fails) => [
    [`removing the source's tags line (first save ${fails ? "fails" : "succeeds"})`, "tags", "Old", null, fails],
    [`reducing alias:: AI, ML to AI (first save ${fails ? "fails" : "succeeds"})`, "alias-ml", "Machine Learning", "AI", fails],
    [`removing alias:: ML (first save ${fails ? "fails" : "succeeds"})`, "alias-models", "Models", null, fails],
  ] as const),
  ["control: another tags value (first save succeeds)", "tags", "Old", "z", false],
  ["control: another tags value (first save fails)", "tags", "Old", "z", true],
] as const)("a later page the user changed during the first save keeps the user's value: %s", async (_, shape, later, typed, fails) => {
  const rename = vi.spyOn(backend(), "renamePage");
  let first: string, before: string;
  if (shape === "tags") {
    page("New", "tags:: b, c", "- kept");
    page("Old", "tags:: a, b", "- gone");
    offer(tagged);
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    [first, before] = ["New", "tags:: b, c"];
  } else {
    page("Machine Learning", "alias:: AI, ML", "- ml body");
    page("Models", "alias:: ML", "- models body");
    page("ML notes", null, "- notes");
    offer(ownEdits(shape === "alias-ml" ? "Models" : "Machine Learning"));
    [first, before] = shape === "alias-ml" ? ["Models", "alias:: ML"] : ["Machine Learning", "alias:: AI, ML"];
  }
  const key = shape === "tags" ? "tags" : "alias";
  saveFails = fails;
  // Inside the first page's save: the user edits the later page. A failing
  // first save lets the writes after it succeed.
  onWrite = () => {
    setPageProperty(later, key, typed);
    if (fails) onWrite = () => { saveFails = false; };
  };
  const done = shape === "tags"
    ? renameOrMergePage("Old", "New", pageTarget({ name: "Old", pageKind: "page", path: "pages/Old.md" }))
    : (async () => { const run = renameOrMergePage("ML notes", "ML"); await answer("own"); return run; })();
  expect(await done).toBe("cancelled");
  expect(await flushAll()).toBe(true);
  expect(rename).not.toHaveBeenCalled();
  expect(header(first)).toBe(before);
  expect(header(later) || null).toBe(typed === null ? null : `${key}:: ${typed}`);
});
