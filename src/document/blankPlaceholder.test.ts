// A page with no body is shown as one blank bullet, seeded by `ensureEmptyBlock`
// (the one seeder), and saving that bullet untouched writes no body
// (`lonePlaceholder`, the one predicate: the save, the host echo comparison and
// the day move's destination ask it). Each case opens real file bytes through
// the browser core, goes through the app's entry points and checks the bytes the
// save writes.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { initParser } from "../render/parse";
import { loadBrowserCore } from "../interface/browserCore";
import { backend } from "../interface/backend";
import { graphReads } from "../interface/graphForwards";
import { openMockGraph } from "../interface/mockGraph";
import { installDiskHost } from "../diskHost.test.support";
import { bindTestHost } from "./host/wiring.test.support";
import { localDayKey } from "../journal";
import { editingId, startEditing } from "../editorController";
import { appendToTodayJournal, beginPageHeaderEdit, ensureEmptyBlock, flushPage, installAliasDraftRouteHandler, loadFeed, loadRoutedPage, moveDayBlocks, pageByName, resetStore } from "./index";
import { markDirty } from "./host/wiring";
import { installPageContent, loadSingle } from "./workingSet";
import { doc } from "./model";
import { emptyPage, lonePlaceholder } from "./convert";
import type { PageDto, PageRead } from "../types";

beforeAll(() => initParser());
beforeEach(() => resetStore());
afterEach(() => { installAliasDraftRouteHandler(() => {}); vi.restoreAllMocks(); });

let disk: Map<string, PageDto & { rev: string }>;
let text: Map<string, string>;

/** Open `files` as the graph; each save goes through the core, and `text` holds the bytes it wrote. */
async function graph(files: Record<string, string>) {
  const mock = openMockGraph(new Map(Object.entries(files)));
  const reads = graphReads(mock.read);
  const { BrowserGraph } = await loadBrowserCore();
  const paths = Object.keys(files);
  const core = new BrowserGraph(paths, paths.map(p => new TextEncoder().encode(files[p])), '{"editable":true}');
  disk = new Map();
  text = new Map(Object.entries(files));
  for (const path of paths) {
    const { page } = await mock.current().page(path);
    if (page) disk.set(path, { ...structuredClone(page), rev: "r0" });
  }
  const current = (page: PageRead | null) => page && disk.has(page.id) ? structuredClone(disk.get(page.id)!) as PageRead : page;
  const api = backend();
  vi.spyOn(api, "getPage").mockImplementation(async (name, kind) => current(await reads.getPage(name, kind)));
  vi.spyOn(api, "journalDay").mockImplementation(async day => {
    const answer = await reads.journalDay(day);
    const page = current(answer.page);
    return { ...answer, page: page && { ...page, day } };
  });
  vi.spyOn(api, "resolvePage").mockImplementation(reads.resolvePage);
  vi.spyOn(api, "getPageByPath").mockImplementation(async (path, source) => current(await reads.getPageByPath(path, source)));
  vi.spyOn(api, "resolveBlocks").mockImplementation(async ids => ids.map(() => null));
  // A bound graph's window has a page open.
  expect(loadSingle({ name: "Elsewhere", kind: "page", title: "Elsewhere", id: "pages/Elsewhere.md", pre_block: null, blocks: [] })).toBeNull();
  let rev = 0;
  installDiskHost(await bindTestHost(), {
    read: (path) => disk.get(path) ?? null,
    write: (path, dto) => {
      const reply = JSON.parse(core.submit_page_json(path, JSON.stringify(dto), core.version(path)));
      expect(reply).toHaveProperty("written.text");
      text.set(path, reply.written.text);
      disk.set(path, { ...structuredClone(dto), rev: `r${++rev}` });
      return `r${rev}`;
    },
  });
}

/** Open page `name` as its route does, and show it: the view seeds a page with no body. */
async function openShown(name: string) {
  const dto = await backend().getPage(name, "page");
  expect(loadRoutedPage(dto!)).toBeNull();
  ensureEmptyBlock(name, { afterProperties: true });
}

const raws = (name: string) => (pageByName(name)?.roots ?? []).map(id => doc.byId[id].raw);
const todayPath = () => {
  const d = new Date();
  return `journals/${d.getFullYear()}_${String(d.getMonth() + 1).padStart(2, "0")}_${String(d.getDate()).padStart(2, "0")}.md`;
};

it("only one childless block with blank text is the placeholder", async () => {
  await graph({});
  const cases: [string, [string, string[]][], boolean][] = [
    ["empty text", [["", []]], true],
    ["spaces and a tab", [[" \t ", []]], true],
    ["no-break space", [[" ", []]], true],
    ["byte-order mark", [["﻿", []]], true],
    ["next line (U+0085) is not blank to JavaScript", [["\u0085", []]], false],
    ["zero-width space", [["​", []]], false],
    ["text", [["x", []]], false],
    ["a blank parent", [["", ["child"]]], false],
    ["two blank roots", [["", []], ["", []]], false],
    ["no roots", [], false],
  ];
  for (const [label, roots, placeholder] of cases) {
    const blocks = roots.map(([raw, children], i) => ({ id: `r${i}`, raw, collapsed: false,
      children: children.map((c, j) => ({ id: `r${i}c${j}`, raw: c, collapsed: false, children: [] })) }));
    resetStore();
    expect(loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, blocks })).toBeNull();
    expect(lonePlaceholder(pageByName("P")!.roots), label).toBe(placeholder ? "r0" : null);
  }
});

it.each([
  ["no body", ""], ["one empty bullet", "-"], ["a bullet of spaces", "-   "], ["a no-break space", "-  "],
  ["a zero-width space", "- ​"], ["page properties", "alias:: x\n"], ["page properties and an empty bullet", "alias:: x\n- "],
  ["a bulleted property line", "- alias:: x"], ["an id-only block", "- id:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f"],
  ["an empty block with a child", "-\n  - child"], ["two empty bullets", "-\n-"],
])("a shown page with %s, saved untouched, keeps its file", async (_label, file) => {
  await graph({ "pages/P.md": file });
  await openShown("P");
  markDirty("P", "save-block");
  expect(await flushPage("P")).toBe(true);
  // Develop's bytes: an untouched blank bullet is not written back.
  const kept = { "-": "", "-   ": "", "-  ": "", "alias:: x\n- ": "alias:: x", "- alias:: x": "alias:: x" }[file] ?? file;
  expect(text.get("pages/P.md")).toBe(kept);
});

it("a quick capture into today's empty journal, loaded by the feed and not yet shown, writes no empty bullet before it", async () => {
  const path = todayPath();
  await graph({ [path]: "" });
  const { page } = await backend().journalDay(localDayKey());
  expect(loadFeed([page!])).toBe("published");
  expect(await appendToTodayJournal("- captured")).toBe(true);
  expect(text.get(path)).toBe("- captured");
});

it("a read-only journal day with no body, loaded by the feed, shows no block", async () => {
  const path = todayPath();
  await graph({ [path]: "" });
  const { page } = await backend().journalDay(localDayKey());
  expect(loadFeed([{ ...page!, read_only: true }])).toBe("published");
  expect(pageByName(page!.name)!.roots).toEqual([]);
  expect(ensureEmptyBlock(page!.name, { afterProperties: true })).toBeNull();
});

it("the day move drops the blank bullet below an open page-header editor", async () => {
  await graph({ "pages/P.md": "alias:: x", "pages/Src.md": "- moved note" });
  await openShown("P");
  expect(beginPageHeaderEdit("P")).toBeTruthy();
  ensureEmptyBlock("P", { afterProperties: true });
  expect(raws("P")).toEqual(["alias:: x", ""]);
  const src = await backend().getPage("Src", "page");
  expect(loadRoutedPage(src!)).toBeNull();
  const { moved, persisted } = moveDayBlocks("Src", "P", "Moved to [[P]]");
  expect(moved).toBe(1);
  expect(await persisted).toBeTruthy();
  expect(raws("P")).toEqual(["alias:: x", "moved note"]);
  await vi.waitFor(() => expect(text.get("pages/P.md")).toBe("alias:: x\n\n- moved note"));
});

it("an editor on the seeded bullet of a page with no file stays on it when the host's answer reloads it", async () => {
  await graph({});
  expect(loadSingle(emptyPage("P", "page"))).toBeNull();
  ensureEmptyBlock("P", { afterProperties: true }); // the view shows its bullet
  startEditing(pageByName("P")!.roots[0], 0);
  installPageContent("P", null, "pages/P.org"); // still no file, now spelled as Org: a reload
  expect(pageByName("P")!.format).toBe("org");
  const [bullet] = pageByName("P")!.roots;
  expect(raws("P")).toEqual([""]);
  expect(editingId()).toBe(bullet);
});

it("an editor on the bullet of an empty file closes when an external edit leaves the file with no body", async () => {
  await graph({ "pages/P.md": "" });
  await openShown("P");
  startEditing(pageByName("P")!.roots[0], 0);
  installPageContent("P", { ...disk.get("pages/P.md")!, pre_block: "alias:: x", rev: "r9" });
  expect(pageByName("P")!.roots).toEqual([]);
  expect(editingId()).toBeNull();
});
