import { isCalcLang, renderedBlockText, type RenderedPiece, type RenderedTextOptions } from "./renderedText";
import { isQuotedPagePropertyValue, propertyKeyNorm } from "./block";
import { createContext, onCleanup, onMount, useContext, type Accessor } from "solid-js";
import { codeBodyEnd, codeFences, rawOffsetToVisibleOffset, splitProps, visibleOffsetToRawByte, type HidePolicy, type PropFormat } from "../text";
import { blockRegions } from "./parse";
import { utf8ToUtf16Cursor } from "./utf16Cursor";
import type { Format, Span, SpanMap } from "./ast";

const UTF8 = new TextEncoder();

const renderedTextOptions: RenderedTextOptions = {
  typographicGlyphs: false,
  stripLinks: false,
  removeTags: false,
  removeProperties: false,
};

export function buildBlockFindModel(raw: string, format: Format, hiddenProperties?: readonly string[]): BlockFindModel {
  const opts = hiddenProperties?.length ? { ...renderedTextOptions, hiddenProperties } : renderedTextOptions;
  const { text, pieces } = renderedBlockText(raw, format, opts, "pieces");
  return { raw, format, text, pieces };
}

type Slot = { node: Text; start: number; end: number };

function appendText(text: string, node: Text, slots: Slot[] | undefined, start: number) {
  text += node.textContent ?? "";
  slots?.push({ node, start, end: text.length });
  return text;
}

/** One mounted Find read. Only actual Text contributes; skips aria-hidden, badges and KaTeX TeX annotations. */
export function findParts(root: HTMLElement) {
  const parts: Slot[] = [];
  let text = "";
  const walker = root.ownerDocument.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    const parent = node.parentElement;
    if (!parent || !node.length) continue;
    const hidden = parent.closest('[aria-hidden="true"], .block-refs-count, .katex-mathml annotation');
    if (hidden && root.contains(hidden)) continue;
    const control = parent.closest("button,input,textarea,select");
    if (control && control !== root && !control.hasAttribute("data-inpage-find-text")) continue;
    text = appendText(text, node, parts, text.length);
  }

  /** Ordered UTF-16 hits start on the right of a join and end on the left. */
  function pieces(hits: { start: number; end: number }[], createRangeIn: (root: HTMLElement) => Range) {
    const ranges: Range[] = [];
    let left = 0, right = 0;
    for (const { start, end } of hits) {
      while (left < parts.length && parts[left].end <= start) left++;
      while (right < parts.length && parts[right].end < end) right++;
      const a = parts[left], b = parts[right];
      if (!a || !b || start < a.start || end <= b.start) continue;
      const range = createRangeIn(root);
      range.setStart(a.node, start - a.start);
      range.setEnd(b.node, end - b.start);
      ranges.push(range);
    }
    return ranges;
  }
  return { text, parts, pieces };
}

/** Marks an element that draws a DIFFERENT source inside a block's rendered content. */
export const FOREIGN_SOURCE_ATTR = "data-foreign-source";

export function utf16ToUtf8ByteOffset(text: string, utf16Offset: number): number {
  return UTF8.encode(text.slice(0, Math.max(0, Math.min(text.length, utf16Offset)))).length;
}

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
    private readonly slots?: Slot[],
  ) {}

  /** One DOM pass. Only restoration needs Text intervals. */
  static read(root: Node, request: Boundary | "inverse"): ShownText {
    const slots: Slot[] | undefined = request === "inverse" ? [] : undefined;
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
          text += tag === "BR" ? "\n" : el.getAttribute("alt") ?? "";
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
    return new ShownText(text, caret, slots);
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
export const BodySourceContext = createContext<{ raw?: string; codeEditAction?: CodeEditAction }>();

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
 * per request, then one logical body read per in-text endpoint. */
function shownCard(root: Element, card: Element, buffer: () => string, format: PropFormat) {
  const slot = slots.get(card);
  if (slot?.root !== root || !root.contains(card) || !card.classList.contains("code-block")) return null;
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
  const fence = codeFences(visible, format).filter(f => !isCalcLang(f.lang))[index];
  if (!fence?.closed) return null;
  const bodyStart = fence.openEnd, length = codeBodyEnd(visible, fence) - bodyStart;
  function offset(point?: Boundary | null) {
    if (!point || !text.contains(point.startContainer)) return length;
    return Math.min(ShownText.read(text, point).caret ?? length, length);
  }
  return { bodyStart, offset };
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

  return (root: Element, raw: string, hide: HidePolicy, format: PropFormat = "md") => {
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
    return { at, point, buffer, toVisible, card: (pre: Element) => shownCard(root, pre, buffer, format) };
  };
}

declare const WRITABLE_SOURCE_BRAND: unique symbol;
export interface WritableSourceRange { readonly [WRITABLE_SOURCE_BRAND]: true; readonly raw: string; readonly start: number; readonly end: number; readonly byteStart: number; readonly byteEnd: number }
export type FindAnchor =
  | { kind: "plain-bytes"; byteStart: number; byteEnd: number; coarse?: { span: Span; localOrdinal: number; localCount: number } }
  | { kind: "coarse-span"; span: Span; localOrdinal: number; localCount: number; fallbackSelector?: string }
  | { kind: "chrome"; selector: string; localOrdinal: number; prop?: { key: string; value: string; rowOrdinal: number; unique: boolean; topLevel: boolean } }
  | { kind: "mixed" };
export interface BlockFindModel { readonly raw: string; readonly format: Format; readonly text: string; readonly pieces: readonly RenderedPiece[] }
export interface ProducedOccurrence {
  readonly start: number; readonly end: number;
  readonly source: WritableSourceRange | null;
  readonly singleSource: WritableSourceRange | null;
  readonly anchor: FindAnchor;
}

function proveRuns(textBytes: Uint8Array, rawBytes: Uint8Array, span: Span, spanMap?: SpanMap): SpanMap | null {
  const runs: SpanMap = spanMap?.length ? spanMap : [[0, span[0], span[1] - span[0]]];
  for (const [t, s, len] of runs) {
    if (t + len > textBytes.length || s + len > rawBytes.length) return null;
    for (let i = 0; i < len; i++) if (textBytes[t + i] !== rawBytes[s + i]) return null;
  }
  return runs;
}

function stepUtf8(text: string, vp: { u: number; b: number }, target: number): number {
  if (target < vp.u) vp.u = vp.b = 0;
  if (target > vp.u) { vp.b += utf16ToUtf8ByteOffset(text.slice(vp.u, target), target - vp.u); vp.u = target; }
  return vp.b;
}

function findUniqueBytes(hay: Uint8Array, sub: Uint8Array, s0: number, s1: number): number {
  let found = -1;
  for (let i = Math.max(0, s0), end = Math.min(hay.length, s1) - sub.length; sub.length && i <= end; i++) {
    if (sub.every((b, j) => hay[i + j] === b)) { if (found >= 0) return -1; found = i; }
  }
  return found;
}

// Legacy request (DEFERRED: specs/areas/DEFERRED.tsv, step property-row-spans):
// keep develop's occurrence answer for property rows until PropertyRows emits spans directly.
function legacyPropertyAndLabelOccurrences(
  model: BlockFindModel, pieceIdx: number, hit: { start: number; end: number },
  cache: { verified?: Map<number, { startByte: number; u: number; b: number; unique: boolean } | null>; rawBytes: () => Uint8Array },
  toUtf16: (b: number) => number, nextOrd: (key: string) => number,
): { source: WritableSourceRange | null; anchor: FindAnchor } {
  const p = model.pieces[pieceIdx];
  if (p.meta.kind !== "legacy-property") return { source: null, anchor: { kind: "mixed" } };
  const { key, value, topLevel } = p.meta, relStart = hit.start - p.start, relEnd = hit.end - p.start, valOff = key.length + 3;
  if (relEnd <= key.length) return { source: null, anchor: { kind: "chrome", selector: ".block-properties .prop-key", localOrdinal: nextOrd("h:.block-properties .prop-key") } };
  if (relStart < valOff) return { source: null, anchor: { kind: "mixed" } };
  if (!cache.verified) {
    const verified = cache.verified = new Map();
    const regions = blockRegions(model.raw, model.format);
    if (!regions.quarantined) {
      const counts = new Map<string, number>(), rawBytes = cache.rawBytes(), used = new Set<number>();
      let firstTop: string | undefined;
      for (const { meta: m } of model.pieces) if (m.kind === "legacy-property" && m.span) {
        const bk = `${m.span[0]}:${m.span[1]}`, kk = `${bk}:${propertyKeyNorm(m.key)}`;
        if (m.topLevel && !firstTop) firstTop = bk;
        counts.set(kk, (counts.get(kk) ?? 0) + 1);
      }
      model.pieces.forEach(({ meta: m }, idx) => {
        if (m.kind !== "legacy-property" || !m.span) return;
        const [s0, s1] = m.span, bk = `${s0}:${s1}`;
        const j = regions.properties.findIndex((rp, k) => !used.has(k) && rp.line[0] >= s0 && rp.line[1] <= s1 && rp.key.toLowerCase() === m.key.toLowerCase());
        if (j < 0) return;
        used.add(j);
        const rp = regions.properties[j], valBytes = UTF8.encode(m.value), span: Span = [rp.value_range[0], Math.min(rp.line[1], rp.value_range[0] + valBytes.length)];
        const unique = (!m.topLevel || bk === firstTop) && counts.get(`${bk}:${propertyKeyNorm(m.key)}`) === 1;
        verified.set(idx, proveRuns(valBytes, rawBytes, span) ? { startByte: span[0], u: 0, b: 0, unique } : null);
      });
    }
  }
  const vp = cache.verified.get(pieceIdx);
  const anchor: FindAnchor = {
    kind: "chrome", selector: ".block-properties .prop-value", localOrdinal: nextOrd("h:.block-properties .prop-value"),
    prop: { key, value, rowOrdinal: nextOrd(`pv:${pieceIdx}`), unique: !!vp?.unique, topLevel: !!topLevel },
  };
  if (!vp) return { source: null, anchor };
  const byteStart = vp.startByte + stepUtf8(value, vp, relStart - valOff), byteEnd = vp.startByte + stepUtf8(value, vp, relEnd - valOff);
  const start = toUtf16(byteStart), end = toUtf16(byteEnd);
  return { source: model.raw.slice(start, end) === model.text.slice(hit.start, hit.end) ? ({ raw: model.raw, start, end, byteStart, byteEnd } as WritableSourceRange) : null, anchor };
}

/** Produce every Find occurrence in one block with its exact verified source range (or null) and highlight anchor. */
export function findBlockOccurrences(model: BlockFindModel, findSpans: (text: string) => { start: number; end: number }[]): ProducedOccurrence[] {
  const hits = findSpans(model.text);
  if (!hits.length) return [];
  const { raw, text, pieces } = model;
  let rawBytes: Uint8Array | undefined;
  const getRawBytes = () => rawBytes ??= UTF8.encode(raw), toUtf16 = utf8ToUtf16Cursor(raw);
  const verified = new Map<number, { runs: SpanMap; u: number; b: number; ri: number } | null>(), legacyCache = { rawBytes: getRawBytes };
  const verify = (idx: number) => {
    let v = verified.get(idx);
    if (v !== undefined) return v;
    const p = pieces[idx], m = p.meta;
    let runs: SpanMap | null = null;
    if (m.kind === "plain") runs = proveRuns(UTF8.encode(p.text), getRawBytes(), m.span, m.spanMap);
    else if (m.kind === "coarse" && !m.noWrite) {
      const tb = UTF8.encode(p.text), rb = getRawBytes();
      if (m.writeSpan) runs = proveRuns(tb, rb, m.writeSpan, m.writeSpanMap);
      else if (m.span) { const at = findUniqueBytes(rb, tb, m.span[0], m.span[1]); if (at >= 0) runs = [[0, at, tb.length]]; }
    }
    verified.set(idx, v = runs ? { runs, u: 0, b: 0, ri: 0 } : null);
    return v;
  };
  const ord = new Map<string, number>();
  const nextOrd = (key: string) => { const n = ord.get(key) ?? 0; ord.set(key, n + 1); return n; };
  const out: ProducedOccurrence[] = [];
  for (let pi = 0, hi = 0; hi < hits.length; hi++) {
    const hit = hits[hi];
    while (pi < pieces.length && pieces[pi].end <= hit.start) pi++;
    let firstIdx = pi, lastIdx = pi;
    while (lastIdx + 1 < pieces.length && pieces[lastIdx + 1].start < hit.end) lastIdx++;
    let source: WritableSourceRange | null = null, anchor: FindAnchor = { kind: "mixed" };
    const first = pieces[firstIdx], last = pieces[lastIdx];
    if (first && last && first.start <= hit.start && last.end >= hit.end) {
      if (firstIdx === lastIdx && first.meta.kind === "legacy-property") {
        const legacy = legacyPropertyAndLabelOccurrences(model, firstIdx, hit, legacyCache, toUtf16, nextOrd);
        out.push({ start: hit.start, end: hit.end, source: legacy.source, singleSource: null, anchor: legacy.anchor });
        continue;
      }
      let allWritable = true, contiguous = true, byteStart = -1, byteEnd = -1, prevEnd = -1;
      const fMeta = first.meta;
      const fHost = fMeta.kind === "plain" || fMeta.kind === "coarse" ? fMeta.hostSpan : undefined;
      let sameCoarse = fMeta.kind === "coarse" && !!fMeta.span, sameChrome = fMeta.kind === "chrome", sameHost = !!fHost;
      for (let k = firstIdx; k <= lastIdx; k++) {
        const p = pieces[k], pm = p.meta;
        if (sameCoarse && (pm.kind !== "coarse" || pm.span?.[0] !== (fMeta as { span?: Span }).span![0]
          || pm.span?.[1] !== (fMeta as { span?: Span }).span![1] || pm.fallbackSelector !== (fMeta as { fallbackSelector?: string }).fallbackSelector)) sameCoarse = false;
        if (sameChrome && (pm.kind !== "chrome" || pm.selector !== (fMeta as { selector: string }).selector)) sameChrome = false;
        if (sameHost && ((pm.kind !== "plain" && pm.kind !== "coarse") || pm.hostSpan?.[0] !== fHost![0] || pm.hostSpan?.[1] !== fHost![1])) sameHost = false;
        const vp = verify(k);
        if (!vp) { allWritable = contiguous = false; continue; }
        const b0 = stepUtf8(p.text, vp, Math.max(hit.start, p.start) - p.start), b1 = stepUtf8(p.text, vp, Math.min(hit.end, p.end) - p.start);
        if (vp.ri >= vp.runs.length || vp.runs[vp.ri][0] > b0) vp.ri = 0;
        while (vp.ri < vp.runs.length && vp.runs[vp.ri][0] + vp.runs[vp.ri][2] <= b0) vp.ri++;
        let pos = b0, s0 = -1, s1 = -1;
        for (let j = vp.ri; j < vp.runs.length && pos < b1; j++) {
          const [t, s, len] = vp.runs[j];
          if (t + len <= pos) continue;
          if (t > pos) { contiguous = false; pos = Math.min(b1, t); if (pos >= b1) break; }
          const end = Math.min(b1, t + len), cs = s + (pos - t), ce = s + (end - t);
          if (s0 < 0) s0 = cs; else if (cs !== s1) contiguous = false;
          s1 = ce; pos = end;
        }
        if (s0 < 0 || pos < b1) { allWritable = contiguous = false; continue; }
        if (k === firstIdx) byteStart = s0;
        if (k === lastIdx) byteEnd = s1;
        if (prevEnd >= 0 && s0 !== prevEnd) contiguous = false;
        prevEnd = s1;
      }
      if (allWritable && contiguous && byteStart >= 0 && byteEnd > byteStart) {
        const start = toUtf16(byteStart), end = toUtf16(byteEnd);
        if (raw.slice(start, end) === text.slice(hit.start, hit.end)) source = { raw, start, end, byteStart, byteEnd } as WritableSourceRange;
      }
      const hostOrd = sameHost && fHost ? nextOrd(`l:${fHost[0]}:${fHost[1]}`) : -1;
      if (sameCoarse && fMeta.kind === "coarse" && fMeta.span) {
        const [s0, s1] = fMeta.span;
        anchor = { kind: "coarse-span", span: fMeta.span, localOrdinal: nextOrd(`c:${s0}:${s1}:${fMeta.fallbackSelector ?? ""}`), localCount: 0, fallbackSelector: fMeta.fallbackSelector };
      } else if (sameChrome && fMeta.kind === "chrome") {
        anchor = { kind: "chrome", selector: fMeta.selector, localOrdinal: nextOrd(`h:${fMeta.selector}`) };
      } else if (fMeta.kind === "plain" && last.meta.kind === "plain" && byteStart >= 0 && byteEnd > byteStart) {
        anchor = { kind: "plain-bytes", byteStart, byteEnd, ...(sameHost && fHost ? { coarse: { span: fHost, localOrdinal: hostOrd, localCount: 0 } } : {}) };
      }
    }
    out.push({ start: hit.start, end: hit.end, source, singleSource: anchor.kind === "plain-bytes" && !anchor.coarse ? source : null, anchor });
  }
  for (const occ of out) {
    if (occ.anchor.kind === "coarse-span") {
      const a = occ.anchor;
      a.localCount = ord.get(`c:${a.span[0]}:${a.span[1]}:${a.fallbackSelector ?? ""}`) ?? 1;
    } else if (occ.anchor.kind === "plain-bytes" && occ.anchor.coarse) {
      const c = occ.anchor.coarse;
      c.localCount = ord.get(`l:${c.span[0]}:${c.span[1]}`) ?? 1;
    }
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

function coarseTarget(root: HTMLElement, span: Span) {
  return Array.from(root.querySelectorAll<HTMLElement>(`[data-so="${span[0]}"][data-sce="${span[1]}"]`))
    .find(el => !el.parentElement || !hasForeignSourceWithin(root, el.parentElement, true)) ?? null;
}

function ownSel(root: HTMLElement, sel: string): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(sel)).filter(el => !hasForeignSourceWithin(root, el));
}

/** Locate DOM Ranges for produced occurrences in one mounted root (never shifts across foreign/coarse/badge DOM). */
export function findRootRanges(
  root: HTMLElement, blockId: string, raw: string | undefined,
  occurrences: readonly { ordinalInBlock: number; anchor?: FindAnchor }[],
  findSpans: (text: string) => { start: number; end: number }[],
  createRangeIn: (root: HTMLElement) => Range,
): (Range | null)[] {
  if (!occurrences.length) return [];
  if (raw === undefined || !isSpanBackedRoot(root, blockId)) {
    const { text, pieces } = findParts(root);
    const ranges = pieces(findSpans(text), createRangeIn);
    return occurrences.map(o => ranges[o.ordinalInBlock] ?? null);
  }
  let leaves: { shown: ShownText; runs: SpanMap; toUtf16: (b: number) => number }[] | undefined;
  let leafHint = 0;
  const getLeaves = () => {
    if (leaves) return leaves;
    const rawBytes = UTF8.encode(raw);
    leaves = [];
    for (const el of root.querySelectorAll("[data-so][data-se]")) {
      if (el.querySelector("[data-so]") || hasForeignSourceWithin(root, el, el === root)) continue;
      const hidden = el.closest('.block-refs-count, [aria-hidden="true"]');
      if (hidden && root.contains(hidden)) continue;
      const data = spanDataFromElement(el);
      if (data?.kind !== "plain") continue;
      const shown = ShownText.read(el, "inverse");
      const runs = proveRuns(UTF8.encode(shown.text), rawBytes, data.span, data.spanMap);
      if (runs) leaves.push({ shown, runs, toUtf16: utf8ToUtf16Cursor(shown.text) });
    }
    return leaves;
  };
  const pointForByte = (byte: number, edge: "start" | "end") => {
    const ls = getLeaves();
    for (let step = 0; step < ls.length; step++) {
      const idx = (leafHint + step) % ls.length, leaf = ls[idx];
      for (const [t, s, len] of leaf.runs) {
        if (!(edge === "start" ? s <= byte && byte < s + len : s < byte && byte <= s + len)) continue;
        const pt = leaf.shown.point(leaf.toUtf16(t + (byte - s)), edge);
        if (pt) { leafHint = idx; return pt; }
      }
    }
    return null;
  };
  const subCache = new Map<HTMLElement, Range[]>();
  const rangesIn = (el: HTMLElement) => {
    let cached = subCache.get(el);
    if (!cached) { const { text, pieces } = findParts(el); cached = pieces(findSpans(text), createRangeIn); subCache.set(el, cached); }
    return cached;
  };
  return occurrences.map(({ anchor }) => {
    if (!anchor || anchor.kind === "mixed") return null;
    if (anchor.kind === "plain-bytes") {
      const a = pointForByte(anchor.byteStart, "start"), b = pointForByte(anchor.byteEnd, "end");
      if (a && b) { const r = createRangeIn(root); r.setStart(a.node, a.offset); r.setEnd(b.node, b.offset); return r; }
      if (!anchor.coarse) return null;
      const el = coarseTarget(root, anchor.coarse.span);
      const rs = el && !ownSel(el, "[data-so][data-se]").length ? rangesIn(el) : [];
      return rs.length === anchor.coarse.localCount ? rs[anchor.coarse.localOrdinal] ?? null : null;
    }
    if (anchor.kind === "chrome") return ownSel(root, anchor.selector).flatMap(rangesIn)[anchor.localOrdinal] ?? null;
    const match = coarseTarget(root, anchor.span), sel = anchor.fallbackSelector;
    const sub = match && sel ? ownSel(match, sel) : [];
    const els = sub.length ? sub : match ? [match] : sel ? ownSel(root, sel) : [];
    return els.flatMap(rangesIn)[anchor.localOrdinal] ?? null;
  });
}

/** Sole owner of single-Replace write right: grants any occurrence whose drawn text proves equal to its written text. */
export function proveSingleSource(
  root: HTMLElement | null, blockId: string, format: Format,
  match: { source: WritableSourceRange | null; singleSource: WritableSourceRange | null; anchor?: FindAnchor },
  findSpans: (text: string) => { start: number; end: number }[],
): WritableSourceRange | null {
  if (match.singleSource) return match.singleSource;
  const { source, anchor } = match;
  if (!source || !anchor) return null;
  const spanBacked = !!root && isSpanBackedRoot(root, blockId);
  if (anchor.kind === "coarse-span" || anchor.kind === "plain-bytes") {
    const c = anchor.kind === "coarse-span" ? anchor : anchor.coarse;
    if (!c) return null;
    if (!spanBacked) return source;
    const el = coarseTarget(root!, c.span);
    if (anchor.kind === "plain-bytes" && el && ownSel(el, "[data-so][data-se]").length) return source;
    const sel = anchor.kind === "coarse-span" ? anchor.fallbackSelector : undefined;
    const els = el ? (sel ? ownSel(el, sel) : [el]) : [];
    const drawn = els.flatMap(e => { const t = findParts(e).text; return findSpans(t).map(h => t.slice(h.start, h.end)); });
    return els.length && drawn.length === c.localCount && drawn[c.localOrdinal] === source.raw.slice(source.start, source.end) ? source : null;
  }
  if (anchor.kind !== "chrome" || !anchor.prop?.unique) return null;
  const { key, value, rowOrdinal, topLevel } = anchor.prop;
  if (!spanBacked || (topLevel && root!.classList.contains("sheet-cell-body"))) {
    return isQuotedPagePropertyValue(value) || renderedBlockText(value, format, renderedTextOptions) === value ? source : null;
  }
  const slot = ownSel(root!, anchor.selector).flatMap(el => findSpans(findParts(el).text).map((_, inRow) => ({ el, inRow })))[anchor.localOrdinal];
  const pk = slot?.el.closest(".prop")?.querySelector<HTMLElement>(".prop-key");
  return slot && slot.inRow === rowOrdinal && pk && propertyKeyNorm(findParts(pk).text.trim()) === propertyKeyNorm(key) && findParts(slot.el).text === value ? source : null;
}
