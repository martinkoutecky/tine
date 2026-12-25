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
import { parseBody } from "../text";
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
  { name: "text after the table", file: `- Savings\n  ${TABLE}\n  Total is low\n`, raw: `Savings\n${VIEW}\n\nTotal is low`, grid: CELLS },
  { name: "text and no title, table first", file: `- ${TABLE}\n\n  Total is low\n`, raw: `\nTotal is low\n${VIEW}`, grid: CELLS },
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
    raw: `Sum\n${VIEW}\n\n#+TBLFM: $2=$1*2`, grid: [["a", "b"], ["1", "2"]],
  },
  {
    name: "a formula line followed by text",
    file: "- Sum\n  | a | b |\n  | --- | --- |\n  | 1 | 2 |\n  #+TBLFM: $2=$1*2\n  after\n",
    raw: `Sum\n${VIEW}\n\n#+TBLFM: $2=$1*2\nafter`, grid: [["a", "b"], ["1", "2"]],
  },
  {
    name: "the formulas plugin's comment",
    file: "- Sum\n  | a | b |\n  | --- | --- |\n  | 1 | 2 |\n  <!-- TBLFM: $2=$1*2 -->\n",
    raw: `Sum\n${VIEW}\n\n<!-- TBLFM: $2=$1*2 -->`, grid: [["a", "b"], ["1", "2"]],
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

  // The way back puts the table after the block's text, and a grid does not record where it stood.
  const HEADS = ["", "Title", "TODO Title", "> quote", "Title\n  SCHEDULED: <2026-12-25 Fri>", "Title\n  more"];
  const TAILS = ["", "after", "#+TBLFM: $2=$1*2", "<!-- TBLFM: $2=$1*2 -->", "> quoted", "* item"];
  const shapes = HEADS.flatMap((head) => TAILS.map((tail) => [head, tail] as const));

  it.each(shapes)("above %j, below %j: the way back keeps each line on its side of the table, or writes nothing", async (head, tail) => {
    const lines = [...(head ? [head, ""] : []), "| a | b |", "| --- | --- |", "| 1 | 2 |", ...(tail ? ["", tail] : [])];
    const file = `- ${lines.join("\n").split("\n").map((line) => line.trim()).join("\n  ").replace(/\n  (?=\n)/g, "\n")}\n`;
    let page = await open(file);
    expect(convertPipeTableToGrid(page.id)).toBe(true);
    const grid = await page.saved();
    page = (await reopen(grid)).page;
    if (!convertGridToPipeTable(page.id)) {
      expect(await page.saved()).toBe(grid);
      expect(toasts().at(-1)?.message).toContain("Can't convert");
      return;
    }
    const back = await page.saved();
    const sides = (text: string) => {
      const all = text.split("\n").map((line) => line.replace(/^(- | {2})/, "").trim()).filter(Boolean);
      const first = all.findIndex((line) => line.startsWith("|"));
      const last = all.length - 1 - [...all].reverse().findIndex((line) => line.startsWith("|"));
      return [all.slice(0, first), all.slice(last + 1)];
    };
    expect(sides(back)).toEqual(sides(file));
    const table = parseBody(docNode(page.id)!.raw, "md").filter((block) => block.kind === "table");
    expect(table).toHaveLength(1);
  });

  it("converts a titled table back to the same file", async () => {
    for (const head of ["Title", "TODO Title", `Title\n  id:: ${UUID}`]) {
      const file = `- ${head}\n  ${TABLE}\n`;
      let page = await open(file);
      expect(convertPipeTableToGrid(page.id)).toBe(true);
      page = (await reopen(await page.saved())).page;
      expect(convertGridToPipeTable(page.id)).toBe(true);
      expect(await page.saved()).toBe(file);
      resetStore();
      vi.restoreAllMocks();
    }
  });

  // A row the parser reads as a divider yields no row block, so it must not be taken out of the file.
  const DIVIDER_ROWS = ["| + | - |", "| - | - |", "|-:|:-|", "|   |   |"];
  const AROUND: [string, (row: string) => string[]][] = [
    ["a table followed by text", (row) => ["| a | b |", "| --- | --- |", row, "| 1 | 2 |", "after"]],
    ["a table at the end", (row) => ["| a | b |", "| --- | --- |", row, "| 1 | 2 |"]],
    ["the row just before text", (row) => ["| a | b |", "| --- | --- |", "| 1 | 2 |", row, "after"]],
    ["a table without a delimiter row", (row) => ["| a | b |", "| 1 | 2 |", row, "| 3 | 4 |", "after"]],
  ];

  it.each(DIVIDER_ROWS.flatMap((row) => AROUND.map(([name, lines]) => [row, name, lines(row)] as const)))(
    "refuses the row %s in %s",
    async (_row, _name, lines) => {
      const file = `- T\n  ${lines.join("\n  ")}\n`;
      const page = await open(file);
      expect(convertPipeTableToGrid(page.id)).toBe(false);
      expect(toasts().map((toast) => toast.message).join("\n")).toContain("would disappear");
      expect(await page.saved()).toBe(file);
    },
  );

  it.each([
    ["dashes", "---"],
    ["a plus", "+"],
    ["nothing", ""],
  ])("does not write a grid row holding only %s as a divider", async (_name, cell) => {
    const rows = ["A", cell, "B"].map((text) => `\t-\n\t\t- ${text}`.trimEnd()).join("\n");
    const file = `- tine.view:: grid\n${rows}\n`;
    const page = await open(file);
    const before = await page.saved();
    expect(convertGridToPipeTable(page.id)).toBe(false);
    expect(toasts().at(-1)?.message).toContain("read back");
    expect(await page.saved()).toBe(before);
  });

  // What the parser reads in a block, leaving its table (`#+TBLFM:` is part of it) and the two sheet
  // properties aside. A title and a paragraph read alike here, and breaks at a construct's edges do not count.
  function reading(raw: string): unknown[] {
    type Part = { kind?: string; k?: string; name?: string; props?: string[][]; inline?: Part[]; children?: Part[] };
    const edges = (parts: Part[]) => {
      const from = parts.findIndex((part) => part.k !== "break");
      let to = parts.length;
      while (to > 0 && parts[to - 1].k === "break") to--;
      return from < 0 ? [] : parts.slice(from, to);
    };
    const clean = (part: Part): Part[] => {
      if (part.kind === "table" || part.name === "TBLFM") return [];
      const props = part.props?.filter(([key]) => !["tine.view", "tine.header", "TBLFM"].includes(key));
      if (props) return props.length ? [{ ...part, props }] : [];
      const inline = part.inline && edges(part.inline);
      if (inline && !inline.length && (part.kind === "bullet" || part.kind === "paragraph")) return [];
      if (part.kind === "bullet") return [{ kind: "paragraph", inline }];
      return [{ ...part, ...(inline && { inline }), ...(part.children && { children: part.children.flatMap(clean) }) }];
    };
    return JSON.parse(JSON.stringify(parseBody(raw, "md"), (key, value) => key === "span" ? undefined : value)).flatMap(clean);
  }

  const ABOVE = [[], ["Some words"], ["> quoted"], ["* item"], ["owner:: me"]];
  const BELOW = ["after", "<!-- TBLFM: $2=$1*2 -->", "#+TBLFM: $2=$1*2", "due:: friday", "tine.view:: table", "tine.header:: false", "TODO call"];
  const COMBINATIONS = ABOVE.flatMap((above) => BELOW.flatMap((below) =>
    [false, true].flatMap((gapAbove) => [false, true].map((gapBelow) =>
      [[...above, ...(above.length && gapAbove ? [""] : [])], [...(gapBelow ? [""] : []), below]] as const))));
  const blockFile = (lines: readonly string[]) => `- ${lines.join("\n  ").replace(/\n  (?=\n)/g, "\n")}\n`;

  it.each(COMBINATIONS)("takes only the table's lines out between %j and %j", async (above, below) => {
    const file = blockFile([...above, "| a | b |", "| --- | --- |", "| 1 | 2 |", ...below]);
    let page = await open(file);
    const before = docNode(page.id)!.raw;
    if (!canConvertPipeTableToGrid(page.id)) return; // the parser draws no table here
    if (!convertPipeTableToGrid(page.id)) {
      expect(await page.saved()).toBe(file);
      expect(toasts().at(-1)?.message).toContain("Can't turn into a grid");
      return;
    }
    const converted = await page.saved();
    undo();
    expect(await page.saved()).toBe(file);
    page = (await reopen(converted)).page;
    const raw = docNode(page.id)!.raw;
    // One empty line stands in for the table where only it kept two parts apart, or before what would be the title.
    const gap = below[0] !== "" && above.at(-1) !== "" ? [""] : [];
    const sheet = (line: string) => line.startsWith("tine.");
    const trimEnd = (lines: string[]) => lines.join("\n").replace(/\n+$/, "");
    const rest = (lines: readonly string[]) => trimEnd(lines.filter((line) => !sheet(line)));
    expect(rest(raw.split("\n"))).toEqual(rest([...above, ...gap, ...below]));
    expect(raw.split("\n").filter((line) => line.startsWith("tine.view::"))).toEqual(["tine.view:: grid"]);
    expect(raw.split("\n").filter((line) => line.startsWith("tine.header::"))).toEqual(["tine.header:: true"]);
    expect(reading(raw)).toEqual(reading(before));
  });

  /** The way back writes nothing and says where the text can go. */
  async function refusesTheWayBack(grid: string) {
    const page = (await reopen(grid)).page;
    expect(convertGridToPipeTable(page.id)).toBe(false);
    expect(toasts().at(-1)?.message).toContain("block of its own");
    expect(await page.saved()).toBe(grid);
  }

  // The property editor puts its lines at the end of a block that opens with code, below the text.
  it.each([
    ["inline code and text", ["`cfg` options", "|a|", "|---|", "|1|", "Conclusion"]],
    ["a closed fence and text", ["```", "code", "```", "|a|", "|---|", "|1|", "", "Conclusion"]],
    ["inline code and a formula line", ["`cfg` options", "|a|", "|---|", "|1|", "#+TBLFM: $1=1"]],
    ["a view line under the text", ["Title", "|a|", "|---|", "|1|", "after", "tine.view:: table"]],
  ])("a block with %s does not convert back", async (_name, lines) => {
    const page = await open(blockFile(lines));
    expect(convertPipeTableToGrid(page.id)).toBe(true);
    await refusesTheWayBack(await page.saved());
  });

  const gridFile = (...lines: string[]) => `${blockFile(lines)}\t-\n\t\t- a\n\t\t- b\n\t-\n\t\t- 1\n\t\t- 2\n`;

  it.each([
    ["a quote that would take the table in", ["tine.header:: true", "> quoted", "", "tine.view:: grid"]],
    ["a title that is a quote", ["> quoted", "", "tine.view:: grid"]],
  ])("writes nothing for %s", async (_name, lines) => {
    const page = await open(gridFile(...lines));
    const before = await page.saved();
    expect(convertGridToPipeTable(page.id)).toBe(false);
    expect(toasts().at(-1)?.message).toContain("Can't convert");
    expect(await page.saved()).toBe(before);
  });

  it("converts a titled grid back whatever the case of its view key", async () => {
    const page = await open(gridFile("Title", "Tine.View:: grid"));
    expect(convertGridToPipeTable(page.id)).toBe(true);
    expect(await page.saved()).toContain("- Title\n");
    expect(docNode(page.id)!.raw).toBe("Title\n| a | b |\n| 1 | 2 |");
  });

  it.each(["## ", "### ", "TODO ", "[#A] ", "TODO [#A] "].flatMap((mark) =>
    [[], ["after"], ["", "after"]].map((below) => [mark, below] as const)))(
    "keeps %j before the table in the block and nothing of the table, above %j",
    async (mark, below) => {
      const file = blockFile([`${mark}| Name | Cost |`, "| --- | --- |", "| Tea | 2 |", ...below]);
      let page = await open(file);
      expect(convertPipeTableToGrid(page.id)).toBe(true);
      const converted = await page.saved();
      undo();
      expect(await page.saved()).toBe(file);
      const after = await reopen(converted);
      expect(after.grid).toEqual([["Name", "Cost"], ["Tea", "2"]]);
      expect(after.raw).not.toContain("|");
      expect(after.raw.split("\n").filter((line) => !line.startsWith("tine."))).toEqual([mark, ...below]);
    },
  );


  it("does not offer an Org table", async () => {
    const page = await open("* Savings\n| Month | Savings |\n|---+---|\n| January | $250 |\n", "org");
    expect(canConvertPipeTableToGrid(page.id)).toBe(false);
  });
});
