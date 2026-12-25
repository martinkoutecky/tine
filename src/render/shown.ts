import { renderedBlockText, type PieceHost, type PieceWrite, type RenderedPiece, type RenderedTextOptions } from "./renderedText";
import { createContext, onCleanup, onMount, useContext, type Accessor } from "solid-js";
import { codeBodyEnd, codeFences, rawOffsetToVisibleOffset, splitProps, visibleOffsetToRawByte, type HidePolicy, type PropFormat } from "../text";
import { utf16ToUtf8ByteOffset, utf8ToUtf16Cursor } from "../text/utf16Cursor";
import type { Format, Span, SpanMap } from "../text/ast";
import { rawHtmlPresentation } from "./htmlSanitize";
export { utf16ToUtf8ByteOffset };

const UTF8 = new TextEncoder();

/** What Find reads of the graph's settings: which properties a block hides or links, and whether links show brackets. */
export type FindTextOptions = Required<Pick<RenderedTextOptions, "stripLinks" | "hiddenProperties" | "linkableProperties">>;
const renderedTextOptions = { typographicGlyphs: false, removeTags: false, removeProperties: false };

/** What Find reads of a block: its text for every block, the source of that text only where a hit is placed. `redraws`:
 *  whether writing `replacement` over an "html" source changes the HTML drawn at the text highlighted at `range` and nowhere else. */
export function buildBlockFindModel(raw: string, format: Format, options: FindTextOptions, wholeAnnotation = false) {
  const draw = (text: string, output: "find" | "pieces") => renderedBlockText(text, format, { ...renderedTextOptions, ...options, wholeAnnotation }, output);
  const { text, annotation, html } = draw(raw, "find");
  let pieces: readonly RenderedPiece[] | undefined;
  return { raw, text, annotation, get pieces() { return pieces ??= draw(raw, "pieces").pieces; },
    redraws: ({ start, end }: FindHit, range: Range, replacement: string) =>
      redrawsOnlyHit(html, draw(raw.slice(0, start) + replacement + raw.slice(end), "find").html, range, replacement) };
}

type Slot<N = Text | HTMLImageElement> = { node: N; start: number; end: number };

/** The DOM position of text offset `at` in its slot; an image (an emoji) has only its two sides. */
function slotPoint({ node, start }: Slot, at: number, edge: "start" | "end") {
  if (!("alt" in node)) return { node, offset: at - start };
  const parent = node.parentNode!;
  return { node: parent, offset: Array.prototype.indexOf.call(parent.childNodes, node) + (edge === "end" ? 1 : 0) };
}

/** The one answer to "is this drawn element outside what Find reads?": aria-hidden, badges, KaTeX TeX annotations. */
function hiddenFromFind(root: HTMLElement, el: Element) {
  const hidden = el.closest('[aria-hidden="true"], .block-refs-count, .katex-mathml annotation');
  return !!hidden && root.contains(hidden);
}

function appendText<N extends Text | HTMLImageElement>(text: string, node: N, slots: Slot<N>[] | undefined, start: number) {
  text += ("alt" in node ? node.alt : node.textContent) ?? "";
  slots?.push({ node, start, end: text.length });
  return text;
}

/** One mounted Find read. Only actual Text contributes, and with `emoji` the emoji drawn as images; skips aria-hidden, badges and KaTeX TeX annotations. */
export function findParts(root: HTMLElement, emoji = false) {
  const parts: Slot[] = [];
  let text = "";
  const walker = root.ownerDocument.createTreeWalker(root, NodeFilter.SHOW_TEXT | (emoji ? NodeFilter.SHOW_ELEMENT : 0));
  for (let node = walker.nextNode() as Slot["node"] | null; node; node = walker.nextNode() as Slot["node"] | null) {
    const parent = node.parentElement;
    if (!parent || ("matches" in node ? !node.matches("img.emoji") : !node.length)) continue;
    if (hiddenFromFind(root, parent)) continue;
    const control = parent.closest("button,input,textarea,select");
    if (control && control !== root && !control.hasAttribute("data-inpage-find-text")) continue;
    text = appendText(text, node, parts, text.length);
  }

  let left = 0, right = 0, last = { start: 0, end: 0 };
  /** UTF-16 hits start on the right of a join and end on the left. Hits in order, also over several calls, walk the
   *  slots once; a hit before the last one walks them again. */
  function pieces(hits: { start: number; end: number }[], createRangeIn: (root: HTMLElement) => Range) {
    const ranges: Range[] = [];
    for (const { start, end } of hits) {
      if (start < last.start || end < last.end) left = right = 0;
      last = { start, end };
      while (left < parts.length && parts[left].end <= start) left++;
      while (right < parts.length && parts[right].end < end) right++;
      const a = parts[left], b = parts[right];
      if (!a || !b || start < a.start || end <= b.start) continue;
      const range = createRangeIn(root);
      const from = slotPoint(a, start, "start"), to = slotPoint(b, end, "end");
      range.setStart(from.node, from.offset);
      range.setEnd(to.node, to.offset);
      ranges.push(range);
    }
    return ranges;
  }
  return { text, parts, pieces };
}

/** Marks an element that draws a DIFFERENT source inside a block's rendered content. */
export const FOREIGN_SOURCE_ATTR = "data-foreign-source";

function byteAttr(el: Element, name: string): number | null {
  const value = el.getAttribute(name);
  if (value == null || value === "") return null;
  const n = Number(value);
  return Number.isInteger(n) && n >= 0 ? n : null;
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

export function spanDataFromElement(el: Element): SpanDomData | null {
  const start = byteAttr(el, "data-so");
  if (start == null) return null;
  const end = byteAttr(el, "data-se");
  if (end == null) return { kind: "coarse", start, end: byteAttr(el, "data-sce") };
  if (end < start) return null;
  const spanMap = decodeSpanMap(el.getAttribute("data-sm"));
  if (spanMap === null) return null;
  return { kind: "plain", span: [start, end], spanMap };
}

/** The source an element was drawn from; `exact` when its text is that source, character by character. */
export function claimedSpan(el: Element): { span: Span; exact: boolean } | null {
  const data = spanDataFromElement(el);
  return data && (data.kind === "plain" ? { span: data.span, exact: true } : { span: [data.start, data.end ?? data.start], exact: false });
}

export function hasForeignSourceWithin(root: Element, node: Node, includeRoot = false): boolean {
  for (let el = node.nodeType === Node.ELEMENT_NODE ? node as Element : node.parentElement; el; el = el.parentElement) {
    if (el === root) return includeRoot && el.hasAttribute(FOREIGN_SOURCE_ATTR);
    if (el.hasAttribute(FOREIGN_SOURCE_ATTR)) return root.contains(el);
  }
  return false;
}

type PlainClaim = { kind: "plain"; span: Span; spanMap?: SpanMap };
export type Boundary = Pick<Range, "startContainer" | "startOffset">;

/** Logical UTF-16 text of one mounted subtree for one synchronous request.
 * A leaf's claim still needs source validation. */
export class ShownText {
  private constructor(
    readonly text: string, readonly caret: number | null,
    private readonly slots?: Slot<Text>[], private readonly images?: Slot<HTMLImageElement>[],
  ) {}

  /** One DOM pass. Only restoration needs Text intervals. */
  static read(root: Node, request: Boundary | "inverse"): ShownText {
    const slots: Slot<Text>[] | undefined = request === "inverse" ? [] : undefined, images: Slot<HTMLImageElement>[] = [];
    const container = request === "inverse" ? null : request.startContainer;
    let text = "";
    let caret: number | null = null;
    const { TEXT_NODE, ELEMENT_NODE } = Node;
    const walk = (node: Node) => {
      const offset = node === container && request !== "inverse" ? request.startOffset : null;
      const start = text.length;
      if (node.nodeType === TEXT_NODE) {
        text = appendText(text, node as Text, slots, start);
        if (offset != null) caret = Math.min(text.length, start + Math.max(0, offset));
      } else if (node.nodeType === ELEMENT_NODE) {
        const el = node as Element;
        const tag = el.tagName;
        if (tag === "BR" || tag === "IMG") {
          text = tag === "BR" ? text + "\n" : appendText(text, el as HTMLImageElement, images, start);
          if (offset != null) caret = tag === "BR" || offset <= 0 ? start : text.length;
          return;
        }
        let count = 0;
        if (offset != null && offset <= 0) caret = start;
        for (let child = node.firstChild; child; child = child.nextSibling) {
          walk(child);
          if (offset != null && offset === ++count) caret = text.length;
        }
        if (offset != null && caret == null) caret = text.length;
      }
    };
    walk(root);
    return new ShownText(text, caret, slots, images);
  }

  /** First inclusive Text interval, or null in an image or break gap. */
  point(at: number, edge?: "start" | "end") {
    const slot = edge === "start"
      ? this.slots?.find(s => s.start <= at && at < s.end) ?? this.slots?.find(s => s.start <= at && at <= s.end)
      : edge === "end"
        ? this.slots?.find(s => s.start < at && at <= s.end) ?? this.slots?.find(s => s.start <= at && at <= s.end)
        : this.slots?.find(s => s.start <= at && at <= s.end);
    return slot ? { node: slot.node, offset: at - slot.start } : null;
  }

  /** The side of the image that draws the text at `at`, where `point` finds no Text. */
  imagePoint(at: number, edge: "start" | "end") {
    const image = this.images?.find(i => edge === "start" ? i.start <= at && at < i.end : i.start < at && at <= i.end);
    return image ? slotPoint(image, at, edge) : null;
  }
}

// This body's parser source and optional live-host code action share one context.
// A checkbox click maps its item to a raw
// line through the item's own lsdoc source span, which is a position in THIS text;
// `toggleAstCheckbox` refuses when it is not the block's current raw (a macro
// expansion, or a render older than the text), so a click never edits a line the
// renderer did not draw. Fragment hosts can provide only the code action,
// leaving checkboxes inert without a matching raw source.
// Only code widgets read editability; prose must not observe page-host revisions.
export type CodeEditAction = Accessor<((sourceByte: number) => void) | undefined>;
export const BodySourceContext = createContext<{ raw?: string; source?: SourceText; codeEditAction?: CodeEditAction }>();
export type SourceText = (span: Span) => string;
/** Reads parser spans of `raw` as text. Spans in document order cost one walk of `raw` together. */
export const sourceText = (raw: string): SourceText => { const at = utf8ToUtf16Cursor(raw); return ([start, end]) => raw.slice(at(start), at(end)); };

const slots = new WeakMap<Element, { root: Node; code: Element; text: HTMLElement }>();

/** Pin the actual CodeBlock ref to its installed host for this Solid lifetime. */
export function bindCard(text: HTMLElement) {
  const code = text.parentElement, card = code?.parentElement;
  if (!useContext(BodySourceContext) || !code || !card || code.tagName !== "CODE" || card.tagName !== "PRE") return;
  onMount(() => {
    if (slots.has(card)) return;
    // Custom blocks can carry any authored class, including the host's.
    const root = card.closest("[data-rendered-block], [data-code-fragment], [data-cm6-construct], [data-foreign-source]") ?? card.getRootNode();
    slots.set(card, { root, code, text });
    onCleanup(() => slots.delete(card));
  });
}

/** Count the current own prefix, including unbound predecessors. A target
 * nested inside a skipped card uses the exhausted count. One fence pass
 * per request, then one logical body read per in-text endpoint. `from`: where `root` begins to draw the buffer. */
function shownCard(root: Element, within: Element, buffer: () => string, format: PropFormat, from: number) {
  const card = within.closest("pre.code-block"), slot = card && slots.get(card);
  if (!slot || slot.root !== root || !root.contains(card) || !card.classList.contains("code-block")) return null;
  const { code, text } = slot;
  if (code.parentElement !== card || text.parentElement !== code || !text.classList.contains("code-text")) return null;
  let index = 0;
  let current = root.firstElementChild;
  while (current && current !== card) {
    if (!current.hasAttribute("data-foreign-source")) {
      if (current.tagName === "PRE" && (current.className === "code-block" || current.classList.contains("code-block"))) index++;
      else if (current.firstElementChild) {
        current = current.firstElementChild;
        continue;
      }
    }
    while (current !== root && !current.nextElementSibling) current = current.parentElement!;
    current = current === root ? null : current.nextElementSibling;
  }
  const visible = buffer();
  const fence = codeFences(visible, format).filter(f => !f.calc && f.start >= from)[index];
  if (!fence?.closed) return null;
  const bodyStart = fence.openEnd, length = codeBodyEnd(visible, fence) - bodyStart;
  function offset(point?: Boundary | null) {
    if (!point || !text.contains(point.startContainer)) return length;
    return Math.min(ShownText.read(text, point).caret ?? length, length);
  }
  return { bodyStart, offset, text, point: (at: number, edge: "start" | "end") => ShownText.read(text, "inverse").point(clamp(at - bodyStart, length), edge) };
}
const clamp = (at: number, max: number) => Math.max(0, Math.min(at, max));

/** The calculator that draws `within`, with the answers of `shownCard`: three cells for each line of its body. */
function shownCalc(root: Element, within: Element, fenceAt: (byte: number) => { bodyStart: number; body: string } | null) {
  const calc = within.closest(".calc-block"), byte = calc && root.contains(calc) ? byteAttr(calc, "data-so") : null, fence = byte === null ? null : fenceAt(byte);
  if (!calc || !fence) return null;
  const { bodyStart, body } = fence, lines = body.split("\n"), cells = [...calc.children];
  const lineStart = (row: number) => lines.slice(0, row).reduce((at, line) => at + line.length + 1, 0);
  /** The number of a line stands for its start, the result for its end. */
  function offset(point?: Boundary | null) {
    const cell = cells.findIndex(el => el.contains(point?.startContainer ?? null)), row = Math.floor(cell / 3), { length } = lines[row] ?? "";
    if (cell < 0 || row >= lines.length) return body.length;
    return lineStart(row) + [0, clamp(ShownText.read(cells[cell], point!).caret ?? length, length), length][cell % 3];
  }
  function point(at: number, edge: "start" | "end") {
    const before = body.slice(0, clamp(at - bodyStart, body.length)).split("\n"), row = before.length - 1;
    return cells[3 * row + 1] ? ShownText.read(cells[3 * row + 1], "inverse").point(before[row].length, edge) : null;
  }
  return { bodyStart, offset, text: calc, point };
}

export type SpanDomData = PlainClaim | { kind: "coarse"; start: number; end: number | null };
type Exact = { range: Boundary; edge: "start" | "end" };
type Proof = { rawBytes: Uint8Array } & (Pick<Exact, "edge"> | { sourceByte: number });
type Request = { range: Boundary } | ({ root: Element; bytes: () => Uint8Array } & (Exact | { sourceByte: number }));

function incident(source: number, length: number, byte: number) {
  return source <= byte && byte <= source + length;
}

/** Byte cursor for one claim. Production callers enter through the mounted reader. */
export class PlainRuns {
  private readonly runs: SpanMap;
  private readonly limit?: number;
  constructor({ span, spanMap }: PlainClaim) {
    if (!spanMap?.length) this.limit = span[1];
    this.runs = spanMap?.length ? spanMap : [[0, span[0], span[1] - span[0]]];
  }

  includes(byte: number) {
    return this.runs.some(([, source, length]) => incident(source, length, byte));
  }

  locate(text: Uint8Array, at: number, proof?: Proof): { byte: number | null; hits?: number[] } | null {
    const inverse = proof && "sourceByte" in proof;
    if (!inverse && (at < 0 || at > text.length)) return null;
    const hits: number[] | undefined = inverse ? [] : undefined;
    let interior = null, starting = null, ending = null, previous = null;
    for (const [start, source, length] of this.runs) {
      const end = start + length;
      if (proof) {
        if (end > text.length || source + length > proof.rawBytes.length) return null;
        for (let i = 0; i < length; i++) if (text[start + i] !== proof.rawBytes[source + i]) return null;
        if (inverse) {
          if (incident(source, length, proof.sourceByte)) hits!.push(start + (proof.sourceByte - source));
          continue;
        }
      }
      const byte = source + (at - start);
      if (!proof) {
        // First gap, half-open copy or shown-final end wins, in encounter order.
        if (this.limit != null) return byte <= this.limit ? { byte } : null;
        if (at < start) return { byte: source };
        if (at < end || (at === end && at === text.length)) return { byte };
        previous = source + length;
      } else {
        // Even a later strict interior beats an edge. Keep proving subsequent runs.
        if (start < at && at < end) interior ??= byte;
        if (at === start) starting ??= source;
        if (at === end) ending ??= source + length;
      }
    }
    if (!proof) return { byte: previous };
    const edge = !inverse && proof.edge === "start" ? starting ?? ending : ending ?? starting;
    return { byte: interior ?? edge, hits };
  }
}

/** Wire the span primitives once. Each binding lasts one synchronous action.
 * A forward read walks one leaf and proves all runs for exact edges. Restoration
 * scans leaves, sorts hits and pays for a slot search and fresh proof per retry. */
export function mountedEditor(
  closest: (root: Element, node: Node) => Element | null,
  decode: (bytes: Uint8Array, byte: number) => number,
) {
  function read(el: Element, claim: PlainClaim, request: Request) {
    const runs = new PlainRuns(claim);
    if ("sourceByte" in request && !runs.includes(request.sourceByte)) return null;
    if ("root" in request) {
      const { root } = request;
      if (hasForeignSourceWithin(root, el, el === root)) return null;
      for (let up = el.parentElement; up && up !== root; up = up.parentElement) {
        if (!root.contains(up)) return null;
        if (!up.hasAttribute("data-so")) continue;
        const outer = spanDataFromElement(up);
        if (!outer) return null;
        const [start, end] = outer.kind === "plain" ? outer.span : [outer.start, outer.end];
        if (claim.span[0] < start || (end != null && claim.span[1] > end)) return null;
      }
    }
    const shown = ShownText.read(el, "range" in request ? request.range : "inverse");
    const text = UTF8.encode(shown.text);
    const at = shown.caret == null ? -1 : utf16ToUtf8ByteOffset(shown.text, shown.caret);
    const proof = "sourceByte" in request ? { sourceByte: request.sourceByte, rawBytes: request.bytes() }
      : "edge" in request ? { edge: request.edge, rawBytes: request.bytes() } : undefined;
    const result = runs.locate(text, at, proof);
    return result && { shown, text, byte: result.byte, hits: result.hits };
  }

  return (root: Element, raw: string, hide: HidePolicy, format: PropFormat = "md", from = 0) => {
    let encoded: Uint8Array | undefined, visible: string | undefined;
    const bytes = () => encoded ??= UTF8.encode(raw);
    const buffer = () => visible ??= splitProps(raw, hide, format).visible;
    const toVisible = (offset: number) => rawOffsetToVisibleOffset(raw, offset, hide, format);

    function at(range: Boundary, mode: "click" | "handoff" | Exact["edge"]): number | null {
      const el = closest(root, range.startContainer);
      const data = el && spanDataFromElement(el);
      if (!el || !data) return null;
      const snap = mode === "click" || mode === "handoff";
      let byte;
      if (data.kind === "plain") {
        byte = read(el, data, snap ? { range } : { root, bytes, range, edge: mode })?.byte;
        if (byte == null || (!snap && byte > bytes().length)) return null;
      } else {
        if (!snap) return null;
        byte = data.start;
        if (data.end != null) {
          const { text, caret } = ShownText.read(el, range);
          if (text.length && caret != null && caret * 2 >= text.length) byte = data.end;
        }
      }
      const offset = toVisible(decode(bytes(), byte));
      return mode === "handoff" ? Math.min(offset, buffer().length) : offset;
    }

    function point(offset: number, edge: Exact["edge"]) {
      const sourceByte = visibleOffsetToRawByte(raw, offset, hide, format);
      const candidates: { shown: ShownText; text: Uint8Array; hit: number; defer: boolean }[] = [];
      for (const el of root.querySelectorAll("[data-so]")) {
        if (el.querySelector("[data-so]")) continue;
        const data = spanDataFromElement(el);
        if (data?.kind !== "plain") continue;
        const leaf = read(el, data, { root, bytes, sourceByte });
        if (!leaf?.hits) continue;
        const { shown, text } = leaf;
        for (const hit of leaf.hits) candidates.push({ shown, text, hit, defer: hit === (edge === "start" ? text.length : 0) });
      }
      candidates.sort((a, b) => Number(a.defer) - Number(b.defer));
      for (const { shown, text, hit } of candidates) {
        const p = shown.point(decode(text, hit));
        if (p && at({ startContainer: p.node, startOffset: p.offset }, edge) === offset) return p;
      }
      return null;
    }
    /** The code or the calculator that draws `within`. */
    const card = (within: Element) => shownCard(root, within, buffer, format, from) ?? shownCalc(root, within, byte => {
      const start = toVisible(decode(bytes(), byte)), fence = codeFences(buffer(), format).find(f => f.calc && f.closed && f.start === start);
      return fence ? { bodyStart: fence.openEnd, body: buffer().slice(fence.openEnd, codeBodyEnd(buffer(), fence)) } : null;
    });

    /** Where a range that starts or ends at `offset` starts or ends in the drawing. A place that is not drawn (hidden
     *  markup) is the end of what is drawn before it, or the start of what comes after: on its own line, unless that line
     *  draws nothing. One inside a construct without places of its own (a formula) is that side of the construct. */
    function nearest(offset: number, edge: Exact["edge"]): { node: Node; offset: number } {
      const exact = point(offset, edge);
      if (exact) return exact;
      const byteOf = (at: number) => visibleOffsetToRawByte(raw, at, hide, format), text = buffer(), newline = text.indexOf("\n", offset);
      const byte = byteOf(offset), lineStart = byteOf(text.slice(0, offset).lastIndexOf("\n") + 1), lineEnd = byteOf(newline < 0 ? text.length : newline);
      const own = (el: Element) => !el.parentElement || el === root || !hasForeignSourceWithin(root, el.parentElement, true);
      let before: { el: Element; span: Span } | undefined, after: typeof before;
      for (const el of root.querySelectorAll("[data-so]")) {
        const span = own(el) && claimedSpan(el)?.span;
        if (!span || [...el.querySelectorAll("[data-so]")].some(own)) continue;
        if (span[0] < byte && (!before || span[0] >= before.span[0])) before = { el, span };
        if (span[1] > byte && (!after || span[1] < after.span[1])) after = { el, span };
      }
      const last = !!before && before.span[1] > lineStart, first = !!after && after.span[0] < lineEnd;
      const end = last === first ? edge === "end" : last, side = end ? "end" : "start", piece = end ? before : after;
      if (!piece) return { node: root, offset: end === !!(before ?? after) ? 0 : root.childNodes.length };
      const { el, span } = piece, at = end ? Math.min(byte, span[1]) : Math.max(byte, span[0]);
      return card(el)?.point(offset, side) ?? point(toVisible(decode(bytes(), at)), side) ?? { node: el, offset: end ? el.childNodes.length : 0 };
    }
    return { at, point, nearest, buffer, toVisible, card };
  };
}

declare const WRITABLE_SOURCE_BRAND: unique symbol;
/** The bytes of a block one Find hit was drawn from: the only value Replace writes over. Made by `placeHits` alone. */
export interface WritableSourceRange { readonly [WRITABLE_SOURCE_BRAND]: true; readonly raw: string; readonly start: number; readonly end: number; readonly by: Exclude<PieceWrite, "none"> }
export type BlockFindModel = Readonly<ReturnType<typeof buildBlockFindModel>>;
export type FindHit = { start: number; end: number };
type FindSpans = (text: string) => FindHit[];

/** The source of each hit (ascending, in `model.text`): its first and last byte where the pieces there copy source,
 *  and the range Replace may write: one that reads exactly as the hit, over pieces that may be written. O(text + hits). */
export function placeHits(model: BlockFindModel, hits: readonly FindHit[]) {
  const { raw, text, pieces } = model, toUtf16 = utf8ToUtf16Cursor(raw), toByte = byteOffsets(text);
  let first = 0, run = 0, owner = -1;
  const byteAt = (index: number, offset: number, edge: "start" | "end"): number | null => {
    const { start, span, map } = pieces[index];
    if (!span) return null;
    if (owner !== index) { owner = index; run = 0; }
    const at = toByte[offset] - toByte[start], runs: SpanMap = map ?? [[0, span[0], span[1] - span[0]]];
    while (run < runs.length && (edge === "start" ? runs[run][0] + runs[run][2] <= at : runs[run][0] + runs[run][2] < at)) run++;
    const [t, s] = runs[run] ?? [Infinity, 0];
    return (edge === "start" ? t <= at : t < at) ? s + (at - t) : null;
  };
  return hits.map(({ start, end }) => {
    while (first < pieces.length && pieces[first].end <= start) first++;
    let last = first;
    while (last + 1 < pieces.length && pieces[last + 1].start < end) last++;
    const over = pieces.slice(first, last + 1), from = byteAt(first, start, "start"), to = byteAt(last, end, "end");
    let source: WritableSourceRange | null = null;
    if (from !== null && to !== null && over.every(p => p.write !== "none")) {
      const range = [toUtf16(from), toUtf16(to)], by = over.find(p => p.write !== "any")?.write ?? "any";
      if (raw.slice(range[0], range[1]) === text.slice(start, end)) source = { raw, start: range[0], end: range[1], by } as WritableSourceRange;
    }
    const host = over[0]?.host;
    return { from, to, source, host: over.every(p => p.host === host) ? host : undefined };
  });
}

/** Joined strings, entities and dropped markup make one word's source another's, so the HTML drawn before and after a write
 *  is compared, not its text. An iframe draws no HTML, so it refuses. O(HTML of the block), once per click. */
function redrawsOnlyHit(before: readonly string[], after: readonly string[], range: Range, replacement: string): boolean {
  const [old, now] = [before, after].map(html => html.map(h =>
    new DOMParser().parseFromString(`<body>${rawHtmlPresentation(h, true).html}`, "text/html").body));
  const host = range.startContainer.parentElement?.closest(".raw-html"), changed = old.find((body, i) => body.innerHTML !== now[i]?.innerHTML);
  const at = host && changed && ShownText.read(changed, "inverse").point(ShownText.read(host, range).caret!, "start");
  at?.node.replaceData(at.offset, range.endOffset - range.startOffset, replacement);
  return !!at && old.length === now.length && old.every((body, i) => body.innerHTML === now[i].innerHTML);
}

/** UTF-8 offset of every UTF-16 position of `text`. */
function byteOffsets(text: string): Uint32Array {
  const out = new Uint32Array(text.length + 1);
  for (let i = 0, byte = 0; i < text.length;) {
    const c = text.codePointAt(i)!, wide = c > 0xffff;
    byte += c < 0x80 ? 1 : c < 0x800 ? 2 : wide ? 4 : 3;
    if (wide) out[++i] = byte;
    out[++i] = byte;
  }
  return out;
}

/** Single owner of "does this mounted root hold own lsdoc spans for blockId?". */
export function isSpanBackedRoot(root: HTMLElement, blockId: string): boolean {
  if (root.hasAttribute("data-code-fragment") || root.closest("[data-code-fragment]")) return false;
  if (root.querySelector(".block-render-raw, .ast-deferred, .ast-fallback, .sheet-cell-defer")) return false;
  return root.getAttribute("data-rendered-block") === blockId
    || (root.classList.contains("sheet-cell-body") && !!root.querySelector(".sheet-title-body"))
    || root.closest(".ref-block")?.getAttribute("data-block-id") === blockId;
}

function own(root: HTMLElement, selector: string): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(selector)).filter(el => !hasForeignSourceWithin(root, el));
}

/** Finds the mounted elements that draw a run of pieces. */
function hostFinder(root: HTMLElement) {
  let rows: Map<string | undefined, HTMLElement> | undefined;
  return ({ span, property, selector }: PieceHost): HTMLElement[] => {
    if (property !== undefined) rows ??= new Map(own(root, ".block-property").map(el => [el.dataset.property, el]));
    const el = property !== undefined ? rows!.get(property)
      : span && Array.from(root.querySelectorAll<HTMLElement>(`[data-so="${span[0]}"][data-sce="${span[1]}"]`))
        .find(el => !el.parentElement || !hasForeignSourceWithin(root, el.parentElement, true));
    const inner = selector && (el || !span) ? own(el ?? root, selector) : [];
    return inner.length ? inner : el ? [el] : [];
  };
}

/** One hit in the drawing. `exact`: the range shows the very characters the hit was read from, so its source may be written. */
export interface DrawnHit { range: Range; exact: boolean }

/** Reads what `els` draw for `pieces` and finds their hits there. Text Replace may write is drawn as written and in order;
 *  between such runs the drawing may differ (a reference, math). A run with one possible place,
 *  its first and its last one, is exact there. Any other hit is only painted, by its order. */
function readDrawing(els: HTMLElement[], pieces: readonly RenderedPiece[], findSpans: FindSpans, createRangeIn: (root: HTMLElement) => Range) {
  const parts = els.map(el => findParts(el, true)), text = parts.map(p => p.text).join("\n");
  const runs: { start: number; text: string; at: number }[] = [];
  for (const p of pieces) if (p.write !== "none") {
    const last = runs[runs.length - 1];
    if (last && last.start + last.text.length === p.start) last.text += p.text;
    else runs.push({ start: p.start, text: p.text, at: -1 });
  }
  let from = 0, to = text.length;
  for (const run of runs) { run.at = from < 0 ? -1 : text.indexOf(run.text, from); from = run.at < 0 ? -1 : run.at + run.text.length; }
  for (const run of from < 0 ? [] : [...runs].reverse()) {
    to = text.lastIndexOf(run.text, to - run.text.length);
    if (to !== run.at) run.at = -1;
  }
  let ordered: Range[] | undefined, r = 0;
  return ({ start, end }: FindHit, k: number): DrawnHit | null => {
    if (r && runs[r].start > start) r = 0;
    while (r < runs.length - 1 && runs[r + 1].start <= start) r++;
    const run = runs[r] as typeof runs[0] | undefined;
    if (run && from >= 0 && run.at >= 0 && run.start <= start && end <= run.start + run.text.length) for (let i = 0, at = run.at + start - run.start; i < parts.length; at -= parts[i++].text.length + 1) {
      const [range] = at <= parts[i].text.length ? parts[i].pieces([{ start: at, end: at + end - start }], createRangeIn) : [];
      if (range) return { range, exact: true };
    }
    const range = (ordered ??= parts.flatMap(p => p.pieces(findSpans(p.text), createRangeIn)))[k];
    return range ? { range, exact: false } : null;
  };
}

/** Where one mounted root draws each hit of a block. Null: drawn otherwise. Undefined: this copy lacks the element that draws it.
 *  `hits` are all the block's hits in `model.text` (in the root's own text when the block has no model). The one locator:
 *  highlight, reveal and single Replace use its answer. A hit is found by its source bytes in a leaf that carries them,
 *  else in the element that draws its pieces. */
export function locateHits(
  root: HTMLElement, blockId: string, model: BlockFindModel | undefined, hits: readonly FindHit[],
  findSpans: FindSpans, createRangeIn: (root: HTMLElement) => Range,
): (DrawnHit | null | undefined)[] {
  if (!hits.length) return [];
  if (!model || !isSpanBackedRoot(root, blockId)) return hits.map(readDrawing([root], model?.pieces ?? [], findSpans, createRangeIn));
  const places = placeHits(model, hits), point = leafPoints(root, model.raw), elements = hostFinder(root);
  const hosts = new Map<PieceHost, { pieces: RenderedPiece[]; next: number; find?: ReturnType<typeof readDrawing> | null }>();
  for (const { host } of places) if (host) hosts.set(host, { pieces: [], next: 0 });
  for (const p of model.pieces) if (p.host) hosts.get(p.host)?.pieces.push(p);
  return places.map(({ from, to, host }, i) => {
    const group = host && hosts.get(host)!, k = group ? group.next++ : 0;
    const a = from !== null && to !== null && host?.property === undefined ? point(from, "start") : null, b = a && point(to!, "end");
    if (a && b) {
      const range = createRangeIn(root);
      range.setStart(a.node, a.offset);
      range.setEnd(b.node, b.offset);
      return { range, exact: true };
    }
    if (!group) return null;
    if (group.find === undefined) {
      const els = elements(host);
      group.find = els.length ? readDrawing(els, group.pieces, findSpans, createRangeIn) : null;
    }
    return group.find?.(hits[i], k);
  });
}

/** The Text position of a source byte in the root's leaves: elements whose drawn text is proved equal to the bytes they claim. */
function leafPoints(root: HTMLElement, raw: string) {
  let leaves: { shown: ShownText; runs: SpanMap; toUtf16: (b: number) => number }[] | undefined;
  let hint = 0;
  const read = () => {
    const bytes = UTF8.encode(raw), out: NonNullable<typeof leaves> = [];
    for (const el of root.querySelectorAll("[data-so][data-se]")) {
      if (el.querySelector("[data-so]") || hasForeignSourceWithin(root, el, el === root) || hiddenFromFind(root, el)) continue;
      const data = spanDataFromElement(el);
      if (data?.kind !== "plain") continue;
      const shown = ShownText.read(el, "inverse"), text = UTF8.encode(shown.text);
      const runs: SpanMap = data.spanMap?.length ? data.spanMap : [[0, data.span[0], data.span[1] - data.span[0]]];
      if (runs.every(([t, s, n]) => t + n <= text.length && s + n <= bytes.length && text.subarray(t, t + n).every((b, i) => b === bytes[s + i])))
        out.push({ shown, runs, toUtf16: utf8ToUtf16Cursor(shown.text) });
    }
    return out;
  };
  return (byte: number, edge: "start" | "end") => {
    leaves ??= read();
    for (let step = 0; step < leaves.length; step++) {
      const at = (hint + step) % leaves.length, leaf = leaves[at];
      for (const [t, s, n] of leaf.runs) {
        if (!(edge === "start" ? s <= byte && byte < s + n : s < byte && byte <= s + n)) continue;
        const offset = leaf.toUtf16(t + (byte - s)), found = leaf.shown.point(offset, edge) ?? leaf.shown.imagePoint(offset, edge);
        if (found) { hint = at; return found; }
      }
    }
    return null;
  };
}
