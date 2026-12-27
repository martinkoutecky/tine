// An `id::` keeps the spelling it was written with, and an invisible character
// before it does not keep its block from being opened.
import { beforeAll, describe, expect, it } from "vitest";
import { initParser } from "../text/parse";
import { authored } from "../names";
import { corePage, openCorePage } from "./coreKeys.test.support";

beforeAll(async () => {
  await initParser();
  await corePage("pages/Seed.md", "- x\n");
});

const UUID = "6a56b1c2-d3e4-4f50-8a9b-0c1d2e3f4a5b";
const BOM = "﻿";
const found = (graph: ReturnType<typeof openCorePage>["graph"], asked: string) =>
  JSON.parse(graph.resolve_blocks_json(JSON.stringify([asked])))[0] !== null;

describe("ids as written", () => {
  it("opens a block whose id starts with an invisible character from a row the core sends", () => {
    const page = openCorePage("pages/A.md", `- TODO kept [[B]]\n  id:: ${BOM}${UUID}\n`, { "pages/B.md": `- see ((${UUID}))\n` });
    type Groups = { blocks: unknown[] }[];
    const from = (groups: Groups) => groups.flatMap(group => group.blocks);
    const { query } = JSON.parse(page.graph.parse_query_json("(task todo)", "macro_query", undefined));
    const queried = JSON.parse(page.graph.query_run_json(JSON.stringify(query), "{}", undefined)).answer as { groups: Groups };
    const sources = [
      [page.read().blocks[0]], // the page itself
      from(JSON.parse(page.graph.search_json("kept", 10)) as Groups), // a search hit, the `((` picker
      from(JSON.parse(page.graph.get_backlinks_json("B")).answer as Groups), // a reference row
      from(queried.groups), // a query result
    ];
    for (const source of sources) expect(source.length).toBeGreaterThan(0);
    const rows = sources.flat();
    for (const row of rows) {
      const { external } = authored(row as Parameters<typeof authored>[0]);
      expect(external).toBe(UUID);
      expect(found(page.graph, external)).toBe(true);
    }
  });

  it.each([
    ["pages/A.md", `- one\n  id:: ${UUID.toUpperCase()}\n- two\n  ID:: ${BOM}Ä\n`, "- one", "- uno"],
    ["pages/A.org", `* one\n:PROPERTIES:\n:ID: ${UUID.toUpperCase()}\n:END:\n`, "* one", "* uno"],
  ])("keeps the id rows of %s as written through an edit and a save", (path, text) => {
    const page = openCorePage(path, text);
    const read = page.read();
    read.blocks[0]!.raw = read.blocks[0]!.raw.replace("one", "uno");
    const answer = JSON.parse(page.graph.submit_page_json(path, JSON.stringify(read), page.graph.version(path)));
    expect(answer.written.text).toBe(text.replace("one", "uno"));
  });
});
