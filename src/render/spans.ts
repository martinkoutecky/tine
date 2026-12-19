import type { TypoSeg } from "./typography";
import type { Span, SpanMap } from "./ast";
import { mountedEditor, type ExactHit, type SpanDomData } from "./shown";
export type { ExactHit };

const UTF8 = new TextEncoder();
const UTF8_DECODER = new TextDecoder();

/** Marks an element that draws a DIFFERENT source inside a block's rendered
 *  content: a user macro's expansion, a block reference's target text, an
 *  embed, a query's output, one of the app's own notices. Span attributes below
 *  it are offsets into that other text, never into the host block's raw, so
 *  exact host mapping stops there (GH #375 review). */
export const FOREIGN_SOURCE_ATTR = "data-foreign-source";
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
export const editorProjection = mountedEditor(
  closestSpanElement, spanDataFromElement, hasForeignSourceWithin, UTF8, utf16ToUtf8ByteOffset, decodedPrefixLength,
);
export const { exactHit, createExactHitMemo } = editorProjection;

function clamp(n: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, n));
}

export function utf8ByteLength(text: string): number {
  return UTF8.encode(text).length;
}

export function utf16ToUtf8ByteOffset(text: string, utf16Offset: number): number {
  return UTF8.encode(text.slice(0, clamp(utf16Offset, 0, text.length))).length;
}

export function utf8ByteToUtf16Offset(text: string, byteOffset: number): number {
  return decodedPrefixLength(UTF8.encode(text), byteOffset);
}

function decodedPrefixLength(bytes: Uint8Array, byteOffset: number): number {
  return UTF8_DECODER.decode(bytes.subarray(0, clamp(byteOffset, 0, bytes.length))).length;
}

export function encodeSpanMap(spanMap: SpanMap): string {
  return spanMap.map(([textOff, sourceOff, len]) => `${textOff}:${sourceOff}:${len}`).join(";");
}

function decodeSpanMap(value: string | null): SpanMap | undefined | null {
  if (!value) return undefined;
  const out: SpanMap = [];
  for (let start = 0; start <= value.length;) {
    const next = value.indexOf(";", start);
    const part = value.slice(start, next < 0 ? value.length : next);
    start = next < 0 ? value.length + 1 : next + 1;
    const a = part.indexOf(":"), b = part.indexOf(":", a + 1);
    if (a < 0 || b < 0 || part.indexOf(":", b + 1) >= 0) return null;
    const t = Number(part.slice(0, a)), s = Number(part.slice(a + 1, b)), n = Number(part.slice(b + 1));
    if (!Number.isInteger(t) || !Number.isInteger(s) || !Number.isInteger(n) || t < 0 || s < 0 || n < 0) return null;
    out.push([t, s, n]);
  }
  return out;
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
 *  the rendered literal body. When the remaining bytes split evenly between
 *  the two delimiters, expose only the body span as byte-exact plain text. Fall
 *  back to edge-only mapping for a parser shape that cannot prove symmetry. */
export function literalSpanAttrs(text: string, span: Span | undefined): SpanDomAttrs | undefined {
  if (!span) return undefined;
  const extra = span[1] - span[0] - utf8ByteLength(text);
  if (extra < 2 || extra % 2 !== 0) return coarseSpanAttrs(span);
  const delimiter = extra / 2;
  return plainSpanAttrs([span[0] + delimiter, span[1] - delimiter]);
}

function byteAttr(el: Element, name: string): number | null {
  const value = el.getAttribute(name);
  if (value == null || value === "") return null;
  const n = Number(value);
  return Number.isInteger(n) && n >= 0 ? n : null;
}

function spanDataFromElement(el: Element): SpanDomData | null {
  const start = byteAttr(el, "data-so");
  if (start == null) return null;
  const end = byteAttr(el, "data-se");
  if (end == null) return { kind: "coarse", start, end: byteAttr(el, "data-sce") };
  if (end < start) return null;
  const spanMap = decodeSpanMap(el.getAttribute("data-sm"));
  if (spanMap === null) return null;
  return { kind: "plain", span: [start, end], spanMap };
}

function elementFromNode(node: Node): Element | null {
  return node.nodeType === Node.ELEMENT_NODE ? node as Element : node.parentElement;
}

function closestSpanElement(root: Element, node: Node): Element | null {
  let el = elementFromNode(node);
  while (el && root.contains(el)) {
    if (el.hasAttribute("data-so")) return el;
    if (el === root) break;
    el = el.parentElement;
  }
  return null;
}

/** Finds a foreign-source marker on the node's path within root. O(ancestor depth). */
export function hasForeignSourceWithin(root: Element, node: Node, includeRoot = false): boolean {
  for (let el = elementFromNode(node); el; el = el.parentElement) {
    if (el === root) return includeRoot && el.hasAttribute(FOREIGN_SOURCE_ATTR);
    if (el.hasAttribute(FOREIGN_SOURCE_ATTR)) return root.contains(el);
  }
  return false;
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
  let bottom = -Infinity;
  for (let i = 0; i < boxes.length; i++) bottom = Math.max(bottom, boxes[i].bottom);
  let top = Infinity;
  let right = -Infinity;
  let left = Infinity;
  for (let i = 0; i < boxes.length; i++) {
    const box = boxes[i];
    // Half a pixel of slack: sub-pixel line heights otherwise split one visual
    // line into two bands that each look like "not the last one".
    if (box.bottom < bottom - 0.5) continue;
    top = Math.min(top, box.top);
    right = Math.max(right, box.right);
    left = Math.min(left, box.left ?? Infinity);
  }
  return y >= top && y <= bottom && (rtl ? x < left : x > right);
}

/** {@link beyondFinalGlyph} against a live element's rendered line boxes.
 *  Measures the CONTENTS, not the element: a block-level container is full
 *  width, so its own border box says nothing about where the text ends. */
export function clickBeyondRenderedEnd(root: Element, x: number, y: number): boolean {
  const doc = root.ownerDocument;
  const range = doc.createRange();
  // An environment with no layout engine has no line boxes to ask about: jsdom
  // does not implement Range.getClientRects at all, and calling it there threw
  // out of the click handler and took the whole edit gesture with it. Declining
  // is the right answer, not an approximation — the caller falls back to the
  // ordinary span mapping, which is what ran before GH #465.
  if (typeof range.getClientRects !== "function") return false;
  const view = doc.defaultView;
  const boxes: LineBox[] = [];
  for (const child of Array.from(root.childNodes)) collectInFlowRects(child, view, range, boxes);
  range.detach?.();
  // GH #823: a right-to-left block's text ends at its left edge.
  return beyondFinalGlyph(boxes, x, y, root.closest("[dir]")?.getAttribute("dir") === "rtl");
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
