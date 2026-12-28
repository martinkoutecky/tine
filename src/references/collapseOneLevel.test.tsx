// GH #1022: "Collapse (one level)" folds the deepest open level under the block in play, the block itself last.
import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { resetStore, undo } from "../document";
import { runGlobalCommand } from "../actions/keybindings";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { contextMenu, setContextMenu } from "../ui";
import { loadSingle } from "../document/workingSet";
import { selectBlock } from "../actions";
import { doc, setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import type { ParsedQuery, Source } from "../query/queryIr";
import { readEdnOptions } from "../render/edn";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "../query/queryResultCache";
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
    children: [{ id: "kid", raw: "Kid row", collapsed: false, children: [{ id: "grand", raw: "Grand row", collapsed: false, children: [] }] }],
  }], ...readNow() }];
  vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev: "0", answer: blockRunResult(groups) }));
}
function mount() {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(() => <Block id="query" />, root) };
}
const shown = (root: HTMLElement, id: string) => root.querySelector(`.query-group [data-block-id="${id}"]`) !== null;
/** A result row drawn with its children hidden. */
const folded = (root: HTMLElement, id: string) => root.querySelector(`.query-group [data-block-id="${id}"]`)?.classList.contains("collapsed") ?? false;

const press = async () => { run("editor/collapse-one-level"); await settle(); };
const tree = () => loadSingle({ name: "Tree", kind: "page", title: "Tree", pre_block: null, blocks: [
  { id: "a", raw: "A", collapsed: false, children: [
    { id: "a1", raw: "A1", collapsed: false, children: [{ id: "a11", raw: "A11", collapsed: false, children: [] }] },
    { id: "a2", raw: "A2", collapsed: false, children: [] }] },
  { id: "b", raw: "B", collapsed: false, children: [{ id: "b1", raw: "B1", collapsed: false, children: [] }] },
] });
const flags = (...ids: string[]) => ids.map((id) => doc.byId[id].collapsed);

describe("Collapse (one level) (GH #1022)", () => {
  afterEach(() => resetTabsToJournals());

  it("folds the deepest open level first and the block itself last, never its siblings, one undo step each", async () => {
    tree();
    selectBlock("a");
    await press();
    expect(flags("a", "a1", "b")).toEqual([false, true, false]);
    await press();
    expect(flags("a", "a1", "b")).toEqual([true, true, false]);
    await press();
    expect(flags("a", "a1", "b")).toEqual([true, true, false]);
    undo();
    expect(flags("a", "a1")).toEqual([false, true]);
  });

  it("with no block in play folds the deepest open level of the page", async () => {
    resetPaneLayoutToSingle();
    tree();
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Tree", pageKind: "page" });
    await press();
    expect(flags("a", "a1", "b")).toEqual([false, true, false]);
    await press();
    expect(flags("a", "a1", "b")).toEqual([true, true, true]);
  });

  it("is named apart from the old command, which keeps its id", () => {
    const names = Object.fromEntries(paletteCommands().map((c) => [c.id, c.label]));
    expect(names["editor/collapse-children"]).toBe("Collapse children");
    expect(names["editor/collapse-one-level"]).toBe("Collapse (one level)");
  });

  it("folds query results through their own rows and leaves the source file alone", async () => {
    load("{{query (task TODO)}}");
    const { root, dispose } = mount();
    try {
      await settle();
      selectBlock("query");
      run("editor/expand-children");
      await settle();
      expect(shown(root, "grand")).toBe(true);
      await press();
      expect(folded(root, "kid")).toBe(true);
      expect(folded(root, "todo")).toBe(false);
      await press();
      expect(folded(root, "todo")).toBe(true);
      expect(flags("todo", "kid")).toEqual([false, false]);
      expect(doc.byId.query.raw).not.toContain("collapsed::");
    } finally { dispose(); }
  });

  it("from the menu of a result row folds that row only, writing no file", async () => {
    load("{{query (task TODO)}}");
    const { root, dispose } = mount();
    try {
      await settle();
      root.querySelector('.query-group [data-block-id="todo"] .block-main')!
        .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
      const menu = contextMenu() as { blockId: string; row?: { id: string; surface: unknown } };
      expect(menu.row?.id).toBe("todo");
      runGlobalCommand("editor/collapse-one-level"); // a key with nothing selected or edited: not the menu's row
      const { runCommand } = await import("../actions/commandRegistry");
      runCommand("editor/collapse-one-level", { ids: [menu.blockId], row: menu.row });
      await settle();
      expect(folded(root, "todo")).toBe(true);
      expect(flags("todo", "kid", "src")).toEqual([false, false, false]);
    } finally { setContextMenu(null); dispose(); }
  });
});
