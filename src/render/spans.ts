import type { TypoSeg } from "../text";
import type { Span, SpanMap } from "../text/ast";
import { utf8ByteLength, utf8ByteToUtf16Offset } from "../text/utf16Cursor";
import { literalBodySpan } from "./literalBody";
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
/** The same for a range selected in a finished block: it takes a callout's title only as a part of the callout. */
export const selectionProjection = mountedEditor(selectionSpanElement, decodedPrefixLength);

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

function selectionSpanElement(root: Element, node: Node): Element | null {
  const el = closestSpanElement(root, node);
  return el?.matches(".callout-label[data-se]") ? closestSpanElement(root, el.parentElement!) : el;
}

/** An endpoint must belong to this source. A snapping endpoint also refuses a
 * construct whose rendered length would count generated output. */
export function renderedRangeEndIsOwned(root: Element, node: Node, snap: boolean): boolean {
  return !hasForeignSourceWithin(root, node, true)
    && (!snap || !selectionSpanElement(root, node)?.querySelector(GENERATED_OUTPUT));
}

/** Rectangles of one rendered block's content, one per visual line box.
 *  Narrower than `DOMRectList` so tests can hand in plain objects. */
export interface LineBox {
  readonly top: number;
  readonly bottom: number;
  readonly right: number;
  readonly left?: number;
}

/** One visual line holds boxes of different bottoms: an emoji, inline code or an image can reach below the text beside it
 *  (GH #767). Two boxes are on one line when they share most of the height of the lower of them. */
export function onLineOf(box: LineBox, of: LineBox): boolean {
  const shared = Math.min(box.bottom, of.bottom) - Math.max(box.top, of.top);
  return 2 * shared > Math.min(box.bottom - box.top, of.bottom - of.top);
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
  let top = Infinity;
  let right = -Infinity;
  let left = Infinity;
  for (let i = 0; i < boxes.length; i++) {
    const box = boxes[i];
    if (!onLineOf(box, lowest)) continue;
    top = Math.min(top, box.top);
    right = Math.max(right, box.right);
    left = Math.min(left, box.left ?? Infinity);
  }
  return y >= top && y <= lowest.bottom && (rtl ? x < left : x > right);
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
