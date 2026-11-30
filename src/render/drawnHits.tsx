// Which source bytes draw the hit Find highlights: the one answer Replace writes
// through (src/inpageReplace.ts). The hit is the k-th occurrence of the query in
// Find's walk of the block's drawing. A candidate range is an exact occurrence of
// the hit's drawn characters inside the source range of the nearest element that
// owns it; it is accepted only when the block, drawn again with that range
// replaced by a private-use sentinel, draws exactly the hit replaced.
import { render } from "solid-js/web";
import { ProofDraw } from "../createNearBlockMount";
import { Rendered, detectMacro } from "../components/Rendered";
import { depthOf, node as docNode } from "../document";
import { findBlockTextRoot, findTextOccurrences, inPageFindBlockElement, textPartsForRoot } from "../inpageFind";
import { effectiveHeadingLevel, facetsOf } from "./facets";
import { utf8ByteLength, utf8ByteToUtf16Offset } from "./spans";
import type { Format } from "../types";

type Walk = ReturnType<typeof textPartsForRoot>;
/** Hit `i` (index into the listed ordinals): its drawn text, walk offset, source range [lo, hi) and offset `at` in D0. */
type Hit = { i: number; text: string; start: number; lo: number; hi: number; anchor: Element | null; at: number };
type Pick = { hit: Hit; c: number };

const SENTINELS = 0x1900; // the BMP private-use area, U+E000..U+F8FF
const MAX_CANDIDATES = 8;
const ATTRS = ["data-so", "data-se", "data-sce", "data-sm"];

/** `text` with each [at, at + len) replaced by sentinel `s`; edits disjoint. O(text + edits). */
function splice(text: string, edits: { at: number; len: number; s: number }[]): string {
  let out = "", from = 0;
  for (const e of edits.sort((a, b) => a.at - b.at)) { out += text.slice(from, e.at) + String.fromCharCode(0xe000 + e.s); from = e.at + e.len; }
  return out + text.slice(from);
}

const holdsSentinel = (text: string, n: number) => { for (let i = 0; i < text.length; i++) if (text.charCodeAt(i) - 0xe000 >>> 0 < n) return true; return false; };

/** Draw `raw` as block `id`'s read view, detached and synchronously under {@link ProofDraw}, read its walk root and
 *  dispose it. Null when the drawing has no text root; a draw that throws propagates. One parse and one DOM build. */
function proofDraw<T>(id: string, raw: string, format: Format, read: (root: HTMLElement, walk: Walk) => T): T | null {
  const node = { ...docNode(id), raw }, facets = facetsOf(raw, format), host = document.createElement("div");
  const heading = effectiveHeadingLevel(facets, depthOf(id)), macro = detectMacro(raw, format);
  const dispose = render(() => <ProofDraw.Provider value={true}><Rendered id={id} node={() => node} fmt={() => format}
    facets={() => facets} headingLevel={() => heading} macro={() => macro} /></ProofDraw.Provider>, host);
  try {
    const root = findBlockTextRoot(host);
    return root ? read(root, textPartsForRoot(root)) : null;
  } finally {
    dispose();
  }
}

/** The listed hits of `q` in a drawing, each with its anchor: the nearest element enclosing the hit whose `data-so`
 *  source range lies inside `raw`, or none (the whole raw). O(walk + hits × (log parts + anchor depth)). */
function hitsIn(root: HTMLElement, walk: Walk, raw: string, q: string, ordinals: readonly number[], removeAccents: boolean): (Hit | null)[] {
  const found = findTextOccurrences(walk.text, q, removeAccents), bytes = utf8ByteLength(raw), ranges = new Map<Element, number[] | null>();
  const rangeOf = (el: Element) => {
    if (!ranges.has(el)) {
      const so = Number(el.getAttribute("data-so")), end = el.getAttribute("data-se") ?? el.getAttribute("data-sce");
      const se = end === null ? bytes : Number(end);
      ranges.set(el, so >= 0 && so <= se && se <= bytes ? [utf8ByteToUtf16Offset(raw, so), utf8ByteToUtf16Offset(raw, se)] : null);
    }
    return ranges.get(el)!;
  };
  // The element holding the walk character at `at` (`end`: the one before it). Binary search over the parts.
  const elementAt = (at: number, end: boolean) => {
    let lo = 0, hi = walk.parts.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (walk.parts[mid].end < at + (end ? 0 : 1)) lo = mid + 1; else hi = mid; }
    return walk.parts[lo]?.node.parentElement;
  };
  return ordinals.map((k, i) => {
    const m = found[k], a = m && elementAt(m.start, false), b = m && elementAt(m.end, true);
    if (!m || !a || !b) return null;
    let el: Element | null = a;
    while (el && !el.contains(b)) el = el.parentElement;
    while (el && el !== root && !(el.hasAttribute("data-so") && rangeOf(el))) el = el.parentElement;
    const anchor = el && el !== root ? el : null, range = anchor ? rangeOf(anchor)! : [0, raw.length];
    return { i, text: walk.text.slice(m.start, m.end), start: m.start, lo: range[0], hi: range[1], anchor, at: -1 };
  });
}

/** Where each hit of the reference drawing sits in D0, the proof draw of the same raw: for the root anchor the same
 *  offset when the two walks are equal; for a span anchor, the first D0 element with the anchor's tag, span
 *  attributes and walk text, at the same offset in it. `at` stays -1 when not found. O(walk + anchors' text). */
function locate(hits: (Hit | null)[], ref: Walk, d0root: HTMLElement, d0: Walk): void {
  const starts = (walk: Walk) => new Map<Node, number>(walk.parts.map((p) => [p.node, p.start]));
  const refStarts = starts(ref), d0Starts = starts(d0), same = ref.text === d0.text, shifts = new Map<Element, number | null>();
  const shiftOf = (anchor: Element) => {
    const own = textPartsForRoot(anchor as HTMLElement), from = own.parts.length ? refStarts.get(own.parts[0].node) : undefined;
    for (const el of from === undefined ? [] : Array.from(d0root.querySelectorAll(`${anchor.tagName}[data-so="${anchor.getAttribute("data-so")}"]`))) {
      const other = ATTRS.every((x) => el.getAttribute(x) === anchor.getAttribute(x)) ? textPartsForRoot(el as HTMLElement) : null;
      const to = other?.parts.length && other.text === own.text ? d0Starts.get(other.parts[0].node) : undefined;
      if (to !== undefined) return to - from!;
    }
    return null;
  };
  for (const hit of hits) {
    if (hit?.anchor && !shifts.has(hit.anchor)) shifts.set(hit.anchor, shiftOf(hit.anchor));
    const shift = !hit ? null : hit.anchor ? shifts.get(hit.anchor) : same ? 0 : null;
    if (hit && shift != null) hit.at = hit.start + shift;
  }
}

/** For each listed ordinal of `query` in block `id`, the raw range [start, end) whose bytes draw Find's highlighted
 *  hit, or null. `all`: the ranges are proved together (one draw); otherwise each alone. Synchronous.
 *  The reference is the block's first drawing in the Find pane, or its proof draw when it is not drawn there (a
 *  placeholder, an open editor, not mounted). Cost: one proof draw of `raw`, then per hit up to eight proof draws
 *  (single) or one joint proof draw for the block (`all`); walks, anchors and location are linear in the drawing. */
export function drawnHitSources(id: string, raw: string, format: Format, query: string,
  ordinals: readonly number[], removeAccents: boolean, all: boolean): ({ start: number; end: number } | null)[] {
  const out = ordinals.map((): { start: number; end: number } | null => null);
  const q = query.trim();
  if (!q || !docNode(id)) return out;
  const row = inPageFindBlockElement(id), shown = row && findBlockTextRoot(row);
  const drawn = shown && shown.closest("[data-block-id]") === row && !shown.querySelector(".ast-deferred") ? shown : null;
  const d0 = proofDraw(id, raw, format, (root, walk) => {
    const ref = drawn && textPartsForRoot(drawn), hits = hitsIn(drawn ?? root, ref ?? walk, raw, q, ordinals, removeAccents);
    if (ref) locate(hits, ref, root, walk); else for (const hit of hits) if (hit) hit.at = hit.start;
    return { text: walk.text, hits: hits.filter((hit): hit is Hit => !!hit && hit.at >= 0) };
  });
  if (!d0) return out;
  // Each pick's range replaced by its own sentinel must draw D0 with each located hit replaced by the same one.
  const proves = (picks: Pick[]) => picks.length <= SENTINELS && !holdsSentinel(raw, picks.length) && !holdsSentinel(d0.text, picks.length)
    && proofDraw(id, splice(raw, picks.map((p, s) => ({ at: p.c, len: p.hit.text.length, s }))), format, (_root, walk) =>
      walk.text === splice(d0.text, picks.map((p, s) => ({ at: p.hit.at, len: p.hit.text.length, s })))) === true;
  const accept = (picks: Pick[]) => { for (const { hit, c } of picks) out[hit.i] = { start: c, end: c + hit.text.length }; };
  if (!all) {
    for (const hit of d0.hits) {
      for (let c = raw.indexOf(hit.text, hit.lo), n = 0; c >= 0 && c + hit.text.length <= hit.hi && n < MAX_CANDIDATES; c = raw.indexOf(hit.text, c + 1), n++) {
        if (proves([{ hit, c }])) { accept([{ hit, c }]); break; }
      }
    }
    return out;
  }
  // All: a hit located over an earlier one in D0 is dropped; every other hit takes its first candidate after the
  // previous pick (one monotone scan of the raw), and the picks are proved together or not at all.
  const kept = new Set<Hit>(), picks: Pick[] = [];
  let end = -1, after = 0;
  for (const hit of [...d0.hits].sort((a, b) => a.at - b.at)) if (hit.at >= end) { kept.add(hit); end = hit.at + hit.text.length; }
  for (const hit of d0.hits) {
    const c = kept.has(hit) ? raw.indexOf(hit.text, Math.max(hit.lo, after)) : -1;
    if (c >= 0 && c + hit.text.length <= hit.hi) { picks.push({ hit, c }); after = c + hit.text.length; }
  }
  if (picks.length && proves(picks)) accept(picks);
  return out;
}
