// @vitest-environment jsdom
import { afterEach, beforeAll, expect, it, vi } from "vitest";
const listened = vi.hoisted(() => ({ ids: 0 }));
vi.mock("./document", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./document")>();
  return { ...actual, onBlockRawChanged: (fn: (id: string) => void, ids: Iterable<string>) => {
    const all = [...ids];
    listened.ids += all.length;
    return actual.onBlockRawChanged(fn, all);
  } };
});
import { initParser } from "./text/parse";
import { closeInPageFind, inPageFindMatches, openInPageFind, setInPageFindQuery } from "./inpageFind";
import { loadFeed, resetStore, setRaw } from "./document";
import { resetPaneLayoutToSingle } from "./navigation/panes";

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
