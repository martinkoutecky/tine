import { msg } from "./i18n";
// In-page find & replace (GH #208, #338). Replace edits only the outline blocks of
// the pane find was opened in: never sidebar items, query/reference rows or the
// rest of the graph. Every write is the ordinary block edit (`setRaw`, the call
// the editor's commit makes) inside one `withUndoUnit`, so writability, undo,
// the page host's base-revision-guarded save and external-change handling
// behave exactly as typing does. This module never touches a file.
//
// Find matches what a block SHOWS (render/shownText.ts). A match is written only
// where the window draws the file's bytes as they are: copy pieces over one
// stretch of the file, whole characters the query named, and a re-read of the
// written block showing the same pieces outside the replacement, none of the
// replacement hidden or undrawn. Everything else is counted as skipped.
import { createRoot, createSignal } from "solid-js";
import { blockWritable, formatForBlock, node as docNode, setRaw, withUndoUnit } from "./document";
import { annotationInfo } from "./editor/annotation";
import { searchSubstringSpans } from "./editor/searchQuery";
import { facetsOf } from "./render/facets";
import { shownPieces, type ShownPiece } from "./render/shownPieces";
import type { Format } from "./types";
import {
  activateInPageFindIndex,
  findTextOccurrences,
  inPageFindActiveIndex,
  inPageFindDrawnCounts,
  inPageFindMatches,
  inPageFindPaneScopeId,
  inPageFindQuery,
  inPageFindShownText,
  type InPageFindMatch,
} from "./inpageFind";
import { searchRemoveAccents } from "./ui";
import { pushToast } from "./toasts";

type Span = { start: number; end: number };

export interface BlockReplacementPlan {
  /** The block's new raw (the old raw when nothing was replaced). */
  raw: string;
  replaced: number;
  /** Targeted matches not written. */
  skipped: number;
}

const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });
const clusters = (s: string) => Array.from(graphemes.segment(s), (g) => g.segment);
// A cluster without its accents; a keycap, skin tone or joiner stays.
const bare = (s: string) => s.normalize("NFD").replace(/\p{Mn}/gu, "");

/** The match names whole characters, each named by the query's (Find's matcher widens a hit to whole clusters). */
function namesWholeClusters(matched: string, query: string, removeAccents: boolean): boolean {
  const m = clusters(matched);
  const q = clusters(query);
  const whole = (a: string, b: string) => searchSubstringSpans(a, b, 1, removeAccents).some((s) => s.start === 0 && s.end === a.length);
  return m.length === q.length && m.every((c, i) => whole(bare(c), bare(q[i])) && whole(bare(q[i]), bare(c)));
}

/** The file interval of a shown match covered by copy pieces of one stretch of the file, else null. */
function copyInterval(pieces: readonly ShownPiece[], m: Span, raw: string, matched: string): Span | null {
  let start = -1;
  let end = -1;
  for (const { shown: [a, b], source, cls } of pieces) {
    if (!(a < m.end && b > m.start || a === b && a > m.start && a < m.end)) continue;
    if (cls !== "copy") return null;
    const s = source[0] + Math.max(m.start - a, 0);
    if (start >= 0 && s !== end) return null;
    if (start < 0) start = s;
    end = source[0] + Math.min(m.end, b) - a;
  }
  return start >= 0 && raw.slice(start, end) === matched ? { start, end } : null;
}

/** The pieces outside `spans` (file intervals) in order, copy pieces cut at their ends,
 *  each with the gap it lies in; null when a piece other than copy crosses an end,
 *  or (`written`) when a written byte is undrawn or in no piece. */
function outsidePieces(pieces: readonly ShownPiece[], spans: readonly Span[], written: boolean): string[] | null {
  const out: string[] = [];
  const covered: Span[] = [];
  const gap = (x: number) => spans.filter((s) => s.start < x || s.end <= x).length;
  for (const p of pieces) {
    const [a, b] = p.source;
    const hits = spans.filter((s) => s.start < b && a < s.end || a === b && s.start < a && a < s.end);
    if (hits.length && written && p.cls === "undrawn") return null;
    for (const s of hits) covered.push({ start: Math.max(a, s.start), end: Math.min(b, s.end) });
    if (hits.length && p.cls !== "copy") {
      if (hits.length === 1 && hits[0].start <= a && b <= hits[0].end) continue;
      return null;
    }
    let at = a;
    for (const s of [...hits, { start: b, end: b }]) {
      if (at < s.start || a === b) out.push(`${gap(at)}\0${p.kind}\0${p.cls}\0${p.text.slice(at - a, s.start - a)}`);
      at = Math.max(at, s.end);
      if (a === b) break;
    }
  }
  covered.sort((x, y) => x.start - y.start);
  const reach = (s: Span) => covered.reduce((r, c) => (c.start <= r && c.end > r ? c.end : r), s.start);
  return written && spans.some((s) => reach(s) < s.end) ? null : out;
}

/** Plan replacing find's shown occurrences `ordinals` (or all) of `query` in one
 *  block. `drawnCounts`: the hits each mounted copy of the block draws; a copy
 *  drawing another count than the block shows refuses the block. Pure but for the
 *  parser and the window's drawing decisions. Cost: one pieces read, one re-read. */
export function planBlockReplacement(
  raw: string,
  format: Format,
  query: string,
  replacement: string,
  ordinals: readonly number[] | "all",
  removeAccents: boolean,
  drawnCounts: readonly number[] = [],
  blockId?: string,
): BlockReplacementPlan {
  const q = query.trim();
  const shown = inPageFindShownText(raw, format);
  const hits = q ? findTextOccurrences(shown.text, q, removeAccents) : [];
  const targeted = ordinals === "all" ? hits.map((_, i) => i) : [...new Set(ordinals)];
  const unchanged = { raw, replaced: 0, skipped: targeted.length };
  // The window draws an annotation's first line re-parsed, not the block's text.
  if (!hits.length || drawnCounts.some((n) => n !== hits.length) || annotationInfo(facetsOf(raw, format).properties)) return unchanged;
  const pieces = shownPieces(shown, blockId);
  const spans: Span[] = [];
  for (const t of targeted.filter((i) => i >= 0 && i < hits.length).sort((a, b) => a - b)) {
    const matched = shown.text.slice(hits[t].start, hits[t].end);
    const at = namesWholeClusters(matched, q, removeAccents) ? copyInterval(pieces, hits[t], raw, matched) : null;
    if (at && !spans.some((s) => s.start < at.end && at.start < s.end)) spans.push(at);
  }
  spans.sort((a, b) => a.start - b.start);
  let next = raw;
  for (const s of [...spans].reverse()) next = next.slice(0, s.start) + replacement + next.slice(s.end);
  let shift = 0;
  const written = spans.map((s) => {
    const start = s.start + shift;
    shift += replacement.length - (s.end - s.start);
    return { start, end: start + replacement.length };
  });
  const before = outsidePieces(pieces, spans, false);
  const after = spans.length ? outsidePieces(shownPieces(inPageFindShownText(next, format), blockId), written, true) : null;
  if (!before || !after || JSON.stringify(before) !== JSON.stringify(after)) return unchanged;
  return { raw: next, replaced: spans.length, skipped: targeted.length - spans.length };
}

export interface InPageReplaceOutcome {
  replaced: number;
  skipped: number;
  /** Why nothing was written, when that is the answer. */
  refused?: "no-match" | "other-scope" | "read-only" | "unprovable";
}

const replaceState = createRoot(() => {
  const [open, setOpen] = createSignal(false);
  const [text, setText] = createSignal("");
  return { open, setOpen, text, setText };
});
/** Whether the find panel shows its replace row (session-only UI state). */
export const inPageReplaceOpen = replaceState.open;
export const setInPageReplaceOpen = replaceState.setOpen;
export const inPageReplaceText = replaceState.text;
export const setInPageReplaceText = replaceState.setText;

function replaceableInScope(match: InPageFindMatch, scopeId: string): boolean {
  return !match.surfaceId && (match.scopeId ?? scopeId) === scopeId && !!docNode(match.blockId);
}

/** Plan every block, then write them as ONE undo step through setRaw. Returns
 *  null when the undo unit refused (a frozen graph rewrite or a read-only page). */
function applyPlans(byBlock: Map<string, readonly number[] | "all">, query: string, replacement: string): InPageReplaceOutcome | null {
  const removeAccents = searchRemoveAccents();
  let skipped = 0;
  const writes: { id: string; raw: string; replaced: number }[] = [];
  for (const [id, ordinals] of byBlock) {
    const node = docNode(id);
    if (!node) continue;
    const format = formatForBlock(id);
    const plan = planBlockReplacement(node.raw, format, query, replacement, ordinals, removeAccents,
      inPageFindDrawnCounts(id, query), id);
    skipped += plan.skipped;
    if (plan.replaced && plan.raw !== node.raw) writes.push({ id, raw: plan.raw, replaced: plan.replaced });
  }
  if (!writes.length) return { replaced: 0, skipped, ...(skipped ? { refused: "unprovable" as const } : { refused: "no-match" as const }) };
  const pages = [...new Set(writes.map((w) => docNode(w.id)!.page))];
  const done = withUndoUnit("find-replace", pages, () => {
    for (const w of writes) setRaw(w.id, w.raw);
    return true;
  });
  if (done !== true) return null;
  return { replaced: writes.reduce((n, w) => n + w.replaced, 0), skipped };
}

function reportRefusedUnit(): InPageReplaceOutcome {
  pushToast(msg("inpage-replace-nothing-was-replaced-this-page-cannot-be-edited"), "error");
  return { replaced: 0, skipped: 0, refused: "read-only" };
}

/** Replace find's active match, then move to the next match. */
export function replaceActiveInPageFindMatch(replacement = inPageReplaceText()): InPageReplaceOutcome {
  const matches = inPageFindMatches();
  const index = inPageFindActiveIndex();
  const match = matches[index];
  const query = inPageFindQuery();
  if (!match) return { replaced: 0, skipped: 0, refused: "no-match" };
  const scopeId = inPageFindPaneScopeId();
  if (!replaceableInScope(match, scopeId)) {
    pushToast(msg("inpage-replace-replace-changes-only-the-page-you-opened-find"), "info");
    activateInPageFindIndex(index + 1);
    return { replaced: 0, skipped: 1, refused: "other-scope" };
  }
  if (!blockWritable(match.blockId)) return reportRefusedUnit();
  const outcome = applyPlans(new Map([[match.blockId, [match.ordinalInBlock]]]), query, replacement);
  if (!outcome) return reportRefusedUnit();
  if (!outcome.replaced) {
    pushToast(msg("inpage-replace-this-match-is-inside-a-link-or-markup"), "info");
    activateInPageFindIndex(index + 1);
    return outcome;
  }
  // The replacement's own occurrences stay behind the caret: skip past them.
  const reintroduced = findTextOccurrences(replacement, query.trim(), searchRemoveAccents()).length;
  activateInPageFindIndex(index + reintroduced);
  return outcome;
}

/** Replace every match find shows on the page it was opened in, as one undo step. */
export function replaceAllInPageFindMatches(replacement = inPageReplaceText()): InPageReplaceOutcome {
  const query = inPageFindQuery();
  const scopeId = inPageFindPaneScopeId();
  const byBlock = new Map<string, number[]>();
  let readOnly = 0;
  for (const match of inPageFindMatches()) {
    if (!replaceableInScope(match, scopeId)) continue;
    if (!blockWritable(match.blockId)) { readOnly++; continue; }
    const ordinals = byBlock.get(match.blockId);
    if (ordinals) ordinals.push(match.ordinalInBlock);
    else byBlock.set(match.blockId, [match.ordinalInBlock]);
  }
  if (!byBlock.size) {
    if (readOnly) return reportRefusedUnit();
    pushToast(msg("inpage-replace-no-matches-on-this-page-to-replace"), "info");
    return { replaced: 0, skipped: 0, refused: "no-match" };
  }
  const outcome = applyPlans(byBlock, query, replacement);
  if (!outcome) return reportRefusedUnit();
  const skipped = outcome.skipped + readOnly;
  if (!outcome.replaced) {
    pushToast(msg("inpage-replace-skipped", { count: skipped }), "info");
  } else {
    pushToast(msg("inpage-replace-result", { count: outcome.replaced, skipped }), "success");
  }
  activateInPageFindIndex(0);
  return { ...outcome, skipped };
}
