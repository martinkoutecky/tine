// A tag board counts spellings of one tag as one column, live and in the export.
import { blockNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { doc, setDoc, type Node, type FeedPage } from "../document/model";
import * as wasm from "../interface/wasm/lsdoc_wasm.js";
import { buildBoardColumns } from "./boardColumns";
import { addEmptyTagColumn, emptyTagColumnsForBoard, resetCellSelectionForTests } from "./selection";
import { computeSheetExport } from "./staticExport";

vi.mock("../interface/wasm/lsdoc_wasm.js", { spy: true });

beforeAll(async () => { await initParser(); });
afterEach(() => { resetCellSelectionForTests(); resetStore(); document.body.innerHTML = ""; });

const BOARD = "Board\ntine.view:: board\ntine.group-by:: tags";
const n = (id: string, raw: string, parent: string | null, children: string[] = []): Node =>
  ({ id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() });
function loadTagBoard(rows: Record<string, string>) {
  const ids = Object.keys(rows);
  setDoc({
    byId: { board: n("board", BOARD, null, ids), ...Object.fromEntries(ids.map((id) => [id, n(id, rows[id], "board")])) },
    pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["board"], format: "md", readOnly: false, guide: false } as FeedPage],
    feed: ["Sheet"], loaded: true,
  });
}
const mount = () => { const root = document.createElement("div"); document.body.appendChild(root); return { root, dispose: render(() => <Block id="board" />, root) }; };
const headers = (root: HTMLElement) => [...root.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim());
const addTag = (root: HTMLElement, tag: string) => {
  (root.querySelector(".sheet-board-add-tag-ghost") as HTMLElement).click();
  const input = root.querySelector<HTMLInputElement>(".sheet-board-add-tag-input")!;
  input.value = tag;
  input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
};
const pointer = (type: string, x: number) => {
  const event = new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: x });
  Object.defineProperty(event, "pointerId", { value: 1 });
  return event;
};

describe("spellings of one tag are one column", () => {
  it("#Bug on one card and #bug on another: one column, two cards, named by the first spelling", () => {
    loadTagBoard({ a: "First #Bug", b: "Second #bug" });
    const { root, dispose } = mount();
    try { expect(headers(root)).toEqual(["Bug2"]); } finally { dispose(); }
  });

  it("control: two different tags are two columns", () => {
    loadTagBoard({ a: "First #Bug", b: "Second #bee" });
    const { root, dispose } = mount();
    try { expect(headers(root)).toEqual(["Bug1", "bee1"]); } finally { dispose(); }
  });

  it("a card dropped on its own column keeps its text byte for byte", () => {
    loadTagBoard({ a: "First #Bug", b: "Second  #bug" });
    const { root, dispose } = mount();
    const previous = document.elementFromPoint;
    try {
      // The column of the first spelling: the only one, when spellings share a column.
      document.elementFromPoint = () => root.querySelector(".sheet-board-column")!;
      root.querySelector<HTMLElement>('[data-block-id="b"]')!.dispatchEvent(pointer("pointerdown", 0));
      window.dispatchEvent(pointer("pointermove", 30));
      window.dispatchEvent(pointer("pointerup", 30));
      expect(doc.byId.b.raw).toBe("Second  #bug");
    } finally { document.elementFromPoint = previous; dispose(); }
  });

  it("a card with the second spelling moves to another column like any other", () => {
    loadTagBoard({ a: "First #Bug", b: "Second #bug", c: "Third #bee" });
    const { root, dispose } = mount();
    const previous = document.elementFromPoint;
    try {
      document.elementFromPoint = () => root.querySelectorAll(".sheet-board-column")[1];
      root.querySelector<HTMLElement>('[data-block-id="b"]')!.dispatchEvent(pointer("pointerdown", 0));
      window.dispatchEvent(pointer("pointermove", 30));
      window.dispatchEvent(pointer("pointerup", 30));
      expect(doc.byId.b.raw).toBe("Second #bee");
    } finally { document.elementFromPoint = previous; dispose(); }
  });

  it.each([
    ["another spelling of a standing column", "First #Bug", "bug", "Bug1"],
    ["the same spelling", "First #Bug", "Bug", "Bug1"],
    ["a tag of two words", "First #[[two words]]", "Two Words", "two words1"],
  ])("typing %s selects that column", (_name, raw, typed, header) => {
    loadTagBoard({ a: raw });
    const { root, dispose } = mount();
    try {
      addTag(root, typed);
      expect(headers(root)).toEqual([header]);
      expect(emptyTagColumnsForBoard("board")).toEqual([]);
      expect(root.querySelector(".sheet-board-add-tag-input")).toBeNull();
      expect(root.querySelector('[data-block-id="a"]')!.classList.contains("sheet-cell-selected")).toBe(true);
    } finally { dispose(); }
  });

  it("typing the name of an added column that is still empty closes the box and keeps one column", () => {
    loadTagBoard({ a: "First #Bug" });
    const { root, dispose } = mount();
    const scrolled: (string | null)[] = [];
    const previous = HTMLElement.prototype.scrollIntoView;
    HTMLElement.prototype.scrollIntoView = function (this: HTMLElement) { scrolled.push(this.textContent); };
    try {
      addTag(root, "bee");
      scrolled.length = 0;
      addTag(root, "Bee");
      expect(headers(root)).toEqual(["Bug1", "bee0"]);
      expect(root.querySelector(".sheet-board-add-tag-input")).toBeNull();
      expect(scrolled).toEqual(["bee0"]);
    } finally { HTMLElement.prototype.scrollIntoView = previous; dispose(); }
  });

  it("control: a new tag that is really new makes a column", () => {
    loadTagBoard({ a: "First #Bug" });
    const { root, dispose } = mount();
    try {
      addTag(root, "bee");
      expect(headers(root)).toEqual(["Bug1", "bee0"]);
    } finally { dispose(); }
  });

  it("an added tag that a card carries in another spelling is no longer an empty column", () => {
    loadTagBoard({ a: "First #Bug" });
    const { root, dispose } = mount();
    try {
      addEmptyTagColumn("board", "bug");
      addEmptyTagColumn("board", "bee");
      expect(headers(root)).toEqual(["Bug1", "bee0"]);
      expect(emptyTagColumnsForBoard("board")).toEqual(["bee"]);
    } finally { dispose(); }
  });

  it("the export has the same one column", () => {
    const row = (raw: string, tag: string) => ({ id: tag, raw, collapsed: false, children: [], breadcrumb: [], tags: [tag], properties: [] as [string, string][] });
    const exported = computeSheetExport({
      page: "Sheet", path: [0], fp: "fp", omitted: 0,
      owner: { id: "board", raw: BOARD, collapsed: false, children: [], breadcrumb: [], properties: [["tine.view", "board"], ["tine.group-by", "tags"]] },
      rows: [row("First #Bug", "Bug"), row("Second #bug", "bug")],
    }, { now: new Date(), workflow: "todo" });
    expect(exported?.view === "board" && exported.columns.map((col) => [col.label, col.cards.length])).toEqual([["Bug", 2]]);
  });

  it("asks about each spelling once, not once for each card", () => {
    const rows = Array.from({ length: 100 }, (_, i) => ({ id: String(i), page: "Sheet" }));
    const ask = vi.mocked(wasm.tag_member_key);
    ask.mockClear();
    const columns = buildBoardColumns(rows, "tags", [], { workflow: "todo", rowKeys: (row) => [Number(row.id) % 2 ? "bug" : "Bug"] });
    expect(columns.map((col) => [col.key, col.rows.length])).toEqual([["Bug", 100]]);
    expect(ask).toHaveBeenCalledTimes(2);
  });
});
