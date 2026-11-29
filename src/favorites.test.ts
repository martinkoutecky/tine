// Family 22 (master 5b3808ce2, d5bb17858, 7b162cb8d): the arrangement page as
// user data. Drives the real entry points against a fake disk behind the
// backend: page reads/writes through the document door, config through
// setFavorites, on config.edn's text.
//
// A favorites save is decided by the store's decision on that text. Its answers
// are the Rust decision's own, recorded in DECISIONS and checked against it by
// crates/tine-config/tests/favorites_decisions.rs; a save the record lacks fails the
// test. To add one: run this file with BLESS_FAVORITES=1 (it records the
// question), then that Rust test with BLESS_FAVORITES=1 (it answers), then
// this file again.
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { applyConfigDerivedState } from "./graph"; // installs the Favorites page door, as at app start
import { backend } from "./backend";
import { installDiskHost } from "./diskHost.test.support";
import { bindTestHost } from "./document/host/wiring.test.support";
import { bumpDataRev, graphMeta, setGraphMeta } from "./graphSession";
import { applyChangeSummary } from "./changeSummary";
import {
  addFavoriteGroup, deleteFavoriteGroup, favorites, favoritesLayout, moveFavoriteRow,
  renameFavoriteGroup, seedFavorites, setFavoriteRowCollapsed, toggleFavorite,
  favoriteBlock, isFavoriteBlock, adoptRenamedFavorites,
} from "./favorites";
import { ensurePageLoaded } from "./document";
import { layoutToMarkdown } from "./favoritesLayout";
import { renamePageInNavigation } from "./ui";
import { installPageIndex, refreshPageIndex, resetPageIndex } from "./pageIndex";
import { toasts, setToasts } from "./toasts";
import type { BlockDto, Format, GraphMeta, PageRead } from "./types";

type DiskPage = { pre_block: string | null; blocks: BlockDto[]; rev: number; format?: Format };
let disk: Map<string, DiskPage>;
type Values = { names: string[]; page: string | null };
/** What config.edn holds, as the backend publishes it. A test may set it;
 *  the file then holds those values in the plain shape Logseq writes. */
let config: Values;
/** config.edn: its text (null when absent) and what that text holds. */
let file: { text: string | null } & Values;
let writes: string[];
/** Runs as a page write lands, once set. */
let onPageWrite: (() => void) | null = null;

type Answer = { write: string; names: string[]; page: string | null } | { unchanged: true } | { changed: Values } | { invalid: string };
type Decision = { source: string; names: string[]; page: string | null; expected: Values | null; answer: Answer | null };
const DECISIONS = path.resolve(__dirname, "../crates/tine-config/tests/fixtures/favorites-decisions.json");
const decisions = JSON.parse(readFileSync(DECISIONS, "utf8")) as Decision[];
const question = (d: Omit<Decision, "answer">) => JSON.stringify([d.source, d.names, d.page, d.expected]);
const answers = new Map(decisions.map((d) => [question(d), d.answer]));
let unanswered: Decision[] = [];
const blessed: Decision[] = [];
const same = (a: Values, b: Values) => a.page === b.page && a.names.length === b.names.length && a.names.every((n, i) => n === b.names[i]);
const plain = (v: Values) =>
  `{:favorites [${v.names.map((n) => JSON.stringify(n)).join(" ")}]${v.page === null ? "" : ` :tine/favorites-page ${JSON.stringify(v.page)}`}}\n`;
/** Deliver config.edn text that holds `values`, as another writer would. */
const deliver = (text: string | null, { names, page }: Values) => {
  file = { text, names: [...names], page };
  config = { names: [...names], page };
};
/** Open a graph whose config.edn holds `names` and `page`. */
const open = (names: string[], page: string | null = null) => {
  deliver(plain({ names, page }), { names, page });
  seedFavorites(names, page);
};
/** config.edn's publication reaching the window, as graph.ts applies it. */
const publish = () => {
  const previous = graphMeta() ?? ({ favorites: [], favorites_page: null } as unknown as GraphMeta);
  applyConfigDerivedState({ ...previous, favorites: [...config.names], favorites_page: config.page }, previous);
};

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
  deliver(null, { names: [], page: null });
  writes = [];
  onPageWrite = null;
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
      onPageWrite?.();
      const current = disk.get(dto.name);
      const rev = (current?.rev ?? 0) + 1;
      disk.set(dto.name, { pre_block: dto.pre_block, blocks: toDisk(dto.blocks), rev, format: current?.format ?? preferred() });
      writes.push(`page:${dto.name}:${kinds.join(",")}`);
      return String(rev);
    },
  });
  vi.spyOn(api, "setFavorites").mockImplementation(async (names, page, expected) => {
    if (!same(config, file)) deliver(plain(config), config);
    const ask = { source: file.text ?? "{}\n", names: [...names], page, expected };
    const answer = answers.get(question(ask));
    if (!answer) {
      unanswered.push({ ...ask, answer: null });
      throw new Error("no recorded decision for this save");
    }
    if ("invalid" in answer) throw new Error(answer.invalid);
    if ("changed" in answer) return answer.changed;
    if ("write" in answer) {
      deliver(answer.write, answer);
      writes.push(`config:${names.join("|")}:${page ?? "-"}`);
    }
    return null;
  });
  seedFavorites([]);
});
afterEach(() => {
  vi.restoreAllMocks(); setToasts([]); setGraphMeta(null);
  const missed = unanswered;
  unanswered = [];
  if (process.env.BLESS_FAVORITES) blessed.push(...missed);
  else expect(missed, "saves with no recorded decision; see the header").toEqual([]);
});
afterAll(() => {
  const fresh = blessed.filter((d, i) => !answers.has(question(d)) && blessed.findIndex((e) => question(e) === question(d)) === i);
  if (fresh.length) writeFileSync(DECISIONS, JSON.stringify([...decisions, ...fresh], null, 2) + "\n");
});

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
    open(["A"], "Favorites");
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
    open(["A", "B"], "Favs");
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
    open(["A", "a]b"], "Favs");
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
    open(["A"], "Favs");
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
    adoptRenamedFavorites({ names: ["A"], page: "Faves" });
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
  seedFavorites(["A"], "Favs");
  await settle();
  addFavoriteGroup("Home");
  await settle();
  expect(disk.get("Favs")!.pre_block).toBe(pre);
  expect(disk.get("Favs")!.blocks.map((x) => x.raw)).toEqual(["[[A]]", "Work", "Home"]);
});

describe("a favorites save over a config.edn changed meanwhile", () => {
  const names = () => favorites().map((f) => f.name);
  const errors = () => toasts().filter((t) => t.kind === "error").length;
  const flat = (list: string[]) => ({ names: list, page: null });
  /** The next save waits, before the store reads config.edn, until released. */
  /** The next save is decided at once, on the file as it is now; its reply
   *  (or `fail` instead) waits until released. */
  const holdReply = (fail?: Error) => {
    const api = vi.mocked(backend().setFavorites);
    const store = api.getMockImplementation()!;
    let release!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    api.mockImplementationOnce(async (...args) => {
      const reply = fail ? null : store(...args);
      reply?.catch(() => {});
      await gate;
      if (fail) throw fail;
      return reply;
    });
    return release;
  };
  const holdNextSave = () => {
    const api = vi.mocked(backend().setFavorites);
    const store = api.getMockImplementation()!;
    let release!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    api.mockImplementationOnce(async (...args) => { await gate; return store(...args); });
    return release;
  };

  it.each([
    ["adding B over a delivered C", ["A"], ["A", "C"], () => toggleFavorite("B")],
    ["removing A while D was removed", ["A", "D"], ["A"], () => toggleFavorite("A")],
    ["adding B over a delivered reorder", ["A", "D"], ["D", "A"], () => toggleFavorite("B")],
  ] as const)("%s is refused and the window shows the file's list", async (_label, start, delivered, act) => {
    open([...start]);
    await settle();
    deliver(plain(flat([...delivered])), flat([...delivered])); // not yet published
    act();
    await settle();
    expect(config.names).toEqual(delivered);
    expect(writes).toEqual([]);
    expect(names()).toEqual(delivered);
    expect(errors()).toBe(1);
  });

  it("an edit from the old arrangement is refused after an unseen pointer switch", async () => {
    disk.set("Old", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    open(["A"], "Old");
    await settle();
    deliver(plain({ names: ["A"], page: "New" }), { names: ["A"], page: "New" });
    renameFavoriteGroup([1], "Office");
    await settle();
    expect(config).toEqual({ names: ["A"], page: "New" });
    expect(writes.filter((w) => w.startsWith("config:"))).toEqual([]);
    expect(errors()).toBe(1);
  });

  it("a pointer switch published during the page write refuses the config write", async () => {
    disk.set("Old", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    open(["A"], "Old");
    await settle();
    onPageWrite = () => {
      onPageWrite = null;
      deliver(plain({ names: ["A"], page: "New" }), { names: ["A"], page: "New" });
      publish();
    };
    renameFavoriteGroup([1], "Office");
    await settle();
    expect(config).toEqual({ names: ["A"], page: "New" });
    expect(writes.filter((w) => w.startsWith("config:"))).toEqual([]);
    expect(errors()).toBe(1);
  });

  it("a save after a failed one is checked against the list the failed one was made on", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("Work")], rev: 1 });
    open(["A"], "Favs");
    await settle();
    vi.mocked(backend().getPage).mockRejectedValueOnce(new Error("unreadable"));
    toggleFavorite("B"); // its save fails at the page
    renameFavoriteGroup([1], "Office"); // made on the list with B
    await settle();
    expect(config.names).toEqual(["A"]);
    expect(names()).toEqual(["A"]);
    expect(errors()).toBe(1);
  });

  it("a pointer removed elsewhere and skipped by the publication is not written back", async () => {
    setGraphMeta({ favorites: ["A"], favorites_page: null } as unknown as GraphMeta);
    open(["A"]);
    await settle();
    addFavoriteGroup("Work");
    await settle();
    expect(config).toEqual({ names: ["A"], page: "Favorites" });
    deliver(plain(flat(["A"])), flat(["A"]));
    publish(); // equal to the meta the window last saw, so it is not applied
    renameFavoriteGroup([1], "Office");
    await settle();
    expect(config).toEqual(flat(["A"]));
    expect(errors()).toBe(1);
  });

  it("a reseed while a save is queued does not let a later save drop the queued favorite", async () => {
    open(["A"]);
    await settle();
    toggleFavorite("B");
    await settle();
    const release = holdNextSave();
    toggleFavorite("C"); // held
    publish(); // config.edn changed elsewhere: the window is shown A, B
    toggleFavorite("D");
    release();
    await settle();
    expect(config.names).toEqual(["A", "B", "C"]);
    expect(names()).toEqual(["A", "B", "C"]);
    expect(errors()).toBe(1);
  });

  it("a toggle queued before a rename's config step does not restore the old name", async () => {
    open(["A", "X"]);
    await settle();
    const release = holdNextSave();
    toggleFavorite("B");
    deliver(plain(flat(["A", "Y"])), flat(["A", "Y"])); // the rename's config step
    adoptRenamedFavorites(flat(["A", "Y"]));
    release();
    await settle();
    expect(config.names).toEqual(["A", "Y"]);
    expect(names()).toEqual(["A", "Y"]);
    expect(errors()).toBe(1);
  });

  it("three stars queued over an unseen delivery are all refused", async () => {
    open(["A"]);
    await settle();
    deliver(plain(flat(["A", "C"])), flat(["A", "C"]));
    toggleFavorite("B");
    toggleFavorite("D");
    toggleFavorite("E");
    await settle();
    expect(config.names).toEqual(["A", "C"]);
    expect(writes).toEqual([]);
    expect(names()).toEqual(["A", "C"]);
    expect(errors()).toBe(1);
  });

  it.each([
    ["[]", "{:favorites []}\n"],
    ["nil", "{:favorites nil}\n"],
    ["a missing key", "{:x 1}\n"],
    ["a missing file", null],
  ] as const)("unstarring A after the file dropped it as %s writes nothing", async (_label, text) => {
    open(["A"]);
    await settle();
    deliver(text, flat([]));
    toggleFavorite("A");
    await settle();
    expect(file.text).toBe(text);
    expect(writes).toEqual([]);
    expect(errors()).toBe(0);
    expect(names()).toEqual([]);
  });

  it("a delivered vector holding a comment is not written over", async () => {
    const text = "{:favorites [\"C\" ; kept\n]}\n";
    open(["A"]);
    await settle();
    deliver(text, flat(["C"]));
    toggleFavorite("B");
    await settle();
    expect(file.text).toBe(text);
    expect(errors()).toBe(1);
    publish();
    await settle();
    expect(names()).toEqual(["C"]);
  });

  it("unstarring removes the stored spelling or alias", async () => {
    vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", entries: [
      { key: "alpha", name: "Alpha", is_journal: false, day: null, target: { kind: "existing", id: "pages/Alpha.md", others: [] } },
      { key: "al", name: "Al", is_journal: false, day: null, target: { kind: "alias", owners: ["pages/Alpha.md"] }, link: { name: "Alpha", kind: "page" } },
    ] } as never);
    installPageIndex();
    resetPageIndex();
    await refreshPageIndex();
    open(["Al", "Café"]);
    await settle();
    toggleFavorite("Alpha");
    toggleFavorite("café");
    await settle();
    expect(config.names).toEqual([]);
    expect(errors()).toBe(0);
    resetPageIndex();
  });

  it("unstarring over a delivered vector holding a comment rolls back without adopting", async () => {
    const text = "{:favorites [\"C\" ; kept\n]}\n";
    open(["A"]);
    await settle();
    deliver(text, flat(["C"]));
    toggleFavorite("A");
    await settle();
    expect(file.text).toBe(text);
    expect(names()).toEqual(["A"]);
    expect(errors()).toBe(1);
  });

  it("a star made on the adopted rename list is saved over it", async () => {
    open(["A", "X"]);
    await settle();
    deliver(plain(flat(["A", "Y"])), flat(["A", "Y"])); // the rename's config step
    adoptRenamedFavorites(flat(["A", "Y"]));
    toggleFavorite("B");
    await settle();
    expect(config.names).toEqual(["A", "Y", "B"]);
    expect(names()).toEqual(["A", "Y", "B"]);
    expect(errors()).toBe(0);
  });

  it("a refusal older than a publication the window showed since shows nothing", async () => {
    open(["A"]);
    await settle();
    deliver(plain({ names: ["A", "C"], page: "Favs" }), { names: ["A", "C"], page: "Favs" });
    const release = holdReply();
    toggleFavorite("B"); // decided against A, C and Favs; the reply waits
    await settle();
    disk.set("Other", { pre_block: "tine/favorites:: true", blocks: [b("[[A]]"), b("[[D]]")], rev: 1 });
    deliver(plain({ names: ["A", "D"], page: "Other" }), { names: ["A", "D"], page: "Other" });
    publish();
    await settle();
    const favs: DiskPage = { pre_block: null, blocks: [b("[[B]]")], rev: 1 };
    disk.set("Favs", favs);
    release();
    await settle();
    expect(names()).toEqual(["A", "D"]);
    toggleFavorite("E");
    await settle();
    expect(disk.get("Favs")).toBe(favs);
    expect(config).toEqual({ names: ["A", "D", "E"], page: "Other" });
  });

  describe("a reply that settles after a graph switch", () => {
    let binding = 1;
    beforeEach(() => {
      binding = 1;
      vi.spyOn(backend(), "graphBindingGeneration").mockImplementation(() => binding);
    });
    /** Open a graph in a new binding, as graph.ts does: its own pages and config.edn. */
    const switchTo = (root: string, values: Values, pages: [string, DiskPage][] = []) => {
      binding += 1;
      disk = new Map(pages);
      deliver(plain(values), values);
      applyConfigDerivedState({ ...graphMeta(), root, favorites: [...values.names], favorites_page: values.page } as GraphMeta, null);
    };
    const marked = (...rows: string[]): DiskPage => ({ pre_block: "tine/favorites:: true", blocks: rows.map((r) => b(r)), rev: 1 });
    const favs: DiskPage = { pre_block: null, blocks: [b("[[B]]")], rev: 1 }; // an ordinary page in Two
    const two = () => switchTo("Two", { names: ["X"], page: "Other" }, [["Favs", favs], ["Other", marked("[[X]]")]]);
    /** In One: a refused star, then a second star whose reply is held. */
    const refusedThenHeld = async (fail?: Error) => {
      switchTo("One", flat(["A"]));
      await settle();
      deliver(plain({ names: ["A", "C"], page: "Favs" }), { names: ["A", "C"], page: "Favs" });
      const first = holdReply();
      const second = holdReply(fail);
      toggleFavorite("B");
      toggleFavorite("D");
      first();
      await settle();
      expect(errors()).toBe(1);
      return second;
    };

    it("shows the new graph's own list and writes nothing to its pages", async () => {
      const second = await refusedThenHeld();
      two();
      await settle();
      second();
      await settle();
      expect(names()).toEqual(["X"]);
      toggleFavorite("E");
      await settle();
      expect(disk.get("Favs")).toBe(favs);
      expect(config).toEqual({ names: ["X", "E"], page: "Other" });
    });

    it("adopts nothing once the first graph is open again in a new binding", async () => {
      const second = await refusedThenHeld();
      two();
      await settle();
      switchTo("One", flat(["A", "C", "F"]));
      await settle();
      second();
      await settle();
      expect(names()).toEqual(["A", "C", "F"]);
    });

    it("a failure rolls nothing back into the new graph and toasts", async () => {
      const second = await refusedThenHeld(new Error("config.edn: refused"));
      two();
      await settle();
      second();
      await settle();
      expect(names()).toEqual(["X"]);
      expect(toasts().filter((t) => t.kind === "error").map((t) => t.count ?? 1)).toEqual([2]); // the same toast, twice
    });

    it("a success leaves the new graph's config pointer as it knows it", async () => {
      switchTo("One", flat(["A"]));
      await settle();
      const api = vi.mocked(backend().setFavorites);
      const store = api.getMockImplementation()!;
      api.mockImplementationOnce((...args) => {
        const reply = store(...args);
        // After the reply's ownership is checked, before the save continues.
        void reply.then(() => Promise.resolve().then(() => switchTo("Two", flat(["X"]))));
        return reply;
      });
      addFavoriteGroup("Work"); // One's save names the new page "Favorites"
      await settle();
      expect(graphMeta()?.root).toBe("Two");
      addFavoriteGroup("Home"); // Two's first page, also "Favorites"
      await settle();
      expect(config).toEqual({ names: ["X"], page: "Favorites" });
      expect(errors()).toBe(0);
    });

    it("a failure keeps the page base the new graph's read set", async () => {
      switchTo("One", { names: ["A"], page: "Favs" }, [["Favs", marked("[[A]]")]]);
      await settle();
      const release = holdReply(new Error("ipc failed"));
      addFavoriteGroup("Work"); // the page is written, the config reply held
      await settle();
      switchTo("Two", { names: ["X"], page: "Other" }, [["Other", marked("[[X]]")]]);
      await settle();
      release();
      await settle();
      expect(errors()).toBe(1);
      addFavoriteGroup("Home");
      await settle();
      expect(disk.get("Other")!.blocks.map((x) => x.raw)).toEqual(["[[X]]", "Home"]);
      expect(config).toEqual({ names: ["X"], page: "Other" });
      expect(errors()).toBe(1);
    });
  });

  it("an arranged save keeps the page's order and one entry per page", async () => {
    disk.set("Favs", { pre_block: "tine/favorites:: true", blocks: [b("[[B]]"), b("[[A]]")], rev: 1 });
    open(["A", "B", "A"], "Favs");
    await settle();
    addFavoriteGroup("Work");
    await settle();
    expect(config).toEqual({ names: ["B", "A"], page: "Favs" });
    expect(errors()).toBe(0);
  });
});
