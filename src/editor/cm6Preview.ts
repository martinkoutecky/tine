import type { previewItems } from "../render";
export type PreviewSpan = ReturnType<typeof previewItems>["spans"][number];
export type InlineLook = NonNullable<ReturnType<NonNullable<NonNullable<PreviewSpan["text"]>["look"]>>>;
export function constructRevealed(span: { from: number; to: number; revealFrom?: number }, selections: readonly { from: number; to: number }[]): boolean {
  const from = span.revealFrom ?? span.from;
  return selections.some(r => r.from <= span.to && r.to >= from);
}

/** One rule for every construct, in source order. Boundaries
 * reveal too, so native typing/deletion can reach every source byte. */
export function concealedSpans(spans: readonly PreviewSpan[], selections: readonly { from: number; to: number }[], asText: (span: PreviewSpan) => boolean = () => false): PreviewSpan[] {
  const result: PreviewSpan[] = [];
  let coveredTo = -1;
  for (const span of spans) {
    if (constructRevealed(span, selections)) continue;
    // A rendered parent already renders its descendants. When revealed, or kept as text,
    // descendants remain free to render using this same rule.
    if (span.to <= coveredTo) continue;
    result.push(span);
    if (!asText(span)) coveredTo = span.to;
  }
  return result;
}

/** What the editor's glyph pass did, for the counting tests: glyph spans compared against a range, and glyph
 *  decorations made. */
export const glyphWork = { examined: 0, built: 0 };

/** The first glyph ending at or after `pos` (glyphs are sorted and disjoint, so their ends are sorted too). */
function firstGlyphFrom(glyphs: readonly PreviewSpan[], pos: number): number {
  let lo = 0, hi = glyphs.length;
  while (lo < hi) { const mid = (lo + hi) >> 1; if (glyphs[mid].to < pos) lo = mid + 1; else hi = mid; }
  return lo;
}

type Ranges = readonly { from: number; to: number }[];

/** Whether moving the selection from `before` to `after` reveals or hides a glyph in `visible`. A glyph can flip only
 *  where exactly one of the two selections lies, so only the glyphs in that symmetric difference, inside the visible
 *  ranges, are looked at: shrinking a long selection by a character looks at the glyphs at that character. */
export function glyphRevealChanges(glyphs: readonly PreviewSpan[], before: Ranges, after: Ranges, visible: Ranges): boolean {
  const covers = (ranges: Ranges, x: number) => ranges.some(r => r.from <= x && x <= r.to);
  const flips = (x: number) => covers(before, x) !== covers(after, x);
  const points = [...new Set([...before, ...after].flatMap(r => [r.from, r.to]))].sort((x, y) => x - y);
  const diff: { from: number; to: number }[] = [];
  points.forEach((x, i) => {
    if (flips(x)) diff.push({ from: x, to: x });
    const y = points[i + 1];
    if (y !== undefined && flips((x + y) / 2)) diff.push({ from: x, to: y });
  });
  for (const d of diff) {
    for (const v of visible) {
      const from = Math.max(d.from, v.from), to = Math.min(d.to, v.to);
      for (let i = firstGlyphFrom(glyphs, from); from <= to && i < glyphs.length && glyphs[i].from <= to; i++) {
        glyphWork.examined++;
        if (constructRevealed(glyphs[i], before) !== constructRevealed(glyphs[i], after)) return true;
      }
    }
  }
  return false;
}

/** The glyphs to draw in `visible`: those no selection touches and no concealed construct covers (a concealed
 *  construct's widget is the view's renderer, which draws its own glyphs). `concealed` is concealedSpans' output:
 *  sorted and disjoint. Work is bounded by the glyphs in view. */
export function glyphDecorations<T>(glyphs: readonly PreviewSpan[], visible: readonly { from: number; to: number }[], concealed: readonly PreviewSpan[],
  selections: readonly { from: number; to: number }[], make: (glyph: PreviewSpan) => T): T[] {
  const out: T[] = [];
  let next = 0; // a glyph is drawn once even where two visible ranges meet
  for (const range of visible) {
    let lo = 0, hi = concealed.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (concealed[mid].to < range.from) lo = mid + 1; else hi = mid; }
    let c = lo;
    for (let i = Math.max(next, firstGlyphFrom(glyphs, range.from)); i < glyphs.length && glyphs[i].from <= range.to; i++) {
      const glyph = glyphs[i];
      next = i + 1;
      glyphWork.examined++;
      while (c < concealed.length && concealed[c].to < glyph.from) c++;
      if (c < concealed.length && concealed[c].from <= glyph.from && glyph.to <= concealed[c].to) continue;
      if (constructRevealed(glyph, selections)) continue;
      glyphWork.built++;
      out.push(make(glyph));
    }
  }
  return out;
}
