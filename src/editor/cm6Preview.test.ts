import { calloutParts, previewItems } from "../render/previewItems";
import type { QuoteBlock, Inline } from "../text/ast";
import { describe, expect, it } from "vitest";
import { concealedSpans, glyphDecorations } from "./cm6Preview";
import { cm6PreviewCases } from "../tests/cm6PreviewCases";
import { facetsOf } from "../text/facets";

describe("experimental CM6 preview from lsdoc", () => {
  it("uses the first plain by identity and splits only at the first soft break", () => {
    const lead: Inline = { k: "plain", text: "[!Tip] " };
    const title: Inline[] = [{ k: "hardbreak" }, { k: "code", text: "--" }];
    const rest: Inline[] = [{ k: "break" }, { ...lead }];
    const quote: QuoteBlock = { kind: "quote", children: [
      { kind: "paragraph", inline: [lead, ...title, { k: "break" }, ...rest] },
      { kind: "hr" },
    ] };
    const parts = calloutParts(quote)!;
    expect(parts.lead).toBe(lead);
    expect(parts.split()).toEqual({ type: "tip", head: { k: "plain", text: "" }, markup: title,
      body: [{ kind: "paragraph", inline: rest }, { kind: "hr" }] });
    expect(previewItems("after\n> [!NOTE] Heads -> **up --**\n> body ->", "md").glyphs.map(g => g.glyph))
      .toEqual(["–", "→"]);
  });
  it("uses UTF-16 coordinates after Unicode and styles parsed syntax", () => {
    const raw = "TODO 中文😀 **bold** *italic* `code` [[Target]]";
    const spans = previewItems(raw, "md").spans;
    expect(spans.map(s => [s.kind, raw.slice(s.from, s.to)])).toEqual([
      ["task", "TODO"], ["bold", "**bold**"], ["italic", "*italic*"],
      ["code", "`code`"], ["page", "[[Target]]"],
    ]);
  });
  it("keeps code opaque and treats an escaped plain run as one parser-owned span", () => {
    const spans = previewItems("`[[not a link]]` \\*plain*", "md").spans;
    expect(spans.map(s => s.kind)).toEqual(["code", "plain"]);
  });
  it("takes Org syntax and task ranges from the same parser", () => {
    const raw = "DOING *bold* /italic/ ~code~ [[Target]]";
    expect(previewItems(raw, "org").spans.map(s => [s.kind, raw.slice(s.from, s.to)]))
      .toEqual([["task", "DOING"], ["bold", "*bold*"], ["italic", "/italic/"], ["code", "~code~"], ["page", "[[Target]]"]]);
  });
  it.each(cm6PreviewCases)("applies the shared policy to $name", fixture => {
    const raw = fixture.raw ?? `before ${fixture.source} after`;
    const spans = previewItems(raw, fixture.format).spans;
    const span = spans.find(s => s.kind === fixture.kind)!;
    expect(span).toBeDefined();
    const outside = span.from > 0 ? 0 : raw.length;
    expect(concealedSpans(spans, [{ from: outside, to: outside }])).toContain(span);
    for (const [from, to] of [[span.from, span.from], [span.to, span.to], [span.from + 1, span.from + 1], [Math.max(0, span.from - 1), Math.min(raw.length, span.to + 1)]]) {
      expect(concealedSpans(spans, [{ from, to }])).not.toContain(span);
    }
  });
  it("honors secondary selections and hides descendants only under a rendered parent", () => {
    const spans = previewItems("before **bold *inner* tail** and `code` after", "md").spans;
    const [bold, italic, code] = spans;
    expect(concealedSpans(spans, [{ from: 0, to: 0 }])).toEqual([bold, code]);
    expect(concealedSpans(spans, [{ from: bold.from + 3, to: bold.from + 3 }])).toEqual([italic, code]);
    expect(concealedSpans(spans, [{ from: 0, to: 0 }, { from: italic.from + 1, to: code.to }])).toEqual([]);
  });
});

// CM6-DEADLINE (Martin, 2026-10-30): a standalone SCHEDULED/DEADLINE line showed as bare source text or as a
// `<date>` code chip in edit mode but as the view's date chip when read.
describe("planning lines follow the view's date chip", () => {
  const raw = "Pay the invoice\nDEADLINE: <2026-10-31 Fri>";
  it("makes one parser-owned planning span that carries the line break before it", () => {
    const [span, ...rest] = previewItems(raw, "md").spans;
    expect(rest).toEqual([]);
    expect(span.kind).toBe("planning");
    expect(span.planning).toEqual({ ts: "Deadline", value: "2026-10-31 Fri" });
    expect(raw.slice(span.from, span.to)).toBe("\nDEADLINE: <2026-10-31 Fri>");
    expect(raw.slice(span.revealFrom!, span.to)).toBe("DEADLINE: <2026-10-31 Fri>");
  });
  it("shows the same text as the view's chip, repeaters and times included", () => {
    for (const [text, ts] of [["Write\nSCHEDULED: <2026-10-31 Fri>", "Scheduled"], ["Water\nDEADLINE: <2026-10-31 Fri 14:00 +1w>", "Deadline"],
      ["Water\nDEADLINE: <2026-10-31 Fri .+2d>", "Deadline"], ["Indented\n  SCHEDULED: <2026-10-31 Fri 09:00-10:00>", "Scheduled"]] as const) {
      const span = previewItems(text, "md").spans.find(s => s.kind === "planning")!;
      const facets = facetsOf(text, "md");
      expect(span.planning).toEqual({ ts, value: ts === "Deadline" ? facets.deadline : facets.scheduled });
    }
  });
  it("makes no date chip on a first line that holds only a date (GH #1012)", () => {
    for (const text of ["SCHEDULED: <2026-10-31 Fri>", "DEADLINE: <2026-10-31 Fri>\nbody"])
      expect(previewItems(text, "md").spans.some(s => s.kind === "planning")).toBe(false);
  });
  it("renders when the caret is elsewhere, including the end of the header line, and reveals only inside the line", () => {
    const spans = previewItems(raw, "md").spans;
    const at = (n: number) => concealedSpans(spans, [{ from: n, to: n }]).length;
    expect([at(0), at(7), at(15)]).toEqual([1, 1, 1]);
    expect([at(16), at(20), at(raw.length)]).toEqual([0, 0, 0]);
    expect(concealedSpans(spans, [{ from: 0, to: 15 }]).length).toBe(1);
    expect(concealedSpans(spans, [{ from: 0, to: raw.length }]).length).toBe(0);
  });
  it("treats scheduled and deadline lines separately and leaves lookalikes in the text", () => {
    const both = "Review\nSCHEDULED: <2026-10-30 Thu>\nDEADLINE: <2026-11-02 Mon>";
    expect(previewItems(both, "md").spans.map(s => s.planning?.ts)).toEqual(["Scheduled", "Deadline"]);
    expect(previewItems("Discuss DEADLINE: <2026-10-31 Fri> later", "md").spans.some(s => s.kind === "planning")).toBe(false);
    expect(previewItems("`DEADLINE: <2026-10-31 Fri>`", "md").spans.some(s => s.kind === "planning")).toBe(false);
  });
  it("keeps body text that follows the timestamp on its own line, and takes CRLF and indentation with the break", () => {
    const text = "Head\nDEADLINE: <2026-10-31 Fri> and a note";
    const [span] = previewItems(text, "md").spans.filter(s => s.kind === "planning");
    expect(text.slice(span.from, span.to)).toBe("DEADLINE: <2026-10-31 Fri>");
    expect(span.revealFrom).toBeUndefined();
    const crlf = "Head\r\n  DEADLINE: <2026-10-31 Fri>  ";
    const [wrapped] = previewItems(crlf, "md").spans.filter(s => s.kind === "planning");
    expect(crlf.slice(wrapped.from, wrapped.to)).toBe("\r\n  DEADLINE: <2026-10-31 Fri>  ");
    expect(crlf.slice(wrapped.revealFrom!, wrapped.to)).toBe("  DEADLINE: <2026-10-31 Fri>  ");
  });
  // CM6-SAMELINE: both keywords on one source line are two planning timestamps (OG: two chips, nothing in the body).
  it("makes one chip per timestamp when SCHEDULED and DEADLINE share a line, the first taking the line break", () => {
    const text = "Review\nSCHEDULED: <2026-10-30 Thu> DEADLINE: <2026-11-02 Mon .+2d>";
    const spans = previewItems(text, "md").spans.filter(s => s.kind === "planning");
    expect(spans.map(s => s.planning)).toEqual([{ ts: "Scheduled", value: "2026-10-30 Thu" }, { ts: "Deadline", value: "2026-11-02 Mon .+2d" }]);
    expect(spans.map(s => text.slice(s.from, s.to))).toEqual(["\nSCHEDULED: <2026-10-30 Thu> ", "DEADLINE: <2026-11-02 Mon .+2d>"]);
    expect(text.slice(spans[0].revealFrom!, spans[0].to)).toBe("SCHEDULED: <2026-10-30 Thu> ");
    expect(spans[1].revealFrom).toBeUndefined();
    const tail = `${text} and a tail`;
    const withTail = previewItems(tail, "md").spans.filter(s => s.kind === "planning");
    expect(withTail.map(s => tail.slice(s.from, s.to))).toEqual(["SCHEDULED: <2026-10-30 Thu>", "DEADLINE: <2026-11-02 Mon .+2d>"]);
    // Not line-leading: stays text.
    expect(previewItems("Discuss SCHEDULED: <2026-10-30 Thu> DEADLINE: <2026-11-02 Mon>", "md").spans.some(s => s.kind === "planning")).toBe(false);
  });
  it("renders under a heading as the same chip", () => {
    const text = "# Title\nDEADLINE: <2026-10-31 Fri>";
    expect(previewItems(text, "md").spans.map(s => [s.kind, text.slice(s.from, s.to)])).toEqual([["bullet", "# Title"], ["planning", "\nDEADLINE: <2026-10-31 Fri>"]]);
  });
});

// the editor draws the glyphs the view draws (render/typography.ts is the one table), only in plain runs
// the view's plain renderer draws, and shows the ASCII where a caret or selection touches it.
describe("typographic glyphs follow the view", () => {
  const glyphs = (raw: string) => previewItems(raw, "md").glyphs.map(s => [raw.slice(s.from, s.to), s.glyph]);
  /** The glyphs the editor draws with the caret or selection at `sel`, the whole text in view. */
  const drawn = (raw: string, sel: { from: number; to: number }) => {
    const concealed = concealedSpans(previewItems(raw, "md").spans, [sel]);
    return glyphDecorations(previewItems(raw, "md").glyphs, [{ from: 0, to: raw.length }], concealed, [sel], g => raw.slice(g.from, g.to));
  };
  it("marks each replaced sequence of a plain run with the view's glyph", () => {
    expect(glyphs("a -- b -> c <--> d --- e => f")).toEqual([["--", "–"], ["->", "→"], ["<-->", "⟺"], ["---", "—"], ["=>", "⇒"]]);
  });
  it("leaves code, math, links, page refs, tags and properties raw, as the view does", () => {
    expect(glyphs("`c -- d` $x -- y$ [l -- m](https://e.org) [[p--q]] #t--g\nk:: v -- w")).toEqual([]);
  });
  it("keeps a callout's title raw, as the view draws it, and its body's glyphs", () => {
    expect(glyphs("> [!NOTE] a -- b\n> c -- d")).toEqual([["--", "–"]]);
    expect(drawn("> [!NOTE] a -- b", { from: 11, to: 11 }), "caret on the title's a reveals the quote").toEqual([]);
  });
  it("draws them inside emphasis once its markers are shown, after Unicode, with UTF-16 offsets", () => {
    const raw = "中文😀 **a -- b**";
    const bold = previewItems(raw, "md").spans.find(s => s.kind === "bold")!;
    const [dash] = previewItems(raw, "md").glyphs;
    expect(raw.slice(dash.from, dash.to)).toBe("--");
    expect(drawn(raw, { from: 0, to: 0 }), "the bold widget draws its own glyph").toEqual([]);
    expect(drawn(raw, { from: bold.from + 2, to: bold.from + 2 })).toEqual(["--"]);
  });
  it("shows the ASCII where the caret or a selection touches the sequence", () => {
    const raw = "a -- b";
    expect(drawn(raw, { from: 6, to: 6 })).toEqual(["--"]);
    expect(drawn(raw, { from: 0, to: 0 })).toEqual(["--"]);
    for (const at of [2, 3, 4]) expect(drawn(raw, { from: at, to: at })).toEqual([]);
    expect(drawn(raw, { from: 0, to: 6 })).toEqual([]);
  });
  it("leaves an escaped run to the view's plain renderer", () => {
    const raw = "\\*a -- b";
    expect(previewItems(raw, "md").spans.map(s => s.kind)).toEqual(["plain"]);
    expect(previewItems(raw, "md").glyphs).toEqual([]);
  });
});
