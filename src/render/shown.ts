import { renderedBlockText, type RenderedTextOptions } from "./renderedText";
import { createContext, onCleanup, onMount, useContext, type Accessor } from "solid-js";
import { codeBodyEnd } from "../editor/codeBodyEnd";
import { codeFences, rawOffsetToVisibleOffset, splitProps, visibleOffsetToRawByte, type HidePolicy, type PropFormat } from "../text";
import type { Format, Span, SpanMap } from "./ast";

const renderedTextOptions: RenderedTextOptions = {
  typographicGlyphs: false,
  stripLinks: false,
  removeTags: false,
  removeProperties: false,
};

export function findBlockText(raw: string, format: Format) {
  return renderedBlockText(raw, format, renderedTextOptions);
}

type Slot = { node: Text; start: number; end: number };

function appendText(text: string, node: Text, slots: Slot[] | undefined, start: number) {
  text += node.textContent ?? "";
  slots?.push({ node, start, end: text.length });
  return text;
}

function isFindText(root: Element, node: Text): boolean {
  const parent = node.parentElement;
  if (!parent || !node.length) return false;
  const hidden = parent.closest('[aria-hidden="true"]');
  if (hidden && root.contains(hidden)) return false;
  const control = parent.closest("button,input,textarea,select");
  return !control || control === root || control.hasAttribute("data-inpage-find-text");
}

/** One mounted Find read. Only actual Text contributes, including badges. */
export function findParts(root: HTMLElement) {
  const parts: Slot[] = [];
  let text = "";
  const walker = root.ownerDocument.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    if (isFindText(root, node)) text = appendText(text, node, parts, text.length);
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
  point(at: number) {
    const slot = this.slots?.find(s => s.start <= at && at <= s.end);
    return slot ? { node: slot.node, offset: at - slot.start } : null;
  }

  /** Map each Text node inside this leaf to its UTF-16 start offset. */
  textStarts() { return new Map(this.slots?.map(s => [s.node, s.start])); }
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
/** True inside a detached synchronous read view (`withReadView`): render plain leaves without starting asset, embed, query or syntax-highlighter I/O. */
export const StaticReadContext = createContext(false);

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
  const fence = codeFences(visible, format).filter(f => f.lang !== "calc")[index];
  if (!fence?.closed) return null;
  const bodyStart = fence.openEnd, length = codeBodyEnd(visible, fence) - bodyStart;
  function offset(point?: Boundary | null) {
    if (!point || !text.contains(point.startContainer)) return length;
    return Math.min(ShownText.read(text, point).caret ?? length, length);
  }
  return { bodyStart, offset };
}

export type SpanDomData = PlainClaim | { kind: "coarse"; start: number; end: number | null };
declare const exactHitBrand: unique symbol;
/** Raw UTF-16 slice proven from a block's own rendered plain leaves. */
export type ExactHit = { readonly [exactHitBrand]: true; readonly blockId: string; readonly raw: string; readonly start: number; readonly end: number };
export const exactHitCountsForTests = { leaves: 0, segments: 0, rawConversions: 0 };
const detachedRoots = new WeakSet<Element>();
/** Authorize one detached synchronous `<Rendered>` root for `exactHit` during `read`. */
export function withDetachedReadRoot<T>(root: HTMLElement, read: (root: HTMLElement) => T): T {
  detachedRoots.add(root);
  try { return read(root); } finally { detachedRoots.delete(root); }
}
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
  attributes: (el: Element) => SpanDomData | null,
  foreign: (root: Element, el: Element, includeRoot: boolean) => boolean,
  utf8: TextEncoder, prefix: (text: string, offset: number) => number,
  decode: (bytes: Uint8Array, byte: number) => number,
) {
  function ownedPlain(root: Element, el: Element, claim: PlainClaim): boolean {
    if (foreign(root, el, el === root)) return false;
    for (let up = el.parentElement; up && up !== root; up = up.parentElement) {
      if (!root.contains(up)) return false;
      if (!up.hasAttribute("data-so")) continue;
      const outer = attributes(up);
      if (!outer) return false;
      const [start, end] = outer.kind === "plain" ? outer.span : [outer.start, outer.end];
      if (claim.span[0] < start || (end != null && claim.span[1] > end)) return false;
    }
    return true;
  }

  function read(el: Element, claim: PlainClaim, request: Request) {
    const runs = new PlainRuns(claim);
    if ("sourceByte" in request && !runs.includes(request.sourceByte)) return null;
    if ("root" in request && !ownedPlain(request.root, el, claim)) return null;
    const shown = ShownText.read(el, "range" in request ? request.range : "inverse");
    const text = utf8.encode(shown.text);
    const at = shown.caret == null ? -1 : prefix(shown.text, shown.caret);
    const proof = "sourceByte" in request ? { sourceByte: request.sourceByte, rawBytes: request.bytes() }
      : "edge" in request ? { edge: request.edge, rawBytes: request.bytes() } : undefined;
    const result = runs.locate(text, at, proof);
    return result && { shown, text, byte: result.byte, hits: result.hits };
  }

  const bind = (root: Element, raw: string, hide: HidePolicy, format: PropFormat = "md") => {
    let encoded: Uint8Array | undefined, visible: string | undefined;
    const bytes = () => encoded ??= utf8.encode(raw);
    const buffer = () => visible ??= splitProps(raw, hide, format).visible;
    const toVisible = (offset: number) => rawOffsetToVisibleOffset(raw, offset, hide, format);

    function at(range: Boundary, mode: "click" | "handoff" | Exact["edge"]): number | null {
      const el = closest(root, range.startContainer);
      const data = el && attributes(el);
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
        const data = attributes(el);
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

  type LeafIdx = { bytes: Uint8Array; runs: SpanMap; starts: Map<Text, number>; map: Int32Array | null; cur: number };
  type RawIdx = { bytes: Uint8Array; toUtf16: (b: number) => number | null; leaves: WeakMap<Element, LeafIdx | null> };
  const createExactHitMemo = () => new Map<string, RawIdx>();

  function analyzeLeaf(root: Element, leaf: Element, rawIdx: RawIdx): LeafIdx | null {
    if (rawIdx.leaves.has(leaf)) return rawIdx.leaves.get(leaf)!;
    exactHitCountsForTests.leaves++;
    const claim = attributes(leaf);
    const fail = () => (rawIdx.leaves.set(leaf, null), null);
    if (claim?.kind !== "plain" || leaf.closest("[data-rendered-block]") !== root || !ownedPlain(root, leaf, claim)) return fail();
    const shown = ShownText.read(leaf, "inverse"), bytes = utf8.encode(shown.text);
    const runs: SpanMap = claim.spanMap?.length ? claim.spanMap : [[0, claim.span[0], claim.span[1] - claim.span[0]]];
    for (let prevT = 0, r = 0; r < runs.length; r++) {
      const [t, s, len] = runs[r];
      if (t < prevT || len < 0 || t + len > bytes.length || s + len > rawIdx.bytes.length) return fail();
      for (let i = 0; i < len; i++) if (bytes[t + i] !== rawIdx.bytes[s + i]) return fail();
      prevT = t + len;
    }
    let map: Int32Array | null = null;
    if (bytes.length !== shown.text.length) {
      map = new Int32Array(shown.text.length + 1).fill(-1);
      for (let u = 0, b = 0; u < shown.text.length;) {
        const c = shown.text.codePointAt(u)!;
        map[u] = b; b += utf8Len(c); u += c > 0xffff ? 2 : 1;
      }
      map[shown.text.length] = bytes.length;
    }
    const idx: LeafIdx = { bytes, runs, starts: shown.textStarts(), map, cur: 0 };
    rawIdx.leaves.set(leaf, idx);
    return idx;
  }

  function mapSlice(idx: LeafIdx, start: number, end: number): [number, number] | null {
    const { runs } = idx;
    if (start < 0 || end <= start || end > idx.bytes.length || !runs.length) return null;
    const hit = (k: number) => k < runs.length && runs[k][0] <= start && start < runs[k][0] + runs[k][2];
    let i = hit(idx.cur) ? idx.cur : hit(idx.cur + 1) ? idx.cur + 1 : -1;
    if (i < 0) {
      let lo = 0, hi = runs.length - 1;
      while (lo <= hi) { const m = (lo + hi) >> 1; if (runs[m][0] <= start) lo = m + 1; else hi = m - 1; }
      i = hi;
    }
    let cur = start, srcStart = -1, srcEnd = -1;
    while (cur < end) {
      exactHitCountsForTests.segments++;
      if (i < 0 || i >= runs.length) return null;
      const [t, s, len] = runs[i++];
      if (len <= 0 || t > cur || cur >= t + len) return null;
      const runSrc = s + (cur - t), take = Math.min(end, t + len) - cur;
      if (srcStart < 0) srcStart = srcEnd = runSrc; else if (runSrc !== srcEnd) return null;
      cur += take; srcEnd += take;
    }
    idx.cur = Math.max(0, i - 1);
    return [srcStart, srcEnd];
  }

  function exactHit(root: Element, blockId: string, raw: string, range: Range, memo = createExactHitMemo()): ExactHit | null {
    const { startContainer: sc, endContainer: ec, startOffset: so, endOffset: eo } = range;
    if (root.getAttribute("data-rendered-block") !== blockId || (!root.isConnected && !detachedRoots.has(root))
      || sc.nodeType !== Node.TEXT_NODE || ec.nodeType !== Node.TEXT_NODE || !root.contains(sc) || !root.contains(ec)) return null;
    const st = sc as Text, et = ec as Text;
    if (so < 0 || eo < 0 || so > st.length || eo > et.length || (st === et && so >= eo)
      || (st !== et && !(st.compareDocumentPosition(et) & Node.DOCUMENT_POSITION_FOLLOWING))) return null;
    const rawIdx = memo.get(raw) ?? (memo.set(raw, { bytes: utf8.encode(raw), toUtf16: strictUtf8ToUtf16(raw), leaves: new WeakMap() }), memo.get(raw)!);
    let srcStart = -1, srcEnd = -1, painted = "";
    const step = (node: Text, a: number, b: number): boolean => {
      if (a >= b) return true;
      const leaf = isFindText(root, node) ? closest(root, node) : null;
      const idx = leaf && analyzeLeaf(root, leaf, rawIdx), base = idx?.starts.get(node);
      if (!idx || base === undefined) return false;
      const mapped = mapSlice(idx, idx.map ? idx.map[base + a] : base + a, idx.map ? idx.map[base + b] : base + b);
      if (!mapped || (srcStart >= 0 && mapped[0] !== srcEnd)) return false;
      if (srcStart < 0) srcStart = mapped[0];
      srcEnd = mapped[1]; painted += node.data.slice(a, b);
      return true;
    };
    if (st === et) { if (!step(st, so, eo)) return null; }
    else {
      const w = root.ownerDocument.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      w.currentNode = st;
      for (let n: Text | null = st; n; n = w.nextNode() as Text | null) {
        if (!step(n, n === st ? so : 0, n === et ? eo : n.length)) return null;
        if (n === et) break;
      }
    }
    const start = srcStart < 0 ? null : rawIdx.toUtf16(srcStart), end = srcEnd <= srcStart ? null : rawIdx.toUtf16(srcEnd);
    return start !== null && end !== null && end > start && raw.slice(start, end) === painted ? ({ blockId, raw, start, end } as ExactHit) : null;
  }

  return Object.assign(bind, { exactHit, createExactHitMemo });
}

const utf8Len = (c: number) => (c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4);

function strictUtf8ToUtf16(raw: string): (target: number) => number | null {
  let byte = 0, unit = 0;
  return (target) => {
    if (target < 0) return null;
    if (target < byte) byte = unit = 0;
    while (unit < raw.length && byte < target) {
      exactHitCountsForTests.rawConversions++;
      const c = raw.codePointAt(unit)!;
      byte += utf8Len(c); unit += c > 0xffff ? 2 : 1;
    }
    return byte === target ? unit : null;
  };
}
