import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { flushChangeKeys } from "../changeKeys";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "../render/BlockView";
import { QueryMacro } from "./QueryMacro";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { resetStore } from "../document";
import { setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import type { ParsedQuery, Source } from "./queryIr";
import { readEdnOptions } from "../render/edn";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { resetNearObserverForTests } from "../lazyObserve";
import type { RefGroup } from "../types";
import { holdReadingPlace } from "../navigation/readingPlace";

beforeAll(async () => { await initParser(); });
afterEach(() => {
  resetNearObserverForTests();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  resetSharedQueryResultsForTests();
  resetStore();
  localStorage.clear();
  document.body.innerHTML = "";
});
beforeEach(() => {
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (text, _dialect, properties) => {
    const trimmed = text.trim();
    const split = /^([\s\S]*?[)\]"])\s*(\{:[\s\S]*\})$/.exec(trimmed);
    const [original, og_options] = split && !trimmed.startsWith("{") ? [split[1], split[2]] : [trimmed, ""];
    const view = Object.fromEntries((properties ?? []).filter(([key]) => key === "tine.view").map(([, value]) => ["view", value]));
    return {
      query: { anchor: "block", filter: { kind: "raw", text: original, diagnostic_kind: "not_applicable" }, diagnostics: [],
        source: { kind: "og", original, og_options } as Source },
      view, legacy_table: readEdnOptions(og_options)?.table ?? false,
    } as ParsedQuery;
  });
});

const tick = () => new Promise<void>((resolve) => setTimeout(resolve, 0));
const settle = async () => { await tick(); await tick(); await tick(); };
const node = (id: string, raw: string, parent: string | null, children: string[] = []): StoreNode => ({ id, raw, collapsed: false, parent, page: "Tasks", children, ...blockNow() });
const page = (roots: string[]): FeedPage => ({ name: "Tasks", kind: "page", title: "Tasks", preBlock: null, roots, format: "md", readOnly: false, guide: false, ...pageNow() });

/** A query host (`query`) and its one result `todo`, which has a child `kid` that has a child `grand`. In a
 *  query's results the rows below the hit start folded (OG). */
function load(queryRaw: string) {
  setDoc({
    byId: {
      query: node("query", queryRaw, null),
      src: node("src", "Source page block", null),
      todo: node("todo", "TODO Result row", "src", ["kid"]),
      kid: node("kid", "Kid row", "todo", ["grand"]),
      grand: node("grand", "Grand row", "kid"),
    },
    pages: [page(["query", "src"])], feed: ["Tasks"], loaded: true,
  });
  setDoc("byId", "src", "children", ["todo"]);
  const groups: RefGroup[] = [{ page: "Tasks", kind: "page", blocks: [{
    id: "todo", raw: "TODO Result row", marker: "TODO", collapsed: false,
    children: [],
  }], ...readNow() }];
  vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev: "0", answer: blockRunResult(structuredClone(groups)) }));
}
function mount() {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(() => <Block id="query" />, root) };
}


const runs = () => (backend().queryRun as unknown as { mock: { calls: unknown[] } }).mock.calls.length;

// GH #944. Model the changing height of the live query above a visible row.
function readerBelow(root: HTMLElement) {
  const scroller = document.createElement("div");
  const marker = document.createElement("div");
  marker.dataset.blockId = "below";
  document.body.append(scroller);
  scroller.append(root, marker);
  scroller.scrollTop = 500;
  scroller.getBoundingClientRect = () => new DOMRect(0, 0, 600, 400);
  const y = () => 550 + (root.querySelector('[data-block-id="todo"]') ? 100 : 0) - scroller.scrollTop;
  marker.getBoundingClientRect = () => new DOMRect(0, y(), 600, 40);
  return { y, release: holdReadingPlace(scroller) };
}

describe("GH #944: a rerun that replaces an answer holds the reader", () => {
  it("holds the row through the first and second answers", async () => {
    load("{{query (task TODO)}}");
    const { root, dispose } = mount();
    const reader = readerBelow(root);
    const top = reader.y();
    try {
      await settle();
      expect(runs()).toBeGreaterThan(0);
      await vi.waitFor(() => expect(root.querySelector('[data-block-id="todo"]')).not.toBeNull());
      expect(reader.y()).toBe(top);
      vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev: "0", answer: blockRunResult([{ page: "Tasks", kind: "page", blocks: [], ...readNow() }]) }));
      flushChangeKeys(true);
      await vi.waitFor(() => expect(root.querySelector('[data-block-id="todo"]')).toBeNull());
      await settle();
      expect(reader.y()).toBe(top);
    } finally { reader.release(); dispose(); }
  });

  it("a section hidden while empty holds the reader when its answer empties and refills", async () => {
    load("{{query (task TODO)}}");
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <QueryMacro body="query (task TODO)" title="Scheduled & Deadline" hideWhenEmpty builtIn />, root);
    const reader = readerBelow(root);
    const top = reader.y();
    try {
      await vi.waitFor(() => expect(root.querySelector(".query-slot .query-block")).not.toBeNull(), { timeout: 4000 });
      expect(reader.y()).toBe(top);
      const slot = root.querySelector(".query-slot")!;
      vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev: "0", answer: blockRunResult([]) }));
      flushChangeKeys(true);
      await vi.waitFor(() => expect(root.querySelector(".query-block")).toBeNull(), { timeout: 4000 });
      expect(reader.y()).toBe(top);
      vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev: "0", answer: blockRunResult([{ page: "Tasks", kind: "page", blocks: [{
        id: "todo", raw: "TODO Result row", marker: "TODO", collapsed: false, children: [] }], ...readNow() }]) }));
      flushChangeKeys(true);
      await vi.waitFor(() => expect(root.querySelector(".query-slot .query-block")).not.toBeNull(), { timeout: 4000 });
      await settle();
      expect(reader.y()).toBe(top);
      expect(slot.isConnected).toBe(true);
    } finally { reader.release(); dispose(); }
  });
});
