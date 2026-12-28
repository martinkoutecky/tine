// A key, a paste or a drag acts on the cell the screen shows as selected, or on nothing.
import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal, Show, type JSX } from "solid-js";
import { Block, SurfaceContext } from "../render";
import { PageView } from "../render/Page";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { cellSel, topSelected } from "../actions";
import { installKeybindings } from "../actions/keybindings";
import { mainPaneRouter as router } from "../navigation/router";
import { resetSharedQueryResultsForTests } from "../query/queryResultCache";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetStore, setRaw, undo } from "../document";
import { reloadPage } from "../document/workingSet";
import { doc, setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import type { BlockDto } from "../types";
import { resetCellSelectionForTests } from "./selection";

class Near {
  constructor(private seen: IntersectionObserverCallback) {}
  observe(target: Element) { this.seen([{ isIntersecting: true, target } as IntersectionObserverEntry], this as never); }
  unobserve() {} disconnect() {} takeRecords() { return []; }
}

const cleanups: (() => void)[] = [];
beforeAll(async () => { await initParser(); });
beforeEach(() => { vi.stubGlobal("IntersectionObserver", Near); });
afterEach(() => {
  while (cleanups.length) cleanups.pop()!();
  resetCellSelectionForTests();
  resetStore();
  router.resetTabsToJournals();
  resetSharedQueryResultsForTests();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

function mount(view: () => JSX.Element): HTMLElement {
  const root = document.createElement("div");
  document.body.append(root);
  cleanups.push(render(view, root), installKeybindings());
  return root;
}

type Tree = Record<string, [raw: string, children?: string[]]>;
/** `tree[id]` is a block's text and children; a block no other names is a root. */
function load(tree: Tree) {
  const parent: Record<string, string> = {};
  for (const [id, [, children = []]] of Object.entries(tree)) for (const child of children) parent[child] = id;
  const page: FeedPage = { name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: Object.keys(tree).filter((id) => !parent[id]), format: "md", readOnly: false, guide: false, ...pageNow() };
  setDoc({
    byId: Object.fromEntries(Object.entries(tree).map(([id, [raw, children = []]]): [string, StoreNode] =>
      [id, { id, raw, collapsed: false, parent: parent[id] ?? null, page: "Sheet", children, ...blockNow() }])),
    pages: [page], feed: ["Sheet"], loaded: true,
  });
}
const raws = () => Object.fromEntries(Object.entries(doc.byId).map(([id, node]) => [id, node.raw]));

function press(cell: Element) {
  cell.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true, button: 0, shiftKey: true }));
  window.dispatchEvent(new MouseEvent("pointerup", { bubbles: true }));
}
function key(name: string, init: KeyboardEventInit = {}) {
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: name, code: name.startsWith("Arrow") ? name : `Key${name.toUpperCase()}`, bubbles: true, cancelable: true, ...init }));
}
function paste(text: string) {
  const event = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "clipboardData", { value: { getData: (type: string) => type === "text/plain" ? text : "", types: ["text/plain"], files: [], items: [] } });
  document.body.dispatchEvent(event);
}
/** Every gesture that writes to a selected cell. */
const WRITES: [string, () => void][] = [
  ["Delete", () => key("Delete")], ["Backspace", () => key("Backspace")], ["typing", () => key("x")], ["Enter", () => key("Enter")],
  ["paste", () => paste("pasted")], ["paste of a table", () => paste("1\t2\n3\t4")], ["cut", () => key("x", { ctrlKey: true })],
  ["fill", () => key("d", { ctrlKey: true })],
  ["Mod+Right", () => key("ArrowRight", { ctrlKey: true })], ["Mod+Down", () => key("ArrowDown", { ctrlKey: true })],
];
const settle = () => new Promise((done) => setTimeout(done, 20));

/** Draws the queries of a loaded block as boards; `answers[i]` are the blocks the query naming `Qi` finds. */
function answerQueries(face: "board" | "table", answers: string[][]) {
  const parse = backend().parseQuery.bind(backend());
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (...args) => ({ ...await parse(...args), block_presentation: face }) as never);
  vi.spyOn(backend(), "queryRun").mockImplementation(async (query: unknown) => {
    const at = answers.findIndex((_, i) => JSON.stringify(query).includes(`Q${i}`));
    const row = (id: string): BlockDto => ({ id, raw: doc.byId[id].raw, collapsed: false, children: [] });
    return { rev: "0", answer: blockRunResult([{ page: "Sheet", kind: "page", blocks: answers[at].map(row), ...readNow() }]) } as never;
  });
  vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
}

const cardIn = (board: Element, id: string) => board.querySelector<HTMLElement>(`.sheet-board-card[data-block-id="${id}"]`)!;
const selectCard = (card: HTMLElement) => {
  const at = (type: string) => Object.defineProperty(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0 }), "pointerId", { value: 1 });
  card.dispatchEvent(at("pointerdown"));
  window.dispatchEvent(at("pointerup"));
  card.click();
};

/** Presses on `from`, moves over `over` and lets go there. */
function drag(from: Element, over: Element) {
  const at = (type: string, x: number) => Object.defineProperty(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x }), "pointerId", { value: 1 });
  const before = document.elementFromPoint;
  document.elementFromPoint = () => over;
  try {
    from.dispatchEvent(at("pointerdown", 0));
    window.dispatchEvent(at("pointermove", 30));
    window.dispatchEvent(at("pointerup", 30));
  } finally { document.elementFromPoint = before; }
}

describe("several sheets under one block", () => {
  const GRID: Tree = {
    host: ["{{query (task Q0)}}\ntine.view:: grid", ["r0", "r1"]],
    r0: ["", ["a", "b", "a2", "b2", "a3", "b3"]], a: ["A"], b: ["B"], a2: ["A2"], b2: ["B2"], a3: ["A3"], b3: ["B3"], r1: ["", ["c", "d"]], c: ["C"], d: ["D"],
    todo: ["TODO Card"], doing: ["DOING Other"],
  };

  it.each(WRITES.filter(([name]) => name !== "Mod+Right"))("%s on a query's card leaves the grid of the same block alone", async (_name, write) => {
    load(GRID);
    answerQueries("board", [["todo", "doing"]]);
    const root = mount(() => <Block id="host" />);
    await vi.waitFor(() => expect(root.querySelector(".sheet-board")).not.toBeNull());
    expect(root.querySelectorAll('.sheet-cell[data-sheet-grid-id="host"]')).toHaveLength(12);
    const before = raws();
    selectCard(cardIn(root, "todo"));
    const selected = root.querySelectorAll(".sheet-cell-selected").length;
    write();
    await settle();
    expect(raws()).toEqual(before);
    expect(selected).toBe(1);
    expect(doc.byId.host.children).toEqual(["r0", "r1"]);
  });

  it("Delete on a query table's cell leaves the grid of the same block alone, and the grid's own cell still clears", async () => {
    load(GRID);
    answerQueries("table", [["todo", "doing"]]);
    const root = mount(() => <Block id="host" />);
    await vi.waitFor(() => expect(root.querySelector(".sheet-table")).not.toBeNull());
    const before = raws();
    press(root.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="0"]')!);
    const selected = root.querySelectorAll(".sheet-cell-selected").length;
    for (const [, write] of WRITES.slice(0, 2)) write();
    paste("pasted");
    key("a", { ctrlKey: true });
    key("Delete");
    await settle();
    expect(raws()).toEqual(before);
    expect(selected).toBe(1);
    expect(Object.keys(doc.byId)).toEqual(Object.keys(before));

    press(root.querySelector('.sheet-cell[data-block-id="a"]')!);
    expect(root.querySelectorAll(".sheet-cell-selected")).toHaveLength(1);
    key("Delete");
    expect(raws()).toEqual({ ...before, a: "" });
    undo();
    expect(raws()).toEqual(before);
  });

  it("a card moved by key or drag takes the tag of its own board", async () => {
    load({
      host: ["{{query (task Q0)}} {{query (task Q1)}}\ntine.view:: board\ntine.group-by:: tags"],
      shared: ["Shared #alpha"], one: ["One #beta"], two: ["Two #gamma"],
    });
    answerQueries("board", [["shared", "one"], ["shared", "two"]]);
    const root = mount(() => <Block id="host" />);
    await vi.waitFor(() => expect(root.querySelectorAll(".sheet-board .sheet-board-card")).toHaveLength(4));
    const [first, second] = root.querySelectorAll<HTMLElement>(".sheet-board");
    const before = raws();
    for (const [board, tag] of [[first, "beta"], [second, "gamma"]] as const) {
      selectCard(cardIn(board, "shared"));
      const selected = [...root.querySelectorAll(".sheet-cell-selected")].map((card) => card.closest(".sheet-board"));
      key("ArrowRight", { ctrlKey: true });
      expect(raws()).toEqual({ ...before, shared: `Shared #${tag}` });
      expect(selected).toEqual([board]);
      undo();
      expect(raws()).toEqual(before);
      const other = board === first ? second : first;
      const column = (at: HTMLElement) => cardIn(at, at === first ? "one" : "two").closest(".sheet-board-column")!;
      drag(cardIn(board, "shared"), column(other));
      expect(raws(), "dropped on the other board").toEqual(before);
      drag(cardIn(board, "shared"), column(board));
      expect(raws()).toEqual({ ...before, shared: `Shared #${tag}` });
      undo();
      expect(raws()).toEqual(before);
    }
  });

  it("a drag from one query's table over another's selects in the first only", async () => {
    load({ host: ["{{query (task Q0)}} {{query (task Q1)}}"], a: ["TODO A"], b: ["TODO B"], c: ["TODO C"], d: ["TODO D"] });
    answerQueries("table", [["a", "b"], ["c", "d"]]);
    const root = mount(() => <Block id="host" />);
    await vi.waitFor(() => expect(root.querySelectorAll(".sheet-table")).toHaveLength(2));
    const [first, second] = root.querySelectorAll(".sheet-table");
    const cell = (table: Element, row: number) => table.querySelector(`.sheet-cell[data-row="${row}"][data-col="0"]`)!;
    drag(cell(first, 0), cell(second, 1));
    expect([...root.querySelectorAll(".sheet-cell-selected, .sheet-cell-in-range")]).toEqual([cell(first, 0)]);
  });

  it("Escape and arrows leave a query's board through the block it stands in", async () => {
    load({ above: ["Above"], host: ["{{query (task Q0)}}\ntine.view:: board"], below: ["Below"], todo: ["TODO Card"] });
    answerQueries("board", [["todo"]]);
    const root = mount(() => <><Block id="above" /><Block id="host" /><Block id="below" /></>);
    await vi.waitFor(() => expect(root.querySelector(".sheet-board-card")).not.toBeNull());
    for (const [name, id] of [["Escape", "host"], ["ArrowUp", "above"], ["ArrowDown", "below"]]) {
      selectCard(cardIn(root, "todo"));
      key(name);
      expect([cellSel(), topSelected()], name).toEqual([null, [id]]);
    }
  });
});

describe("a selected cell that is no longer drawn", () => {
  const GRID: Tree = { host: ["Grid\ntine.view:: grid", ["r0", "r1"]], r0: ["", ["a", "b"]], a: ["A"], b: ["B"], r1: ["", ["c", "d"]], c: ["C"], d: ["D"] };
  const everything = () => JSON.stringify(doc.byId);

  it.each(WRITES)("%s writes nothing once the sheet is gone from its pane", async (_name, write) => {
    load(GRID);
    const [open, setOpen] = createSignal(true);
    const pane = (name: string, shown: () => boolean) => (
      <Show when={shown()}><SurfaceContext.Provider value={name}><div id={name}><Block id="host" /></div></SurfaceContext.Provider></Show>
    );
    const root = mount(() => <>{pane("left", open)}{pane("right", () => true)}</>);
    press(root.querySelector('#left .sheet-cell[data-block-id="a"]')!);
    expect(root.querySelectorAll("#left .sheet-cell-selected")).toHaveLength(1);
    setOpen(false);
    expect(root.querySelector(".sheet-cell-selected")).toBeNull();
    const before = everything();
    write();
    await settle();
    expect(everything()).toBe(before);
  });

  it.each(WRITES)("%s writes nothing while the block is folded", async (_name, write) => {
    load(GRID);
    const root = mount(() => <Block id="host" />);
    press(root.querySelector('.sheet-cell[data-block-id="a"]')!);
    setDoc("byId", "host", "collapsed", true);
    expect(root.querySelector(".sheet-cell")).toBeNull();
    const before = everything();
    write();
    await settle();
    expect(everything()).toBe(before);
  });

  it.each(WRITES)("%s writes nothing once the row is gone from the grid", async (_name, write) => {
    load(GRID);
    const root = mount(() => <Block id="host" />);
    press(root.querySelector('.sheet-cell[data-block-id="d"]')!);
    setDoc("byId", "host", "children", ["r0"]);
    expect(root.querySelector(".sheet-cell-selected")).toBeNull();
    const before = everything();
    write();
    await settle();
    expect(everything()).toBe(before);
  });

  it("no key writes to a sheet hidden by style, as focus mode hides the sidebars", async () => {
    load(GRID);
    const root = mount(() => <Block id="host" />);
    const before = everything();
    const shown = vi.fn(() => false);
    Object.defineProperty(HTMLElement.prototype, "checkVisibility", { configurable: true, value: shown });
    cleanups.push(() => { delete (HTMLElement.prototype as Partial<HTMLElement>).checkVisibility; });
    for (const [name, write] of WRITES) {
      press(root.querySelector('.sheet-cell[data-block-id="a"]')!);
      write();
      await settle();
      expect(everything(), name).toBe(before);
    }
    shown.mockReturnValue(true);
    press(root.querySelector('.sheet-cell[data-block-id="a"]')!);
    key("Delete");
    expect(doc.byId.a.raw).toBe("");
  });

  it("the first of two copies of a sheet keeps its keys when the second goes", () => {
    load(GRID);
    const [open, setOpen] = createSignal(true);
    const root = mount(() => <><Block id="host" /><Show when={open()}><Block id="host" /></Show></>);
    setOpen(false);
    press(root.querySelector('.sheet-cell[data-block-id="d"]')!);
    key("Delete");
    expect(doc.byId.d.raw).toBe("");
    undo();
    expect(doc.byId.d.raw).toBe("D");
  });

  const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, children, collapsed: false });
  const grid = (name: string): BlockDto =>
    ({ ...block(`${name}grid`, `Grid\ntine.view:: grid`, [block(`${name}row`, "", [block(`${name}cell`, `Text${name}`)])]), properties: [["tine.view", "grid"]] });
  it.each([
    ["one of two embeds in a block", null, "{{embed [[A]]}} and {{embed [[B]]}}", () => setRaw("host", "{{embed [[B]]}}")],
    ["the second of two embeds in a block", null, "{{embed [[B]]}} and {{embed [[A]]}}", () => setRaw("host", "{{embed [[B]]}}")],
    ["an embed turned into code", null, "{{embed [[A]]}}", () => setRaw("host", "`{{embed [[A]]}}`")],
    ["an embed in a page property", "example:: {{embed [[A]]}}", "plain", (page: (name: string, pre: string | null) => object) => reloadPage({ ...page("Host", null), rev: "r2" } as never)],
  ] as const)("no key writes to %s that went away", async (_name, pre, raw, remove) => {
    const page = (name: string, preBlock: string | null) => ({
      id: `pages/${name}.md`, name, title: name, rev: "r", kind: "page" as const, pre_block: preBlock,
      blocks: name === "Host" ? [block("host", raw), block("tail", "tail")] : [grid(name)],
    });
    const read = (name: string) => page(name, name === "Host" ? pre : null) as never;
    vi.spyOn(backend(), "getPage").mockImplementation(async (name) => read(name));
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => read(path.slice(6, -3)));
    router.replaceActiveRoute({ name: "Host", kind: "page", pageKind: "page" });
    const root = mount(() => <PageView />);
    const shown = () => [...root.querySelectorAll<HTMLElement>(".sheet-cell")].find((cell) => cell.textContent?.includes("TextA"));
    await vi.waitFor(() => expect(shown()).toBeDefined(), { timeout: 4000 });
    press(shown()!);
    expect(root.querySelectorAll(".sheet-cell-selected")).toHaveLength(1);
    remove(page);
    await settle();
    expect(shown()).toBeUndefined();
    for (const [name, write] of WRITES) {
      write();
      await settle();
      expect(doc.byId.Acell.raw, name).toBe("TextA");
      expect(doc.byId.Agrid.children, name).toEqual(["Arow"]);
    }
  });
});
