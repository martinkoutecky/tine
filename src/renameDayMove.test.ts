import { fromRow } from "./names";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { renameOrMergePage } from "./graph";
import { ensurePageLoaded, flushAll, loadFeed, moveDayBlocks, loadedPage, resetStore, setPageProperty } from "./document";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { initParser } from "./text/parse";
import { setGraphMeta } from "./graphSession";
import { renderEnglish } from "./i18n";
import { renameHelperRequest } from "./renameHelperDialogs";
import { setToasts, toasts } from "./toasts";
import type { BlockDto, ContestedOffer, DayMoveOffer, GraphMeta, PageDto, PageRead } from "./types";
import type { RenameOffer } from "./interface/ipc.gen";

// The day move and the contested-name helper (D-20261111-CMDF, -MA, -MOA,
// D-20261019-M2(6), D-20261115-HELP), driven through the rename the window
// performs (`renameOrMergePage`), with the page host over a fake disk:
// assertions read the files, what the user would find on disk.

const DAY = "Nov 18th, 2026";
const DAY_FILE = "journals/2026_11_18.md";
let serial = 0;
const block = (raw: string): BlockDto => ({ id: `dm-${++serial}`, raw, collapsed: false, children: [] });
const page = (name: string, path: string, blocks: BlockDto[], pre_block: string | null = null): PageRead => ({
  name, title: name, kind: path.startsWith("journals/") ? "journal" : "page", id: path, rev: `initial-${name}`, pre_block, blocks,
  format: path.endsWith(".org") ? "org" : "md",
});

let files: Map<string, PageDto>;
let writes: string[];
let saveFails = false;
async function bindDisk(pages: PageRead[]) {
  files = new Map(pages.map((p) => [p.id, structuredClone(p)]));
  writes = [];
  saveFails = false;
  let n = 0;
  return installDiskHost(await bindTestHost(), {
    read: (key) => files.get(key) ?? null,
    write: (key, dto) => {
      if (saveFails) throw new Error("disk full");
      writes.push(key);
      const rev = `w${++n}`;
      files.set(key, { ...structuredClone(dto), rev });
      return rev;
    },
  });
}
const saved = (path: string) => files.get(path)?.blocks.map((b) => b.raw) ?? null;
const header = (path: string) => files.get(path)?.pre_block ?? null;
/** The file's text as the user reads it: its preamble, then every block's text in outline order. */
const text = (path: string): string => {
  const raws = (blocks: BlockDto[]): string[] => blocks.flatMap((b) => [b.raw, ...raws(b.children)]);
  const file = files.get(path);
  return file ? [file.pre_block ?? "", ...raws(file.blocks)].join("\n") : "";
};
const errors = () => toasts().filter((t) => t.kind === "error").map((t) => renderEnglish(t.text));
const dayPage = (pre: string | null = "alias:: Launch day") => page(DAY, DAY_FILE, [block("day note"), block("TODO call")], pre);
const dayMove = (over: Partial<DayMoveOffer> = {}): DayMoveOffer => ({
  kind: "dayMove", reason: { kind: "day", name: DAY }, message: "",
  day: { name: DAY, path: DAY_FILE, journal: true, aliases: ["Launch day"] },
  name: "Trip", journal: false, into: null, path: "pages/Trip.md", references: ["diary"], referenceCount: 1, release: null, retargeted: null,
  ...over,
});
const offer = (...values: RenameOffer[]) => {
  const spy = vi.spyOn(backend(), "renameOffer");
  for (const value of values) spy.mockResolvedValueOnce(value);
  return spy;
};
/** Files that do not exist yet: the name is free and its file would be `pages/<name>.<ext>`. */
const absent = (ext = "md") => {
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => {
    const found = [...files.entries()].find(([, p]) => p.name === name);
    return found ? { ...structuredClone(found[1]), id: found[0] } : null;
  });
  vi.spyOn(backend(), "resolvePage").mockImplementation(async (name) => {
    const found = [...files.entries()].find(([, p]) => p.name === name);
    return found ? { kind: "existing", id: found[0], others: [] } : { kind: "absent", id: `pages/${name}.${ext}` };
  });
};
const answer = async (value: true | string | null) => {
  await vi.waitFor(() => expect(renameHelperRequest()).not.toBeNull());
  const request = renameHelperRequest()!;
  (request.finish as (answer: typeof value) => void)(value);
};
const target = { name: DAY, pageKind: "journal" as const, path: DAY_FILE };

beforeAll(() => initParser());
beforeEach(() => {
  serial = 0;
  resetStore();
  setToasts([]);
  setGraphMeta({ root: "/g", pages_dir: "pages", journals_dir: "journals", assets_dir: "assets", preferred_format: "md" } as unknown as GraphMeta);
});
afterEach(() => { vi.restoreAllMocks(); resetStore(); setGraphMeta(null); setToasts([]); });

describe("renaming a day moves its notes to a page", () => {
  it("to a new page: the page holds the notes, the day keeps its header and one Moved to block", async () => {
    const day = dayPage();
    loadFeed([day]);
    await bindDisk([day]);
    absent();
    offer(dayMove());
    const done = renameOrMergePage(DAY, "Trip", target);
    await answer(true);
    expect(await done).toEqual({ moved: "Trip", kind: "page", path: "pages/Trip.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Trip.md")).toEqual(["day note", "TODO call"]);
    expect(saved(DAY_FILE)).toEqual(["Moved to [[Trip]]"]);
    expect(header(DAY_FILE)).toBe("alias:: Launch day");
    expect(errors()).toEqual([]);
  });

  it("into an existing page: the notes follow that page's own blocks", async () => {
    const day = dayPage(null), trip = page("Trip", "pages/Trip.md", [block("trip plan")]);
    loadFeed([day, trip]);
    await bindDisk([day, trip]);
    absent();
    offer(dayMove({ into: { name: "Trip", path: "pages/Trip.md", journal: false, aliases: [] }, day: { name: DAY, path: DAY_FILE, journal: true, aliases: [] } }));
    const done = renameOrMergePage(DAY, "trip", target);
    await answer(true);
    expect(await done).toEqual({ moved: "Trip", kind: "page", path: "pages/Trip.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Trip.md")).toEqual(["trip plan", "day note", "TODO call"]);
    expect(saved(DAY_FILE)).toEqual(["Moved to [[Trip]]"]);
  });

  it("cancelling writes nothing", async () => {
    const day = dayPage();
    loadFeed([day]);
    await bindDisk([day]);
    absent();
    offer(dayMove());
    const done = renameOrMergePage(DAY, "Trip", target);
    await answer(null);
    expect(await done).toBe("cancelled");
    expect(await flushAll()).toBe(true);
    expect(writes).toEqual([]);
  });

  it("a move the host refuses leaves both pages as they were and says so", async () => {
    const day = dayPage();
    loadFeed([day]);
    const spies = await bindDisk([day]);
    absent();
    spies.move.mockResolvedValueOnce({ reason: "failed", message: "host stopped" });
    offer(dayMove());
    const done = renameOrMergePage(DAY, "Trip", target);
    await answer(true);
    expect(await done).toBe("cancelled");
    expect(await flushAll()).toBe(true);
    expect(saved(DAY_FILE)).toEqual(["day note", "TODO call"]);
    expect(saved("pages/Trip.md")).toBeNull();
    expect(errors().length).toBeGreaterThan(0);
    expect(toasts().filter((t) => renderEnglish(t.text).startsWith("Moved the notes"))).toEqual([]);
  });

  it("to the day's own alias: the alias is released for the move and is back on the day after it", async () => {
    const day = dayPage("alias:: Launch day");
    loadFeed([day]);
    await bindDisk([day]);
    absent();
    const release = { page: DAY, path: DAY_FILE, journal: true, key: "alias", before: "Launch day", after: null };
    offer(dayMove({ name: "Launch day", release }));
    const done = renameOrMergePage(DAY, "Launch day", target);
    await answer(true);
    expect(await done).toEqual({ moved: "Launch day", kind: "page", path: "pages/Launch day.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Launch day.md")).toEqual(["day note", "TODO call"]);
    expect(saved(DAY_FILE)).toEqual(["Moved to [[Launch day]]"]);
    expect(header(DAY_FILE)).toBe("alias:: Launch day");
  });

  it("to the day's own alias, a refused move puts the alias line back", async () => {
    const day = dayPage("alias:: Launch day");
    loadFeed([day]);
    const spies = await bindDisk([day]);
    absent();
    spies.move.mockResolvedValueOnce({ reason: "failed", message: "host stopped" });
    const release = { page: DAY, path: DAY_FILE, journal: true, key: "alias", before: "Launch day", after: null };
    offer(dayMove({ name: "Launch day", release }));
    const done = renameOrMergePage(DAY, "Launch day", target);
    await answer(true);
    expect(await done).toBe("cancelled");
    expect(await flushAll()).toBe(true);
    expect(header(DAY_FILE)).toBe("alias:: Launch day");
    expect(saved(DAY_FILE)).toEqual(["day note", "TODO call"]);
    expect(saved("pages/Launch day.md")).toBeNull();
  });

  it("a receiver publication refusal leaves the accepted move in place", async () => {
    const day = dayPage();
    loadFeed([day]);
    const spies = await bindDisk([day]);
    absent();
    const path = "pages/Launch day.md";
    const release = { page: DAY, path: DAY_FILE, journal: true, key: "alias", before: "Launch day", after: null };
    offer(dayMove({ name: "Launch day", path, release }));
    const wait = spies.wait.getMockImplementation()!;
    spies.wait.mockImplementation(async (...args) =>
      args[1].some(({ key }) => key === path) ? { refused: [path] } : wait(...args));
    const done = renameOrMergePage(DAY, "Launch day", target);
    await answer(true);
    expect(await done).toBe("cancelled");
    expect(spies.move).toHaveBeenCalledOnce();
    expect(spies.submit).toHaveBeenCalledOnce();
    expect(saved(path)).toEqual(["day note", "TODO call"]);
    expect(saved(DAY_FILE)).toEqual(["Moved to [[Launch day]]"]);
    expect(header(DAY_FILE)).toBe("alias:: Launch day");
  });

  /** Load `count` unrelated pages, as browsing does: more than the working
   *  set holds (80), so unpinned pages are evicted. */
  const browse = (count: number) => {
    for (let i = 0; i < count; i++) {
      ensurePageLoaded(page(`Filler ${i}`, `pages/Filler ${i}.md`, [block("filler")]));
    }
  };
  const release = { page: DAY, path: DAY_FILE, journal: true, key: "alias", before: "Launch day", after: null };

  it("to the day's own alias, loading the destination page cannot evict the day under its helper edit", async () => {
    const day = dayPage("alias:: Launch day");
    loadFeed([]);
    await bindDisk([day]);
    absent();
    const read = backend().getPage.bind(backend());
    vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) => { if (name === "Launch day") browse(90); return read(name, kind); });
    offer(dayMove({ name: "Launch day", release }));
    const done = renameOrMergePage(DAY, "Launch day", target);
    await answer(true);
    expect(await done).toEqual({ moved: "Launch day", kind: "page", path: "pages/Launch day.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Launch day.md")).toEqual(["day note", "TODO call"]);
    expect(saved(DAY_FILE)).toEqual(["Moved to [[Launch day]]"]);
    expect(header(DAY_FILE)).toBe("alias:: Launch day");
    expect(errors()).toEqual([]);
  });

  it.each([
    ["a move", () => {}],
    ["a refused move", (spies: Awaited<ReturnType<typeof bindDisk>>) => spies.move.mockResolvedValueOnce({ reason: "failed", message: "host stopped" })],
  ] as const)("after %s to the day's own alias the day can be evicted again", async (_, arrange) => {
    const day = dayPage("alias:: Launch day");
    loadFeed([]);
    const spies = await bindDisk([day]);
    absent();
    arrange(spies);
    offer(dayMove({ name: "Launch day", release }));
    const done = renameOrMergePage(DAY, "Launch day", target);
    await answer(true);
    await done;
    expect(await flushAll()).toBe(true);
    expect(loadedPage(DAY)).toBeTruthy();
    browse(90);
    expect(loadedPage(DAY)).toBeFalsy();
  });

  it("to the day's own alias, a failed alias save that cannot be put back says the line was not restored", async () => {
    const day = dayPage("alias:: Launch day");
    loadFeed([day]);
    await bindDisk([day]);
    absent();
    saveFails = true;
    offer(dayMove({ name: "Launch day", release }));
    const done = renameOrMergePage(DAY, "Launch day", target);
    await answer(true);
    expect(await done).toBe("cancelled");
    expect(errors().some((text) => text.includes("could not save the restored text"))).toBe(true);
    expect(errors().some((text) => text.includes("so it was put back"))).toBe(false);
  });

  // Round 2 (merge review d326456c6). Finding 1: an unrelated property typed
  // while the destination loads survives; only the released alias comes back.
  it.each([
    ["a Markdown preamble", () => dayPage("alias:: Launch day\nmood:: calm")],
    ["a first-root property header", () => page(DAY, DAY_FILE, [block("alias:: Launch day\nmood:: calm"), block("day note"), block("TODO call")])],
  ] as const)("to the day's own alias with %s, a property edited during the move survives", async (_, make) => {
    const day = make();
    loadFeed([day]);
    await bindDisk([day]);
    absent();
    const read = backend().getPage.bind(backend());
    vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) => {
      if (name === "Launch day") setPageProperty(DAY, "mood", "happy");
      return read(name, kind);
    });
    offer(dayMove({ name: "Launch day", path: "pages/Launch day.md", release }));
    const done = renameOrMergePage(DAY, "Launch day", target);
    await answer(true);
    expect(await done).toEqual({ moved: "Launch day", kind: "page", path: "pages/Launch day.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Launch day.md")).toEqual(["day note", "TODO call"]);
    const dayText = text(DAY_FILE);
    expect(dayText).toContain("mood:: happy");
    expect(dayText).toContain("alias:: Launch day");
    expect(dayText).not.toContain("mood:: calm");
    expect(dayText).toContain("Moved to [[Launch day]]");
    expect(dayText).not.toContain("day note");
  });

  // Finding 2: the file that receives the notes is the one the user confirmed.
  it.each([
    ["a new page became an existing one", dayMove(),
      () => files.set("pages/Trip.md", page("Trip", "pages/Trip.md", [block("trip plan")])), "pages/Trip.md", ["trip plan"]],
    ["another file now claims the name", dayMove({ into: { name: "Trip", path: "pages/Trip.md", journal: false, aliases: [] } }),
      () => { files.delete("pages/Trip.md"); files.set("pages/trip.md", page("Trip", "pages/trip.md", [block("other trip")])); }, "pages/trip.md", ["other trip"]],
  ] as const)("when %s while the dialog was open, the move is asked again", async (_, first, change, file, kept) => {
    const day = dayPage(), trip = page("Trip", "pages/Trip.md", [block("trip plan")]);
    loadFeed([day]);
    await bindDisk(first.into ? [day, trip] : [day]);
    absent();
    const offers = offer(first, dayMove({ into: { name: "Trip", path: file, journal: false, aliases: [] }, path: file }));
    const done = renameOrMergePage(DAY, "Trip", target);
    await vi.waitFor(() => expect(renameHelperRequest()).not.toBeNull());
    change();
    await answer(true);
    await vi.waitFor(() => expect(offers).toHaveBeenCalledTimes(2));
    await answer(null);
    expect(await done).toBe("cancelled");
    expect(await flushAll()).toBe(true);
    expect(saved(file)).toEqual(kept);
    expect(saved(DAY_FILE)).toEqual(["day note", "TODO call"]);
  });

  it("a page the first move created receives a second day's notes (its file is the confirmed one)", async () => {
    const day = dayPage(null), next = page("Nov 19th, 2026", "journals/2026_11_19.md", [block("third note")]);
    loadFeed([day, next]);
    await bindDisk([day, next]);
    absent();
    offer(dayMove());
    const first = renameOrMergePage(DAY, "Trip", target);
    await answer(true);
    expect(await first).toEqual({ moved: "Trip", kind: "page", path: "pages/Trip.md" });
    expect(await flushAll()).toBe(true);
    const offers = offer(dayMove({ day: { name: "Nov 19th, 2026", path: "journals/2026_11_19.md", journal: true, aliases: [] },
      into: { name: "Trip", path: "pages/Trip.md", journal: false, aliases: [] }, path: "pages/Trip.md" }));
    const second = renameOrMergePage("Nov 19th, 2026", "Trip", fromRow({ name: "Nov 19th, 2026", pageKind: "journal", path: "journals/2026_11_19.md" }));
    await answer(true);
    expect(await second).toEqual({ moved: "Trip", kind: "page", path: "pages/Trip.md" });
    expect(offers).toHaveBeenCalledTimes(1);
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Trip.md")).toEqual(["day note", "TODO call", "third note"]);
  });

  // Finding 3: every format pair, to a new page and into an existing one.
  it.each([
    ["md", "md", false], ["md", "md", true], ["org", "org", false], ["org", "org", true],
    ["md", "org", false], ["md", "org", true], ["org", "md", false], ["org", "md", true],
  ] as const)("a %s day to a %s page (existing: %s) moves only when the formats match", async (from, to, existing) => {
    const dayFile = `journals/2026_11_18.${from}`, dest = `pages/Trip.${to}`;
    const day = page(DAY, dayFile, [block("day note"), block("TODO call")]);
    const trip = page("Trip", dest, [block("trip plan")]);
    loadFeed([day]);
    await bindDisk(existing ? [day, trip] : [day]);
    absent(to);
    offer(dayMove({
      day: { name: DAY, path: dayFile, journal: true, aliases: [] },
      into: existing ? { name: "Trip", path: dest, journal: false, aliases: [] } : null, path: dest,
    }));
    const done = renameOrMergePage(DAY, "Trip", { ...target, path: dayFile });
    await answer(true);
    const before = existing ? ["trip plan"] : [];
    if (from === to) {
      expect(await done).toEqual({ moved: "Trip", kind: "page", path: dest });
      expect(await flushAll()).toBe(true);
      expect(saved(dest)).toEqual([...before, "day note", "TODO call"]);
      expect(saved(dayFile)).toEqual(["Moved to [[Trip]]"]);
      expect(errors()).toEqual([]);
    } else {
      expect(await done).toBe("cancelled");
      expect(await flushAll()).toBe(true);
      expect(saved(dest)).toEqual(existing ? before : null);
      expect(saved(dayFile)).toEqual(["day note", "TODO call"]);
      expect(errors().some((t) => t.includes("use different formats"))).toBe(true);
    }
  });

  // Finding 4: notes nested under the page-header block move too; the header stays.
  it.each([
    ["only under the header", [] as string[]],
    ["under the header and after it", ["day note"]],
  ] as const)("notes %s move to the page; the header stays on the day", async (_, after) => {
    const head: BlockDto = { ...block("mood:: calm"), children: [block("nested note")] };
    const day = page(DAY, DAY_FILE, [head, ...after.map(block)]);
    loadFeed([day]);
    await bindDisk([day]);
    absent();
    offer(dayMove());
    const done = renameOrMergePage(DAY, "Trip", target);
    await answer(true);
    expect(await done).toEqual({ moved: "Trip", kind: "page", path: "pages/Trip.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Trip.md")).toEqual(["nested note", ...after]);
    const dayText = text(DAY_FILE);
    expect(dayText).toContain("mood:: calm");
    expect(dayText).toContain("Moved to [[Trip]]");
    expect(dayText).not.toContain("nested note");
  });

  // Round 3 (merge review 1b45a4f1f), finding 1: the retained header is decided
  // before the alias release. A first-root header holding only the day's own
  // alias is emptied by the release; its notes still become the page's roots
  // (not nested, so not hidden under a collapsed blank bullet), and the header
  // stays on the day with the alias back. The reviewer's 8 probes (collapsed /
  // expanded x one / two children x with / without ordinary roots), then the
  // siblings: a header with another property, and a Markdown preamble header.
  const headed = (raw: string, collapsed: boolean, notes: string[], after: string[]) =>
    page(DAY, DAY_FILE, [{ ...block(raw), collapsed, children: notes.map(block) }, ...after.map(block)]);
  it.each([
    ...[true, false].flatMap((collapsed) => [["one child"], ["one child", "two child"]].flatMap((notes) => [[], ["day note"]].map((after) =>
      [`an alias-only first-root header (collapsed: ${collapsed}, ${notes.length} children, ${after.length} other roots)`,
        () => headed("alias:: Launch day", collapsed, notes, after), [...notes, ...after]] as const))),
    ["a first-root header with another property", () => headed("alias:: Launch day\nmood:: calm", true, ["one child"], ["day note"]), ["one child", "day note"]],
    ["an alias-only Markdown preamble", () => dayPage("alias:: Launch day"), ["day note", "TODO call"]],
    ["a Markdown preamble with another property", () => dayPage("alias:: Launch day\nmood:: calm"), ["day note", "TODO call"]],
  ] as const)("to the day's own alias with %s: the notes become the page's roots, the header stays", async (_, make, moved) => {
    const day = make();
    loadFeed([day]);
    await bindDisk([day]);
    absent();
    offer(dayMove({ name: "Launch day", path: "pages/Launch day.md", release }));
    const done = renameOrMergePage(DAY, "Launch day", target);
    await answer(true);
    expect(await done).toEqual({ moved: "Launch day", kind: "page", path: "pages/Launch day.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Launch day.md")).toEqual(moved);
    expect(files.get("pages/Launch day.md")!.blocks.every((b) => b.children.length === 0)).toBe(true);
    const dayFile = files.get(DAY_FILE)!;
    expect(dayFile.blocks.every((b) => b.raw.trim() !== "" && b.children.length === 0)).toBe(true);
    const dayText = text(DAY_FILE);
    expect(dayText.split("alias:: Launch day")).toHaveLength(2); // back once, in the header it left
    expect(dayText).toContain("Moved to [[Launch day]]");
    for (const note of moved) expect(dayText).not.toContain(note);
    if (String(day.pre_block ?? day.blocks[0].raw).includes("mood::")) expect(dayText).toContain("mood:: calm");
  });

  // Finding 2: detaching the header's children visits each once. The cost of
  // the move's array work, counted as elements visited by the array methods
  // the move calls, doubles (not quadruples) when the children double.
  it("moving a header's children costs work linear in their number (128 / 256 / 512)", async () => {
    const visits = async (k: number) => {
      resetStore();
      const notes = Array.from({ length: k }, (_, i) => `note ${i}`);
      const day = headed("mood:: calm", false, notes, []), trip = page("Trip", "pages/Trip.md", [block("trip plan")]);
      loadFeed([day, trip]);
      await bindDisk([day, trip]);
      const methods = ["filter", "map", "forEach", "some", "every", "find", "findIndex", "indexOf", "includes", "splice", "reduce", "flatMap"] as const;
      const proto = Array.prototype as unknown as Record<string, (...args: unknown[]) => unknown>;
      const originals = methods.map((m) => proto[m]);
      let count = 0;
      methods.forEach((m, i) => { proto[m] = function (this: unknown[], ...args: unknown[]) { count += this.length; return originals[i].apply(this, args); }; });
      let moved: ReturnType<typeof moveDayBlocks>;
      try { moved = moveDayBlocks(DAY, "Trip", "Moved to [[Trip]]"); } finally { methods.forEach((m, i) => { proto[m] = originals[i]; }); }
      expect(moved.moved).toBe(k);
      expect(await moved.persisted).toMatchObject({ receiver: { key: "pages/Trip.md" } });
      expect(await flushAll()).toBe(true);
      expect(saved("pages/Trip.md")).toEqual(["trip plan", ...notes]);
      return count;
    };
    const [a, b, c] = [await visits(128), await visits(256), await visits(512)];
    expect(b / a).toBeLessThan(2.5);
    expect(c / b).toBeLessThan(2.5);
  });

  // Follow-up (finding 6): the move's operations, counted (PC-3). The lower
  // bound: one read of a destination not loaded, one host move of the two
  // pages, each file written once; the own-alias case adds the alias save.
  // One name resolution checks the receiving file (finding 2).
  it.each([
    ["to a new page", dayMove(), 0, "pages/Trip.md"],
    ["to the day's own alias", dayMove({ name: "Launch day", path: "pages/Launch day.md", release }), 1, "pages/Launch day.md"],
  ] as const)("a move %s costs one destination read, one host move and one write per file", async (_, made, aliasSaves, dest) => {
    const day = dayPage();
    loadFeed([day]);
    const spies = await bindDisk([day]);
    absent();
    const reads = vi.mocked(backend().getPage);
    offer(made);
    const done = renameOrMergePage(DAY, made.name, target);
    await answer(true);
    expect(await done).toEqual({ moved: made.name, kind: "page", path: dest });
    expect(await flushAll()).toBe(true);
    expect(reads).toHaveBeenCalledTimes(1);
    // The helper's check, and the page host opening the page that has no file yet.
    expect(backend().resolvePage).toHaveBeenCalledTimes(2);
    expect(spies.move).toHaveBeenCalledTimes(1);
    expect(spies.submit).toHaveBeenCalledTimes(aliasSaves);
    expect(writes.filter((key) => key === dest)).toHaveLength(1);
    expect(writes.filter((key) => key === DAY_FILE)).toHaveLength(1 + aliasSaves);
  });

  // KC2SE (reviews 2171d5664 / d4f72086d follow-up 1, PC-3, PC-8): the same
  // operation counts on a 5,000-note day, own alias included; the window's
  // wall time (median of 3, node + jsdom) is printed, not asserted (it moves
  // with machine load; the linear-work test above pins the growth).
  it("a 5,000-note day costs the same operations, and its move time is recorded", async () => {
    const notes = Array.from({ length: 5_000 }, (_, i) => `note ${i} with some text`);
    const times: number[] = [];
    for (let run = 0; run < 3; run++) {
      resetStore();
      setToasts([]);
      const day = page(DAY, DAY_FILE, notes.map(block), "alias:: Launch day");
      loadFeed([day]);
      const spies = await bindDisk([day]);
      absent();
      const reads = vi.mocked(backend().getPage);
      offer(dayMove({ name: "Launch day", path: "pages/Launch day.md", release }));
      const started = performance.now();
      const done = renameOrMergePage(DAY, "Launch day", target);
      await answer(true);
      expect(await done).toEqual({ moved: "Launch day", kind: "page", path: "pages/Launch day.md" });
      expect(await flushAll()).toBe(true);
      times.push(performance.now() - started);
      expect(reads).toHaveBeenCalledTimes(1);
      expect(spies.move).toHaveBeenCalledTimes(1);
      expect(spies.submit).toHaveBeenCalledTimes(1);
      expect(writes.filter((key) => key === "pages/Launch day.md")).toHaveLength(1);
      expect(writes.filter((key) => key === DAY_FILE)).toHaveLength(2);
      expect(saved("pages/Launch day.md")).toEqual(notes);
      vi.restoreAllMocks();
    }
    times.sort((a, b) => a - b);
    console.info(`KC2SE day move, 5,000 notes: median ${times[1].toFixed(0)} ms (${times.map((t) => t.toFixed(0)).join(", ")})`);
  }, 60_000);

  // Round 4 (fresh review 0076d3d2b), finding 1: an own-alias move that does
  // not happen puts the alias back into the header it was released from, even
  // when the release emptied that header, so the day reads as before (no
  // alias in the preamble, no blank parent around the notes). The reviewer's
  // 40 probes: host refusal, format mismatch, destination-identity mismatch
  // ("again"), destination-read exception x collapsed / expanded x zero / one /
  // two children x with / without ordinary roots, wherever notes exist.
  type Arrange = (spies: Awaited<ReturnType<typeof bindDisk>>) => void;
  const refusals: [string, Arrange, string][] = [
    ["the host refuses the move", (spies) => { spies.move.mockResolvedValueOnce({ reason: "failed", message: "host stopped" }); }, "pages/Launch day.md"],
    ["the formats differ", () => absent("org"), "pages/Launch day.org"],
    ["the destination is no longer the confirmed one", () => {
      const resolve = backend().resolvePage.bind(backend());
      vi.mocked(backend().resolvePage).mockImplementation(async (name, kind) =>
        name === "Launch day" ? { kind: "existing", id: "pages/Launch day.md", others: [] } : resolve(name, kind));
    }, "pages/Launch day.md"],
    ["the destination read fails", () => {
      vi.mocked(backend().getPage).mockImplementation(async () => { throw new Error("read failed"); });
    }, "pages/Launch day.md"],
  ];
  it.each(refusals.flatMap(([why, arrange, dest]) => [true, false].flatMap((collapsed) => [[], ["one child"], ["one child", "two child"]].flatMap((notes) =>
    [[], ["day note"]].filter((after) => notes.length + after.length > 0).map((after) =>
      [`${why} (collapsed: ${collapsed}, ${notes.length} children, ${after.length} other roots)`, arrange, dest, collapsed, notes, after] as const)))))(
    "to the day's own alias from an alias-only first-root header, when %s the day reads as before", async (_, arrange, dest, collapsed, notes, after) => {
      const day = headed("alias:: Launch day", collapsed, notes, after);
      loadFeed([day]);
      const spies = await bindDisk([day]);
      absent();
      arrange(spies);
      offer(dayMove({ name: "Launch day", path: dest, release }), { kind: "refused", reason: { kind: "day", name: DAY }, message: "" });
      const done = renameOrMergePage(DAY, "Launch day", target);
      await answer(true);
      await done.catch(() => "failed");
      expect(await flushAll()).toBe(true);
      const dayFile = files.get(DAY_FILE)!;
      // A childless properties-only first root is saved as the preamble (the
      // same header, GH #198); with notes under it, it stays the first bullet.
      const shape = dayFile.blocks.map((b) => [b.raw.trim(), b.children.map((c) => c.raw)]);
      const rest = after.map((raw) => [raw, []]);
      if (notes.length) {
        expect(dayFile.pre_block ?? "").toBe("");
        expect(shape).toEqual([["alias:: Launch day", notes], ...rest]);
      } else {
        expect(dayFile.pre_block).toBe("alias:: Launch day");
        expect(shape).toEqual(rest);
      }
      if (notes.length) expect(dayFile.blocks[0].collapsed).toBe(collapsed);
      expect(saved(dest)).toBeNull();
    });

  // Finding 2: after the contested helper merged a twin away, a window that
  // had the discarded twin open still moves the notes into the file the user
  // confirmed (the kept one), not into the discarded file's stale slot.
  it("after a contested merge, the day move lands in the kept file, not the discarded twin still open", async () => {
    const day = dayPage(null);
    const kept = page("Trip", "pages/Trip.md", [block("trip plan")]), twin = page("Trip", "pages/trip copy.md", [block("copy note")]);
    loadFeed([day, twin]);
    await bindDisk([day, kept, twin]);
    absent();
    vi.spyOn(backend(), "mergePages").mockImplementation(async (from, into) => {
      const merged = files.get(into)!;
      files.set(into, { ...merged, blocks: [...merged.blocks, ...files.get(from)!.blocks], rev: `${merged.rev}-merged` });
      files.delete(from);
      return undefined as never;
    });
    const contested: ContestedOffer = {
      kind: "contested", reason: { kind: "contested", name: "Trip", files: ["pages/Trip.md", "pages/trip copy.md"] },
      message: "", name: "Trip", files: ["pages/Trip.md", "pages/trip copy.md"], opens: "pages/Trip.md",
    };
    const offers = offer(contested, dayMove({ into: { name: "Trip", path: "pages/Trip.md", journal: false, aliases: [] }, path: "pages/Trip.md",
      day: { name: DAY, path: DAY_FILE, journal: true, aliases: [] } }));
    const done = renameOrMergePage(DAY, "Trip", target);
    await answer("pages/Trip.md");
    await vi.waitFor(() => expect(offers).toHaveBeenCalledTimes(2));
    await answer(true);
    expect(await done).toEqual({ moved: "Trip", kind: "page", path: "pages/Trip.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Trip.md")).toEqual(["trip plan", "copy note", "day note", "TODO call"]);
    expect(files.has("pages/trip copy.md")).toBe(false);
    expect(saved(DAY_FILE)).toEqual(["Moved to [[Trip]]"]);
    expect(errors()).toEqual([]);
  });

  // Its sibling: the day itself. A window holding another file under the
  // day's name (a duplicate-day file opened by path) moves the notes of the
  // day file the dialog named, not that other file's.
  it("the notes that move are those of the day file the dialog named, not another file open under the day's name", async () => {
    const day = dayPage(null), stray = page(DAY, "journals/2026_11_18 (1).md", [block("stray note")]);
    loadFeed([stray]);
    await bindDisk([day, stray]);
    absent();
    vi.mocked(backend().getPage).mockImplementation(async (name) => {
      if (name === DAY) return { ...structuredClone(files.get(DAY_FILE)!), id: DAY_FILE };
      const found = [...files.entries()].find(([, p]) => p.name === name);
      return found ? { ...structuredClone(found[1]), id: found[0] } : null;
    });
    offer(dayMove({ day: { name: DAY, path: DAY_FILE, journal: true, aliases: [] } }));
    const done = renameOrMergePage(DAY, "Trip", target);
    await answer(true);
    expect(await done).toEqual({ moved: "Trip", kind: "page", path: "pages/Trip.md" });
    expect(await flushAll()).toBe(true);
    expect(saved("pages/Trip.md")).toEqual(["day note", "TODO call"]);
    expect(saved(DAY_FILE)).toEqual(["Moved to [[Trip]]"]);
    expect(saved("journals/2026_11_18 (1).md")).toEqual(["stray note"]);
  });

  it("a day with nothing to move says so and writes nothing", async () => {
    const day = page(DAY, DAY_FILE, [block("")]);
    loadFeed([day]);
    await bindDisk([day]);
    absent();
    offer(dayMove());
    expect(await renameOrMergePage(DAY, "Trip", target)).toBe("cancelled");
    expect(renameHelperRequest()).toBeNull();
    expect(writes).toEqual([]);
  });
});

describe("a name several files claim", () => {
  const contested: ContestedOffer = {
    kind: "contested", reason: { kind: "contested", name: "Twin", files: ["pages/Twin.md", "pages/twin copy.md"] },
    message: "", name: "Twin", files: ["pages/Twin.md", "pages/twin copy.md"], opens: "pages/Twin.md",
  };

  it("keeping one file merges the others into it, then the rename is asked again", async () => {
    const offers = offer(contested, { kind: "rename" });
    const merge = vi.spyOn(backend(), "mergePages").mockResolvedValue(undefined as never);
    const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Src", to: "Twin", path: "pages/Src.md" }], touched: [] });
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    const done = renameOrMergePage("Src", "Twin", fromRow({ name: "Src", pageKind: "page", path: "pages/Src.md" }));
    await answer("pages/twin copy.md");
    expect(await done).toBe("renamed");
    expect(merge).toHaveBeenCalledExactlyOnceWith("pages/Twin.md", "pages/twin copy.md", ["insert-blocks", "delete-page"], undefined);
    expect(offers).toHaveBeenCalledTimes(2);
    expect(rename).toHaveBeenCalledOnce();
  });

  it("only a listed file can be kept; cancelling merges nothing", async () => {
    offer(contested);
    const merge = vi.spyOn(backend(), "mergePages");
    const done = renameOrMergePage("Src", "Twin");
    await answer("pages/elsewhere.md");
    expect(renameHelperRequest()).not.toBeNull();
    renameHelperRequest()!.finish(null);
    expect(await done).toBe("cancelled");
    expect(merge).not.toHaveBeenCalled();
  });
});
