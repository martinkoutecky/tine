import { msg } from "./i18n";
// In-page find & replace (GH #208, #338). Replace edits only the blocks of the
// pane find was opened in: never sidebar items, query/reference surfaces or a
// fallback pane after the opened pane closes. Every write uses the exact
// source range Find reads for a match (`inPageFindSources`),
// committed through `setRaw(..., { timetracking: false })` inside one
// `withUndoUnit`, so writability, undo, base-revision saves and external-change
// handling match typing. This module never touches a file or re-derives ranges.
import { batch, createRoot, createSignal } from "solid-js";
import { blockWritable, node as docNode, setRaw, withUndoUnit } from "./document";
import type { WritableSourceRange } from "./render/shown";
import {
  activateInPageFindIndex,
  findPub,
  findTargetChanged,
  mountedRowsInScope,
  paintInPageFindNow,
  findTextOccurrences,
  inPageFindActiveIndex,
  inPageFindActiveSource,
  inPageFindMatches,
  inPageFindOpenPaneId,
  inPageFindQuery,
  inPageFindSources,
  type InPageFindMatch,
} from "./inpageFind";
import { searchRemoveAccents } from "./ui";
import { pushToast } from "./toasts";

export interface InPageReplaceOutcome {
  replaced: number;
  skipped: number;
  /** Why nothing was written, when that is the answer. */
  refused?: "no-match" | "other-scope" | "read-only" | "unprovable" | "all-only" | "changed";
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

/** Splice producer-verified non-overlapping ranges in one forward pass, or null on stale/overlap. */
function spliceSources(raw: string, ranges: readonly WritableSourceRange[], replacement: string): string | null {
  const sorted = [...ranges].sort((a, b) => a.start - b.start || a.end - b.end);
  const deduped: WritableSourceRange[] = [];
  for (const r of sorted) {
    if (r.raw !== raw || r.start < 0 || r.end > raw.length || r.start > r.end) return null;
    const prev = deduped[deduped.length - 1];
    if (prev) {
      if (prev.start === r.start && prev.end === r.end) continue;
      if (prev.end > r.start) return null;
    }
    deduped.push(r);
  }
  let out = "", pos = 0;
  for (const r of deduped) {
    out += raw.slice(pos, r.start) + replacement;
    pos = r.end;
  }
  return out + raw.slice(pos);
}

function commitWrites(writes: readonly { id: string; raw: string }[]): boolean {
  const pages = [...new Set(writes.map(w => docNode(w.id)!.page))];
  return withUndoUnit("find-replace", pages, () => {
    batch(() => { for (const w of writes) setRaw(w.id, w.raw, { timetracking: false }); });
    return true;
  }) === true;
}

function reportRefusedUnit(): InPageReplaceOutcome {
  pushToast(msg("inpage-replace-nothing-was-replaced-this-page-cannot-be-edited"), "error");
  return { replaced: 0, skipped: 0, refused: "read-only" };
}

/** Replace find's active match, then move to the next match. */
export function replaceActiveInPageFindMatch(replacement = inPageReplaceText()): InPageReplaceOutcome {
  const index = inPageFindActiveIndex();
  const match = inPageFindMatches()[index];
  const query = inPageFindQuery();
  if (!match) return { replaced: 0, skipped: 0, refused: "no-match" };
  const scopeId = inPageFindOpenPaneId();
  if (!scopeId || !replaceableInScope(match, scopeId)) {
    pushToast(msg("inpage-replace-replace-changes-only-the-page-you-opened-find"), "info");
    if (scopeId) activateInPageFindIndex(index + 1);
    return { replaced: 0, skipped: 1, refused: "other-scope" };
  }
  if (findTargetChanged(findPub(), match)) {
    pushToast(msg("inpage-replace-changed"), "info");
    paintInPageFindNow();
    return { replaced: 0, skipped: 0, refused: "changed" };
  }
  if (!blockWritable(match.blockId)) return reportRefusedUnit();
  const node = docNode(match.blockId)!, source = inPageFindActiveSource(replacement);
  if (!source || source === "all-only") {
    pushToast(msg(source ? "inpage-replace-footnote-name" : "inpage-replace-cannot-replace-match"), "info");
    activateInPageFindIndex(index + 1);
    return { replaced: 0, skipped: 1, refused: source ?? "unprovable" };
  }
  const next = spliceSources(node.raw, [source], replacement);
  if (next === null || next === node.raw) {
    activateInPageFindIndex(index + 1);
    return { replaced: 0, skipped: 0, refused: "no-match" };
  }
  if (!commitWrites([{ id: match.blockId, raw: next }])) return reportRefusedUnit();
  // The replacement's own occurrences stay behind the caret: skip past them.
  const reintroduced = findTextOccurrences(replacement, query.trim(), searchRemoveAccents()).length;
  activateInPageFindIndex(index + reintroduced);
  return { replaced: 1, skipped: 0 };
}

/** Replace every writable match find counts on the pane it was opened in, as one undo step. */
export function replaceAllInPageFindMatches(replacement = inPageReplaceText()): InPageReplaceOutcome {
  const scopeId = inPageFindOpenPaneId();
  if (!scopeId) {
    pushToast(msg("inpage-replace-replace-changes-only-the-page-you-opened-find"), "info");
    return { replaced: 0, skipped: 0, refused: "other-scope" };
  }
  const byBlock = new Map<string, InPageFindMatch[]>();
  const mounted = mountedRowsInScope(scopeId);
  let readOnly = 0;
  for (const match of inPageFindMatches()) {
    if (!replaceableInScope(match, scopeId)) continue;
    if (match.dom && !mounted(match.blockId, match.whole)) continue;
    if (!blockWritable(match.blockId)) { readOnly++; continue; }
    const hits = byBlock.get(match.blockId);
    if (hits) hits.push(match);
    else byBlock.set(match.blockId, [match]);
  }
  if (!byBlock.size) {
    if (readOnly) return reportRefusedUnit();
    pushToast(msg("inpage-replace-no-matches-on-this-page-to-replace"), "info");
    return { replaced: 0, skipped: 0, refused: "no-match" };
  }
  let skipped = 0;
  const writes: { id: string; raw: string; replaced: number }[] = [];
  for (const [id, hits] of byBlock) {
    const node = docNode(id);
    if (!node) continue;
    const writable = inPageFindSources(id, hits).filter(s => s !== null).filter(s => s.by === "any" || s.by === "all");
    skipped += hits.length - writable.length;
    if (!writable.length) continue;
    const next = spliceSources(node.raw, writable, replacement);
    if (next === null) { skipped += writable.length; continue; }
    if (next !== node.raw) writes.push({ id, raw: next, replaced: writable.length });
  }
  const totalSkipped = skipped + readOnly;
  if (!writes.length) {
    const refused = skipped ? "unprovable" as const : "no-match" as const;
    if (totalSkipped) pushToast(msg("inpage-replace-skipped", { count: totalSkipped }), "info");
    else pushToast(msg("inpage-replace-no-matches-on-this-page-to-replace"), "info");
    activateInPageFindIndex(0);
    return { replaced: 0, skipped: totalSkipped, refused };
  }
  if (!commitWrites(writes)) return reportRefusedUnit();
  const replaced = writes.reduce((n, w) => n + w.replaced, 0);
  pushToast(msg("inpage-replace-result", { count: replaced, skipped: totalSkipped }), "success");
  activateInPageFindIndex(0);
  return { replaced, skipped: totalSkipped };
}
