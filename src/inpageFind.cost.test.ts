// @vitest-environment jsdom
import { blockNow, pageNow } from "./tests/shownNow.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
const listened = vi.hoisted(() => ({ ids: 0 }));
const parsed = vi.hoisted(() => ({ blocks: 0, whole: 0 }));
vi.mock("./interface/wasm/lsdoc_wasm.js", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./interface/wasm/lsdoc_wasm.js")>();
  return { ...actual,
    shown_block_json: (...args: Parameters<typeof actual.shown_block_json>) => { parsed.blocks++; return actual.shown_block_json(...args); },
    parse_block_bundle_json: (...args: Parameters<typeof actual.parse_block_bundle_json>) => { parsed.whole++; return actual.parse_block_bundle_json(...args); },
  };
});
vi.mock("./document", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./document")>();
  return { ...actual, onBlockRawChanged: (fn: (id: string) => void, ids: Iterable<string>) => {
    const all = [...ids];
    listened.ids += all.length;
    return actual.onBlockRawChanged(fn, all);
  } };
});
import { clearParseCache, initParser } from "./text/parse";
import { closeInPageFind, inPageFindMatches, openInPageFind, setInPageFindQuery } from "./inpageFind";
import { loadFeed, resetStore, setRaw } from "./document";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { setDoc } from "./document/model";
import { buildBlockFindModel } from "./render/shown";

beforeAll(async () => { await initParser(); });
afterEach(() => { setInPageFindQuery(""); closeInPageFind({ restoreFocus: false }); resetStore(); });

it("a longer word listens to no block again, and an edit still moves the hits of the word on screen", () => {
  const blocks = Array.from({ length: 200 }, (_, i) => ({ id: `b${i}`, raw: i % 10 ? `text ${i}` : `needle ${i}`, collapsed: false, children: [] }));
  loadFeed([{ name: "P", title: "P", kind: "page", pre_block: null, format: "md", blocks }]);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "P", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  openInPageFind();
  setInPageFindQuery("ne");
  expect(inPageFindMatches()).toHaveLength(20);
  const first = listened.ids;
  expect(first).toBeGreaterThanOrEqual(200);
  for (const word of ["nee", "need", "needle"]) { setInPageFindQuery(word); expect(inPageFindMatches()).toHaveLength(20); }
  expect(listened.ids).toBe(first);
  setRaw("b1", "a needle more");
  expect(inPageFindMatches().map((hit) => hit.blockId).slice(0, 3)).toEqual(["b0", "b1", "b10"]);
  setRaw("b0", "need");
  expect(inPageFindMatches()).toHaveLength(20);
  setInPageFindQuery("need");
  expect(inPageFindMatches()).toHaveLength(21);
});

it.each([[4000, ""], [8192, ""], [4000, "\nstatus:: [[active]] now\nowner:: someone"], [8192, "\nstatus:: [[active]] now\nowner:: someone"]])("the first letter reads each of %i blocks%j once, and the second none", (n, rows) => {
  const ids = Array.from({ length: n }, (_, i) => `n${i}`);
  setDoc({ loaded: true, feed: ["P"], pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ids, format: "md", readOnly: false, guide: false, ...pageNow() }],
    byId: Object.fromEntries(ids.map((id, i) => [id, { id, raw: (i % 10 ? `alpha ${n} ${i}` : `yxz ${n} ${i}`) + rows, collapsed: false, parent: null, page: "P", children: [], ...blockNow() }])) });
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "P", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  clearParseCache();
  openInPageFind();
  const reads = (word: string) => {
    parsed.blocks = parsed.whole = 0; setInPageFindQuery(word);
    expect(inPageFindMatches()).toHaveLength(Math.ceil(n / 10)); return { ...parsed };
  };
  expect(reads("yx")).toEqual({ blocks: n, whole: 0 });
  expect(reads("yxz")).toEqual({ blocks: 0, whole: 0 });
});

it("the text Find searches is the text its pieces give a source to", () => {
  const values = ["plain", "[[Page]], b", "**b** `c`", "\"a, b\"", "TODO x", "> quote", "- item", "<b>h</b> &amp;", "[:b \"x\"]", "((6501b0f0-0000-4000-8000-00000000000a))", "<2026-12-23 Wed>", "[^1]: note", "---", ""];
  const rows = [(v: string) => `t\nk:: ${v}\ntags:: ${v}\nid:: ${v}`, (v: string) => `t\n:PROPERTIES:\n:k: ${v}\n:END:`, (v: string) => `t\n#+k: ${v}`, (v: string) => `> q\nk:: ${v}`, (v: string) => `t\nls-type:: annotation\nk:: ${v}`, (v: string) => v];
  const options = { hiddenProperties: [], linkableProperties: ["tags"], stripLinks: false };
  for (const format of ["md", "org"] as const) for (const value of values) for (const row of rows) for (const whole of [false, true]) {
    const raw = row(value), model = buildBlockFindModel(raw, format, options, whole);
    expect(model.pieces.map(piece => piece.text).join(""), JSON.stringify([raw, format, whole])).toBe(model.text);
  }
});

it("a value the parser refuses reads as written, and the blocks after it as before", () => {
  const options = { hiddenProperties: [], linkableProperties: [], stripLinks: false }, deep = "> ".repeat(1100) + "end";
  const text = (raw: string) => buildBlockFindModel(raw, "md", options).text;
  expect(text(`t\nk:: ${deep}\nm:: **b**`)).toBe(`t\nk:: ${deep}\nm:: b`);
  expect(text("t\nk:: **b**")).toBe("t\nk:: b");
});
