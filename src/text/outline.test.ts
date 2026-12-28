import { describe, it, expect } from "vitest";
import { parseOutline, pastedPlainBlocks } from "./outline";

describe("parseOutline", () => {
  it("flat multiline text -> sibling blocks", () => {
    expect(parseOutline("one\ntwo\nthree")).toEqual([
      { raw: "one", children: [] },
      { raw: "two", children: [] },
      { raw: "three", children: [] },
    ]);
  });

  it("skips blank lines in flat text", () => {
    expect(parseOutline("a\n\nb")).toEqual([
      { raw: "a", children: [] },
      { raw: "b", children: [] },
    ]);
  });

  it("bulleted outline with nesting", () => {
    const text = "- parent\n\t- child a\n\t- child b\n- sibling";
    expect(parseOutline(text)).toEqual([
      {
        raw: "parent",
        children: [
          { raw: "child a", children: [] },
          { raw: "child b", children: [] },
        ],
      },
      { raw: "sibling", children: [] },
    ]);
  });

  it("space-indented bullets nest too", () => {
    const text = "- a\n  - b\n    - c";
    expect(parseOutline(text)).toEqual([
      { raw: "a", children: [{ raw: "b", children: [{ raw: "c", children: [] }] }] },
    ]);
  });

  it("recognizes common unordered and ordered Markdown list markers", () => {
    const text = "+ plus\n  * star child\n1. first\n2) second";
    expect(parseOutline(text)).toEqual([
      { raw: "plus", children: [{ raw: "star child", children: [] }] },
      { raw: "first", children: [] },
      { raw: "second", children: [] },
    ]);
  });

  it("keeps a contiguous GFM table as one block", () => {
    const table = "| Name | Value |\n| --- | ---: |\n| Alpha | 1 |\n| Beta | 2 |";
    expect(parseOutline(table)).toEqual([{ raw: table, children: [] }]);
  });

  it("keeps a fenced code block as one block", () => {
    const code = "```ts\nconst x = 1;\n```";
    expect(parseOutline(code)).toEqual([{ raw: code, children: [] }]);
  });

  it("keeps a bullet's indented continuation lines in the same block", () => {
    const text = "- first line\n  second line\n- next";
    expect(parseOutline(text)).toEqual([
      { raw: "first line\nsecond line", children: [] },
      { raw: "next", children: [] },
    ]);
  });

  it("does NOT drop headings/paragraphs that sit before or between bullets", () => {
    // Markdown with headings + paragraphs + a `- ` list, intermixed. Regression
    // for the paste bug where pre-bullet content was dropped and post-bullet
    // content was swallowed into the last bullet as a continuation.
    const text = [
      "# Summary",
      "",
      "The paper studies shortest-path network design.",
      "",
      "## Strengths",
      "",
      "- the paper is well written",
      "- it studies a relevant problem",
      "",
      "## Weaknesses",
      "",
      "I would be in favor of accepting.",
      "",
      "The ILP is solved by branch-and-price.",
    ].join("\n");
    expect(parseOutline(text)).toEqual([
      { raw: "# Summary", children: [] },
      { raw: "The paper studies shortest-path network design.", children: [] },
      { raw: "## Strengths", children: [] },
      { raw: "the paper is well written", children: [] },
      { raw: "it studies a relevant problem", children: [] },
      { raw: "## Weaknesses", children: [] },
      { raw: "I would be in favor of accepting.", children: [] },
      { raw: "The ILP is solved by branch-and-price.", children: [] },
    ]);
  });

  it("is lossless: every non-blank source line survives somewhere", () => {
    const text =
      "# Summary\n\npara one\n\n- bullet a\n- bullet b\n\n## Weaknesses\n\npara two\n";
    const flatten = (ns: ReturnType<typeof parseOutline>): string[] =>
      ns.flatMap((n) => [...n.raw.split("\n"), ...flatten(n.children)]);
    const got = flatten(parseOutline(text))
      .map((l) => l.trim())
      .filter((l) => l.length > 0);
    const want = text
      .split("\n")
      .map((l) => l.replace(/^- /, "").trim())
      .filter((l) => l.length > 0);
    expect(got.sort()).toEqual(want.sort());
  });
});

it("keeps list segmentation outside inline parser literals", () => {
  expect(parseOutline("- `inline`\n2) second")).toEqual([
    { raw: "`inline`", children: [] }, { raw: "second", children: [] },
  ]);
});

it("uses parser byte ranges after Unicode text and normalizes CRLF once", () => {
  const literal = "  ```text\n  - 値\n\n  ```";
  expect(parseOutline(`- ž😀\r\n${literal.replaceAll("\n", "\r\n")}\r\n2) second`)).toEqual([
    { raw: `ž😀\n${literal}`, children: [] }, { raw: "second", children: [] },
  ]);
});

// L3-08: OG nests an Org outline paste by its star levels.
describe("Org outline paste", () => {
  it("nests headlines by level", () => {
    expect(pastedPlainBlocks("* Parent\n** Child\n*** Grand\n** Second\n* Next", "org")).toEqual([
      { raw: "Parent", children: [
        { raw: "Child", children: [{ raw: "Grand", children: [] }] },
        { raw: "Second", children: [] },
      ] },
      { raw: "Next", children: [] },
    ]);
  });
  it("keeps Org body lines, drawers and planning attached and leaves Markdown alone", () => {
    // Org paste uses lsdoc's outline reader, so column-0 body lines (`**bold** text`,
    // `:PROPERTIES:`, `:LOGBOOK:`, `SCHEDULED:`) stay attached to their headline.
    expect(parseOutline("* Parent\n**bold** text", "org").map((n) => n.raw)).toEqual(["Parent\n**bold** text"]);
    expect(parseOutline("* Parent\n:PROPERTIES:\n:id: abc\n:END:\nbody\n** Child", "org")).toEqual([
      { raw: "Parent\n:PROPERTIES:\n:id: abc\n:END:\nbody", children: [{ raw: "Child", children: [] }] },
    ]);
    expect(parseOutline("** Child", "md")).toEqual([{ raw: "** Child", children: [] }]);
  });
  it("strips trailing blank lines between pasted Org headlines", () => {
    expect(parseOutline("* a\n\n* b", "org")).toEqual([
      { raw: "a", children: [] },
      { raw: "b", children: [] },
    ]);
    expect(pastedPlainBlocks("* a\nbody\n\n* b", "org")).toEqual([
      { raw: "a\nbody", children: [] },
      { raw: "b", children: [] },
    ]);
  });
});

it("opens no block at a dash before a non-breaking space, as a page does; a capture strips the marker", () => {
  expect(pastedPlainBlocks("-\u00a0a\n  -\u00a0b", "md")).toBeNull();
  expect(parseOutline("1.\u00a0a\n2.\u00a0b", "md")).toEqual([
    { raw: "a", children: [] },
    { raw: "b", children: [] },
  ]);
});

describe("the outline reader's marker roles and literal query", () => {
  it("skips protected markers and keeps looking for a real one", () => {
    const fence = "```\n- 字\n\n🍋\n- C\n```";
    for (let i = 0; i < 2; i++) {
      expect(pastedPlainBlocks(fence, "md")).toBeNull();
      expect(pastedPlainBlocks("#+BEGIN_SRC\n* B\n#+END_SRC", "org")).toBeNull();
      expect(pastedPlainBlocks(fence + "\n\nTail", "md")?.map((n) => n.raw)).toEqual([fence, "Tail"]);
      expect(pastedPlainBlocks(fence + "\n- Next", "md")?.map((n) => n.raw)).toEqual([fence, "Next"]);
      const two = "`a` b\n" + fence + "\n" + fence;
      expect(pastedPlainBlocks(two + "\n  - Next", "md")?.map((n) => n.raw)).toEqual([two, "Next"]);
      expect(pastedPlainBlocks("- First", "md")?.[0].raw).toBe("First");
    }
  });

  it("asks the file reader which line of a paste opens a block", () => {
    for (const [fmt, open, list] of [["md", "# Heading", "+ Item"], ["org", "** Heading", "- Item"]] as const) {
      expect(pastedPlainBlocks("Intro\n1. Item", fmt)).toBeNull();
      expect(pastedPlainBlocks("Intro\n" + open, fmt)).toEqual(parseOutline("Intro\n" + open, fmt));
      expect(parseOutline(list, fmt)[0].raw).toBe("Item");
    }
    for (const bare of ["Intro\n*", "Intro\n*\n"]) {
      expect(pastedPlainBlocks(bare, "md")).toBeNull();
      expect(pastedPlainBlocks(bare, "org")).toEqual([{ raw: "Intro", children: [] }, { raw: "", children: [] }]);
    }
    expect(pastedPlainBlocks("Intro\n- Item", "org")).toBeNull();
    expect(pastedPlainBlocks("Intro\n+ Item", "md")).toBeNull();
    expect(pastedPlainBlocks("Intro\n# Heading", "md")?.[1].raw).toBe("# Heading");
    expect(pastedPlainBlocks("Intro\n** Strong", "md")).toBeNull();
    expect(pastedPlainBlocks("🍋\r\n```\r\n- Item\r\n```", "md")).toBeNull();
  });

  it("delegates outline parsing to the single Rust paste owner (no JS regex scanner)", async () => {
    const { readFileSync } = await import("node:fs");
    const source = readFileSync(new URL("./outline.ts", import.meta.url), "utf8");
    expect(source).not.toMatch(/new RegExp\(|\[-\+\*\]|\\\\\*\+|#\+|BLOCKS_MD|BLOCKS_ORG|matchAll|\.literals\.map|TextEncoder|blockRegions\(/);
    expect(source).toContain('from "./parse"');
  });
});
