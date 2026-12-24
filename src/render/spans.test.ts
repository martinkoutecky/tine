import { typographicSegments } from "../text";
import { describe, expect, it } from "vitest";
import { BUILTIN_HIDE, rawOffsetToVisibleOffset } from "../text/properties";
import { beyondFinalGlyph, literalSpanAttrs, glyphCopyAttrs, plainSpanAttrs, utf16ToUtf8ByteOffset, utf8ByteToUtf16Offset } from "./spans";
import { utf8ByteLength } from "../text/utf16Cursor";
import { PlainRuns } from "./shown";
import { parseBlock } from "../text/parse";

/** The span of the block's top node and of its first plain run. */
function readSpans(raw: string): { top: number[] | undefined; plain: number[] | undefined } {
  const [top] = parseBlock(raw, false);
  const plain = top && "inline" in top ? top.inline.find((i) => i.k === "plain") : undefined;
  return { top: top?.span, plain: plain?.span };
}

function decodeSm(attrs: { "data-sm"?: string } | undefined): [number, number, number][] {
  return (attrs?.["data-sm"] ?? "").split(";").filter(Boolean)
    .map((p) => p.split(":").map(Number) as [number, number, number]);
}

describe("span offset helpers", () => {
  it("places a block's text after OG's ECMAScript trim set: past a BOM, not past NEL", () => {
    expect(readSpans("\u0085Title").plain?.[0]).toBe(0);
    expect(readSpans("\ufeffTitle").plain?.[0]).toBe(3);
  });
  it("turns symmetric inline literal delimiters into an exact body span", () => {
    expect(literalSpanAttrs("code", [10, 16])).toEqual({ "data-so": "11", "data-se": "15" });
    expect(literalSpanAttrs("文", [4, 11])).toEqual({ "data-so": "6", "data-se": "9" });
    expect(literalSpanAttrs("code", [10, 17])).toEqual({ "data-so": "10", "data-sce": "17" });
  });

  it("converts UTF-16 offsets to UTF-8 byte offsets for emoji and CJK", () => {
    const text = "a😀文";
    expect(utf16ToUtf8ByteOffset(text, 0)).toBe(0);
    expect(utf16ToUtf8ByteOffset(text, 1)).toBe(1);
    expect(utf16ToUtf8ByteOffset(text, 3)).toBe(5);
    expect(utf16ToUtf8ByteOffset(text, 4)).toBe(8);
    expect(utf8ByteToUtf16Offset(text, -1)).toBe(0);
    expect(utf8ByteToUtf16Offset(text, 99)).toBe(text.length);
    expect(utf8ByteToUtf16Offset("😀", 2)).toBe(1);
    expect(utf8ByteToUtf16Offset("\uFEFFa", 3)).toBe(0);
    expect(utf8ByteToUtf16Offset(text, 0)).toBe(0);
    expect(utf8ByteToUtf16Offset(text, 1)).toBe(1);
    expect(utf8ByteToUtf16Offset(text, 5)).toBe(3);
    expect(utf8ByteToUtf16Offset(text, 8)).toBe(4);
  });

  it("maps exact plain text bytes linearly through the source span", () => {
    const click = new PlainRuns({ kind: "plain", span: [10, 14], spanMap: undefined });
    const clickBytes = new Uint8Array(4);
    expect(click.locate(clickBytes, 0)?.byte).toBe(10);
    expect(click.locate(clickBytes, 2)?.byte).toBe(12);
    expect(click.locate(clickBytes, 4)?.byte).toBe(14);
    expect(click.locate(clickBytes, 5)).toBeNull();
  });

  it("maps span_map segments and snaps rendered gaps to the next source segment", () => {
    const click = new PlainRuns({ kind: "plain", span: [2, 6], spanMap: [[0, 2, 1], [1, 4, 2]] });
    const clickBytes = new Uint8Array(3);
    expect(click.locate(clickBytes, 0)?.byte).toBe(2);
    expect(click.locate(clickBytes, 1)?.byte).toBe(4);
    expect(click.locate(clickBytes, 2)?.byte).toBe(5);
    expect(click.locate(clickBytes, 3)?.byte).toBe(6);

    const gapped: [number, number, number][] = [[0, 10, 1], [3, 20, 2]];
    const gap = new PlainRuns({ kind: "plain", span: [10, 22], spanMap: gapped });
    const gapBytes = new Uint8Array(5);
    expect(gap.locate(gapBytes, 1)?.byte).toBe(20);
    expect(gap.locate(gapBytes, 2)?.byte).toBe(20);
    expect(gap.locate(gapBytes, 5)?.byte).toBe(22);
  });

  it("gives the tree's positions as raw bytes past the leading whitespace", () => {
    const raw = "  😀abc";
    // The block's own node starts where its content does, not inside the whitespace.
    expect(readSpans(raw)).toEqual({ top: [2, utf8ByteLength(raw)], plain: [2, utf8ByteLength(raw)] });
  });

  it("typographic plains keep exact mapping: unchanged runs map, glyphs are gaps", () => {
    // AST text "a -> b" (6 bytes) at source span [2, 8); rendered "a → b".
    // Unchanged runs: "a " (2 bytes) and " b" (2 bytes); "→" is 3 rendered bytes.
    const attrs = glyphCopyAttrs("a -> b", [2, 8], undefined, typographicSegments("a -> b"))!;
    expect(attrs["data-so"]).toBe("2");
    expect(attrs["data-se"]).toBe("8");
    const sm = decodeSm(attrs);
    expect(sm).toEqual([[0, 2, 2], [5, 6, 2]]);
    // Click positions on the rendered "a → b" (7 bytes): "a"(0)→2; " "(1)→3;
    // inside the glyph (2..4) snaps forward to the " b" run's source (6, i.e.
    // right after the source "->"); "b"(6)→7.
    const click = new PlainRuns({ kind: "plain", span: [2, 8], spanMap: sm });
    const clickBytes = new Uint8Array(7);
    expect(click.locate(clickBytes, 0)?.byte).toBe(2);
    expect(click.locate(clickBytes, 1)?.byte).toBe(3);
    expect(click.locate(clickBytes, 3)?.byte).toBe(6);
    expect(click.locate(clickBytes, 6)?.byte).toBe(7);
  });

  it("typographic mapping composes through an existing span_map", () => {
    // AST text "a*b--c" from escaped source "a\\*b--c" at span [2, 9):
    // inner map: "a" [0→2], "*b--c" [1→4..9). Rendered: "a*b–c".
    const inner: [number, number, number][] = [[0, 2, 1], [1, 4, 5]];
    const attrs = glyphCopyAttrs("a*b--c", [2, 9], inner, typographicSegments("a*b--c"))!;
    const sm = decodeSm(attrs);
    // Unchanged runs "a*b" and "c" compose: [0,2,1] stays split from [1,4,2]
    // (inner boundary), "c" (rendered byte 6: after 3-byte en dash) → source 8.
    expect(sm).toEqual([[0, 2, 1], [1, 4, 2], [6, 8, 1]]);
  });

  it("typographic plain that is ONLY a glyph degrades to coarse attrs", () => {
    const attrs = glyphCopyAttrs("->", [4, 6], undefined, typographicSegments("->"))!;
    expect(attrs["data-so"]).toBe("4");
    expect(attrs["data-se"]).toBeUndefined();
    expect(attrs["data-sm"]).toBeUndefined();
  });

  it("maps raw offsets into the editor-visible buffer using hidden property lines", () => {
    const raw = "alpha\nid:: 123\ncollapsed:: true\nbeta";
    expect(rawOffsetToVisibleOffset(raw, raw.indexOf("beta") + 2, BUILTIN_HIDE)).toBe("alpha\nbe".length);
    expect(rawOffsetToVisibleOffset(raw, raw.indexOf("123"), BUILTIN_HIDE)).toBe("alpha".length);

    const fenced = "```\nid:: visible\n```\nid:: hidden\nz";
    expect(rawOffsetToVisibleOffset(fenced, fenced.indexOf("visible"), BUILTIN_HIDE)).toBe("```\nid:: ".length);
    expect(rawOffsetToVisibleOffset(fenced, fenced.indexOf("hidden"), BUILTIN_HIDE)).toBe("```\nid:: visible\n```".length);
  });
});

// GH #465: which clicks count as "past the end of the block". The rule is
// geometric on purpose — see beyondFinalGlyph's comment — so these are the
// cases that decide whether the caret goes to the true source end.
describe("beyondFinalGlyph (GH #465)", () => {
  // One 20px line box from x=100 to x=200, then a shorter wrapped second line.
  const twoLines = [
    { top: 0, bottom: 20, right: 200 },
    { top: 20, bottom: 40, right: 150 },
  ];

  it("is true only in the run-out past the last line's final glyph", () => {
    expect(beyondFinalGlyph(twoLines, 160, 30)).toBe(true);
    expect(beyondFinalGlyph(twoLines, 140, 30)).toBe(false); // still over text
    expect(beyondFinalGlyph(twoLines, 150, 30)).toBe(false); // exactly at the edge
  });

  it("leaves a click past an earlier wrapped line to the ordinary span mapping", () => {
    // x=180 is past nothing on line 1 (it runs to 200) and would be past the
    // end of line 2 — but the click is on line 1, so it is not "the end".
    expect(beyondFinalGlyph(twoLines, 180, 10)).toBe(false);
    // Even beyond line 1's own right edge: that caret belongs at line 1's end,
    // which is not the end of the block.
    expect(beyondFinalGlyph(twoLines, 220, 10)).toBe(false);
  });

  it("ignores vertical space outside the block", () => {
    expect(beyondFinalGlyph(twoLines, 300, 60)).toBe(false);
    expect(beyondFinalGlyph(twoLines, 300, -10)).toBe(false);
  });

  it("finds the bottom band by coordinate, not by DOM order", () => {
    // A float or inline-block can emit the visually-last rect first. Taking the
    // last entry would measure the wrong line.
    const outOfOrder = [
      { top: 20, bottom: 40, right: 150 },
      { top: 0, bottom: 20, right: 200 },
    ];
    expect(beyondFinalGlyph(outOfOrder, 160, 30)).toBe(true);
    expect(beyondFinalGlyph(outOfOrder, 140, 30)).toBe(false);
  });

  it("treats sub-pixel line-box splits as one line", () => {
    // Two rects of the same visual line whose bottoms differ by rounding: the
    // rightmost must still count, or a click past the true end reads as "inside".
    const split = [
      { top: 0, bottom: 20, right: 120 },
      { top: 0, bottom: 19.7, right: 200 },
    ];
    expect(beyondFinalGlyph(split, 210, 10)).toBe(true);
    expect(beyondFinalGlyph(split, 160, 10)).toBe(false);
  });

  it("keeps the words on the last line when an emoji reaches below them (GH #767)", () => {
    const emojiLower = [
      { top: 0, bottom: 22, right: 120 },
      { top: 1, bottom: 19, right: 200 },
    ];
    expect(beyondFinalGlyph(emojiLower, 160, 10)).toBe(false);
    expect(beyondFinalGlyph(emojiLower, 210, 10)).toBe(true);
  });

  it("says nothing about a block that rendered no line boxes", () => {
    expect(beyondFinalGlyph([], 100, 100)).toBe(false);
  });
});

it("leaves a zero-hit plain alone", () => {
  const maps: (import("../text/ast").SpanMap | undefined)[] = [undefined, [], [[0, 5, 3]]];
  for (const inner of maps) {
    expect(glyphCopyAttrs("abc", [0, 3], inner, [])).toEqual(plainSpanAttrs([0, 3], inner));
  }
});

it("visits ordered source segments linearly and preserves unordered intersection order", () => {
  const raw = "a->".repeat(256);
  let visits = 0;
  const map = Array.from(raw, (_, i): [number, number, number] => [i, i, 1]);
  const counted = new Proxy(map, { get(target, key, receiver) {
    if (typeof key === "string" && /^\d+$/.test(key)) visits++;
    return Reflect.get(target, key, receiver);
  } });
  const attrs = glyphCopyAttrs(raw, [0, raw.length], counted, typographicSegments(raw))!;
  expect(decodeSm(attrs)).toEqual(Array.from({ length: 256 }, (_, i) => [4 * i, 3 * i, 1]));
  expect(visits).toBeLessThan(8 * raw.length);
  const reverse = glyphCopyAttrs("ab->c", [0, 5], [[1, 1, 4], [0, 0, 1]], typographicSegments("ab->c"))!;
  expect(decodeSm(reverse)).toEqual([[1, 1, 1], [0, 0, 1], [5, 4, 1]]);
});
