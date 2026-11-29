// Family 22 (master 5b3808ce2, d5bb17858, 7b162cb8d): the arrangement page as
// user data. Drives the real entry points against a fake disk behind the
// backend: page reads/writes through the document door, config through
// setFavorites.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "./graph"; // installs the Favorites page door, as at app start
import { backend } from "./backend";
import { installDiskHost } from "./diskHost.test.support";
import { bindTestHost } from "./document/host/wiring.test.support";
import { bumpDataRev, graphMeta, setGraphMeta } from "./graphSession";
import { applyChangeSummary } from "./changeSummary";
import {
  addFavoriteGroup, deleteFavoriteGroup, favorites, favoritesLayout, moveFavoriteRow,
  renameFavoriteGroup, seedFavorites, setFavoriteRowCollapsed, toggleFavorite,
  favoriteBlock, isFavoriteBlock, adoptFavorites,
} from "./favorites";
import { ensurePageLoaded } from "./document";
import { layoutToMarkdown } from "./favoritesLayout";
import { renamePageInNavigation } from "./ui";
import { toasts, setToasts } from "./toasts";
import type { BlockDto, Format, GraphMeta, PageRead } from "./types";
import { applyConfigDerivedState } from "./graph";

type DiskPage = { pre_block: string | null; blocks: BlockDto[]; rev: number; format?: Format };
let disk: Map<string, DiskPage>;
let config: { names: string[]; page: string | null };
let writes: string[];
let failPageWrites = 0;
/** `:favorites ["A" ; a note]`: the store cannot rewrite the vector. */
let commentedVector = false;

const b = (raw: string, children: BlockDto[] = []): BlockDto => ({ id: "", raw, collapsed: false, children });
// The real save path writes raw only; a read derives `collapsed` from the raw.
const toDisk = (bs: BlockDto[]): BlockDto[] => bs.map((x) => ({ ...x, collapsed: false, children: toDisk(x.children) }));
const COLLAPSED: Record<Format, RegExp> = { md: /^collapsed:: true$/m, org: /^:PROPERTIES:\n:collapsed: true\n:END:$/m };
const fromDisk = (bs: BlockDto[], f: Format = "md"): BlockDto[] =>
  bs.map((x) => ({ ...x, collapsed: COLLAPSED[f].test(x.raw), children: fromDisk(x.children, f) }));
// As the store: a new page takes the graph's preferred format (pages/<name>.org in an Org graph).
const preferred = (): Format => graphMeta()?.preferred_format ?? "md";
// A page write is a page-host round trip (open, submit, publication, close), so
// let several task turns pass, not one.
const settle = async () => { for (let turn = 0; turn < 8; turn++) { for (let i = 0; i < 30; i++) await Promise.resolve(); await new Promise((r) => setTimeout(r, 0)); } };
const md = () => layoutToMarkdown(favoritesLayout());
const line = (x: BlockDto, d: number): string => `${"\t".repeat(d)}- ${x.raw}\n${x.children.map((c) => line(c, d + 1)).join("")}`;
const shape = (page: DiskPage) => ({ pre: page.pre_block, text: page.blocks.map((x) => line(x, 0)).join("") });

beforeEach(async () => {
  disk = new Map();
  config = { names: [], page: null };
  writes = [];
  failPageWrites = 0;
  commentedVector = false;
  const api = backend();
  vi.spyOn(api, "getPage").mockImplementation(async (name: string) => {
    const page = disk.get(name);
    return page ? ({ name, kind: "page", title: name, pre_block: page.pre_block, blocks: fromDisk(page.blocks, page.format), rev: String(page.rev), format: page.format ?? "md", id: `pages/${name}.${page.format ?? "md"}` } as PageRead) : null;
  });
  vi.spyOn(api, "resolvePage").mockImplementation(async (name: string) =>
    disk.has(name) ? { kind: "existing", id: `pages/${name}.${disk.get(name)!.format ?? "md"}`, others: [] } : { kind: "absent", id: `pages/${name}.${preferred()}` });
  installDiskHost(await bindTestHost(), {
    read: (_key, name) => {
      const page = disk.get(name);
      // The host parses the file: every block gets its own runtime id.
      let n = 0;
      const ids = (bs: BlockDto[]): BlockDto[] => bs.map((x) => ({ ...x, id: `${name}-${++n}`, children: ids(x.children) }));
      return page ? { name, kind: "page", title: name, pre_block: page.pre_block, blocks: ids(fromDisk(page.blocks, page.format)),
        rev: String(page.rev), format: page.format ?? "md" } : null;
    },
    write: (_key, dto, kinds) => {
      if (failPageWrites > 0) { failPageWrites--; throw new Error("disk full"); }
      const current = disk.get(dto.name);
      const rev = (current?.rev ?? 0) + 1;
      disk.set(dto.name, { pre_block: dto.pre_block, blocks: toDisk(dto.blocks), rev, format: current?.format ?? preferred() });
      writes.push(`page:${dto.name}:${kinds.join(",")}`);
      return String(rev);
    },
  });
  // As the store (config::set_favorites): equal values are not written; a
  // file that no longer holds what the window saw is refused.
  vi.spyOn(api, "setFavorites").mockImplementation(async (names: string[], page: string | null, expected) => {
    const same = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i]);
    if (same(config.names, names) && (page === null || config.page === page)) return { kind: "unchanged" };
    if (!same(config.names, expected.names) || (page !== null && config.page !== expected.page))
      return { kind: "changed" };
    if (commentedVector) throw new Error("config.edn: the setting contains authored trivia; not editing it");
    config = { names: [...names], page: page ?? config.page };
    writes.push(`config:${names.join("|")}:${page ?? "-"}`);
    return { kind: "written" };
  });
  seedFavorites([]);
});
afterEach(() => { vi.restoreAllMocks(); setToasts([]); setGraphMeta(null); });

describe("favorites arrangement page", () => {
  it("GX4: unrelated saves do not read the arrangement; its page key, full and gaps do", async () => {
    applyChangeSummary({ rev: "100000", full: true, pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false });
    bumpDataRev(true);
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]")], rev: 1 });
    seedFavorites(["A"], "Favs"); await settle();
    const read = vi.mocked(backend().getPage);
    read.mockClear();
    const publish = (rev: string, pages: string[], full = false) => {
      applyChangeSummary({ rev, pages, full, blocks: [], linksTo: [], props: {}, inventoryChanged: false });
      bumpDataRev(true);
    };
    publish("100001", ["other"]); await settle();
    expect(read).not.toHaveBeenCalled();
    for (const [rev, full] of [["100002", false], ["100003", true], ["100005", false]] as const) {
      publish(rev, ["favs"], full); await settle();
      expect(read).toHaveBeenCalledWith("Favs", "page"); read.mockClear();
    }
  });
  it("GH #570: favourite action publishes the source ID before the Favorites row through the page host", async () => {
    disk.set("Source", { pre_block: null, blocks: [b("important block")], rev: 1 });
    ensurePageLoaded({ name: "Source", title: "Source", kind: "page", id: "pages/Source.md", rev: "1", format: "md", pre_block: null,
      blocks: [{ ...b("important block"), id: "Source-1" }] });
    await favoriteBlock("Source-1");
    await settle();
    const target = disk.get("Source")!.blocks[0].raw;
    expect(target).toContain("id::");
    const uuid = favoritesLayout()[0].blockId!;
    expect(target).toContain(uuid);
    expect(shape(disk.get("Favorites")!).text).toContain(`((${uuid}))`);
    expect(isFavoriteBlock(uuid)).toBe(true);
    expect(config.names).toEqual([]);
    expect(writes.findIndex(w => w.startsWith("page:Source:"))).toBeLessThan(writes.findIndex(w => w.startsWith("page:Favorites:")));
  });
  it("GH #570: block rows survive reopen and live edits without entering config favorites", async () => {
    const uuid = "57000000-0000-4000-8000-000000000001";
    disk.set("Favorites", { pre_block: "tine/favorites:: true", blocks: [b("Work", [b(`((${uuid}))`), b("[[A]]")])], rev: 1 });
    config = { names: ["A"], page: "Favorites" };
    seedFavorites(["A"], "Favorites");
    await settle();
    expect(favoritesLayout()[0].children[0].blockId).toBe(uuid);
    expect(writes).toEqual([]);
    addFavoriteGroup("Home");
    await settle();
    expect(config.names).toEqual(["A"]);
    expect(shape(disk.get("Favorites")!).text).toContain(`((${uuid}))`);
    disk.set("Favorites", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]")], rev: 3 });
    bumpDataRev(); await settle();
    expect(favoritesLayout().some(node => node.blockId)).toBe(false);
  });
  it("a flat list never grows a page; the first label creates it, page first, then config", async () => {
    toggleFavorite("A");
    toggleFavorite("B");
    await settle();
    expect(disk.size).toBe(0);
    expect(writes).toEqual(["config:A:-", "config:A|B:-"]);
    addFavoriteGroup();
    await settle();
    expect(shape(disk.get("Favorites")!)).toEqual({ pre: "tine.favorites:: true", text: "- [[A]]\n- [[B]]\n- New group\n" });
    expect(writes.slice(2)).toEqual(["page:Favorites:create-page", "config:A|B:Favorites"]);
    expect(config).toEqual({ names: ["A", "B"], page: "Favorites" });
  });

  it("nests, renames, collapses and deletes groups; membership is the pre-order projection", async () => {
    toggleFavorite("A");
    toggleFavorite("B");
    addFavoriteGroup("Work");
    await settle();
    moveFavoriteRow([0], [2], 0); // A into Work
    await settle();
    expect(md()).toBe("- [[B]]\n- Work\n\t- [[A]]\n");
    expect(config.names).toEqual(["B", "A"]);
    addFavoriteGroup("Work");
    renameFavoriteGroup([1], "work");
    await settle();
    expect(md()).toBe("- [[B]]\n- work\n\t- [[A]]\n- Work 2\n");
    setFavoriteRowCollapsed([1], true);
    await settle();
    expect(disk.get("Favorites")!.blocks[1].raw).toBe("work\ncollapsed:: true");
    seedFavorites(config.names, config.page); // reopen: collapse came back from disk
    await settle();
    expect(favoritesLayout()[1]).toMatchObject({ raw: "work", collapsed: true });
    deleteFavoriteGroup([1]);
    await settle();
    expect(md()).toBe("- [[B]]\n- [[A]]\n- Work 2\n");
    expect(favorites().map((f) => f.name)).toEqual(["B", "A"]);
    expect(writes.filter((w) => w.startsWith("page:")).every((w) => w.endsWith(":create-page") || w.endsWith(":replace-page"))).toBe(true);
  });

  it("never writes over a user's own page named Favorites", async () => {
    disk.set("Favorites", { pre_block: null, blocks: [b("my notes")], rev: 1 });
    toggleFavorite("A");
    addFavoriteGroup();
    await settle();
    expect(shape(disk.get("Favorites")!).text).toBe("- my notes\n");
    expect(config.page).toBe("Favorites 2");
    expect(shape(disk.get("Favorites 2")!).text).toBe("- [[A]]\n- New group\n");
  });

  it.each([
    ["md", "```md\ntine/favorites:: true\n```"],
    ["org", "#+BEGIN_SRC\n#+tine/favorites: true\n#+END_SRC"],
  ] as const)("a %s code example cannot claim a user's Favorites page", async (format, pre_block) => {
    disk.set("Favorites", { pre_block, blocks: [b("my notes")], rev: 1, format });
    toggleFavorite("A");
    addFavoriteGroup("Work");
    await settle();
    expect(config.page).toBe("Favorites 2");
    expect(shape(disk.get("Favorites")!)).toEqual({ pre: pre_block, text: "- my notes\n" });
    expect(shape(disk.get("Favorites 2")!).text).toBe("- [[A]]\n- Work\n");
  });

  it("opens with config.edn membership over the page, writing nothing", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("Work", [b("[[A]]"), b("[[Gone]]", [b("[[C]]")])])], rev: 3 });
    seedFavorites(["A", "C", "New"], "Favs");
    await settle();
    expect(md()).toBe("- Work\n\t- [[A]]\n\t- [[C]]\n- [[New]]\n");
    expect(writes).toEqual([]);
  });

  it("adopts an edit to the page as membership, without writing the page back", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("[[B]]")], rev: 1 });
    config = { names: ["A", "B"], page: "Favs" };
    seedFavorites(["A", "B"], "Favs");
    await settle();
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("Work", [b("[[B]]")]), b("[[D]]")], rev: 2 });
    bumpDataRev();
    await settle();
    expect(md()).toBe("- Work\n\t- [[B]]\n- [[D]]\n");
    expect(writes).toEqual(["config:B|D:Favs"]);
    bumpDataRev(); // an unrelated save: the page is unchanged, nothing happens
    await settle();
    expect(writes).toHaveLength(1);
  });

  it("the parser decides which bullets are favorites (OG-C5 L12 I-12)", async () => {
    // `[[a]b]]` links page "a]b"; a referenced bullet carries `id::`; an asset
    // link and an Org file link are not pages.
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("[[a]b]]"), b("Work")], rev: 1 });
    config = { names: ["A", "a]b"], page: "Favs" };
    seedFavorites(["A", "a]b"], "Favs");
    await settle();
    disk.set("Favs", { pre_block: "tine/favorites:: true", rev: 2, blocks: [
      b("[[A]]"), b("[[a]b]]"), b("Home", [b("[[C]]\nid:: 6679f1c2-0000-4000-8000-000000000002"), b("[[assets/x.pdf]]")]),
    ] });
    bumpDataRev();
    await settle();
    expect(favorites().map((f) => f.name)).toEqual(["A", "a]b", "C"]);
    expect(config.names).toEqual(["A", "a]b", "C"]);
    disk.set("Org Favs", { pre_block: "#+tine/favorites: true", format: "org", rev: 1,
      blocks: [b("[[D]]"), b("[[file:../pages/e.org]]"), b("[[D][Label]]")] });
    seedFavorites(["D"], "Org Favs");
    await settle();
    expect(md()).toBe("- [[D]]\n- [[file:../pages/e.org]]\n- [[D][Label]]\n");
    expect(favorites().map((f) => f.name)).toEqual(["D"]);
  });

  it("does not overwrite an outside edit it has not seen: it adopts it and rolls the change back", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    config = { names: ["A"], page: "Favs" };
    seedFavorites(["A"], "Favs");
    await settle();
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Home")], rev: 2 });
    addFavoriteGroup("Mine");
    await settle();
    expect(shape(disk.get("Favs")!).text).toBe("- [[A]]\n- Home\n");
    expect(md()).toBe("- [[A]]\n- Home\n");
    expect(toasts().some((t) => t.kind === "error")).toBe(true);
  });

  it("kill-and-reopen between the page write and the config write: the next edit recovers the orphan instead of overwriting it", async () => {
    toggleFavorite("A");
    toggleFavorite("B");
    await settle();
    vi.spyOn(backend(), "setFavorites").mockRejectedValueOnce(new Error("killed"));
    addFavoriteGroup("Kept"); // page written, then the process dies
    await settle();
    expect(config).toEqual({ names: ["A", "B"], page: null }); // config never saw the page
    expect(shape(disk.get("Favorites")!).text).toBe("- [[A]]\n- [[B]]\n- Kept\n");
    config.names = ["A"]; // meanwhile Logseq unstarred B: config stays authoritative for membership
    seedFavorites(config.names, config.page); // reopen
    await settle();
    expect(md()).toBe("- [[A]]\n");
    setToasts([]);
    addFavoriteGroup("Work"); // a later grouped edit finds the orphan
    await settle();
    await settle();
    expect(toasts().some((t) => t.message.includes("Recovered the Favorites page"))).toBe(true);
    expect(md()).toBe("- [[A]]\n- Kept\n"); // the orphan's arrangement, config's membership
    expect(config).toEqual({ names: ["A"], page: "Favorites" });
    expect(shape(disk.get("Favorites")!).text).toBe("- [[A]]\n- Kept\n");
    expect(disk.has("Favorites 2")).toBe(false);
    addFavoriteGroup("Work"); // repeating the change now lands over the recovered page
    await settle();
    expect(shape(disk.get("Favorites")!).text).toBe("- [[A]]\n- Kept\n- Work\n");
  });

  it("an orphan recovery scheduled in one graph never lands in the next one (OG-C5 L12, I-20)", async () => {
    toggleFavorite("A");
    await settle();
    vi.spyOn(backend(), "setFavorites").mockRejectedValueOnce(new Error("killed"));
    addFavoriteGroup("Kept"); // page written, config never saw it
    await settle();
    seedFavorites(config.names, config.page); // reopen with the orphan on disk
    await settle();
    setToasts([]);
    addFavoriteGroup("Work"); // finds the orphan and schedules its recovery
    for (let i = 0; i < 60 && !toasts().length; i++) await Promise.resolve();
    expect(toasts().some((t) => t.message.includes("Recovered the Favorites page"))).toBe(true);
    // The next graph binds before the scheduled recovery runs.
    disk.set("Other", { pre_block: "tine/favorites:: true", blocks: [b("[[X]]"), b("[[Y]]")], rev: 1 });
    writes = [];
    seedFavorites(["X"], "Other");
    await settle();
    await settle();
    expect(writes).toEqual([]);
    expect(md()).toBe("- [[X]]\n");
  });

  it("an older page read that lands after a newer one is dropped (I-20)", async () => {
    toggleFavorite("A");
    toggleFavorite("B");
    addFavoriteGroup("G");
    await settle();
    const getPage = backend().getPage as unknown as ReturnType<typeof vi.fn>;
    const real = getPage.getMockImplementation()!;
    const held: { resolve: () => void }[] = [];
    getPage.mockImplementation((...args: unknown[]) => {
      const answer = real(...args); // snapshot the disk as of this read
      return new Promise((resolve) => held.push({ resolve: () => resolve(answer) }));
    });
    const edit = (blocks: BlockDto[]) => {
      const page = disk.get("Favorites")!;
      disk.set("Favorites", { ...page, blocks, rev: page.rev + 1 });
      bumpDataRev();
    };
    edit([b("[[A]]"), b("G")]); // outside edit 1: B removed
    await settle();
    edit([b("[[A]]"), b("[[B]]"), b("[[C]]"), b("G")]); // outside edit 2: C added
    await settle();
    expect(held).toHaveLength(2);
    held[1].resolve(); // the newer read lands first
    await settle();
    held[0].resolve(); // then the older one
    await settle();
    getPage.mockImplementation(real);
    await settle();
    expect(favorites().map((f) => f.name)).toEqual(["A", "B", "C"]);
    expect(config.names).toEqual(["A", "B", "C"]);
  });

  it("renaming the arrangement page moves :tine/favorites-page with it", async () => {
    disk.set("Favorites", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("G")], rev: 1 });
    config = { names: ["A"], page: "Favorites" };
    seedFavorites(config.names, config.page);
    await settle();
    disk.set("Faves", disk.get("Favorites")!); // the rename moved the file
    disk.delete("Favorites");
    // The backend's config step moved `:tine/favorites-page` (one answerer,
    // scenario f10); the window adopts its answer and writes nothing.
    config = { names: ["A"], page: "Faves" };
    const writes = vi.mocked(backend().setFavorites).mock.calls.length;
    renamePageInNavigation("Favorites", "Faves");
    adoptFavorites({ names: ["A"], page: "Faves" });
    await settle();
    expect(vi.mocked(backend().setFavorites).mock.calls.length).toBe(writes);
    expect(favorites().map((f) => f.name)).toEqual(["A"]);
    addFavoriteGroup("H");
    await settle();
    expect(disk.has("Favorites")).toBe(false); // not recreated under the old name
    expect(shape(disk.get("Faves")!).text).toBe("- [[A]]\n- G\n- H\n");
  });

  it("keeps a label's raw text verbatim across a later write (I-4)", async () => {
    disk.set("Favorites", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("  Work  ")], rev: 1 });
    config = { names: ["A"], page: "Favorites" };
    seedFavorites(config.names, config.page);
    await settle();
    toggleFavorite("B"); // an unrelated change rewrites the page
    await settle();
    expect(disk.get("Favorites")!.blocks.map((x) => x.raw)).toEqual(["[[A]]", "  Work  ", "[[B]]"]);
  });

  it("in an Org-preferred graph the page is a valid Org page: #+ marker, collapse as a drawer", async () => {
    setGraphMeta({ preferred_format: "org" } as GraphMeta);
    toggleFavorite("A");
    addFavoriteGroup("Work");
    await settle();
    setFavoriteRowCollapsed([1], true);
    await settle();
    const page = disk.get("Favorites")!;
    expect(page.format).toBe("org");
    expect(page.pre_block).toBe("#+tine.favorites: true");
    expect(page.blocks[1].raw).toBe("Work\n:PROPERTIES:\n:collapsed: true\n:END:");
    seedFavorites(config.names, config.page); // reopen: the Org page is recognised, collapse came back
    await settle();
    expect(favoritesLayout()[1]).toMatchObject({ raw: "Work", collapsed: true });
    toggleFavorite("B"); // a later write keeps the page Org, the drawer not doubled
    await settle();
    expect(disk.get("Favorites")!.blocks.map((x) => x.raw)).toEqual(["[[A]]", "Work\n:PROPERTIES:\n:collapsed: true\n:END:", "[[B]]"]);
    expect(toasts()).toEqual([]);
  });
});

it.each(["md", "org"] as const)("arrangement edits preserve the %s page preamble verbatim", async (format) => {
  const pre = format === "md" ? "tine/favorites:: true\nalias:: My links\n\nKEEP THIS NOTE" : "#+tine/favorites: true\n#+alias: My links\n\nKEEP THIS NOTE";
  disk.set("Favs", { pre_block: pre, blocks: [b("[[A]]"), b("Work")], rev: 1, format });
  config = { names: ["A"], page: "Favs" };
  seedFavorites(["A"], "Favs");
  await settle();
  addFavoriteGroup("Home");
  await settle();
  expect(disk.get("Favs")!.pre_block).toBe(pre);
  expect(disk.get("Favs")!.blocks.map((x) => x.raw)).toEqual(["[[A]]", "Work", "Home"]);
});

// A favorites save is written only over what Tine last saw of config.edn; a
// file changed meanwhile refuses it, and the window adopts the file's values.
describe("a favorites save over a config.edn changed meanwhile", () => {
  const errors = () => toasts().filter((t) => t.kind === "error").reduce((n, t) => n + (t.count ?? 1), 0);
  const names = () => favorites().map((f) => f.name);
  const open = async (list: string[], page: string | null = null) => {
    config = { names: [...list], page };
    setGraphMeta({ favorites: [...list], favorites_page: page } as GraphMeta);
    seedFavorites(list, page);
    await settle();
    writes = [];
    setToasts([]);
  };
  // A publication of config.edn as it is now (Logseq, sync, another key).
  const publish = () => applyConfigDerivedState(
    { ...graphMeta()!, favorites: [...config.names], favorites_page: config.page }, graphMeta());
  // Hold the next config save before the store reads the file.
  const holdNextSave = () => {
    const api = vi.mocked(backend().setFavorites);
    const store = api.getMockImplementation()!;
    let release!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    api.mockImplementationOnce(async (...args) => { await gate; return store(...args); });
    return release;
  };

  it.each([
    ["a favorite delivered meanwhile", ["A", "B", "C"], () => toggleFavorite("X")],
    ["a remove that meets an outside remove of another", ["A"], () => toggleFavorite("A")],
    ["an add that meets a reorder", ["B", "A"], () => toggleFavorite("X")],
    ["a move whose resend would bring back a removed favorite", ["A"], () => moveFavoriteRow([1], [], 0)],
  ] as const)("%s is refused with a toast, and the view ends at the file's values", async (_label, file, act) => {
    await open(["A", "B"]);
    config.names = [...file];
    act();
    publish(); // the delivery's publication reaches the window after the action
    await settle();
    expect(config.names).toEqual(file);
    expect(writes).toEqual([]);
    expect(errors()).toBe(1);
    expect(names()).toEqual(file);
  });

  it("a pointer switched meanwhile refuses an arranged save; the view follows the file's page", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    disk.set("Other", { pre_block: "tine/favorites:: true", blocks: [b("Elsewhere"), b("[[A]]")], rev: 1 });
    await open(["A"], "Favs");
    config.page = "Other";
    toggleFavorite("B");
    publish();
    await settle();
    expect(config).toEqual({ names: ["A"], page: "Other" });
    expect(errors()).toBe(1);
    expect(md()).toBe("- Elsewhere\n- [[A]]\n");
  });

  it("unstarring a page whose config spelling differs removes the entry", async () => {
    await open(["café"]);
    toggleFavorite("Café");
    await settle();
    expect(config.names).toEqual([]);
    expect(errors()).toBe(0);
  });

  it("an unstar another writer already made is no write and no toast", async () => {
    await open(["A"]);
    config.names = [];
    toggleFavorite("A");
    await settle();
    expect(writes).toEqual([]);
    expect(errors()).toBe(0);
    expect(names()).toEqual([]);
  });

  it("an unstar over a delivered favorite is refused, and the view shows it", async () => {
    await open(["A"]);
    config.names = ["C"];
    toggleFavorite("A");
    publish();
    await settle();
    expect(config.names).toEqual(["C"]);
    expect(errors()).toBe(1);
    expect(names()).toEqual(["C"]);
  });

  it("a label-only page edit over a commented :favorites saves no config and raises no toast", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    await open(["A"], "Favs");
    commentedVector = true;
    renameFavoriteGroup([1], "Home");
    await settle();
    expect(writes).toEqual(["page:Favs:replace-page"]);
    expect(errors()).toBe(0);
  });

  it("the page's order reaches config when a favorite is added", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[B]]"), b("[[A]]")], rev: 1 });
    await open(["A", "B"], "Favs");
    toggleFavorite("C");
    await settle();
    expect(config.names).toEqual(["B", "A", "C"]);
    expect(errors()).toBe(0);
  });

  it("a repeated favorite keeps the page's first position when a favorite is added", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[B]]"), b("[[A]]"), b("[[B]]")], rev: 1 });
    await open(["B", "A", "B"], "Favs");
    toggleFavorite("C");
    await settle();
    expect(config.names).toEqual(["B", "A", "C"]);
    expect(errors()).toBe(0);
  });

  it("a star whose page write failed is persisted by the next queued save", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    await open(["A"], "Favs");
    failPageWrites = 1;
    toggleFavorite("B");
    renameFavoriteGroup([1], "Home");
    await settle();
    expect(config.names).toEqual(["A", "B"]);
    expect(shape(disk.get("Favs")!).text).toBe("- [[A]]\n- Home\n- [[B]]\n");
  });

  it("an unrelated config publication while saves are queued loses no star", async () => {
    await open(["A"]);
    toggleFavorite("B");
    await settle();
    const release = holdNextSave();
    toggleFavorite("C");
    publish(); // another key changed: config.edn's favorites are still A, B
    toggleFavorite("D");
    release();
    await settle();
    expect(config.names).toEqual(["A", "B", "C", "D"]);
    expect(names()).toEqual(["A", "B", "C", "D"]);
    expect(errors()).toBe(0);
  });

  it("a toggle queued behind a rename's config step is refused, and the rename's move stays", async () => {
    await open(["A", "B"]);
    const release = holdNextSave();
    toggleFavorite("C");
    config.names = ["A", "B2"]; // the rename's config step
    adoptFavorites({ names: ["A", "B2"], page: null });
    release();
    await settle();
    expect(config.names).toEqual(["A", "B2"]);
    expect(names()).toEqual(["A", "B2"]);
    expect(errors()).toBe(1);
  });

  it("saves queued behind a refused one write nothing; the view ends at the file", async () => {
    await open(["A"]);
    config.names = ["A", "Z"];
    toggleFavorite("B");
    toggleFavorite("C");
    toggleFavorite("D");
    publish();
    await settle();
    expect(config.names).toEqual(["A", "Z"]);
    expect(writes).toEqual([]);
    expect(errors()).toBe(3);
    expect(names()).toEqual(["A", "Z"]);
  });

  it("an arrangement pointer removed outside is not written back by the next star", async () => {
    await open(["A"]);
    addFavoriteGroup("G");
    await settle();
    expect(config).toEqual({ names: ["A"], page: "Favorites" });
    config.page = null;
    toggleFavorite("B");
    publish();
    await settle();
    expect(config).toEqual({ names: ["A"], page: null });
    expect(errors()).toBe(1);
    expect(md()).toBe("- [[A]]\n");
  });

  it("an observed pointer removal is adopted, so the next star saves the flat list", async () => {
    await open(["A"]);
    addFavoriteGroup("G");
    await settle();
    config.page = null;
    publish();
    await settle();
    toggleFavorite("B");
    await settle();
    expect(config).toEqual({ names: ["A", "B"], page: null });
    expect(md()).toBe("- [[A]]\n- [[B]]\n");
    expect(errors()).toBe(0);
  });

  it("a refusal's late reply does not undo a newer publication", async () => {
    await open(["A"]);
    const api = vi.mocked(backend().setFavorites);
    const store = api.getMockImplementation()!;
    let reply!: () => void;
    const gate = new Promise<void>((resolve) => { reply = resolve; });
    api.mockImplementationOnce(async (...args) => { const answer = await store(...args); await gate; return answer; });
    config.names = ["A", "C"];
    toggleFavorite("B"); // the store reads A, C and refuses
    await settle();
    config.names = ["A", "D"];
    publish(); // newer than what the refused save read
    reply();
    await settle();
    expect(config.names).toEqual(["A", "D"]);
    expect(names()).toEqual(["A", "D"]);
    expect(errors()).toBe(1);
  });

  it("a delivery restored before the save reads leaves no stale adoption", async () => {
    await open(["A"]);
    const release = holdNextSave();
    toggleFavorite("B");
    config.names = ["A", "C"];
    publish();
    config.names = ["A"];
    publish();
    release();
    await settle();
    expect(config.names).toEqual(["A", "B"]);
    expect(names()).toEqual(["A", "B"]);
    expect(errors()).toBe(0);
  });

  // The new page is still being read: no edit may be checked against it.
  it.each([
    ["renaming the old group", () => renameFavoriteGroup([1], "Office")],
    ["deleting the old group", () => deleteFavoriteGroup([1])],
    ["moving the old group", () => moveFavoriteRow([1], [], 0)],
    ["collapsing the old group", () => setFavoriteRowCollapsed([1], true)],
    ["starring a page", () => toggleFavorite("B")],
  ] as const)("after a pointer switch, %s does not write over the new page", async (_label, act) => {
    disk.set("Old", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    disk.set("New", { pre_block: "tine/favorites:: true", blocks: [b("Home"), b("[[A]]")], rev: 1 });
    await open(["A"], "Old");
    config.page = "New";
    publish();
    act();
    await settle();
    expect(shape(disk.get("New")!).text).toBe("- Home\n- [[A]]\n");
    expect(config).toEqual({ names: ["A"], page: "New" });
    expect(md()).toBe("- Home\n- [[A]]\n");
  });
});
