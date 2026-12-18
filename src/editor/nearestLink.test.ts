import { describe, expect, it, vi } from "vitest";
import { nearestLink } from "./nearestLink";
import { setFileNameFormat } from "../render/pageRefs";
import { parseBlock } from "../render/parse";
import type { Block } from "../render/ast";

vi.mock("../render/parse", async (importOriginal) => {
  const orig = await importOriginal<typeof import("../render/parse")>();
  return {
    ...orig,
    parseBlock: vi.fn((...args: Parameters<typeof orig.parseBlock>) => orig.parseBlock(...args)),
  };
});

it("follows Org file links with the current codec even when the AST is cached", () => {
  const raw = "[[file:Ten___Child.org]] [[file:a.b.org]]";
  const ast = parseBlock(raw, true);
  try {
    for (const [format, child, dotted] of [
      ["legacy", "Ten___Child", "a/b"],
      ["triple-lowbar", "Ten/Child", "a.b"],
      ["legacy", "Ten___Child", "a/b"],
    ] as const) {
      setFileNameFormat(format);
      expect(parseBlock(raw, true)).toBe(ast);
      expect(nearestLink(raw, 4, { format: "org" })?.value).toBe(child);
      expect(nearestLink(raw, raw.length - 4, { format: "org" })?.value).toBe(dotted);
    }
  } finally {
    setFileNameFormat("legacy");
  }
});

// GH #274. Transcribed from OG `thingatpt.cljs extract-nearest-link-from-text`;
// these cases encode OG's actual rule, including the parts that are surprising.
describe("nearestLink", () => {
  const at = (text: string, caret: number, includeUrls = false) =>
    nearestLink(text, caret, { includeUrls, format: "md" });

  it("finds a page ref the caret is inside", () => {
    const text = "see [[Some Page]] for more";
    expect(at(text, text.indexOf("Some") + 2)).toMatchObject({ kind: "page", value: "Some Page" });
  });

  it("finds the link even when the caret is nowhere near it", () => {
    // OG picks the NEAREST candidate in the whole block, not one under the
    // caret. A caret at the end of a block with one link still follows it.
    const text = "see [[Some Page]] for more";
    expect(at(text, text.length)).toMatchObject({ kind: "page", value: "Some Page" });
  });

  it("prefers the link the caret is inside over a closer-looking neighbour", () => {
    const text = "[[First]] and [[Second]]";
    expect(at(text, text.indexOf("Second") + 1)).toMatchObject({ value: "Second" });
    expect(at(text, 3)).toMatchObject({ value: "First" });
  });

  it("picks the nearer of two links when inside neither", () => {
    const text = "[[First]]           x [[Second]]";
    expect(at(text, text.indexOf("x"))).toMatchObject({ value: "Second" });
  });

  it("strips a tag's leading hash", () => {
    expect(at("a #project note", 4)).toMatchObject({ kind: "tag", value: "project" });
  });

  it("returns a block ref's uuid", () => {
    const text = "see ((6a55b643-0000-4000-8000-000000000000))";
    expect(at(text, 10)).toMatchObject({
      kind: "block",
      value: "6a55b643-0000-4000-8000-000000000000",
    });
  });

  it("finds a URL only when URLs are requested", () => {
    const text = "docs at https://example.test/a/b";
    expect(at(text, 12)).toBeNull();
    expect(at(text, 12, true)).toMatchObject({ kind: "url", value: "https://example.test/a/b" });
  });

  it("prefers a page ref over a URL the caret is further from", () => {
    const text = "[[Notes]] and https://example.test/x";
    expect(at(text, 3, true)).toMatchObject({ kind: "page", value: "Notes" });
  });

  it("returns null when the block has no link at all", () => {
    expect(at("just some prose", 5, true)).toBeNull();
  });

  it("returns null for an empty ref rather than navigating nowhere", () => {
    expect(at("[[   ]]", 3)).toBeNull();
  });

  it("reports the match offsets", () => {
    const text = "see [[Some Page]] here";
    expect(at(text, 8)).toMatchObject({ start: 4, end: 17 });
  });
});

describe("parser-owned caret candidates", () => {
  it("ignores inline and fenced code", () => {
    expect(nearestLink("`[[Hidden]]`", 4, { format: "md" })).toBeNull();
    expect(nearestLink("```\n[[Hidden]] #hidden\n```", 9, { format: "md" })).toBeNull();
  });
  it("uses the accepted punctuation boundary", () => {
    expect(nearestLink("#foo,", 2, { format: "md" })).toMatchObject({ value: "foo", start: 0, end: 4 });
    expect(nearestLink("#foo;bar #foo=bar", 2, { format: "md" })).toMatchObject({ value: "foo;bar" });
  });
});

it("maps Unicode source coordinates and reads accepted property values", () => {
  const raw = "é😀 see [[Page]]";
  expect(nearestLink(raw, 10, { format: "md" })).toMatchObject({ start: raw.indexOf("[["), end: raw.length, value: "Page" });
  expect(nearestLink("body\ncustom:: [[Property Page]]", 15, { format: "md" })).toMatchObject({ value: "Property Page" });
});

it("drops hand-built complex links with null link through urlDest (A9, A9b)", () => {
  const mockBlock = (protocol: string | null, full: string): Block[] =>
    [
      {
        kind: "paragraph",
        inline: [
          {
            k: "link",
            image: false,
            url: { type: "complex", protocol, link: null },
            full,
            span: [0, full.length],
          },
        ],
      },
    ] as unknown as Block[];
  vi.mocked(parseBlock).mockReturnValueOnce(mockBlock("x", "x://"));
  expect(nearestLink("x://", 0, { includeUrls: true, format: "md" })).toBeNull();
  vi.mocked(parseBlock).mockReturnValueOnce(mockBlock(null, "raw-full"));
  expect(nearestLink("raw-full", 0, { includeUrls: true, format: "md" })).toBeNull();
});

it("assigns per-part spans and picks the tightest nested reference at the caret (R-nested-editor)", () => {
  expect(nearestLink("[[a [[b]] c]]", 2, { format: "md" })).toMatchObject({ kind: "page", value: "a [[b]] c", start: 0, end: 13 });
  expect(nearestLink("[[a [[b]] c]]", 6, { format: "md" })).toMatchObject({ kind: "page", value: "b", start: 4, end: 9 });
  expect(nearestLink("[[a [[b]] c]]", 11, { format: "md" })).toMatchObject({ kind: "page", value: "a [[b]] c", start: 0, end: 13 });
  expect(nearestLink("[[[[a]] [[b]]]]", 4, { format: "md" })).toMatchObject({ kind: "page", value: "a", start: 2, end: 7 });
  expect(nearestLink("[[[[a]] [[b]]]]", 10, { format: "md" })).toMatchObject({ kind: "page", value: "b", start: 8, end: 13 });
  expect(nearestLink("[[é [[😀]] c]]", 6, { format: "md" })).toMatchObject({ kind: "page", value: "😀", start: 4, end: 10 });
});
