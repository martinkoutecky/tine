import { msg } from "./i18n";
// In-page find & replace (GH #208, #338). Replace edits only the outline blocks of
// the pane find was opened in: never sidebar items, query/reference rows or the
// rest of the graph. Every write is the ordinary block edit (`setRaw`, the call
// the editor's commit makes) inside one `withUndoUnit`, so writability, undo,
// the page host's base-revision-guarded save and external-change handling
// behave exactly as typing does. This module never touches a file.
//
// The bytes written are the ones that draw the hit Find highlights, as the
// renderer proves them (`drawnHitSources`): the replacement is spliced into the
// raw at those ranges. A listed match with no proven range (Find counts it but
// draws it nowhere, or its drawn text has no exact source) is skipped.
import { createRoot, createSignal } from "solid-js";
import { blockWritable, formatForBlock, node as docNode, setRaw, withUndoUnit } from "./document";
import { drawnHitSources } from "./render/drawnHits";
import {
  activateInPageFindIndex,
  findTextOccurrences,
  inPageFindActiveIndex,
  inPageFindMatches,
  inPageFindPaneScopeId,
  inPageFindQuery,
  type InPageFindMatch,
} from "./inpageFind";
import { searchRemoveAccents } from "./ui";
import { pushToast } from "./toasts";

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

/** Replace the proven ranges of every block, then write them as ONE undo step
 *  through setRaw. Returns null when the undo unit refused (a frozen graph
 *  rewrite or a read-only page). */
function applyPlans(byBlock: Map<string, readonly number[]>, query: string, replacement: string, all: boolean): InPageReplaceOutcome | null {
  const removeAccents = searchRemoveAccents();
  let skipped = 0;
  const writes: { id: string; raw: string; replaced: number }[] = [];
  for (const [id, ordinals] of byBlock) {
    const node = docNode(id);
    if (!node) continue;
    const ranges = drawnHitSources(id, node.raw, formatForBlock(id), query, ordinals, removeAccents, all).filter((r) => r !== null);
    skipped += ordinals.length - ranges.length;
    let raw = "", from = 0;
    for (const r of ranges) { raw += node.raw.slice(from, r.start) + replacement; from = r.end; }
    raw += node.raw.slice(from);
    if (ranges.length && raw !== node.raw) writes.push({ id, raw, replaced: ranges.length });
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
  const outcome = applyPlans(new Map([[match.blockId, [match.ordinalInBlock]]]), query, replacement, false);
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
  const outcome = applyPlans(byBlock, query, replacement, true);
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
