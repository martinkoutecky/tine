// @vitest-environment jsdom
import { afterEach, beforeAll, expect, it, vi } from "vitest";
const listened = vi.hoisted(() => ({ ids: 0 }));
const parsed = vi.hoisted(() => ({ blocks: 0 }));
vi.mock("./interface/wasm/lsdoc_wasm.js", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./interface/wasm/lsdoc_wasm.js")>();
  return { ...actual, parse_block_bundle_json: (...args: Parameters<typeof actual.parse_block_bundle_json>) => {
    parsed.blocks++;
    return actual.parse_block_bundle_json(...args);
  } };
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

it.each([4000, 8192])("the first letter parses each of %i blocks once, and the second none", (n) => {
  const ids = Array.from({ length: n }, (_, i) => `n${i}`);
  setDoc({ loaded: true, feed: ["P"], pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ids, format: "md", readOnly: false, guide: false }],
    byId: Object.fromEntries(ids.map((id, i) => [id, { id, raw: i % 10 ? `alpha ${n} ${i}` : `needle ${n} ${i}`, collapsed: false, parent: null, page: "P", children: [] }])) });
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "P", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  clearParseCache();
  openInPageFind();
  const parses = (word: string) => { parsed.blocks = 0; setInPageFindQuery(word); expect(inPageFindMatches()).toHaveLength(Math.ceil(n / 10)); return parsed.blocks; };
  expect(parses("ne")).toBe(n);
  expect(parses("nee")).toBe(0);
});
