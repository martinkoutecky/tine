import type { TypoSeg } from "../text";
import type { Span, SpanMap } from "../text/ast";
import { utf8ByteLength, utf8ByteToUtf16Offset } from "../text/utf16Cursor";
import { literalBodySpan } from "./renderedText";
import { FOREIGN_SOURCE_ATTR, hasForeignSourceWithin, mountedEditor, utf16ToUtf8ByteOffset } from "./shown";
export { FOREIGN_SOURCE_ATTR, hasForeignSourceWithin, utf16ToUtf8ByteOffset, utf8ByteToUtf16Offset };

const UTF8_DECODER = new TextDecoder();

/** Text the app generated, which no block authored: a query's output (results,
 *  its empty message, its controls) and a notice drawn in place of content (a
 *  region that failed to render, the embed-depth warning). */
const GENERATED_OUTPUT = `[${FOREIGN_SOURCE_ATTR}="query"], [${FOREIGN_SOURCE_ATTR}="notice"]`;

export interface SpanDomAttrs {
  "data-so": string;
  "data-se"?: string;
  "data-sm"?: string;
  "data-sce"?: string;
}

/** Bind mounted editor positions for one synchronous click, selection or restoration. */
export const editorProjection = mountedEditor(closestSpanElement, decodedPrefixLength);

function clamp(n: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, n));
}

function decodedPrefixLength(bytes: Uint8Array, byteOffset: number): number {
  return UTF8_DECODER.decode(bytes.subarray(0, clamp(byteOffset, 0, bytes.length))).length;
}

export function encodeSpanMap(spanMap: SpanMap): string {
  return spanMap.map(([textOff, sourceOff, len]) => `${textOff}:${sourceOff}:${len}`).join(";");
}

export function plainSpanAttrs(span: Span | undefined, spanMap?: SpanMap): SpanDomAttrs | undefined {
  if (!span) return undefined;
  return {
    "data-so": String(span[0]),
    "data-se": String(span[1]),
    ...(spanMap && spanMap.length > 0 ? { "data-sm": encodeSpanMap(spanMap) } : {}),
  };
}

export function coarseSpanAttrs(span: Span | undefined): SpanDomAttrs | undefined {
  // `data-sce` is the coarse end byte (one-past). Unlike `data-se` it does NOT
  // promise byte-exact text mapping — a coarse element's rendered text usually
  // differs from its source bytes (`**bold**`→"bold", aliased links, entities).
  // It only lets a click resolve to whichever EDGE of the construct is nearer,
  // so clicking to the right of a trailing link lands the caret after it (not
  // before it — GH #34) rather than snapping to the span start.
  return span ? { "data-so": String(span[0]), "data-sce": String(span[1]) } : undefined;
}

/** Exact click mapping for inline code/verbatim nodes. lsdoc's span includes the
 *  symmetric Markdown backtick run or Org `=`/`~` delimiters, while `text` is
 *  the rendered literal body. Shares `literalBodySpan` with renderedText.ts. */
export function literalSpanAttrs(text: string, span: Span | undefined): SpanDomAttrs | undefined {
  if (!span) return undefined;
  const body = literalBodySpan(text, span);
  return body ? plainSpanAttrs(body) : coarseSpanAttrs(span);
}

function closestSpanElement(root: Element, node: Node): Element | null {
  let el = node.nodeType === Node.ELEMENT_NODE ? node as Element : node.parentElement;
  while (el && root.contains(el)) {
    if (el.hasAttribute("data-so")) return el;
    if (el === root) break;
    el = el.parentElement;
  }
  return null;
}

/** An endpoint must belong to this source. A snapping endpoint also refuses a
 * construct whose rendered length would count generated output. */
export function renderedRangeEndIsOwned(root: Element, node: Node, snap: boolean): boolean {
  return !hasForeignSourceWithin(root, node, true)
    && (!snap || !closestSpanElement(root, node)?.querySelector(GENERATED_OUTPUT));
}

/** Rectangles of one rendered block's content, one per visual line box.
 *  Narrower than `DOMRectList` so tests can hand in plain objects. */
export interface LineBox {
  readonly top: number;
  readonly bottom: number;
  readonly right: number;
  readonly left?: number;
}

/** True when (x, y) lies horizontally past the last glyph of the FINAL visual
 *  line of `boxes` — i.e. in the empty run-out at the end of the block.
 *
 *  This is the whole of GH #465, and it is deliberately geometric rather than
 *  syntactic. A block ending in `*text*` renders an `<em>` whose span map stops
 *  before the closing `*`, so a click past the end maps to a perfectly valid
 *  interior source offset — one byte before the invisible delimiter — and no
 *  "mapping failed" fallback ever fires. Asking where the click landed instead
 *  of what it landed on covers every trailing construct with a hidden closing
 *  delimiter at once, in Markdown and Org alike, rather than accumulating a
 *  special case per syntax.
 *
 *  Only the final line qualifies: a click past the right edge of an earlier
 *  wrapped line belongs at that line's end, which the ordinary span mapping
 *  already gets right. */
export function beyondFinalGlyph(boxes: ArrayLike<LineBox>, x: number, y: number, rtl = false): boolean {
  if (boxes.length === 0) return false;
  // Line boxes arrive in DOM order, which is visual order for text but need not
  // be once floats or inline-blocks are involved, so find the bottom band by
  // coordinate rather than by taking the last entry.
  let lowest = boxes[0];
  for (let i = 1; i < boxes.length; i++) if (boxes[i].bottom > lowest.bottom) lowest = boxes[i];
  const line = lineOf(boxes, lowest);
  return y >= line.top && y <= line.bottom && (rtl ? x < line.left : x > line.right);
}

/** One visual line holds boxes of different bottoms: an emoji, inline code or
 *  an image can reach below the text beside it (GH #767). A box is on the line
 *  of `of` when it shares most of its height, or of that box's, with it. */
function onLineOf(box: LineBox, of: LineBox): boolean {
  const shared = Math.min(box.bottom, of.bottom) - Math.max(box.top, of.top);
  return 2 * shared > Math.min(box.bottom - box.top, of.bottom - of.top);
}

function lineOf(boxes: ArrayLike<LineBox>, of: LineBox) {
  const line = { top: of.top, bottom: of.bottom, left: of.left ?? Infinity, right: of.right };
  for (let i = 0; i < boxes.length; i++) {
    const box = boxes[i];
    if (!onLineOf(box, of)) continue;
    line.top = Math.min(line.top, box.top);
    line.bottom = Math.max(line.bottom, box.bottom);
    line.right = Math.max(line.right, box.right);
    line.left = Math.min(line.left, box.left ?? Infinity);
  }
  return line;
}

const outside = (at: number, from: number, to: number) => Math.max(from - at, at - to, 0);

/** Where a press that names no character lies in what `root` draws. "start" and "end" are the ends of all its text:
 *  the outer end of its first or last line where that is no farther than any text with a source, or the nearer edge of
 *  a drawing without a source.
 *  Otherwise the drawn element nearest the press, on its line if one is there, and the point of it nearest the press.
 *  Null without layout. `leaves`: the drawn elements with a source. Reads the layout of the whole block, once per such press. */
export function nearestDrawn(root: Element, leaves: () => readonly Element[], x: number, y: number): "start" | "end" | { el: Element; x: number; y: number } | null {
  const boxes = lineBoxes(root), whole = root.getBoundingClientRect();
  if (!boxes.length) return null;
  if (y > whole.bottom) return "end";
  const line = lineOf(boxes, boxes.reduce((a, b) => outside(y, b.top, b.bottom) < outside(y, a.top, a.bottom) ? b : a));
  const first = !boxes.some(box => box.bottom <= line.top), last = !boxes.some(box => box.top >= line.bottom);
  let best: { el: Element; rect: DOMRect; dy: number; dx: number } | undefined;
  for (const el of leaves()) {
    for (const rect of el.getClientRects()) {
      if (!rect.height) continue;
      const dy = onLineOf(rect, line) ? 0 : outside(y, rect.top, rect.bottom), dx = outside(x, rect.left, rect.right);
      if (!best || dy < best.dy || dy === best.dy && dx < best.dx) best = { el, rect, dy, dx };
    }
  }
  const [toLeft, toRight] = [Math.max(x - line.left, 0), Math.max(line.right - x, 0)], rtl = isRtl(root);
  const toStart = first ? rtl ? toRight : toLeft : Infinity, toEnd = last ? rtl ? toLeft : toRight : Infinity;
  const toText = best?.dy === 0 ? best.dx : Infinity;
  if ((first || last) && Math.min(toStart, toEnd) <= toText) return toStart <= toEnd ? "start" : "end";
  if (!best) return y < (whole.top + whole.bottom) / 2 ? "start" : "end";
  const { el, rect } = best, within = (at: number, from: number, to: number) => Math.max(Math.min(at, to - 1), Math.min(from + 1, (from + to) / 2));
  return { el, x: within(x, rect.left, rect.right), y: within(y, rect.top, rect.bottom) };
}

/** GH #823: a right-to-left block's text ends at its left edge. */
const isRtl = (root: Element) => root.closest("[dir]")?.getAttribute("dir") === "rtl";

/** {@link beyondFinalGlyph} against a live element's rendered line boxes.
 *  Measures the CONTENTS, not the element: a block-level container is full
 *  width, so its own border box says nothing about where the text ends. */
export function clickBeyondRenderedEnd(root: Element, x: number, y: number): boolean {
  return beyondFinalGlyph(lineBoxes(root), x, y, isRtl(root));
}

function lineBoxes(root: Element): LineBox[] {
  const doc = root.ownerDocument;
  const range = doc.createRange();
  // An environment with no layout engine has no line boxes to ask about: jsdom
  // does not implement Range.getClientRects at all, and calling it there threw
  // out of the click handler and took the whole edit gesture with it. Declining
  // is the right answer, not an approximation — the caller falls back to the
  // ordinary span mapping, which is what ran before GH #465.
  if (typeof range.getClientRects !== "function") return [];
  const view = doc.defaultView;
  const boxes: LineBox[] = [];
  for (const child of Array.from(root.childNodes)) collectInFlowRects(child, view, range, boxes);
  range.detach?.();
  return boxes;
}

/** Line boxes of the IN-FLOW content of `node`, appended to `out`.
 *
 *  A single range over the whole block also picks up its floats, and a float is
 *  drawn hard against the block's right edge. A float TALLER than the line it
 *  rides then owns the bottom band, and the block reports its text as ending at
 *  the full content width — so no click in it can ever be past the end.
 *  `{{img … right}}` is the live case: measured in the running app, its wrapper
 *  box was right 1080 / bottom 545.2 against text right 665.5 / bottom 542.2,
 *  and the past-the-end caret was dead in that block. The wrapper sits inside
 *  the inline tree rather than directly under `.block-content`, hence the
 *  recursion. (The reference-count badge floats too but is shorter than the
 *  line, so it never defines the bottom band and never had this effect —
 *  measured, not assumed, after a synthetic fixture wrongly said it did.) */
function collectInFlowRects(node: Node, view: Window | null, range: Range, out: LineBox[]): void {
  if (node.nodeType === 1) {
    const el = node as Element;
    // Positive tests, not `float !== "none"`: a stylesheet-less environment
    // reports "" for everything, and treating that as out-of-flow would discard
    // the whole block.
    const style = view?.getComputedStyle(el);
    const f = style?.float;
    const p = style?.position;
    if (f === "left" || f === "right" || p === "absolute" || p === "fixed") return;
    if (el.childElementCount > 0) {
      for (const child of Array.from(el.childNodes)) collectInFlowRects(child, view, range, out);
      return;
    }
  }
  // A leaf: a text node, or an element with no element children — including a
  // replaced one such as an image, which has no contents to measure but does
  // occupy a box on the line. Hence selectNode, not selectNodeContents.
  range.selectNode(node);
  const rects = range.getClientRects();
  for (let i = 0; i < rects.length; i++) out.push(rects[i]);
}

/** Trigger bytes are ASCII. All current replacement glyphs have three UTF-8 bytes. */
export function glyphCopyAttrs(text: string, span: Span, inner: SpanMap | undefined, hits: readonly TypoSeg[]) {
  if (!hits.length) return plainSpanAttrs(span, inner);
  const copies: SpanMap = [];
  let at = 0, byte = 0, shift = 0, i = 0;
  const ordered = !inner || inner.every(([t], j) => !j || t >= inner[j-1][0]);
  function copy(to: number) {
    if (at === to) return;
    const run = text.slice(at, to);
    const end = byte + utf8ByteLength(run);
    if (!inner?.length) copies.push([byte + shift, span[0] + byte, end - byte]);
    else {
      while (i < inner.length && inner[i][0] + inner[i][2] <= byte) i++;
      for (let j = i; j < inner.length; j++) {
        const [t, s, len] = inner[j];
        if (ordered && t >= end) break;
        const a = Math.max(byte, t), b = Math.min(end, t + len);
        if (a < b) copies.push([a + shift, s + (a - t), b - a]);
      }
    }
    byte = end;
  }
  for (const {start, end} of hits) {
    copy(start);
    byte += end - start;
    shift += 3 - (end - start);
    at = end;
  }
  copy(text.length);
  return copies.length ? plainSpanAttrs(span, copies) : coarseSpanAttrs(span);
}
