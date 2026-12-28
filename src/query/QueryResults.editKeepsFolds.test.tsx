import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { flushChangeKeys } from "../changeKeys";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { resetStore, setRaw } from "../document";
import { selectBlock } from "../actions";
import { startEditing, endEdit } from "../document/editorController";
import { setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import type { ParsedQuery, Source } from "./queryIr";
import { readEdnOptions } from "../render/edn";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { resetNearObserverForTests } from "../lazyObserve";
import { paletteCommands, installKeybindings } from "../actions/keybindings";
import type { RefGroup } from "../types";

const saveFixture = vi.hoisted(() => ({ actual: null as Record<string, unknown> | null, markDirty: vi.fn(), persistTransfer: vi.fn(async () => true) }));
vi.mock("../document/host/wiring", () => new Proxy({}, {
  get: (_target, key) => key === "then" ? undefined : key === "markDirty" ? saveFixture.markDirty
    : key === "persistTransfer" ? saveFixture.persistTransfer : saveFixture.actual?.[key as string],
  has: () => true,
}));

let disposeKeys: () => void;
beforeAll(async () => {
  saveFixture.actual = await vi.importActual("../document/host/wiring");
  await initParser();
  disposeKeys = installKeybindings();
});
afterAll(() => disposeKeys());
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
const run = (id: string) => paletteCommands().find((c) => c.id === id)!.run();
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
const shown = (root: HTMLElement, id: string) => root.querySelector(`.query-group [data-block-id="${id}"]`) !== null;
/** A result row drawn with its children hidden. */
const folded = (root: HTMLElement, id: string) => root.querySelector(`.query-group [data-block-id="${id}"]`)?.classList.contains("collapsed") ?? false;


const runs = () => (backend().queryRun as unknown as { mock: { calls: unknown[] } }).mock.calls.length;

// GH #851. The run's rows are shallow, so a child shown under an expanded hit is a live source block, not a
// listed row. Typing in it must not re-run the query, and once editing ends the rerun (new row objects) must
// leave every result row as the user left it.
describe("GH #851: editing under a query result", () => {
  it("holds the rerun while a shown child is edited, then reruns with the fold state kept", async () => {
    load("{{query (task TODO)}}");
    const { root, dispose } = mount();
    try {
      await settle();
      expect(folded(root, "kid")).toBe(true);
      selectBlock("query");
      run("editor/expand-children");
      await settle();
      expect(folded(root, "kid")).toBe(false);
      expect(shown(root, "grand")).toBe(true);
      const before = runs();
      const kidRow = root.querySelector('[data-block-id="kid"]');
      startEditing("kid");
      await settle();
      setRaw("kid", "Kid row edited");
      flushChangeKeys(true);
      await settle();
      expect(runs()).toBe(before);
      endEdit("blur" as never);
      flushChangeKeys(true);
      await vi.waitFor(() => expect(runs()).toBe(before + 1), { timeout: 4000 });
      await settle();
      expect(shown(root, "grand")).toBe(true);
      expect(folded(root, "kid")).toBe(false);
      expect(root.querySelector('[data-block-id="kid"]')).toBe(kidRow);
      expect(root.querySelector('[data-block-id="kid"]')?.textContent).toContain("Kid row edited");
    } finally { dispose(); }
  });
});
