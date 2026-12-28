import { flushChangeKeys } from "./changeKeys";
// Family 22 (master 5b3808ce2, d5bb17858, 7b162cb8d): the arrangement page as
// user data. Drives the real entry points against a fake disk behind the
// backend: page reads/writes through the document door, config through
// changeFavorites.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "./graph"; // installs the Favorites page door, as at app start
import { invalidateBinding } from "./binding";
import { backend } from "./interface/backend";
import { installDiskHost } from "./diskHost.test.support";
import { bindTestHost } from "./document/host/wiring.test.support";
import { graphMeta, setGraphMeta } from "./graphSession";
import { applyChangeSummary } from "./changeSummary";
import {
  addFavoriteGroup, deleteFavoriteGroup, favorites, favoritesLayout, moveFavoriteRow,
  renameFavoriteGroup, seedFavorites, setFavoriteRowCollapsed, toggleFavorite,
  favoriteOfDeleted, unfavoriteBlock, favoriteBlock, isFavoriteBlock, favoritesPublished, writeFavoritesToConfig,
} from "./favorites";
import { favoritesAfter } from "./favorites.test.support";
import { ensurePageLoaded, favoritesArrangementBlocks } from "./document";
import { layoutFromBlocks, layoutMembers, layoutToMarkdown } from "./favoritesLayout";
import { renamePageInNavigation } from "./ui";
import { toasts, setToasts } from "./toasts";
import type { BlockDto, Format, GraphMeta, PageRead } from "./types";

type DiskPage = { pre_block: string | null; blocks: BlockDto[]; rev: number; format?: Format };
let disk: Map<string, DiskPage>;
let config: { names: string[]; page: string | null };
let writes: string[];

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
const rowAt = (index: number) => favoritesLayout()[index].row!;
const line = (x: BlockDto, d: number): string => `${"\t".repeat(d)}- ${x.raw}\n${x.children.map((c) => line(c, d + 1)).join("")}`;
const shape = (page: DiskPage) => ({ pre: page.pre_block, text: page.blocks.map((x) => line(x, 0)).join("") });

beforeEach(async () => {
  disk = new Map();
  config = { names: [], page: null };
  writes = [];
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
      const current = disk.get(dto.name);
      const rev = (current?.rev ?? 0) + 1;
      disk.set(dto.name, { pre_block: dto.pre_block, blocks: toDisk(dto.blocks), rev, format: current?.format ?? preferred() });
      writes.push(`page:${dto.name}:${kinds.join(",")}`);
      return String(rev);
    },
  });
  vi.spyOn(api, "changeFavorites").mockImplementation(async (change) => {
    const page = change.kind === "start_page" ? change.page : null;
    const names = change.kind === "copy_page" ? layoutMembers(layoutFromBlocks(favoritesArrangementBlocks(disk.get(config.page!)!.blocks, "md"))).map((f) => f.name) : favoritesAfter(config.names, change);
    config = { names, page: page ?? config.page };
    writes.push(`config:${names.join("|")}:${page ?? "-"}`);
    return names;
  });
  seedFavorites([]);
});
afterEach(() => { vi.restoreAllMocks(); setToasts([]); setGraphMeta(null); });

describe("favorites arrangement page", () => {
  it("GX4: unrelated saves do not read the arrangement; its page key, full and gaps do", async () => {
    applyChangeSummary({ rev: "100000", full: true, pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false });
    flushChangeKeys(true);
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]")], rev: 1 });
    seedFavorites(["A"], "Favs"); await settle();
    const read = vi.mocked(backend().getPage);
    read.mockClear();
    const publish = (rev: string, pages: string[], full = false) => {
      applyChangeSummary({ rev, pages, full, blocks: [], linksTo: [], props: {}, inventoryChanged: false });
      flushChangeKeys(true);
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
    seedFavorites(["A"], "Favorites");
    await settle();
    expect(favoritesLayout()[0].children[0].blockId).toBe(uuid);
    expect(writes).toEqual([]);
    addFavoriteGroup("Home");
    await settle();
    expect(writes.some((w) => w.startsWith("config:"))).toBe(false);
    expect(shape(disk.get("Favorites")!).text).toContain(`((${uuid}))`);
    disk.set("Favorites", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]")], rev: 3 });
    flushChangeKeys(); await settle();
    expect(favoritesLayout().some(node => node.blockId)).toBe(false);
  });
  it("a flat list never grows a page; the first label creates it, its name recorded first, then the page", async () => {
    toggleFavorite("A");
    toggleFavorite("B");
    await settle();
    expect(disk.size).toBe(0);
    expect(writes).toEqual(["config:A:-", "config:A|B:-"]);
    addFavoriteGroup();
    await settle();
    expect(shape(disk.get("Favorites")!)).toEqual({ pre: "tine.favorites:: true", text: "- [[A]]\n- [[B]]\n- New group\n" });
    expect(writes.slice(2)).toEqual(["config:A|B:Favorites", "page:Favorites:create-page"]);
    expect(config).toEqual({ names: ["A", "B"], page: "Favorites" });
  });

  it("nests, renames, collapses and deletes groups; membership is the pre-order projection", async () => {
    toggleFavorite("A");
    toggleFavorite("B");
    addFavoriteGroup("Work");
    await settle();
    moveFavoriteRow(rowAt(0), [2], 0); // A into Work
    await settle();
    expect(md()).toBe("- [[B]]\n- Work\n\t- [[A]]\n");
    expect(favorites().map((f) => f.name)).toEqual(["B", "A"]);
    expect(config.names).toEqual(["A", "B"]); // the page decides; config.edn keeps its list
    addFavoriteGroup("Work");
    renameFavoriteGroup(rowAt(1), "work");
    await settle();
    expect(md()).toBe("- [[B]]\n- work\n\t- [[A]]\n- Work 2\n");
    setFavoriteRowCollapsed(rowAt(1), true);
    await settle();
    expect(disk.get("Favorites")!.blocks[1].raw).toBe("work\ncollapsed:: true");
    seedFavorites(config.names, config.page); // reopen: collapse came back from disk
    await settle();
    expect(favoritesLayout()[1]).toMatchObject({ raw: "work", collapsed: true });
    deleteFavoriteGroup(rowAt(1));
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

  it("opens with the page's rows, config.edn's list set aside, writing nothing", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("Work", [b("[[A]]"), b("[[Gone]]", [b("[[C]]")])])], rev: 3 });
    seedFavorites(["A", "C", "New"], "Favs");
    await settle();
    expect(md()).toBe("- Work\n\t- [[A]]\n\t- [[Gone]]\n\t\t- [[C]]\n");
    expect(writes).toEqual([]);
  });

  it("shows an edit to the page and writes nothing", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("[[B]]")], rev: 1 });
    seedFavorites(["A", "B"], "Favs");
    await settle();
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("Work", [b("[[B]]")]), b("[[D]]")], rev: 2 });
    flushChangeKeys();
    await settle();
    expect(md()).toBe("- Work\n\t- [[B]]\n- [[D]]\n");
    expect(writes).toEqual([]);
    flushChangeKeys(); // an unrelated save: the page is unchanged, nothing happens
    await settle();
    expect(writes).toEqual([]);
  });

  it("the parser decides which bullets are favorites (OG-C5 L12 I-12)", async () => {
    // `[[a]b]]` links page "a]b"; a referenced bullet carries `id::`; an asset
    // link and an Org file link are not pages.
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("[[a]b]]"), b("Work")], rev: 1 });
    seedFavorites(["A", "a]b"], "Favs");
    await settle();
    disk.set("Favs", { pre_block: "tine/favorites:: true", rev: 2, blocks: [
      b("[[A]]"), b("[[a]b]]"), b("Home", [b("[[C]]\nid:: 6679f1c2-0000-4000-8000-000000000002"), b("[[assets/x.pdf]]")]),
    ] });
    flushChangeKeys();
    await settle();
    expect(favorites().map((f) => f.name)).toEqual(["A", "a]b", "C"]);
    expect(writes).toEqual([]);
    disk.set("Org Favs", { pre_block: "#+tine/favorites: true", format: "org", rev: 1,
      blocks: [b("[[D]]"), b("[[file:../pages/e.org]]"), b("[[D][Label]]")] });
    seedFavorites(["D"], "Org Favs");
    await settle();
    expect(md()).toBe("- [[D]]\n- [[file:../pages/e.org]]\n- [[D][Label]]\n");
    expect(favorites().map((f) => f.name)).toEqual(["D"]);
  });

  it("does not overwrite an outside edit it has not seen: it adopts it and rolls the change back", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    seedFavorites(["A"], "Favs");
    await settle();
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Home")], rev: 2 });
    addFavoriteGroup("Mine");
    await settle();
    expect(backend().changeFavorites).not.toHaveBeenCalled();
    expect(backend().pageSubmit).not.toHaveBeenCalled();
    expect(shape(disk.get("Favs")!).text).toBe("- [[A]]\n- Home\n");
    expect(md()).toBe("- [[A]]\n- Home\n");
    expect(toasts().some((t) => t.kind === "error")).toBe(true);
  });

  it("a save stopped after recording the page name leaves config.edn's list in charge; the next grouped edit creates the page there", async () => {
    // What an interrupted first grouped save leaves: the name is recorded, the page was never written.
    config = { names: ["A", "B"], page: "Favorites" };
    seedFavorites(config.names, config.page); // reopen
    await settle();
    expect(md()).toBe("- [[A]]\n- [[B]]\n");
    toggleFavorite("C"); // still config.edn's list: no page is created for a star
    await settle();
    expect(disk.has("Favorites")).toBe(false);
    expect(config).toEqual({ names: ["A", "B", "C"], page: "Favorites" });
    addFavoriteGroup("Work");
    await settle();
    expect(shape(disk.get("Favorites")!).text).toBe("- [[A]]\n- [[B]]\n- [[C]]\n- Work\n");
    expect(disk.has("Favorites 2")).toBe(false);
    expect(toasts()).toEqual([]);
  });

  it("a marked page config.edn does not name is left alone; the first grouped edit takes the next free name", async () => {
    disk.set("Favorites", { pre_block: "tine.favorites:: true", blocks: [b("[[A]]"), b("Kept")], rev: 1 });
    config = { names: ["A"], page: null };
    seedFavorites(["A"]);
    await settle();
    addFavoriteGroup("Work");
    await settle();
    expect(shape(disk.get("Favorites")!).text).toBe("- [[A]]\n- Kept\n");
    expect(config).toEqual({ names: ["A"], page: "Favorites 2" });
    expect(shape(disk.get("Favorites 2")!).text).toBe("- [[A]]\n- Work\n");
    expect(toasts()).toEqual([]);
  });

  it("while the page exists, a star writes only the page and a config.edn change shows nothing new", async () => {
    disk.set("Favs", { pre_block: "tine.favorites:: true", blocks: [b("[[A]]"), b("G")], rev: 1 });
    config = { names: ["A"], page: "Favs" };
    seedFavorites(config.names, config.page);
    await settle();
    toggleFavorite("B");
    await settle();
    expect(writes).toEqual(["page:Favs:replace-page"]);
    expect(config.names).toEqual(["A"]);
    favoritesPublished(["A", "Z"], "Favs"); // an outside edit of :favorites
    await settle();
    expect(md()).toBe("- [[A]]\n- G\n- [[B]]\n");
    expect(writes).toHaveLength(1);
    moveFavoriteRow(rowAt(0), [], 0); // dropped where it was
    await settle();
    expect(writes).toHaveLength(1);
    favoritesPublished(["A"], null); // the setting removed: config.edn's list again
    toggleFavorite("D");
    await settle();
    expect(config.names).toEqual(["A", "D"]);
  });

  it("a star whose save finds the page deleted before Tine noticed, and an export confirmed after Tine saw the page change, write nothing to config.edn", async () => {
    disk.set("Favs", { pre_block: "tine.favorites:: true", blocks: [b("[[A]]")], rev: 1 });
    config = { names: ["A", "C"], page: "Favs" };
    seedFavorites(config.names, config.page);
    await settle();
    disk.delete("Favs"); // not yet noticed
    toggleFavorite("B");
    await settle();
    expect(backend().changeFavorites).not.toHaveBeenCalled();
    expect(backend().pageSubmit).not.toHaveBeenCalled();
    expect(config.names).toEqual(["A", "C"]);
    expect(md()).toBe("- [[A]]\n- [[C]]\n");
    disk.set("Favs", { pre_block: "tine.favorites:: true", blocks: [b("[[A]]"), b("[[B]]")], rev: 1 });
    flushChangeKeys();
    await settle();
    let answer: (ok: boolean) => void = () => {};
    vi.spyOn(backend(), "confirm").mockReturnValueOnce(new Promise((resolve) => { answer = resolve; }));
    const done = writeFavoritesToConfig();
    disk.set("Favs", { pre_block: "tine.favorites:: true", blocks: [b("[[B]]")], rev: 2 });
    flushChangeKeys();
    await settle();
    answer(true);
    await done;
    expect(backend().changeFavorites).not.toHaveBeenCalled();
    expect(backend().pageSubmit).not.toHaveBeenCalled();
    expect(config.names).toEqual(["A", "C"]);
  });

  it("deleting the page returns to config.edn's list", async () => {
    disk.set("Favs", { pre_block: "tine.favorites:: true", blocks: [b("[[A]]"), b("G")], rev: 1 });
    config = { names: ["A", "C"], page: "Favs" };
    seedFavorites(config.names, config.page);
    await settle();
    expect(md()).toBe("- [[A]]\n- G\n");
    disk.delete("Favs");
    flushChangeKeys();
    await settle();
    expect(md()).toBe("- [[A]]\n- [[C]]\n");
    toggleFavorite("B");
    await settle();
    expect(disk.has("Favs")).toBe(false);
    expect(config).toEqual({ names: ["A", "C", "B"], page: "Favs" });
    addFavoriteGroup("H"); // the page again, from that list
    await settle();
    disk.delete("Favs");
    flushChangeKeys();
    await settle();
    expect(md()).toBe("- [[A]]\n- [[C]]\n- [[B]]\n");
  });

  it("Write favorites to config.edn copies the page's page links in order, without groups or block rows", async () => {
    const uuid = "57000000-0000-4000-8000-000000000002";
    disk.set("Favs", { pre_block: "tine.favorites:: true", blocks: [b("Work", [b("[[B]]"), b(`((${uuid}))`)]), b("[[A]]")], rev: 1 });
    config = { names: ["Z"], page: "Favs" };
    seedFavorites(config.names, config.page);
    await settle();
    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValueOnce(false);
    await writeFavoritesToConfig();
    expect(config.names).toEqual(["Z"]);
    confirm.mockResolvedValueOnce(true);
    await writeFavoritesToConfig();
    await settle();
    expect(config).toEqual({ names: ["B", "A"], page: "Favs" });
    expect(shape(disk.get("Favs")!).text).toBe(`- Work\n\t- [[B]]\n\t- ((${uuid}))\n- [[A]]\n`);
    expect(toasts().some((t) => t.kind === "success")).toBe(true);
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
      flushChangeKeys();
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
    expect(config.names).toEqual(["A", "B"]); // the page decides; config.edn keeps the list it was created with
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
    const writes = vi.mocked(backend().changeFavorites).mock.calls.length;
    renamePageInNavigation("Favorites", "Faves");
    favoritesPublished(["A"], "Faves");
    await settle();
    expect(vi.mocked(backend().changeFavorites).mock.calls.length).toBe(writes);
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
    setFavoriteRowCollapsed(rowAt(1), true);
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
  seedFavorites(["A"], "Favs");
  await settle();
  addFavoriteGroup("Home");
  await settle();
  expect(disk.get("Favs")!.pre_block).toBe(pre);
  expect(disk.get("Favs")!.blocks.map((x) => x.raw)).toEqual(["[[A]]", "Work", "Home"]);
});

it("flat queue and config failure preserve the settled list", async () => {
  config.names = ["Café", "B"];
  seedFavorites(config.names);
  vi.mocked(backend().changeFavorites).mockRejectedValueOnce(new Error("refuse"));
  toggleFavorite("One");
  await settle();
  expect(backend().changeFavorites).toHaveBeenCalledTimes(1);
  expect(backend().changeFavorites).toHaveBeenCalledWith({ kind: "add", name: "One" });
  expect(backend().getPage).not.toHaveBeenCalled();
  expect(favorites().map(f => f.name)).toEqual(["Café", "B"]);
  expect(toasts().some(t => t.kind === "error")).toBe(true);
  toggleFavorite("中文");
  toggleFavorite("B");
  await settle();
  expect(config.names).toEqual(["Café", "中文"]);
});
it("same text is a no-op, even on a named page", async () => {
  disk.set("Favs",{pre_block: null, blocks: [b("[[A]]")], rev: 1});
  seedFavorites(["A"],"Favs"); await settle();
  setFavoriteRowCollapsed(rowAt(0), false); await settle();
  expect(backend().changeFavorites).not.toHaveBeenCalled();
  expect(backend().pageSubmit).not.toHaveBeenCalled();
  expect(writes).toEqual([]);
});
it("failed first name write creates nothing", async () => {
  config.names = ["Café", "B"];
  seedFavorites(config.names);
  vi.mocked(backend().changeFavorites).mockRejectedValueOnce(new Error("refuse"));
  addFavoriteGroup("Work"); await settle();
  expect(backend().changeFavorites).toHaveBeenCalledTimes(1);
  expect(backend().changeFavorites).toHaveBeenCalledWith({ kind: "start_page", page: "Favorites" });
  expect(backend().pageSubmit).not.toHaveBeenCalled();
  expect(disk.size).toBe(0);
  expect(md()).toBe("- [[Café]]\n- [[B]]\n");
});
it("drops a deleted page, retaining duplicates and spaces", async () => {
  config.names = ["A", "B", "B", " C "];
  seedFavorites(config.names);
  favoriteOfDeleted("A", "page")();
  await settle();
  expect(backend().getPage).not.toHaveBeenCalled();
  expect(backend().changeFavorites).toHaveBeenCalledWith({ kind: "remove", names: ["A"] });
  expect(config.names).toEqual(["B", "B", " C "]);
});
it("unstar block and promote its child over an empty preamble", async () => {
  const id = "57000000-0000-4000-8000-000000000001";
  disk.set("Favs", { pre_block: "", blocks: [b("((" + id + "))", [b("[[A]]")])], rev: 1 });
  seedFavorites([], "Favs");
  await settle();
  unfavoriteBlock(id);
  await settle();
  expect(backend().changeFavorites).not.toHaveBeenCalled();
  expect(writes.length).toBe(1);
  expect(shape(disk.get("Favs")!)).toEqual({ pre: "", text: "- [[A]]\n" });
});
it("flat projection skips empty targets but keeps duplicates and collapse", async () => {
  seedFavorites(["", "B", "B"]);
  setFavoriteRowCollapsed(rowAt(1), true);
  await settle();
  expect(backend().getPage).not.toHaveBeenCalled();
  expect(backend().changeFavorites).not.toHaveBeenCalled(); // the flat list has nothing to say about collapse
  expect(favoritesLayout()[1].collapsed).toBe(true);
});
it("retires a pending save lookup with its binding", async () => {
  seedFavorites(["A"], "Old");
  await settle();
  let release!: () => void;
  vi.mocked(backend().getPage).mockImplementationOnce(() => new Promise(r => release = () => r(null)));
  addFavoriteGroup("Team");
  await settle();
  expect(backend().getPage).toHaveBeenLastCalledWith("Old", "page");
  invalidateBinding();
  release();
  await settle();
  expect(backend().changeFavorites).not.toHaveBeenCalled();
  expect(backend().pageSubmit).not.toHaveBeenCalled();
  expect(writes).toEqual([]);
});

it("removing :tine/favorites-page during a pending read drops stale page favorites and preserves config.edn on star; restoring unchanged re-shows the page", async () => {
  const edn = (names: string[], page: string | null) =>
    `{:favorites [${names.map((n) => JSON.stringify(n)).join(" ")}]${page ? ` :tine/favorites-page ${JSON.stringify(page)}` : ""}}\n`;
  disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]")], rev: 1 });
  let configEdn = edn(["B"], "Favs");
  vi.mocked(backend().changeFavorites).mockImplementation(async (change) => {
    const names = favoritesAfter(JSON.parse(configEdn.match(/\[.*?\]/)![0].replaceAll('" "', '","')), change);
    config = { names, page: null };
    configEdn = edn(names, null);
    return names;
  });
  const getPage = vi.mocked(backend().getPage);
  const realGetPage = getPage.getMockImplementation()!;
  let releaseRead!: () => void;
  getPage.mockImplementationOnce((...args) => {
    const answer = realGetPage(...args);
    return new Promise((resolve) => { releaseRead = () => resolve(answer); });
  });

  // Pending read of Favs ([[A]]) while config.edn has :favorites ["B"].
  seedFavorites(["B"], "Favs");
  // Remove :tine/favorites-page externally before the read resolves.
  configEdn = edn(["B"], null);
  favoritesPublished(["B"], null);
  releaseRead();
  await settle();
  expect(favorites().map((f) => f.name)).toEqual(["B"]);
  // A subsequent star must update config.edn's ["B"] to ["B" "C"], not ["A" "C"].
  toggleFavorite("C");
  await settle();
  expect(configEdn).toBe('{:favorites ["B" "C"]}\n');
  expect(config).toEqual({ names: ["B", "C"], page: null });

  // Remove-then-restore unchanged: cached pageText must not suppress showing Favs again.
  seedFavorites(["B"], "Favs");
  await settle();
  expect(favorites().map((f) => f.name)).toEqual(["A"]);
  favoritesPublished(["B"], null);
  await settle();
  expect(favorites().map((f) => f.name)).toEqual(["B"]);
  favoritesPublished(["B"], "Favs");
  await settle();
  expect(favorites().map((f) => f.name)).toEqual(["A"]);
});

describe("a favorite another program changed in config.edn since this window read it", () => {
  it("stays when the user stars, unstars or reorders here, and shows", async () => {
    config.names = ["A", "B"];
    seedFavorites(["A", "B"]);
    config.names = ["A", "B", "Outside"]; // not yet noticed
    toggleFavorite("C");
    await settle();
    expect(config.names).toEqual(["A", "B", "Outside", "C"]);
    expect(favorites().map((f) => f.name).sort()).toEqual(["A", "B", "C", "Outside"]);
    config.names = ["A", "B", "C", "Outside", "Later"];
    toggleFavorite("A");
    await settle();
    expect(config.names).toEqual(["B", "C", "Outside", "Later"]);
    config.names = [...config.names, "Last"];
    moveFavoriteRow(rowAt(1), [], 0);
    await settle();
    expect(config.names).toContain("Last");
    expect(favorites().map((f) => f.name)).toContain("Last");
  });
  it("one removed there is not brought back by a star here", async () => {
    config.names = ["A", "B"];
    seedFavorites(["A", "B"]);
    config.names = ["B"];
    toggleFavorite("C");
    await settle();
    expect(config.names).toEqual(["B", "C"]);
    expect(favorites().map((f) => f.name)).toEqual(["B", "C"]);
  });
  it("is on the page the first label creates", async () => {
    config.names = ["A"];
    seedFavorites(["A"]);
    config.names = ["A", "Outside"];
    addFavoriteGroup("Work");
    await settle();
    expect(shape(disk.get("Favorites")!).text).toBe("- [[A]]\n- Work\n- [[Outside]]\n");
    expect(favorites().map((f) => f.name)).toEqual(["A", "Outside"]);
  });

  // Every way the outside edit, the window's changes and their answers can meet.
  const steps = {
    "a star": () => toggleFavorite("B"),
    "two stars": () => { toggleFavorite("B"); toggleFavorite("C"); },
    "a star and an unstar": () => { toggleFavorite("B"); toggleFavorite("A"); },
    "three stars": () => { toggleFavorite("B"); toggleFavorite("C"); toggleFavorite("D"); },
    "a star and a move": () => { toggleFavorite("B"); moveFavoriteRow(rowAt(0), [], 2); },
    "a star and a collapsed row": () => { toggleFavorite("B"); setFavoriteRowCollapsed(rowAt(0), true); },
  };
  const outside = { added: ["Outside", "A", "Z"], removed: ["A"], both: ["Outside", "A"] };
  const refusals = [null, 1, 2];
  it.each(Object.keys(steps).flatMap((step) => Object.keys(outside).flatMap((edit) => [false, true].flatMap((published) =>
    refusals.map((refused) => [step, edit, published, refused] as const)))))(
    "%s, outside %s, published before the answer: %s, refused save: %s: the sidebar lists what config.edn lists, and the first label writes each once",
    async (step, edit, published, refused) => {
      config.names = ["A", "Z"];
      seedFavorites(["A", "Z"]);
      config.names = [...outside[edit as keyof typeof outside]]; // not yet noticed
      const change = vi.mocked(backend().changeFavorites);
      const apply = change.getMockImplementation()!;
      let call = 0;
      change.mockImplementation(async (wanted) => {
        call += 1;
        if (call === 1 && published) favoritesPublished([...config.names], null);
        if (call === refused) throw new Error("refuse");
        return apply(wanted);
      });
      steps[step as keyof typeof steps]();
      await settle();
      // A window whose only save was refused has not been told of the outside edit.
      if (published || call > (refused ?? 0)) expect(favorites().map((f) => f.name)).toEqual(config.names);
      change.mockImplementation(apply);
      const listed = [...config.names];
      addFavoriteGroup("Work");
      await settle();
      if (edit === "added") expect(layoutMembers(layoutFromBlocks(favoritesArrangementBlocks(disk.get("Favorites")!.blocks, "md"))).map((f) => f.name).sort()).toEqual(listed.sort());
    });
  it("stays in view when the page the first label needs cannot be written, and is on it at the next try", async () => {
    config.names = ["A"];
    seedFavorites(["A"]);
    config.names = ["A", "Outside"];
    vi.spyOn(backend(), "pageOpen").mockResolvedValueOnce({ reason: "failed", message: "disk full" });
    addFavoriteGroup("Work");
    await settle();
    expect(disk.size).toBe(0);
    expect(md()).toBe("- [[A]]\n- [[Outside]]\n");
    addFavoriteGroup("Work");
    await settle();
    expect(shape(disk.get("Favorites")!).text).toBe("- [[A]]\n- [[Outside]]\n- Work\n");
  });
});
