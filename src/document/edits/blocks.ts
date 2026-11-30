import { msg, type Msg } from "../../i18n";
import { blockWritable, pageWritable, writeCollapsed } from "./properties";
import { queryOptionFolds, storedFold } from "./queryFoldOption";
import { doc, loadedPasteHolders, formatForBlock, setDoc, freshId, pageByName } from "../model";

/** Reveal a search result without creating an edit, undo entry, or save. */
export function revealNode(id: string): void {
  if (doc.byId[id]?.collapsed) setDoc("byId", id, "collapsed", false);
}
import { applyMarkerTransition } from "../../logbook";
import { timetrackingEnabled, logbookWithSecondSupport, logicalOutdenting, removeDeletedBlocksFromSidebar } from "../../ui";
import { pushRawUndo, pushUndo, undo, undoTopTag, withUndoUnit } from "../history";
import { markDirty, noteTitleIdentityIntent } from "../host/wiring";
import { produce } from "solid-js/store";
import { applyOutlineChange, markOutlineDirty, noteOutlineRefusal, outlineChange, outlinePasteNeeds, type OutlineChange, type OutlinePlace } from "../kernel";
import { outlineMaxDepth, outlineDepth, type OutlineNode } from "../../editor/outline";
import { isEditorEmpty, BUILTIN_HIDE, isPropertiesOnly, readPropertyValue, visibleOffsetToRawByte, type HidePolicy } from "../../editor/properties";
import { startEditing, editingId, endEdit, type EditorSelection } from "../../editorController";
import { batch } from "solid-js";
import { isBlockMoving, setBlockMoving } from "./moves";
import { depthOf, existingSubtreeFits, OutlineScope } from "../tree";
import { existingBlockId } from "./identity";
import { captureReferenceChangeCount, pushReferenceChangeNotice, pushToast } from "../../toasts";
import { graphEpoch } from "../../graphSession";
import { answeredLookups, parserReady, removalRefs, soleBlockMacro, type PasteLookups } from "../../render/parse";
import { queryMacroExtent } from "../../editor/queryMacro";
import { bodyNeighbor } from "../bodyNavigation";

let referenceEditSeq = 0;
/** Capture the edit's targets before mutation, then publish against its existing
 * undo unit. Work is bounded by the removed subtree and its reference targets. */
export function prepareReferenceChangeNotice(roots: readonly string[], subtree: boolean, transferred = false): { tag: string; show: () => void } {
  const removed = new Set<string>();
  const visit = (id: string) => {
    if (removed.has(id) || !doc.byId[id]) return;
    removed.add(id);
    if (subtree) doc.byId[id].children.forEach(visit);
  };
  roots.forEach(visit);
  // One rule with `tine delete` (tine_outline::removal_refs): a reference removed
  // with its source is not left broken; each source counts once per target.
  const { targets, removed_with: removedReferences } = removalRefs(
    [...removed].map((id) => [doc.byId[id].raw, formatForBlock(id)] as const),
    subtree,
  );
  const count = captureReferenceChangeCount(targets);
  const epoch = graphEpoch();
  const tag = `reference-edit:${++referenceEditSeq}`;
  const showCount = (count: number | null | undefined) => {
    if (count === undefined) return; // A failed count read cannot prove any reference was affected.
    if (graphEpoch() !== epoch || undoTopTag() !== tag) return;
    pushReferenceChangeNotice(count === null ? null : Math.max(0, count - removedReferences), transferred, () => {
      if (graphEpoch() === epoch && undoTopTag() === tag) undo();
    });
  };
  return { tag, show: () => { if (count === undefined || count === null || typeof count === "number") showCount(count); else void count.then(showCount); } };
}

// ---------------------------------------------------------------------------
// Mutations (each schedules a debounced save of the affected page)
// ---------------------------------------------------------------------------


/** The kernel request that inserts `nodes` at `place` beside block `id`, with the same-gesture `edit` the kernel
 *  reads instead of the block's stored text. */
function outlineRequest(id: string, nodes: OutlineNode[], edit: PendingEdit | null, place: "before" | "after" | "children" | "replace-empty") {
  const at: OutlinePlace = place === "children" ? { at: "last_child", key: id } : { at: place === "after" ? "after" : "before", key: id };
  const reuse = place === "replace-empty" ? id : undefined;
  const verb = { verb: "insert_outline" as const, place: at, blocks: nodes, reuse };
  return { verb, pages: [doc.byId[id].page], edited: edit ? { id, raw: edit.raw } : undefined, reuse };
}
export type OutlineRequest = ReturnType<typeof outlineRequest>;

/** Insertion and duplicate handling live in Rust. A paste brings the `lookups` it settled with the graph
 *  (`sanitizeOutlineIdsForPaste`); any other import settles its ids here against the loaded blocks only, one kernel
 *  ask per round (at most three). */
function importedOutlineChange(request: OutlineRequest, lookups?: PasteLookups) {
  let settled = lookups ?? {};
  for (let round = 0; !lookups && round < 3; round++) {
    const need = outlinePasteNeeds({ ...request.verb, lookups: settled }, request.pages, request.edited);
    if ("refused" in need) return need;
    if ("ready" in need) {
      settled = need.ready.lookups;
      break;
    }
    settled = answeredLookups(need.lookup.lookups, need.lookup.ids, loadedPasteHolders(need.lookup.ids, request.reuse));
  }
  return outlineChange({ ...request.verb, lookups: settled }, request.pages, request.edited);
}

type SetRawOptions = { timetracking?: boolean; markerBaseline?: string };

/** What `setRaw(id, raw, opts)` stores: `raw` with the marker transition (the
 *  clock) applied. Pure; one parser call when time tracking is on. A caller
 *  that must know the stored text before writing it settles it here, then
 *  writes it with `timetracking: false` so the transition runs once. */
export function rawToWrite(id: string, raw: string, opts?: SetRawOptions): string {
  return opts?.timetracking === false
    ? raw
    : applyMarkerTransition(
        opts?.markerBaseline ?? doc.byId[id].raw,
        raw,
        formatForBlock(id),
        timetrackingEnabled(),
        logbookWithSecondSupport(),
      );
}

/** An edit to a block's text that the editor has decided on but not written:
 *  `raw` is the block's raw once `write` has run. A structural gesture that
 *  edits the text it acts on (Enter over a selection, the multiline exit's
 *  trim of a trailing blank line) computes the kernel's answer from `raw` and
 *  calls `write` only when the kernel answers, so a refused gesture leaves the
 *  editor and the document as they were. */
export interface PendingEdit { raw: string; write(): void }

export function setRaw(id: string, raw: string, opts?: SetRawOptions) {
  if (!blockWritable(id)) return;
  const prev = doc.byId[id].raw;
  const page = pageByName(doc.byId[id].page);
  if (page?.kind === "page" && page.roots[0] === id
      && (doc.byId[id].originatedFromPageHeader || (!page.preBlock && isPropertiesOnly(prev)))
      && readPropertyValue(prev, "title") !== readPropertyValue(raw, "title")) {
    noteTitleIdentityIntent(page.name);
  }
  const next = rawToWrite(id, raw, opts);
  pushRawUndo(id, prev);
  setDoc("byId", id, "raw", next);
  markDirty(doc.byId[id].page, "save-block");
}

export function insertEmptyChildBlock(parentId: string, at: number): string | null {
  const parent = doc.byId[parentId];
  if (!parent || !blockWritable(parentId) || at < 0 || at > parent.children.length) return null;
  const change = outlineChange({ verb: "insert_empty_child", parent: parentId, at }, [parent.page]);
  if ("refused" in change) {
    if (change.refused === "depth_cap") pushToast(msg("blocks-outline-is-too-deep-to-insert-a-child"), "error");
    return null;
  }
  pushUndo(`insert-child:${parentId}`, [parent.page]);
  applyOutlineChange(change);
  markOutlineDirty(change);
  return change.focus?.key ?? null;
}

/** GH #818 (`editor/new-sibling-after-subtree`): a new empty block at the same
 *  level as `id`, after the block's whole subtree (its children stay put). One
 *  undo step covers `flush`, which saves the text being edited. A zoom root has
 *  no sibling inside the zoomed view, so its new block is its last child, as
 *  Enter makes one there. Returns the new block, or null when nothing changed
 *  (read-only page, outline too deep). */
export function insertSiblingAfterSubtree(id: string, flush: () => void, zoomRoot = false): string | null {
  const n = doc.byId[id];
  if (!n || !blockWritable(id)) return null;
  const made = withUndoUnit(`new-sibling:${id}`, [n.page], () => {
    flush();
    const created = zoomRoot
      ? insertEmptyChildBlock(id, doc.byId[id].children.length)
      : insertOutlineAfter(id, [{ raw: "", children: [] }]);
    return created ?? false;
  });
  return typeof made === "string" ? made : null;
}

/** Replace child ordering for existing blocks under existing parents.
 *  Callers must pass permutations of existing child ids; this helper owns the
 *  produce-level tree write so higher-level sheet code stays out of store shape. */
export function replaceChildOrders(nextByParent: Record<string, readonly string[]>): boolean {
  const parentIds = Object.keys(nextByParent);
  if (!parentIds.length) return false;
  const pages = new Set<string>();
  for (const parentId of parentIds) {
    const parent = doc.byId[parentId];
    if (!parent || !blockWritable(parentId)) return false;
    pages.add(parent.page);
    for (const childId of nextByParent[parentId]) {
      const child = doc.byId[childId];
      if (!child || child.page !== parent.page) return false;
      if (!existingSubtreeFits(childId, parentId)) {
        pushToast(msg("blocks-outline-is-too-deep-to-move"), "error");
        return false;
      }
    }
  }
  pushUndo("replace-child-orders", [...pages]);
  setDoc(
    produce((s) => {
      for (const parentId of parentIds) {
        const next = [...nextByParent[parentId]];
        s.byId[parentId].children = next;
        for (const childId of next) s.byId[childId].parent = parentId;
      }
    })
  );
  for (const pageName of pages) markDirty(pageName, "move-blocks");
  return true;
}

/** Whether an outline fits beside `hostId`, or `levelsBelowHost` levels below
 * it, under the shared depth ceiling. Bounds every recursive outline insert. */
export function outlineFits(hostId: string, nodes: readonly OutlineNode[], levelsBelowHost = 0): boolean {
  return !!doc.byId[hostId] && depthOf(hostId) + levelsBelowHost + outlineDepth(nodes) <= outlineMaxDepth();
}

/** Append parsed outline blocks as children of `parentId`; null means empty,
 *  read-only, missing parent, over-depth or kernel refusal. Shared by editor and sheet paste. */
export function insertOutlineChildren(parentId: string, nodes: OutlineNode[]): string | null {
  return insertedBlock(insertOutlineWithEdit(parentId, nodes, null, "paste-children", "children"));
}

/** Enter: split the block at `offset`, a caret in the editor's visible text
 *  (built-in properties hidden). The kernel's `split` owns the rule
 *  (outline::split): hidden props stay with the original block, a split at the
 *  head inserts an empty block before it, and GH #361's line boundary becomes the
 *  block separator. Returns false when the outline cap refuses a child.
 *
 *  `pending` is an edit to this block's text that belongs to the same gesture
 *  (the selection Enter deletes, in both editors: OG 6e7afa8eb editor.cljs
 *  `compute-fst-snd-block-text`). The kernel splits the text `pending` leaves;
 *  `pending.write` runs once the kernel has answered, in the same undo unit as
 *  the patch. A refusal or a parser failure writes nothing.
 *  `occurrenceCollapsed` carries the active embed's fold. */
export function splitBlock(
  id: string,
  offset: number,
  forceChild: boolean = false,
  keepStartInScope: boolean = false,
  editingSurface: string | null = null,
  hiddenProperties: HidePolicy = BUILTIN_HIDE,
  pending?: PendingEdit,
  occurrenceCollapsed?: boolean,
) {
  const node = doc.byId[id];
  if (!node || !blockWritable(id)) return;
  const change = outlineChange({
    verb: "split",
    key: id,
    raw_offset: visibleOffsetToRawByte(pending?.raw ?? node.raw, offset, hiddenProperties, formatForBlock(id)),
    force_child: forceChild,
    children_visible: node.children.length > 0 && !(occurrenceCollapsed ?? node.collapsed),
    keep_start_in_scope: keepStartInScope,
  }, [node.page], pending && { id, raw: pending.raw });
  if ("refused" in change) {
    if (change.refused !== "depth_cap") return;
    pushToast(msg("blocks-outline-is-too-deep-to-insert-a-child"), "error");
    return false;
  }
  // With `pending` the gesture is one undo unit: one Undo restores the selected text and the single block.
  if (pending) withUndoUnit("split", [node.page], () => { pending.write(); applyOutlineChange(change); });
  else {
    pushUndo("split", [node.page]);
    applyOutlineChange(change);
  }
  if (change.focus) {
    startEditing(change.focus.key, change.focus.editorOffset ?? 0, null, editingSurface, false, "enter-split");
  }
  markOutlineDirty(change);
}

/** Tab: make the block the last child of its previous sibling. Returns false
 *  when that would exceed the outline cap; the caller shows the refusal.
 *
 *  `editingSurface` names the surface the caret must stay on, exactly as the
 *  split/merge operations take it. Without it the caret leaves a block embed
 *  mid-keystroke: `editing()` in Block.tsx prefers the NON-embed rendering when
 *  no surface is named, so the editor remounts on the source copy of the same
 *  block further down the page (GH #477). `editId` is the block whose editor
 *  keeps the caret: a whole-block embed's root indents its host (D-20261030-EMB). */
export function indentBlock(id: string, caretOffset: number | EditorSelection, editingSurface: string | null = null, editId = id) {
  if (!blockWritable(id)) return;
  const pageName = doc.byId[id].page;
  // The kernel refuses the first sibling, a page-header parent (GH #638) and
  // the outline cap; header and cap refusals explain why.
  const change = outlineChange({ verb: "indent", keys: [id] }, [pageName]);
  if ("refused" in change) {
    noteOutlineRefusal(change.refused, "indent");
    return change.refused === "depth_cap" ? false : undefined;
  }
  pushUndo("indent", [pageName]);
  // Reparenting remounts the editor. Publish its selection and ownership in the
  // same reactive flush as the tree change, before the replacement can focus.
  reparentEditingBlock(change, () => {
    applyOutlineChange(change);
    startEditing(editId, caretOffset, null, editingSurface);
  });
}

/** Whether Tab would indent `id`: the kernel's verb, its answer discarded
 *  (DESIGN §5.4), so a preflight never restates the rule. O(page blocks). */
export function canIndentBlock(id: string): boolean {
  const node = doc.byId[id];
  return !!node && blockWritable(id) && !("refused" in outlineChange({ verb: "indent", keys: [id] }, [node.page]));
}

/** Run a reparenting tree update and the editor handoff in one reactive batch,
 *  marked as a block move so the old editor's blur during the flush does not
 *  end edit mode (#519, #495). An already active move (another page) is left
 *  to its owner. */
function reparentEditingBlock(change: OutlineChange, update: () => void): void {
  const ownsMove = !isBlockMoving();
  if (ownsMove) setBlockMoving(true, change.pages[0].name);
  try {
    batch(update);
    markOutlineDirty(change);
  } finally {
    if (ownsMove) setBlockMoving(false);
  }
}

/** Shift+Tab: move the block out to be the next sibling of its parent.
 *  `editingSurface` and `editId` as in `indentBlock`. */
export function outdentBlock(id: string, caretOffset: number | EditorSelection, editingSurface: string | null = null, editId = id) {
  const node = doc.byId[id];
  if (!node || !blockWritable(id)) return;
  // Logical outdenting (OG `outliner/core.cljs:835-852` at `6e7afa8eb`) is a
  // setting, passed so keyboard, mobile and any future caller share the verb.
  const change = outlineChange({ verb: "outdent", keys: [id], logical: logicalOutdenting() }, [node.page]);
  if ("refused" in change) return;
  pushUndo("outdent", [node.page]);
  reparentEditingBlock(change, () => {
    applyOutlineChange(change);
    startEditing(editId, caretOffset, null, editingSurface);
  });
}

/** Backspace at offset 0: merge into the previous visible block (same page). */
export function mergeWithPrev(
  id: string,
  scope: OutlineScope | null = null,
  editingSurface: string | null = null,
): boolean {
  if (!blockWritable(id)) return false;
  // A navOnly display list (ref/query/embed group) is never a merge topology:
  // merging into a rendered neighbour could weld unrelated subtrees that merely
  // sit adjacent in the RESULT list. Fall back to page order.
  if (scope?.navOnly) scope = null;
  const prev = bodyNeighbor(id, -1, scope);
  if (prev === null) return false;
  return absorbInto(prev, id, editingSurface);
}

/** Delete at the END of a block: absorb the NEXT visible block into this one,
 *  caret staying at the join (GH #213). Exact mirror of `mergeWithPrev` —
 *  same page only, one "merge" undo, returns false when nothing merged. */
export function mergeWithNext(
  id: string,
  scope: OutlineScope | null = null,
  editingSurface: string | null = null,
): boolean {
  if (!blockWritable(id)) return false;
  // See mergeWithPrev: navOnly display lists are never a merge topology.
  if (scope?.navOnly) scope = null;
  const next = bodyNeighbor(id, 1, scope);
  if (next === null) return false;
  return absorbInto(id, next, editingSurface);
}

/** The one merge answer for Backspace-at-start and Delete-at-end: the
 *  kernel's `merge` (outline::merge) appends `absorbed`'s visible text and its
 *  children to `survivor` and removes it; the survivor keeps its identity and
 *  hidden props. Absorbed hidden rows and clocks are dropped; a referenced ID
 *  transfers only when the survivor has none. Two IDs refuse rather than break
 *  references (OG rewrites graph-wide referrers, outside this page-local verb).
 *  Cold/unavailable counts conservatively preserve the absorbed identity. Refuses
 *  (false) across pages and past the outline cap. */
function absorbInto(survivor: string, absorbed: string, editingSurface: string | null): boolean {
  const pageName = doc.byId[absorbed].page;
  const id = existingBlockId(doc.byId[absorbed].raw, formatForBlock(absorbed));
  const count = id ? captureReferenceChangeCount([id]) : 0;
  const referenced = typeof count !== "number" || count > 0;
  const change = outlineChange(
    { verb: "merge", survivor, absorbed, absorbed_referenced: referenced },
    [doc.byId[survivor].page, pageName],
  );
  if ("refused" in change) {
    if (change.refused === "depth_cap") pushToast(msg("blocks-outline-is-too-deep-to-merge"), "error");
    if (change.refused === "referenced_identity") pushToast(msg("blocks-merge-would-break-a-reference"), "error");
    return false;
  }
  const transferred = change.notices.some((n) => n.kind === "id_transferred");
  const notice = prepareReferenceChangeNotice([absorbed], false, transferred);
  pushUndo(notice.tag, [pageName]);
  applyOutlineChange(change);
  if (change.focus) {
    startEditing(change.focus.key, change.focus.editorOffset ?? 0, null, editingSurface);
  }
  markOutlineDirty(change);
  notice.show();
  return true;
}

/** Insert parsed outline siblings after `afterId`. Returns the last inserted id
 *  for focus, or null for empty input, read-only, missing host or excess depth. */
export function insertOutlineAfter(afterId: string, nodes: OutlineNode[]): string | null {
  return insertedBlock(insertOutlineWithEdit(afterId, nodes, null, "paste", "after"));
}

/** Insert parsed outline siblings BEFORE `beforeId` — the only way to put a
 *  block above one that owns its own Enter key (a code block first on a page,
 *  GH #480). Returns the FIRST inserted id for focus, or null under the same
 *  refusals as `insertOutlineAfter`. One "insert-block" undo. */
export function insertOutlineBefore(beforeId: string, nodes: OutlineNode[]): string | null {
  return insertedBlock(insertOutlineWithEdit(beforeId, nodes, null, "insert-block", "before"));
}

/** The multiline exit: double Enter on the blank last line of a code, calc, fence, display-math or
 *  page-properties block. `trim` (the block's text without that line) is written and an empty sibling
 *  follows the block, as one undo unit, so one Undo restores the line and removes the sibling; a refusal
 *  or a parser failure changes nothing (see `insertOutlineWithEdit`). Returns the new block, or null. */
export function exitMultilineBlock(id: string, trim: PendingEdit): string | null {
  return insertedBlock(insertOutlineWithEdit(id, [{ raw: "", children: [] }], trim, `multiline-exit:${id}`, "after"));
}

/** Why `insertOutlineWithEdit` changed nothing. `too_deep`: the outline would pass the depth cap.
 *  `told`: the kernel refused or the parser failed, and the user has been told already (exactly one
 *  toast). `refused`: anything else (an empty outline, a read-only page, a host that is not empty for
 *  `replace-empty`); the caller says so. */
export type EditedInsertRefusal = "too_deep" | "told" | "refused";
type EditedInsert = { inserted: string | null } | { refused: EditedInsertRefusal };
const insertedBlock = (result: EditedInsert): string | null => ("inserted" in result ? result.inserted : null);

/** Insert a parsed outline beside block `id`, with the edit to its text that belongs to the same
 *  gesture: a template completed from the slash menu (`edit` removes the trigger text), a multi-line
 *  paste (`edit` commits the text as typed), the multiline exit (`edit` trims the blank line). `edit` is
 *  null when the gesture leaves the text alone (a drop, a sheet paste). Every imported outline goes
 *  through here. `place` is where the outline goes: before or after the block, as its last children, or
 *  in place of the block when the edit leaves it empty (its id and hidden properties are reused for the
 *  first root, as a paste into an empty block does). The kernel is asked over `edit.raw` before anything
 *  is written; on an answer `edit` and the patch are written as one undo unit `tag`, so one Undo restores
 *  the text and removes the outline. A refusal or a parser failure writes nothing and enters no unit (a
 *  rollback would replace the block's node under its mounted editor). Returns the block to focus (the
 *  kernel's answer: the last root after or in place of the block, the first before it), or why nothing
 *  changed. Cost: one kernel ask; O(the page's blocks) for the undo snapshot on success. */
export function insertOutlineWithEdit(
  id: string,
  nodes: OutlineNode[],
  edit: PendingEdit | null,
  tag: string,
  place: "before" | "after" | "children" | "replace-empty",
  lookups?: PasteLookups,
): EditedInsert {
  const host = doc.byId[id];
  // Read-only gate at the choke point: file drops (and any future caller) must not mutate a page the
  // round-trip self-check marked read-only (Phase-6 review finding, validated).
  if (!nodes.length || !host || !blockWritable(id)) return { refused: "refused" };
  if (!outlineFits(id, nodes, place === "children" ? 1 : 0)) return { refused: "too_deep" };
  if (place === "replace-empty" && (host.children.length || !isEditorEmpty(edit?.raw ?? host.raw, BUILTIN_HIDE, formatForBlock(id)))) return { refused: "refused" };
  const change = importedOutlineChange(outlineRequest(id, nodes, edit, place), lookups);
  if ("refused" in change) {
    if (change.refused === "depth_cap") return { refused: "too_deep" };
    noteOutlineRefusal(change.refused);
    return { refused: change.refused === "unparseable" || change.refused === "header_root" ? "told" : "refused" };
  }
  const inserted = withUndoUnit(tag, [host.page], () => {
    edit?.write();
    applyOutlineChange(change);
    markOutlineDirty(change);
    return change.focus?.key ?? null;
  });
  // A frozen graph rewrite skipped the unit: nothing was written.
  return inserted === undefined ? { refused: "refused" } : { inserted };
}

export type EditorOutlineOptions = { children?: boolean; hide?: HidePolicy };
/** Where an editor gesture's outline goes (`insertEditorOutline`). */
function editorOutlinePlace(id: string, edit: PendingEdit, opts: EditorOutlineOptions) {
  const host = doc.byId[id];
  const empty = !opts.children && !!host && !host.children.length
    && (opts.hide ? isEditorEmpty(edit.raw, opts.hide, formatForBlock(id)) : edit.raw.trim() === "");
  return opts.children ? "children" : empty ? "replace-empty" : "after";
}
/** The kernel request `insertEditorOutline` asks with the same arguments. */
export function editorOutlineRequest(id: string, nodes: OutlineNode[], edit: PendingEdit, opts: EditorOutlineOptions): OutlineRequest {
  return outlineRequest(id, nodes, edit, editorOutlinePlace(id, edit, opts));
}
/** An editor gesture's outline with its text edit: a template completed from the slash menu or a
 *  multi-line paste. The outline goes in as the block's last children when `children`, else in place of
 *  a block the edit leaves empty and childless (OG 6e7afa8eb `insert-blocks!` `replace-empty-target?`,
 *  for both gestures), else after it. `hide` is the editor's hide policy: the block is empty when its
 *  edited text shows nothing under it. Without one only a blank text is, so a template keeps a block that
 *  holds hidden properties (an `id::` another block references) and goes after it. A refusal the user has
 *  not been told about shows `tooDeep` or `refused` as the one error toast. `lookups`: a paste's ids, settled with
 *  the graph by `sanitizeOutlineIdsForPaste` over the same gesture. Returns the block to focus,
 *  or null when nothing changed. Cost: `insertOutlineWithEdit`'s, plus with `hide` the parser's emptiness check. */
export function insertEditorOutline(
  id: string,
  nodes: OutlineNode[],
  edit: PendingEdit,
  tag: string,
  opts: EditorOutlineOptions & { tooDeep: Msg; refused: Msg; lookups?: PasteLookups },
): string | null {
  const result = insertOutlineWithEdit(id, nodes, edit, tag, editorOutlinePlace(id, edit, opts), opts.lookups);
  if ("inserted" in result) return result.inserted;
  if (result.refused !== "told") pushToast(result.refused === "too_deep" ? opts.tooDeep : opts.refused, "error");
  return null;
}

/** Remove a block and its subtree (outline::delete). */
export function deleteBlock(id: string) {
  if (!blockWritable(id)) return;
  const pageName = doc.byId[id].page;
  const change = outlineChange({ verb: "delete", keys: [id] }, [pageName]);
  if ("refused" in change) return;
  const notice = prepareReferenceChangeNotice([id], true);
  pushUndo(notice.tag, [pageName]);
  const format = pageByName(pageName)?.format ?? "md";
  const removedSidebarIds = new Set<string>();
  for (const patch of change.pages) for (const key of patch.deleted) {
    removedSidebarIds.add(key);
    const durable = existingBlockId(doc.byId[key].raw, format);
    if (durable) removedSidebarIds.add(durable);
  }
  applyOutlineChange(change);
  removeDeletedBlocksFromSidebar(removedSidebarIds);
  if (editingId() === id) endEdit("delete-block");
  markOutlineDirty(change);
  notice.show();
}

/** Re-seed the phantom empty bullet on a page emptied of its last block. Explicit
 *  "Delete block" / selection-delete bypass the Backspace last-block guard, so a page
 *  CAN reach zero roots — and then has nothing to type into. Mirrors {@link emptyPage}
 *  exactly: an editable blank root that is deliberately NOT marked dirty, so — like a
 *  brand-new day — it shows a bullet to write in but only persists to disk once the
 *  user actually types (the edit path marks it dirty then). Returns the new id, or
 *  null if the page is missing, read-only, or already non-empty. */
export function ensureEmptyBlock(pageName: string, opts: { afterProperties?: boolean } = {}): string | null {
  const page = pageByName(pageName);
  if (!page || !pageWritable(pageName)) return null;
  const onlyPropertyRoot =
    opts.afterProperties === true &&
    page.format === "md" &&
    page.roots.length === 1 &&
    isPropertiesOnly(doc.byId[page.roots[0]]?.raw ?? "");
  if (page.roots.length && !onlyPropertyRoot) return null;
  const id = freshId();
  setDoc(
    produce((s) => {
      s.byId[id] = { id, raw: "", collapsed: false, parent: null, page: pageName, children: [] };
      s.pages[s.pages.findIndex((p) => p.name === pageName)].roots.push(id);
    })
  );
  return id;
}


/** Page-embed bodies share the host's ordinary, persisted outline fold. */
export function blockHasPageEmbed(id: string): boolean {
  const n = doc.byId[id];
  if (!n) return false;
  const macro = soleBlockMacro(n.raw, formatForBlock(id));
  const target = macro?.args.join(", ").trim() ?? "";
  return macro?.name === "embed" && target.startsWith("[[") && target.endsWith("]]");
}

/** A block whose body folds with its outline bullet even without children: a
 *  page embed, or a block holding a query (OG editor.cljs `collapsable?`: a
 *  block with a query macro is collapsable, and query.cljs `custom-query*`
 *  hides the results of a collapsed block; GH #619 c6). */
export function blockHasFoldableBody(id: string): boolean {
  const n = doc.byId[id];
  if (!n) return false;
  return n.children.length > 0 || blockHasPageEmbed(id) || blockHasQueryBody(id);
}

/** A query macro host: its results are the body a fold hides (OG `custom-query*`). */
export function blockHasQueryBody(id: string): boolean {
  const n = doc.byId[id];
  return !!n && parserReady() && n.raw.includes("{{") && queryMacroExtent(n.raw) !== null;
}

export function toggleCollapse(id: string) {
  const n = doc.byId[id];
  if (!n || !blockWritable(id) || !blockHasFoldableBody(id)) return;
  pushUndo("collapse", [n.page]);
  writeCollapsed(id, !storedFold(id), blockHasPageEmbed(id) || queryOptionFolds(id));
  markDirty(n.page, "save-block");
}

/** Explicitly collapse or expand a block (no-op if it has no foldable body or is
 *  already in the requested state). */
export function setCollapsed(id: string, collapsed: boolean) {
  const n = doc.byId[id];
  if (!n || !blockWritable(id) || !blockHasFoldableBody(id) || storedFold(id) === collapsed) return;
  pushUndo("collapse", [n.page]);
  // A query authored `:collapsed? true` writes `collapsed:: false` explicitly, or the default would fold it again.
  writeCollapsed(id, collapsed, blockHasPageEmbed(id) || queryOptionFolds(id));
  markDirty(n.page, "save-block");
}
