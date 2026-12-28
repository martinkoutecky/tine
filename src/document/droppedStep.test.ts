// A step dropped from the history (its page changed outside, was closed, renamed or deleted) takes with it
// every older step that rests on it. Otherwise the older step puts back a page as if the dropped one had not
// happened, and a block moved between pages ends on neither page or on both.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { copyBlockOutline } from "../actions/clipboard";
import {
  buildClipboardPayload, carryUnfinished, clearClipboardPayload, changeTitle, deleteBlock, deletePage, deleteRoots, ensurePageLoaded,
  flushAll, indentBlock, insertSiblingAfterSubtree, installHistoryRouteContextAdapter, loadFeed, loadedPage,
  moveBlockFeed, moveBlocksRelative, moveDayBlocks, moveRoots, outdentBlock, pasteClipboardPayload, peekClipboardPayload,
  pinPageNearViewport, redo, resetStore, retireFeedPages, setBlockProperty, setRaw, toggleUndoRedoMode, undo, undoTopTag, withUndoUnit,
} from "./index";
import { historyPageOnlyMode, invalidateUndoForPage } from "./history";
import { evictIfNeeded, forgetPage, installPageContent, installPageIdentityNavigation, rekeyPageIdentityByPath, reloadPageIfStillSafe } from "./workingSet";
import { setCollapsedTrees } from "./edits/properties";
import { journalFeedDestination } from "./dayDestination";
import { captureBinding } from "../binding";
import { endEdit } from "./editorController";
import { doc, setDoc } from "./model";
import { nextMarker } from "../text";
import { pageToDto } from "./convert";
import { initParser } from "../text/parse";
import { setGraphMeta } from "../graphSession";
import { setToasts, toasts } from "../toasts";
import { bindTestHost } from "./host/wiring.test.support";
import { transferInProgress, unsettledPages } from "./host/wiring";
import { installDiskHost } from "../diskHost.test.support";
import type { BlockDto, PageDto } from "../types";

const cycleTasks = (ids: string[]) => changeTitle(ids, ({ marker }) => ({ marker: nextMarker(marker, "todo") }));

type File = PageDto & { id: string; rev: string };
const NAMES = ["A", "B", "C", "D"];
let serial = 0, rev = 0, route = "A";
let files: Map<string, File>;
let changedOutside: (key: string) => void;
let unpin: (() => void)[] = [];
/** The page `leave` lets go; every other one stays loaded. */
let leaving = "";

const block = (raw: string, children: BlockDto[] = []): BlockDto => ({ id: `k${++serial}`, raw, collapsed: false, children });
const page = (name: string, blocks: BlockDto[]): File => ({
  id: `journals/${name}.md`, rev: `r${++rev}`, name, title: name, kind: "journal", day: 20261201 + NAMES.indexOf(name),
  pre_block: null, blocks, format: "md",
} as unknown as File);

/** Each block of the page, indented by its depth: what the window shows, or the file of a page that is not loaded. */
function shown(name: string): string[] {
  const lines: string[] = [];
  const walk = (blocks: readonly BlockDto[], depth: number) => {
    for (const each of blocks) { lines.push("  ".repeat(depth) + each.raw.split("\n")[0]); walk(each.children, depth + 1); }
  };
  walk((loadedPage(name) ? pageToDto(name)! : files.get(name)!).blocks, 0);
  return lines;
}
const all = () => Object.fromEntries([...files.keys()].map((name) => [name, shown(name)]));
/** The key of the block whose text starts with `label`. */
const key = (label: string) => Object.values(doc.byId).find((node) => node.raw.split(/\s/).includes(label))!.id;
const pagesOf = (label: string) => Object.entries(all()).flatMap(([name, lines]) => lines.filter((line) => line.split(/\s/).includes(label)).map(() => name));

async function saved(): Promise<void> {
  await transferred();
  expect(await flushAll()).toBe(true);
}
/** Another program writes `name`'s file; the window takes it. The blocks get new keys, or keep theirs. */
async function outside(name: string, line = "outside", keepKeys = false, change?: (blocks: BlockDto[]) => BlockDto[]): Promise<void> {
  await saved();
  const again = (each: BlockDto): BlockDto => ({ ...each, id: keepKeys ? each.id : `k${++serial}`, children: each.children.map(again) });
  const now = files.get(name)!.blocks.map(again);
  const next = { ...files.get(name)!, rev: `r${++rev}`, blocks: change ? change(now) : [...now, block(line)] };
  files.set(name, next);
  if (!loadedPage(name)) return;
  const taken = () => pageToDto(name)!.blocks.map((each) => each.raw).join("\n") === next.blocks.map((each) => each.raw).join("\n");
  changedOutside(next.id);
  if (!taken()) reloadPageIfStillSafe(name, structuredClone(next));
  expect(taken()).toBe(true);
}
/** `name` leaves memory, as the oldest page over the working set's cap does. */
async function leave(name: string): Promise<void> {
  await saved();
  for (let i = 0; i < 80; i++) if (!loadedPage(`Filler ${i}`)) ensurePageLoaded({ ...page("A", [block("x")]), id: `pages/Filler ${i}.md`, name: `Filler ${i}`, title: `Filler ${i}`, kind: "page", day: undefined } as never);
  setDoc("feed", doc.feed.filter((each) => each !== name)); // a day in the feed never leaves this way
  endEdit("external-reload"); // nor does the page being edited
  await vi.waitFor(() => expect(unsettledPages()).not.toContain(name));
  leaving = name;
  evictIfNeeded();
  leaving = "";
  expect(loadedPage(name)).toBeUndefined();
}
const open = (name: string) => { if (!loadedPage(name)) expect(ensurePageLoaded(structuredClone(files.get(name)!))).toBeNull(); };
const transferred = () => vi.waitFor(() => expect(transferInProgress()).toBe(false));
async function move(label: string, after: string): Promise<boolean> {
  const moved = await moveBlocksRelative([key(label)], key(after), "after");
  await transferred(); // nothing is edited or undone meanwhile
  return moved;
}
async function cutPaste(label: string, after: string): Promise<void> {
  await cutOnly(label);
  await pasteAfter(after);
  expect(pagesOf(label)).toHaveLength(1);
}
async function cutOnly(label: string): Promise<void> {
  await copyBlockOutline("cut", `- ${label}`, buildClipboardPayload([key(label)])!);
  deleteBlock(key(label));
}
const pasteAfter = (after: string) => pasteClipboardPayload(key(after), peekClipboardPayload()!);
const DISCARDED = "Undo history for this page was discarded: the page was reloaded since those edits";
const told = () => toasts().some((toast) => toast.message === DISCARDED);

/** Press Undo, then Redo, far more often than there are steps, on each page in turn; `check` after each press. */
async function pressAll(check: () => void): Promise<void> {
  for (const press of [undo, redo, undo]) for (let i = 0; i < 16; i++) {
    route = NAMES[i % 4];
    press();
    await transferred();
    check();
  }
}

beforeAll(() => initParser());
async function start(): Promise<void> {
  serial = 0; route = "A"; leaving = "";
  setToasts([]);
  vi.spyOn(backend(), "writeRich").mockResolvedValue();
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) => ids.map(() => null));
  installHistoryRouteContextAdapter({
    capture: () => ({ paneId: "main", page: route, route: { kind: "page", name: route } }), restore: () => true,
  });
  files = new Map(NAMES.map((name) => {
    const a = name.toLowerCase();
    return [name, page(name, [block(`TODO ${a}1`, [block(`${a}5`)]), block(`${a}2`), block(`${a}3`), block(`${a}4`)])];
  }));
  loadFeed([...files.values()].map((file) => structuredClone(file)));
  setGraphMeta({ root: "/graph" } as never);
  installDiskHost(await bindTestHost(), {
    read: (path) => [...files.values()].find((file) => file.id === path) ?? null,
    write: (path, dto) => {
      const file = [...files.values()].find((each) => each.id === path);
      if (file) files.set(file.name, { ...file, ...structuredClone(dto), id: path, rev: `r${++rev}` });
      return `r${rev}`;
    },
  }, { outside: (changed) => { changedOutside = changed; } });
  unpin = [...NAMES, ...Array.from({ length: 80 }, (_, i) => `Filler ${i}`)].map((name) => pinPageNearViewport(() => name === leaving ? null : name));
}
function stop(): void {
  unpin.forEach((release) => release());
  if (historyPageOnlyMode()) toggleUndoRedoMode();
  installHistoryRouteContextAdapter({ capture: () => null, restore: () => false });
  clearClipboardPayload();
  resetStore();
  setGraphMeta(null);
  setToasts([]);
  vi.restoreAllMocks();
}
beforeEach(start);
afterEach(stop);

describe.each([["global", false], ["page only", true]] as const)("Undo and Redo, %s", (_mode, pageOnly) => {
  beforeEach(() => { if (pageOnly) toggleUndoRedoMode(); });

  it.each([true, false])("a moved block is not lost when the page it left changes outside (keys kept: %s)", async (keep) => {
    indentBlock(key("b2"), 0);
    await move("a2", "b4");
    await outside("A", "outside", keep);
    await pressAll(() => {
      expect(pagesOf("a2")).toEqual(["B"]);
      expect(pagesOf("outside")).toEqual(["A"]);
      expect(shown("B")).toEqual(["TODO b1", "  b5", "  b2", "b3", "b4", "a2"]);
    });
    expect(told()).toBe(true);
  });

  it.each(["changes outside", "leaves memory"])("a moved block is not doubled when the page it went to %s", async (how) => {
    indentBlock(key("a4"), 0);
    setRaw(key("a1"), "a1 typed");
    await move("a2", "b4");
    if (how === "changes outside") await outside("B"); else { await leave("B"); open("B"); }
    const before = all();
    await pressAll(() => expect(all()).toEqual(before));
    expect(told()).toBe(true);
  });

  it.each([1, 2])("a chain of moves goes as a whole (%i more)", async (more) => {
    indentBlock(key("a4"), 0);
    await move("a2", "c4");
    if (more === 2) await move("c1", "d4");
    await move("b2", more === 2 ? "d1" : "c1");
    await outside("B");
    const before = all();
    await pressAll(() => expect(all()).toEqual(before));
  });

  it("the same for Redo: a step undone after the dropped one does not double the block", async () => {
    await move("a2", "b4");
    indentBlock(key("b3"), 0);
    route = "B";
    undo(); undo();
    expect(pagesOf("a2")).toEqual(["A"]);
    await outside("A");
    const before = all();
    await pressAll(() => expect(all()).toEqual(before));
    expect(told()).toBe(true);
  });

  it("the same for Redo over a chain", async () => {
    await move("a2", "b4");
    await move("b2", "c4");
    indentBlock(key("c3"), 0);
    for (const name of ["C", "C", "B"]) { route = name; undo(); await transferred(); }
    expect(all()).toEqual({ A: ["TODO a1", "  a5", "a2", "a3", "a4"], B: ["TODO b1", "  b5", "b2", "b3", "b4"], C: ["TODO c1", "  c5", "c2", "c3", "c4"], D: ["TODO d1", "  d5", "d2", "d3", "d4"] });
    await outside("A");
    const before = all();
    await pressAll(() => expect(all()).toEqual(before));
  });

  /** Every step that covers several pages; it changes A and B. */
  const steps: Record<string, () => unknown> = {
    "move a block": () => move("a2", "b4"),
    "move a selection": () => moveBlocksRelative([key("a2"), key("a3")], key("b1"), "child"),
    "move a block to the next day": () => moveBlockFeed(key("a4"), 1),
    "move a selection to the next day": () => moveRoots(captureBinding(), [key("a3"), key("a4")], 1),
    "nudge a selection over two days": () => moveRoots(captureBinding(), [key("a3"), key("b3")], -1),
    "carry unfinished tasks": () => carryUnfinished(journalFeedDestination(files.get("B") as never)!, [journalFeedDestination(files.get("A") as never)!], false, null).persisted,
    "move a day's notes": () => moveDayBlocks("A", "B", "stub").persisted,
    "cut and paste": () => cutPaste("a2", "b4"),
    "delete a selection": () => deleteRoots([key("a2"), key("b2")]),
    "cycle tasks": () => cycleTasks([key("a2"), key("b2")]),
    "set headings": () => changeTitle([key("a2"), key("b2")], { heading: 2 }),
    "set a property": () => setBlockProperty([key("a2"), key("b2")], "color", "red"),
    "fold": () => setCollapsedTrees([key("a1"), key("b1")], true),
    "a unit of edits (replace, table fields, menu)": () => withUndoUnit("find-replace", ["A", "B"], () => { setRaw(key("a2"), "a2 new"); setRaw(key("b2"), "b2 new"); return true; }),
  };
  it.each(Object.keys(steps).flatMap((kind) => [[kind, "A"], [kind, "B"]]))("%s: nothing older goes back when %s changes outside", async (kind, changed) => {
    indentBlock(key("a4"), 0);
    outdentBlock(key("a4"), 0);
    setRaw(key("b1"), "TODO b1 typed");
    indentBlock(key("b4"), 0);
    outdentBlock(key("b4"), 0);
    const without = all();
    const raws = () => NAMES.map((name) => JSON.stringify(pageToDto(name)!.blocks, (field, value) => field === "id" ? undefined : value));
    const rawsWithout = raws();
    await steps[kind]();
    await saved();
    expect(raws()).not.toEqual(rawsWithout);
    expect(Object.keys(without)).toEqual(NAMES);
    await outside(changed);
    const before = raws();
    await pressAll(() => expect(raws()).toEqual(before));
  });

  /** Every other way a step is dropped. The moved block stays where the move put it. */
  const drops: Record<string, () => unknown> = {
    "deleted": async () => { expect(await deletePage("A", "journal", "journals/A.md")).toBe(true); files.delete("A"); },
    "forgotten": () => forgetPage("A"),
    "renamed": () => {
      installPageIdentityNavigation(() => {});
      expect(rekeyPageIdentityByPath("journals/A.md", "A2")).toBe(true);
      files.set("A2", { ...files.get("A")!, name: "A2" }); files.delete("A");
    },
    "rewritten by a rename elsewhere": () => invalidateUndoForPage("A"),
    "closed": () => leave("A"),
    "closed and opened again": async () => { await leave("A"); open("A"); },
    "closed, changed and opened again": async () => { await leave("A"); await outside("A"); open("A"); },
  };
  it.each(Object.keys(drops).flatMap((how) => [[how, "move"], [how, "cut and paste"]]))("the page a block left is %s, after a %s", async (how, kind) => {
    indentBlock(key("b2"), 0);
    await (kind === "move" ? move : cutPaste)("a2", "b4");
    await saved();
    await drops[how]();
    const before = all();
    await pressAll(() => expect(all()).toEqual(before));
    expect(told()).toBe(true);
  });

  it("a cut whose paste was undone comes back by Redo after the cut's page changes", async () => {
    await cutPaste("a2", "b4");
    route = "B";
    undo();
    expect(pagesOf("a2")).toEqual([]);
    await outside("A");
    redo();
    expect(pagesOf("a2")).toEqual(["B"]);
  });

  /** A step between a cut on A and its paste on B; the page C it also covers then changes. */
  const between: Record<string, () => unknown> = {
    "a move from the paste's page": () => move("b2", "c4"),
    "a move from the cut's page": () => move("a3", "c4"),
    "an edit of the cut's page": () => cycleTasks([key("a3"), key("c2")]),
    "an edit of the paste's page": () => cycleTasks([key("b3"), key("c2")]),
  };
  const ways: Record<string, () => unknown> = { "changes outside": () => outside("C"), "is closed": () => leave("C") };
  const cases = Object.keys(between).flatMap((what) => Object.keys(ways).map((how) => [what, how]));
  /** Press `press` on every page until nothing more happens. A cut block may be on no page only until the next steps. */
  async function drain(press: () => unknown, label: string): Promise<void> {
    for (let i = 0; i < 24; i++) { route = NAMES[i % 4]; press(); await transferred(); expect(pagesOf(label).length).toBeLessThan(2); }
    expect(pagesOf(label)).toHaveLength(1);
  }
  it.each(cases)("a cut block comes back or stays pasted: %s between, whose other page %s after the paste", async (what, how) => {
    await cutOnly("a2");
    await between[what]();
    await pasteAfter("b4");
    await ways[how]();
    for (const press of [undo, redo, undo]) await drain(press, "a2");
  });

  it.each(cases)("the same with %s, whose other page %s before the paste", async (what, how) => {
    await cutOnly("a2");
    await between[what]();
    await ways[how]();
    await pasteAfter("b4");
    expect(pagesOf("a2")).toEqual(["B"]);
    for (const press of [undo, redo, undo]) await drain(press, "a2");
  });

  it.each(cases)("the same for Redo, with %s, whose other page %s after the Undo", async (what, how) => {
    await cutOnly("a2");
    await between[what]();
    await pasteAfter("b4");
    for (let i = 0; i < 12; i++) { route = NAMES[i % 4]; undo(); await transferred(); }
    expect(pagesOf("a2")).toEqual(["A"]);
    await ways[how]();
    for (const press of [redo, undo, redo]) await drain(press, "a2");
  });

  it("a paste stays when its cut is older than the history reaches", async () => {
    await cutOnly("a2");
    await pasteAfter("b4");
    for (let i = 0; i < 199; i++) (i % 2 ? outdentBlock : indentBlock)(key("d4"), 0);
    for (const name of ["D", "B"]) { route = name; for (let i = 0; i < 200; i++) undo(); }
    expect(pagesOf("a2")).toEqual(["B"]);
    expect(told()).toBe(true);
  });

  it("a paste redone after its cut's step was dropped stays", async () => {
    await cutPaste("a2", "b4");
    route = "B";
    undo();
    await outside("A");
    redo();
    expect(undo()).toBe(false);
    expect(pagesOf("a2")).toEqual(["B"]);
    expect(told()).toBe(true);
  });

  it("a cut is not undone while its paste is on a page that was closed", async () => {
    await cutPaste("a2", "b4");
    await leave("B");
    const before = all();
    route = "A";
    expect(undo()).toBe(false);
    expect(told()).toBe(true);
    await pressAll(() => expect(all()).toEqual(before));
  });

  it("a cut is not redone once its undone paste was dropped", async () => {
    await cutPaste("a2", "b4");
    route = "B"; undo();
    await outside("B");
    route = "A"; undo(); redo();
    expect(pagesOf("a2")).toEqual(["A"]);
    expect(told()).toBe(true);
  });

  it("a cut whose undone paste gave way to a new edit is redone as before", async () => {
    await cutPaste("a2", "b4");
    route = "B"; undo();
    setRaw(key("b1"), "TODO b1 typed");
    undo();
    route = "A"; undo();
    expect(pagesOf("a2")).toEqual(["A"]);
    redo();
    expect(pagesOf("a2")).toEqual([]);
    undo();
    expect(pagesOf("a2")).toEqual(["A"]);
    expect(told()).toBe(false);
  });

  /** Press on `names` in order, then on until nothing more happens: `label` ends on one page. */
  async function pressOn(press: () => unknown, names: string[], label: string): Promise<void> {
    for (const name of names) { route = name; press(); await transferred(); }
    await drain(press, label);
  }
  it("two cuts and pastes: a source changing outside does not leave the other block on no page", async () => {
    await cutPaste("b2", "c4");
    await cutPaste("a2", "b4");
    await outside("A");
    const before = all();
    await pressOn(undo, ["C", "B"], "b2");
    expect(all()).toEqual(before);
    expect(told()).toBe(true);
  });

  it("the same for Redo", async () => {
    await cutPaste("b2", "a4");
    await cutPaste("c2", "b4");
    for (const name of ["B", "C", "A", "B"]) { route = name; expect(undo()).toBe(true); }
    await outside("A");
    const before = all();
    await pressOn(redo, ["C", "B"], "c2");
    expect(all()).toEqual(before);
    expect(told()).toBe(true);
  });

  it("a paste stays when a move onto its cut's page goes with a page that was closed", async () => {
    await cutPaste("a2", "c4");
    await move("b2", "a4");
    await leave("B");
    const before = all();
    await pressOn(undo, ["C"], "a2");
    expect(all()).toEqual(before);
    expect(told()).toBe(true);
  });

  it("a cut waits for its paste when a later cut took the block on", async () => {
    await cutPaste("c2", "a4");
    await cutPaste("a2", "c4");
    await cutPaste("c2", "b4");
    const before = all();
    for (const label of ["a2", "c2"]) await pressOn(undo, ["C", "B", "C", "A"], label);
    expect([pagesOf("a2"), pagesOf("c2")]).toEqual([["A"], ["C"]]);
    for (const label of ["a2", "c2"]) await pressOn(redo, [], label);
    expect(all()).toEqual(before);
    expect(told()).toBe(false);
  });

  it("a cut and paste is still undone and redone after a save splits a block typed under it", async () => {
    await cutPaste("a2", "b4");
    setRaw(key("b2"), "b2\n- child");
    const dto = pageToDto("B")!;
    installPageContent("B", { ...dto, blocks: dto.blocks.map((each) => each.raw.startsWith("b2") ? block("b2", [block("child")]) : each) } as never, undefined, true);
    const split = all();
    expect(split.B).toContain("  child");
    for (const name of ["B", "B", "A"]) { route = name; expect(undo()).toBe(true); }
    expect([pagesOf("a2"), pagesOf("child")]).toEqual([["A"], []]);
    for (const name of ["A", "B", "B"]) { route = name; redo(); }
    expect(all()).toEqual(split);
    await outside("A"); // the typing is newer than what this drops, and can still be undone
    await pressAll(() => expect(pagesOf("a2")).toEqual(["B"]));
  });

  it("a step that can never be used holds no other step back", async () => {
    await move("c2", "b4");
    await cutPaste("a2", "b1");
    await outside("A");
    route = "C";
    expect(undo()).toBe(false);
    expect(toasts().map((toast) => toast.message)).toEqual([DISCARDED]);
  });

  it("nor does it take a place in the history", async () => {
    setRaw(key("d1"), "d1 typed");
    await cutPaste("a2", "b4");
    await outside("A");
    for (let i = 0; i < 199; i++) (i % 2 ? outdentBlock : indentBlock)(key("c4"), 0);
    for (const name of ["C", "D"]) { route = name; for (let i = 0; i < 199; i++) undo(); }
    undo();
    expect(shown("D")[0]).toBe("TODO d1");
  });

  it("only the steps a dropped one touched go: the cut under it can still be undone", async () => {
    await cutOnly("a2");
    await move("b2", "c4");
    await pasteAfter("b4");
    await outside("C");
    route = "B"; expect(undo()).toBe(true);
    route = "A"; expect(undo()).toBe(true);
    expect(shown("A")).toEqual(["TODO a1", "  a5", "a2", "a3", "a4"]);
    expect([pagesOf("a2"), pagesOf("b2")]).toEqual([["A"], ["C"]]);
  });

  it("steps on pages no dropped step touched stay, and so do newer ones", async () => {
    setRaw(key("c1"), "c1 typed");
    setRaw(key("d1"), "d1 typed");
    await move("a2", "b4");
    setRaw(key("b1"), "b1 typed");
    await outside("A");
    for (const name of ["B", "D", "C"]) { route = name; expect(undo()).toBe(true); }
    expect([shown("B")[0], shown("C")[0], shown("D")[0]]).toEqual(["TODO b1", "TODO c1", "TODO d1"]);
    expect(pagesOf("a2")).toEqual(["B"]);
    expect(told()).toBe(false);
    route = "B";
    expect(undo()).toBe(false);
    expect(told()).toBe(true);
  });

  it("an empty history that lost nothing says nothing", () => {
    expect(undo()).toBe(false);
    redo();
    setRaw(key("a1"), "a1 typed");
    undo(); undo();
    expect(toasts()).toEqual([]);
  });
});

it("retiring a day of the feed drops its steps with the older ones they rest on", async () => {
  indentBlock(key("b2"), 0);
  await move("a2", "b4");
  await saved();
  unpin.forEach((release) => release());
  const extra = Array.from({ length: 10 }, (_, i) => ({ ...page("A", [block("x")]), id: `journals/E${i}.md`, name: `E${i}`, title: `E${i}`, day: 20260101 + i }) as never);
  loadFeed([...NAMES.map((name) => structuredClone(files.get(name)!)), ...extra]);
  expect(retireFeedPages(["A"])).toEqual(["A"]);
  const before = all();
  await pressAll(() => expect(all()).toEqual(before));
});

/** Random histories. Every block has a label of its own; a copy never arises here. */
const SEEDS = 24, STEPS = 28;
const random = (seed: number) => () => { // mulberry32
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
it.each([0, 1, 2, 3])("random edits, moves, saves, outside changes, closings, undos and redos leave each block on one page (group %i)", async (group) => {
  const count = { undo: 0, redo: 0, told: 0, moved: 0, back: 0 };
  for (let seed = group * SEEDS + 1; seed <= (group + 1) * SEEDS; seed++) {
    if (seed > group * SEEDS + 1) { stop(); await start(); }
    const next = random(seed), below = (n: number) => Math.floor(next() * n), log: string[] = [];
    if (seed % 3 > 0) toggleUndoRedoMode();
    const names = NAMES.slice(0, 3);
    const labelsOn = (name: string) => shown(name).map((line) => line.trim().split(" ").find((word) => !/^[A-Z]+$/.test(word))!).filter(Boolean);
    const labels = () => names.flatMap(labelsOn);
    const excused = new Set<string>(); // deleted by the user or removed outside
    const cut = new Set<string>(); // on no page between the cut's step and the paste's
    const paired = new Set<string>(); // cut and pasted as the same block
    const plain = new Set<string>(); // of those, the cuts whose undone paste gave way to a new edit: plain deletions
    const remade = new Set<string>(); // brought back by Redo, whose steps have no tag
    let made = 0, pasted = false, from = ""; // the page the last moved block left
    // Three histories of four are short: linked steps, one page that changes or closes, and presses on any page.
    const linked = () => next() < 0.7 ? 20 : 7, away = () => next() < 0.5 ? 10 : 12;
    const plan = seed % 4 === 0 ? null : next() < 0.5 ? [linked(), linked(), away(), 14, 14, 14] : [linked(), linked(), ...Array<number>(8).fill(14), away(), 18, 18, 18];
    for (let step = 0; step < (plan?.length ?? STEPS); step++) {
      route = names[below(3)];
      names.forEach(open);
      const live = labels(), some = () => live[below(live.length)], label = some();
      // Often onto the page the last one left: steps that rest on each other.
      const near = from && next() < 0.5 ? labelsOn(from) : [], other = near.length ? near[below(near.length)] : some();
      const before = new Set(live), then = pasted ? next() : 1;
      const dice = plan ? plan[step] : then < 0.4 ? 14 : then < 0.7 ? 20 : below(24); // after a paste often an undo, or another cut and paste on top of it
      pasted = false;
      const at = `seed ${seed}: ${log.join("; ")}`;
      if (dice < 10 || dice >= 20) for (const each of paired) if (!before.has(each)) plain.add(each);
      if (dice < 2) { log.push(`type ${label}`); setRaw(key(label), `${doc.byId[key(label)].raw} t${step}`); }
      else if (dice < 3) { log.push(`indent ${label}`); indentBlock(key(label), 0); }
      else if (dice < 4) { log.push(`outdent ${label}`); outdentBlock(key(label), 0); }
      else if (dice < 5) {
        const fresh = `n${++made}`;
        log.push(`make ${fresh} after ${label}`);
        const id = key(label);
        withUndoUnit(`make ${fresh}`, [doc.byId[id].page], () => { setRaw(insertSiblingAfterSubtree(id, () => {})!, fresh); return true; });
      }
      else if (dice < 6) {
        log.push(`delete ${label}`);
        deleteBlock(key(label));
        for (const gone of before) if (!labels().includes(gone)) excused.add(gone);
      }
      else if (dice < 7 || dice >= 20) {
        log.push(`cut ${label}, paste after ${other}`);
        const id = key(label);
        from = doc.byId[id].page;
        await copyBlockOutline("cut", label, buildClipboardPayload([id])!);
        deleteBlock(id);
        const taken = live.filter((each) => !labels().includes(each));
        for (const gone of taken) cut.add(gone);
        // Another step, over two pages, and one of the three pages changing or closing before the paste or after it.
        const [one, two] = [some(), some()].map((each) => labels().includes(each) ? each : null), late = next() < 0.3;
        const disturb = async () => { const name = names[below(3)]; log.push(`disturb ${name}`); if (next() < 0.5) await outside(name, `o${++made}`, next() < 0.5); else await leave(name); };
        if (!plan && one && two && next() < 0.7) {
          log.push(`between: ${one}, ${two}`);
          if (next() < 0.5) await move(one, two); else cycleTasks([key(one), key(two)]);
          if (!late) { await disturb(); names.forEach(open); }
        }
        const target = labels().includes(other) ? other : names.map(shown).find((lines) => lines.length)?.[0].trim().split(" ").pop();
        if (target) await pasteClipboardPayload(key(target), peekClipboardPayload()!);
        for (const each of taken) if (doc.byId[id]) { paired.add(each); plain.delete(each); } else paired.delete(each); // else it was pasted as a copy
        if (!plan && (late || next() < 0.3)) await disturb();
        pasted = true;
        for (const gone of cut) if (!labels().includes(gone)) excused.add(gone);
      }
      else if (dice < 10) { log.push(`move ${label} after ${other}`); from = doc.byId[key(label)].page; if (await move(label, other)) count.moved++; }
      else if (dice < 11) { const name = names[below(3)]; log.push(`outside ${name}`); await outside(name, `o${++made}`, next() < 0.5); }
      else if (dice < 12) {
        const name = names[below(3)];
        log.push(`outside removes from ${name}`);
        await saved();
        await outside(name, "", next() < 0.5, (blocks) => blocks.slice(1));
        for (const gone of before) if (!labels().includes(gone)) excused.add(gone);
      }
      else if (dice < 13) { const name = names[below(3)]; log.push(`close ${name}`); await leave(name); }
      else if (dice < 14) { log.push("save"); await saved(); }
      else {
        const back = dice < 18, gone = new Set<string>();
        // What a press takes off its last page comes back by pressing on in the same direction.
        for (let press = 0; press === 0 || gone.size && press < 60; press++) {
          if (press) route = names[press % 3];
          const had = new Set(labels()), tag = back ? undoTopTag() : null;
          log.push(back ? `undo on ${route}` : `redo on ${route}`);
          setToasts([]);
          if (back) undo(); else redo();
          if (told()) count.told++;
          count[back ? "undo" : "redo"]++;
          await transferred();
          const now = labels();
          expect(now.filter((each, i) => now.indexOf(each) !== i), `doubled. ${log.join("; ")}`).toEqual([]);
          if (!back) for (const each of now) if (!had.has(each)) remade.add(each);
          for (const each of had) if (!now.includes(each)) {
            const unmade = tag === `make ${each}` || back && tag === null && remade.has(each);
            expect(unmade || cut.has(each) && (!back || tag === "clipboard-paste") || excused.has(each), `${each} is lost. ${log.join("; ")}`).toBe(true);
            if (paired.has(each) && !unmade && (back || !plain.has(each)) && !excused.has(each)) gone.add(each);
          }
          for (const each of now) if (gone.delete(each)) count.back++;
        }
        expect([...gone], `does not come back. ${log.join("; ")}`).toEqual([]);
      }
      const now = labels();
      expect(now.filter((each, i) => now.indexOf(each) !== i), `doubled. ${at}; ${log.at(-1)}`).toEqual([]);
    }
  }
  expect(Math.min(count.undo, count.redo, count.moved, count.told), JSON.stringify(count)).toBeGreaterThan(SEEDS / 4);
  expect(count.back).toBeGreaterThan(0);
});
