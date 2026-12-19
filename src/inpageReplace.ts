import { msg } from "./i18n";
// In-page find & replace (GH #208, #338; R4c exact provenance).
// Edits only blocks in the pane Find was opened in, never sidebar items,
// query/reference surfaces, or a fallback pane after closure. Writes use exact
// raw UTF-16 slices proven by `exactHit` from the block's own plain leaves,
// committed via `setRaw(id, next, { timetracking: false })` in one undo unit.
import { createRoot, createSignal } from "solid-js";
import { blockWritable, node as docNode, setRaw, withUndoUnit } from "./document";
import { createExactHitMemo, exactHit, withReadView, type ExactHit } from "./render";
import { activeDocument } from "./windowRealm";
import {
  activateInPageFindIndex, findCountsForTests, findDomMatchSettled, findPub, findTextOccurrences,
  inPageFindActiveIndex, inPageFindMatches, inPageFindOpenPaneId, inPageFindQuery, inPageFindRanges, readViewOrdinal,
  mountedRowsInScope, paintInPageFindNow, sameFindOccurrence, type InPageFindMatch,
} from "./inpageFind";
import { searchRemoveAccents } from "./ui";
import { pushToast } from "./toasts";

export interface InPageReplaceOutcome {
  replaced: number;
  skipped: number;
  refused?: "no-match" | "other-scope" | "read-only" | "unprovable" | "changed";
}

const replaceState = createRoot(() => {
  const [open, setOpen] = createSignal(false);
  const [text, setText] = createSignal("");
  return { open, setOpen, text, setText };
});
export const inPageReplaceOpen = replaceState.open;
export const setInPageReplaceOpen = replaceState.setOpen;
export const inPageReplaceText = replaceState.text;
export const setInPageReplaceText = replaceState.setText;

const replaceableInScope = (match: InPageFindMatch, scopeId: string) =>
  !match.surfaceId && (match.scopeId ?? scopeId) === scopeId && !!docNode(match.blockId);

const sameExactHit = (a: ExactHit, b: ExactHit) =>
  a.blockId === b.blockId && a.raw === b.raw && a.start === b.start && a.end === b.end;

function spliceHits(raw: string, hits: readonly ExactHit[], replacement: string): string {
  let out = "", pos = 0;
  for (const h of hits) { out += raw.slice(pos, h.start) + replacement; pos = h.end; }
  return out + raw.slice(pos);
}

function reportRefused(key: "inpage-replace-nothing-was-replaced-this-page-cannot-be-edited" | "inpage-replace-changed", refused: "read-only" | "changed"): InPageReplaceOutcome {
  pushToast(msg(key), refused === "read-only" ? "error" : "info");
  return { replaced: 0, skipped: 0, refused };
}

/** Deduplicate identical slices from repeated instances and reject overlaps (X2). */
function uniqueDisjointHits(rawHits: readonly ExactHit[]): ExactHit[] {
  if (rawHits.length <= 1) return [...rawHits];
  const sorted = [...rawHits].sort((a, b) => a.start - b.start || a.end - b.end);
  const unique: ExactHit[] = [sorted[0]];
  for (let i = 1; i < sorted.length; i++) {
    const prev = unique[unique.length - 1], cur = sorted[i];
    if (cur.start === prev.start && cur.end === prev.end) continue;
    if (cur.start < prev.end) return [];
    unique.push(cur);
  }
  return unique;
}

/** Replace find's active match, then move to the next match. */
export function replaceActiveInPageFindMatch(replacement = inPageReplaceText()): InPageReplaceOutcome {
  const before = findPub(), index = inPageFindActiveIndex(), match = inPageFindMatches()[index], query = inPageFindQuery();
  if (!match) return { replaced: 0, skipped: 0, refused: "no-match" };
  const openPane = inPageFindOpenPaneId();
  if (!openPane) return reportRefused("inpage-replace-changed", "changed");
  if (!replaceableInScope(match, openPane)) {
    pushToast(msg("inpage-replace-replace-changes-only-the-page-you-opened-find"), "info");
    activateInPageFindIndex(index + 1);
    return { replaced: 0, skipped: 1, refused: "other-scope" };
  }
  if (!findDomMatchSettled(match)) { paintInPageFindNow(); return reportRefused("inpage-replace-changed", "changed"); }
  const now = paintInPageFindNow();
  if (before.intent === now.intent) {
    const changed = before.paneId !== openPane || (before.activeHit && now.activeHit
      ? !sameExactHit(before.activeHit, now.activeHit)
      : !!(before.activeHit || now.activeHit) || !sameFindOccurrence(before.active, now.active));
    if (changed) return reportRefused("inpage-replace-changed", "changed");
  }
  if (!blockWritable(match.blockId)) return reportRefused("inpage-replace-nothing-was-replaced-this-page-cannot-be-edited", "read-only");
  const node = docNode(match.blockId);
  const hit = now.activeHit ?? (!now.activeHasOwnRead && node
    ? withReadView(match.blockId, activeDocument(), (root) => {
        const ordinal = readViewOrdinal(root, match, query);
        const range = ordinal === null ? undefined : inPageFindRanges(root, query)[ordinal];
        return range ? exactHit(root, match.blockId, node.raw, range) : null;
      })
    : null);
  if (!hit || hit.blockId !== match.blockId) {
    pushToast(msg("inpage-replace-this-match-is-inside-a-link-or-markup"), "info");
    activateInPageFindIndex(index + 1);
    return { replaced: 0, skipped: 1, refused: "unprovable" };
  }
  const next = spliceHits(hit.raw, [hit], replacement);
  if (next === hit.raw) {
    pushToast(msg("inpage-replace-this-match-is-inside-a-link-or-markup"), "info");
    activateInPageFindIndex(index + 1);
    return { replaced: 0, skipped: 0, refused: "no-match" };
  }
  const page = docNode(hit.blockId)?.page;
  if (!page) return reportRefused("inpage-replace-changed", "changed");
  if (withUndoUnit("find-replace", [page], () => { setRaw(hit.blockId, next, { timetracking: false }); return true; }) !== true) {
    return reportRefused("inpage-replace-nothing-was-replaced-this-page-cannot-be-edited", "read-only");
  }
  activateInPageFindIndex(index + findTextOccurrences(replacement, query.trim(), searchRemoveAccents()).length);
  return { replaced: 1, skipped: 0 };
}

/** Replace every match find shows on the page it was opened in, as one undo step. */
export function replaceAllInPageFindMatches(replacement = inPageReplaceText()): InPageReplaceOutcome {
  const query = inPageFindQuery(), openPane = inPageFindOpenPaneId();
  if (!openPane) return reportRefused("inpage-replace-changed", "changed");
  const byBlock = new Map<string, number>(), mounted = mountedRowsInScope(openPane);
  let readOnly = 0;
  for (const match of inPageFindMatches()) {
    if (!replaceableInScope(match, openPane) || (match.dom && !mounted(match.blockId))) continue;
    if (!blockWritable(match.blockId)) { readOnly++; continue; }
    byBlock.set(match.blockId, (byBlock.get(match.blockId) ?? 0) + 1);
  }
  if (!byBlock.size) {
    if (readOnly) return reportRefused("inpage-replace-nothing-was-replaced-this-page-cannot-be-edited", "read-only");
    pushToast(msg("inpage-replace-no-matches-on-this-page-to-replace"), "info");
    return { replaced: 0, skipped: 0, refused: "no-match" };
  }
  const now = paintInPageFindNow(), memo = createExactHitMemo();
  let skipped = 0;
  const writes: { id: string; raw: string; replaced: number }[] = [];
  for (const [id, listed] of byBlock) {
    const node = docNode(id);
    if (!node) continue;
    const raw = node.raw, painted = now.paintedByBlock?.get(id), rawHits: ExactHit[] = [];
    if (painted?.hasOwnRead) {
      for (const entry of painted.entries) {
        const hit = entry.raw === raw ? exactHit(entry.root, id, raw, entry.range, memo) : null;
        if (hit) rawHits.push(hit);
      }
    } else {
      findCountsForTests.d0++;
      withReadView(id, activeDocument(), (root) => {
        for (const range of inPageFindRanges(root, query)) {
          const hit = exactHit(root, id, raw, range, memo);
          if (hit) rawHits.push(hit);
        }
      });
    }
    const hits = uniqueDisjointHits(rawHits);
    skipped += Math.max(0, listed - hits.length);
    if (hits.length) {
      const next = spliceHits(raw, hits, replacement);
      if (next !== raw) writes.push({ id, raw: next, replaced: hits.length });
    }
  }
  const totalSkipped = skipped + readOnly;
  if (!writes.length) {
    if (totalSkipped) pushToast(msg("inpage-replace-skipped", { count: totalSkipped }), "info");
    activateInPageFindIndex(0);
    return { replaced: 0, skipped: totalSkipped, refused: totalSkipped ? "unprovable" : "no-match" };
  }
  const pages = [...new Set(writes.map((w) => docNode(w.id)!.page))];
  if (withUndoUnit("find-replace", pages, () => { for (const w of writes) setRaw(w.id, w.raw, { timetracking: false }); return true; }) !== true) {
    return reportRefused("inpage-replace-nothing-was-replaced-this-page-cannot-be-edited", "read-only");
  }
  const replaced = writes.reduce((n, w) => n + w.replaced, 0);
  pushToast(msg("inpage-replace-result", { count: replaced, skipped: totalSkipped }), "success");
  activateInPageFindIndex(0);
  return { replaced, skipped: totalSkipped };
}
