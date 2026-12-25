// "Turn into a grid" on a Markdown table, through the Rust writer and a reload of the written file
// (GH #1058): which blocks convert, what stays in the block, the way back, and one-step undo.
import { afterEach, describe, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { loadBrowserCore } from "../interface/browserCore";
import { flushPage, loadFeed, resetStore, undo, node as docNode } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { setGraphMeta } from "../graphSession";
import { setToasts, toasts } from "../toasts";
import { canConvertPipeTableToGrid, convertGridToPipeTable, convertPipeTableToGrid } from "./conversions";
import type { PageRead } from "../types";

const bytes = (value: string) => new TextEncoder().encode(value);

async function open(initial: string, format: "md" | "org" = "md") {
  const { BrowserGraph } = await loadBrowserCore();
  const path = `pages/G.${format}`;
  const graph = new BrowserGraph([path], [bytes(initial)], '{"editable":true}');
  const read = (): PageRead => JSON.parse(graph.get_page_by_path_json(path)).page;
  const page = { ...read(), rev: "1" };
  const disk = { text: initial };
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => name === page.name ? page : null);
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) => ids.map(() => null));
  loadFeed([page]);
  setGraphMeta({ root: "/graph" } as Parameters<typeof setGraphMeta>[0]);
  installDiskHost(await bindTestHost(), {
    read: (key) => key === path ? { ...read(), rev: String(graph.version(path)) } : null,
    write: (key, dto) => {
      const reply = JSON.parse(graph.submit_page_json(key, JSON.stringify(dto), graph.version(key)));
      disk.text = reply.written?.text ?? JSON.stringify(reply);
      return String(graph.version(key));
    },
  });
  return {
    id: page.blocks[0].id,
    async saved() { await flushPage(page.name); return disk.text; },
  };
}

afterEach(() => { resetStore(); setGraphMeta(null); setToasts([]); vi.restoreAllMocks(); });

/** The block and its grid rows and cells as they are after the page is read back from `file`. */
async function reopen(file: string) {
  resetStore();
  setGraphMeta(null);
  vi.restoreAllMocks();
  const page = await open(file);
  const block = docNode(page.id)!;
  const grid = block.children.map((row) => docNode(row)!.children.map((cell) => docNode(cell)!.raw));
  return { page, raw: block.raw, grid };
}

const TABLE = "| Month | Savings |\n  | --- | --- |\n  | January | $250 |\n  | February | $80 |";
const CELLS = [["Month", "Savings"], ["January", "$250"], ["February", "$80"]];
const VIEW = "tine.view:: grid\ntine.header:: true";
const UUID = "6763a2a1-0000-4000-8000-000000000001";

interface Case {
  name: string;
  file: string;
  /** The block's own text once converted. */
  raw: string;
  grid: string[][];
}

const cases: Case[] = [
  { name: "title and table", file: `- Savings\n  ${TABLE}\n`, raw: `Savings\n${VIEW}`, grid: CELLS },
  { name: "nothing but a table", file: `- ${TABLE}\n`, raw: VIEW, grid: CELLS },
  { name: "blank line before the table", file: `- Savings\n\n  ${TABLE}\n`, raw: `Savings\n${VIEW}`, grid: CELLS },
  { name: "text after the table", file: `- Savings\n  ${TABLE}\n  Total is low\n`, raw: `Savings\n${VIEW}\nTotal is low`, grid: CELLS },
  { name: "text and no title, table first", file: `- ${TABLE}\n\n  Total is low\n`, raw: `Total is low\n${VIEW}`, grid: CELLS },
  {
    name: "inline markup, image and tag cells",
    file: "- Mixed\n  | A | B |\n  | --- | --- |\n  | **bold** [[Page]] | ![x](../assets/x.png) #tag |\n",
    raw: `Mixed\n${VIEW}`, grid: [["A", "B"], ["**bold** [[Page]]", "![x](../assets/x.png) #tag"]],
  },
  {
    name: "a pipe in a cell splits where the table is drawn split",
    file: "- Pipe\n  | A | B |\n  | --- | --- |\n  | a\\|b | c |\n",
    raw: `Pipe\n${VIEW}`, grid: [["A", "B"], ["a\\|", "b", "c"]],
  },
  {
    name: "ragged rows and an empty cell",
    file: "- Ragged\n  | A | B | C |\n  | --- | --- | --- |\n  | 1 |  | 3 |\n  | 4 |\n",
    raw: `Ragged\n${VIEW}`, grid: [["A", "B", "C"], ["1", "", "3"], ["4"]],
  },
  {
    name: "pipe rows without a delimiter row",
    file: "- Rows\n  | a | b |\n  | c | d |\n",
    raw: `Rows\n${VIEW}`, grid: [["a", "b"], ["c", "d"]],
  },
  {
    name: "a block with an id",
    file: `- Savings\n  id:: ${UUID}\n  ${TABLE}\n`,
    raw: `Savings\nid:: ${UUID}\n${VIEW}`, grid: CELLS,
  },
  {
    name: "an image label with an unescaped pipe",
    file: "- Img\n  | 1 | 2 |\n  | --- | --- |\n  | ![Lorem ipsum | Lorem](1) | Lorem |\n",
    raw: `Img\n${VIEW}`, grid: [["1", "2"], ["![Lorem ipsum", "Lorem](1)", "Lorem"]],
  },
  {
    name: "a formula line the parser counts as part of the table",
    file: "- Sum\n  | a | b |\n  | --- | --- |\n  | 1 | 2 |\n  #+TBLFM: $2=$1*2\n",
    raw: `Sum\n${VIEW}\n#+TBLFM: $2=$1*2`, grid: [["a", "b"], ["1", "2"]],
  },
  {
    name: "a formula line followed by text",
    file: "- Sum\n  | a | b |\n  | --- | --- |\n  | 1 | 2 |\n  #+TBLFM: $2=$1*2\n  after\n",
    raw: `Sum\n${VIEW}\n#+TBLFM: $2=$1*2\nafter`, grid: [["a", "b"], ["1", "2"]],
  },
  {
    name: "the formulas plugin's comment",
    file: "- Sum\n  | a | b |\n  | --- | --- |\n  | 1 | 2 |\n  <!-- TBLFM: $2=$1*2 -->\n",
    raw: `Sum\n${VIEW}\n<!-- TBLFM: $2=$1*2 -->`, grid: [["a", "b"], ["1", "2"]],
  },
  { name: "a task", file: `- TODO Budget\n  ${TABLE}\n`, raw: `TODO Budget\n${VIEW}`, grid: CELLS },
];

/** The block's lines that are not rows or dividers of its table, without the grid's own properties. */
const otherLines = (text: string) => text.split("\n")
  .map((line) => line.replace(/^(- | {2})/, ""))
  .filter((line) => line !== "" && !line.startsWith("|") && !line.startsWith("tine."));

describe("turn a Markdown table into a grid", () => {
  it.each(cases)("$name: keeps every other line, survives a reload and undoes byte for byte", async ({ file, raw, grid }) => {
    let page = await open(file);
    expect(canConvertPipeTableToGrid(page.id)).toBe(true);
    expect(convertPipeTableToGrid(page.id)).toBe(true);
    const converted = await page.saved();
    undo();
    expect(await page.saved()).toBe(file);

    const after = await reopen(converted);
    page = after.page;
    expect(after.raw).toBe(raw);
    expect(after.grid).toEqual(grid);
    expect(otherLines(after.raw)).toEqual(otherLines(file));
  });

  it("a block that held only a table converts back and forth twice to the same file", async () => {
    const file = `- ${TABLE}\n`;
    let page = await open(file);
    for (let round = 0; round < 2; round++) {
      expect(convertPipeTableToGrid(page.id)).toBe(true);
      const grid = await page.saved();
        page = (await reopen(grid)).page;
      expect(convertGridToPipeTable(page.id)).toBe(true);
      expect(await page.saved()).toBe(file);
    }
    expect(toasts()).toEqual([]);
  });

  it.each([
    ["children", `- Savings\n  ${TABLE}\n\t- note\n`, "children"],
    ["two tables", `- Savings\n  ${TABLE}\n\n  ${TABLE}\n`, "more than one table"],
  ])("offers a block with %s and says why it refuses", async (_name, file, reason) => {
    const page = await open(file);
    expect(canConvertPipeTableToGrid(page.id)).toBe(true);
    expect(convertPipeTableToGrid(page.id)).toBe(false);
    expect(toasts().map((toast) => toast.message).join("\n")).toContain(reason);
    expect(await page.saved()).toBe(file);
  });

  it("says once that column alignment was dropped", async () => {
    const page = await open("- Align\n  | Left | Right |\n  | :--- | ---: |\n  | a | 1 |\n");
    expect(convertPipeTableToGrid(page.id)).toBe(true);
    expect(toasts().filter((toast) => toast.message.includes("alignment"))).toHaveLength(1);
  });

  it("does not offer an Org table", async () => {
    const page = await open("* Savings\n| Month | Savings |\n|---+---|\n| January | $250 |\n", "org");
    expect(canConvertPipeTableToGrid(page.id)).toBe(false);
  });
});
