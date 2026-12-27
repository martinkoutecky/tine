// An `id::` keeps the spelling it was written with. An invisible character at
// either end is no part of it, a comparison ignores the case of ASCII letters,
// and the window and the core compare alike.
import { beforeAll, describe, expect, it } from "vitest";
import { initParser, pasteIds } from "../text/parse";
import { authored, exactAuthoredId, sameBlockId } from "../names";
import { corePage, openCorePage } from "./coreKeys.test.support";

beforeAll(async () => {
  await initParser();
  await corePage("pages/Seed.md", "- x\n");
});

const UUID = "6a56b1c2-d3e4-4f50-8a9b-0c1d2e3f4a5b";
const BOM = "﻿";
const spellings = [
  UUID, UUID.toUpperCase(), "6A56b1c2-D3E4-4f50-8a9b-0C1D2e3f4a5B", `${BOM}${UUID}`, `${BOM}${UUID.toUpperCase()}`,
  `${UUID}${BOM}`, "Ä", "ä", "Word", "word", `${BOM}word`,
];
const file = (id: string) => `- kept\n  id:: ${id}\n`;
const found = (graph: ReturnType<typeof openCorePage>["graph"], asked: string) =>
  JSON.parse(graph.resolve_blocks_json(JSON.stringify([asked])))[0] !== null;

describe("ids as written", () => {
  it("gives the window the core's answer for every pair of spellings", () => {
    const disagreements: string[] = [];
    for (const written of spellings) {
      const page = openCorePage("pages/A.md", file(written));
      for (const asked of spellings) {
        // The window asks the core by its own key; a spelling without the mark is also asked as it stands.
        const core = found(page.graph, exactAuthoredId(asked));
        if (!asked.includes(BOM) && found(page.graph, asked) !== core) disagreements.push(`${JSON.stringify(asked)} raw and by key differ`);
        const window = sameBlockId(written, asked);
        if (core !== window) disagreements.push(`${JSON.stringify(written)} asked ${JSON.stringify(asked)}: core ${core}, window ${window}`);
      }
    }
    expect(disagreements).toEqual([]);
    expect(sameBlockId("Ä", "ä")).toBe(false);
    expect(sameBlockId(`${BOM}${UUID.toUpperCase()}`, UUID)).toBe(true);
  });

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

  it("holds a pasted id of a block on a page that is not loaded, however either is spelled", () => {
    for (const [there, pasted] of [[UUID.toUpperCase(), UUID], [UUID, UUID.toUpperCase()], [UUID, `${BOM}${UUID}`], [`${BOM}${UUID}`, UUID]]) {
      const page = openCorePage("pages/A.md", file(there!));
      const claims = pasteIds([{ raw: `copy\nid:: ${pasted}`, children: [] }], "md")!;
      expect(claims).toEqual([exactAuthoredId(pasted!)]);
      expect(claims.map(claim => found(page.graph, claim))).toEqual([true]);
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
