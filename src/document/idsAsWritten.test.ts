// An `id::` keeps the spelling it was written with; only a comparison ignores
// its case, a leading invisible character and nothing else, and the window and
// the core compare alike.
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
  "Ä", "ä", "Word", "word", `${BOM}word`,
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
        const core = found(page.graph, asked);
        const window = sameBlockId(written, asked);
        if (core !== window) disagreements.push(`${JSON.stringify(written)} asked ${JSON.stringify(asked)}: core ${core}, window ${window}`);
      }
    }
    expect(disagreements).toEqual([]);
    expect(sameBlockId("Ä", "ä")).toBe(false);
    expect(sameBlockId(`${BOM}${UUID.toUpperCase()}`, UUID)).toBe(true);
  });

  it("opens a block whose id starts with an invisible character from a row the core sends", () => {
    const page = openCorePage("pages/A.md", file(`${BOM}${UUID}`), { "pages/B.md": `- see ((${UUID}))\n` });
    const rows = [page.read().blocks[0], ...(JSON.parse(page.graph.search_json("kept", 10)) as { blocks: unknown[] }[]).flatMap(group => group.blocks)];
    expect(rows.length).toBeGreaterThan(1);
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
