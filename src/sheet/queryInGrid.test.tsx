// A query block with tine.view table/board inside a grid cell draws the query's result once: the view
// belongs to the query, so the block owns no children-source sheet (the one with the "add row" ghost).
import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { blockIsOpaqueSheetView, resetStore } from "../document";
import { backend } from "../interface/backend";
import { setDoc, type Node, type FeedPage } from "../document/model";
import { current } from "../navigation";
import { resetCellSelectionForTests } from "./selection";
import { computeSheetExport } from "./staticExport";
import { resetSharedQueryResultsForTests } from "../query/queryResultCache";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import type { BlockDto, RefGroup } from "../types";

beforeAll(async () => { await initParser(); });
afterEach(() => {
  vi.restoreAllMocks();
  resetSharedQueryResultsForTests();
  resetCellSelectionForTests();
  resetStore();
  current().openRoute({ kind: "journals" }, { inPlace: true });
  document.body.innerHTML = "";
});

const PAGE = "Sheet";
const n = (id: string, raw: string, parent: string | null, children: string[] = []): Node =>
  ({ id, raw, collapsed: false, parent, page: PAGE, children, ...blockNow() });
const row = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [], properties: [["status", "open"]] });
const groups = (): RefGroup[] => [{ page: PAGE, kind: "page", blocks: [row("r1", "TODO A"), row("r2", "TODO B")], ...readNow() }];

function load(byId: Record<string, Node>, root: string) {
  setDoc({
    byId,
    pages: [{ name: PAGE, kind: "page", title: PAGE, preBlock: null, roots: [root], format: "md", readOnly: false, guide: false, ...pageNow() } as FeedPage],
    feed: [PAGE], loaded: true,
  });
  const parse = backend().parseQuery.bind(backend());
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (...args) => {
    const parsed = await parse(...args);
    return { ...parsed, block_presentation: undefined };
  });
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
  vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
  vi.spyOn(backend(), "printQuery").mockResolvedValue("(task TODO)");
}

describe.each(["table", "board"] as const)("a %s-view query inside a grid draws its result once", (view) => {
  const queryRaw = `{{query (task TODO)}}\ntine.view:: ${view}`;
  const inCell = (children: string[]): Record<string, Node> => ({
    grid: n("grid", "Grid\ntine.view:: grid", null, ["row"]),
    row: n("row", "", "grid", ["q"]),
    q: n("q", queryRaw, "row", children),
  });
  const shapes: Record<string, () => void> = {
    "in a cell": () => load(inCell([]), "grid"),
    "as a bullet inside a cell": () => load({
      grid: n("grid", "Grid\ntine.view:: grid", null, ["row"]),
      row: n("row", "", "grid", ["c"]),
      c: n("c", "Cell", "row", ["q"]),
      q: n("q", queryRaw, "c"),
    }, "grid"),
    "in a cell, with a child block": () => load({ ...inCell(["k"]), k: n("k", "a child of the query block", "q") }, "grid"),
    "control: on a page, no grid": () => load({ q: n("q", queryRaw, null) }, "q"),
  };
  it.each(Object.keys(shapes))("%s", async (shape) => {
    shapes[shape]();
    const root = document.createElement("div"); document.body.appendChild(root);
    const dispose = render(() => <Block id={shape.startsWith("control") ? "q" : "grid"} />, root);
    const sheet = view === "table" ? ".sheet-table" : ".sheet-board";
    try {
      await vi.waitFor(() => expect(root.querySelector(sheet)).not.toBeNull());
      await new Promise((r) => setTimeout(r, 50));
      expect(root.querySelectorAll(".sheet-add-row-ghost")).toHaveLength(0);
      expect(root.querySelectorAll(sheet)).toHaveLength(1);
      // The child is the query block's ordinary child, as the keyboard's order and the export have it.
      if (shape.includes("child")) expect(root.textContent).toContain("a child of the query block");
      expect(blockIsOpaqueSheetView("q")).toBe(false);
      const owner = { id: "q", raw: queryRaw, collapsed: false, children: [], breadcrumb: [], properties: [["tine.view", view]] as [string, string][] };
      expect(computeSheetExport({ page: PAGE, path: [0], fp: "fp", omitted: 0, owner, rows: [] }, { now: new Date(), workflow: "todo" })).toBeNull();
    } finally { dispose(); }
  });
});
