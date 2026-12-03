import { describe, it, expect, vi } from "vitest";
import * as parser from "../render/parse";
import { parseOutline, pastedPlainBlocks } from "./outline";

describe("parseOutline", () => {
  it("keeps the lines of a headerless paragraph together", () => {
    expect(parseOutline("one\ntwo\nthree")).toEqual([
      { raw: "one\ntwo\nthree", children: [] },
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

  it("retains heading bodies and all text between block headers", () => {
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
      { raw: "# Summary\n\nThe paper studies shortest-path network design.\n", children: [] },
      { raw: "## Strengths\n", children: [] },
      { raw: "the paper is well written", children: [] },
      { raw: "it studies a relevant problem\n", children: [] },
      { raw: "## Weaknesses\n\nI would be in favor of accepting.\n\nThe ILP is solved by branch-and-price.", children: [] },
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
    { raw: "ž😀\n```text\n- 値\n\n```", children: [] }, { raw: "second", children: [] },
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
  it("leaves emphasis and Markdown alone", () => {
    expect(parseOutline("* Parent\n**bold** text", "org").map((n) => n.raw)).toEqual(["Parent\n**bold** text"]);
    expect(parseOutline("** Child", "md")).toEqual([{ raw: "** Child", children: [] }]);
  });
});

it.each([
  ["md", "-", ""],
  ["md", "#", "#"],
  ["org", "*", ""],
] as const)("opens a %s clipboard outline at a bare %s header", (format, header, raw) => {
  expect(pastedPlainBlocks(`Intro\n${header}`, format)).toEqual([
    { raw: "Intro", children: [] }, { raw, children: [] },
  ]);
});

it("keeps text after the one-space native delimiter", () => {
  expect(parseOutline("-  Parent\n- Sibling")).toEqual([
    { raw: " Parent", children: [] }, { raw: "Sibling", children: [] },
  ]);
});

it("keeps indented Org stars as text", () => {
  expect(pastedPlainBlocks(" * Parent\n ** Child", "org")).toBeNull();
});

it.each([
  ["unindented continuation", "md", "- Parent\nDetails", "Parent\nDetails"],
  ["blank then indented paragraph", "md", "- Parent\n\n  Details", "Parent\n\nDetails"],
  ["Markdown heading body", "md", "# Heading\nDetails", "# Heading\nDetails"],
  ["table body", "md", "- Parent\n| A | B |\n| --- | --- |\n| C | D |", "Parent\n| A | B |\n| --- | --- |\n| C | D |"],
  ["fence indent", "md", "- Parent\n  ```text\n  - Code\n    indented\n  ```", "Parent\n```text\n- Code\n  indented\n```"],
  ["Org headline body", "org", "* Parent\nDetails", "Parent\nDetails"],
  ["Org body list", "org", "* Parent\n- Body list", "Parent\n- Body list"],
] as const)("reads %s with file ownership", (_label, format, source, raw) => {
  const text = `${source}\n${format === "md" ? "-" : "*"} Sibling`;
  const expected = [{ raw, children: [] }, { raw: "Sibling", children: [] }];
  expect(parseOutline(text, format)).toEqual(expected);
  expect(pastedPlainBlocks(text, format)).toEqual(expected);
});

it("uses the native continuation column for a converted list marker", () => {
  expect(parseOutline("- Parent\n2) Item\n   Details")).toEqual([
    { raw: "Parent", children: [] }, { raw: "Item\n Details", children: [] },
  ]);
});

it("keeps leading lines in one block before the first outline header", () => {
  expect(pastedPlainBlocks("Intro\nDetails\n- Parent", "md")).toEqual([
    { raw: "Intro\nDetails", children: [] }, { raw: "Parent", children: [] },
  ]);
});

it("converts foreign list markers outside parser literals only", () => {
  expect(parseOutline("+ Parent\n  ```\n  + Literal\n  2. Literal\n  ```\n2) Sibling")).toEqual([
    { raw: "Parent\n```\n+ Literal\n2. Literal\n```", children: [] }, { raw: "Sibling", children: [] },
  ]);
  expect(pastedPlainBlocks("1. One\n2. Two", "md")).toBeNull();
});

it("keeps a foreign marker after a Unicode separator within the same physical line", () => {
  expect(parseOutline("- Ž😀\u2028+ line\n- Sibling")).toEqual([
    { raw: "Ž😀\u2028+ line", children: [] }, { raw: "Sibling", children: [] },
  ]);
});

it.each(["- Parent\n  - Child", "+ Parent\n  2. Child", "One\n\nTwo"])("reads one file layout for %j", (source) => {
  const read = vi.spyOn(parser, "readClipboardPage");
  try {
    expect(pastedPlainBlocks(source, "md")).toHaveLength(source.includes("\n\n") ? 2 : 1);
    expect(read).toHaveBeenCalledTimes(1);
  } finally {
    read.mockRestore();
  }
});
