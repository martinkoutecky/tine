import { builtin_macro } from "../../interface/wasm/lsdoc_wasm.js";
import { embedPageTarget } from "../../embedTarget";
import { fileFold } from "../../modeHooks";
import { graphConfig, graphEpoch } from "../../graphSession";
import { msg, type Msg } from "../../i18n";
import { blockWritable, pageWritable, writeFoldBatch } from "./properties";
import { doc, editPages, loadedHolders, formatForBlock, setDoc, freshId, loadedPage, type SlotName } from "../model";

import { applyMarkerTransition } from "../../logbook";
import { sidebar } from "../sidebar";
import { newMarks } from "../convert";
import { captureRawSteps, pushRawUndo, undo, undoTopTag, withUndoUnit } from "../history";
import { markDirty, noteTitleIdentityIntent } from "../host/wiring";
import { applyOutlineChange, commitOutlineChange, markOutlineDirty, noteOutlineRefusal, outlineChange, type OutlineChange, type OutlineHostRule, type OutlinePlace } from "../kernel";
import { type OutlineNode, fitsUnderDepthCap, BUILTIN_HIDE, hideKeys, isPropertiesOnly, readPropertyValue, splitProps, visibleOffsetToRawByte, type HidePolicy, queryMacroExtent, shownBody } from "../../text";
import { captureEditIntent, admitEditing, editingId, admitExit, type EditorSelection } from "../editorController";
import { batch } from "solid-js";
import { isBlockMoving, setBlockMoving } from "./moves";
import { depthOf, nextVisible, prevVisible, OutlineScope } from "../tree";
import { authoredBlockId, existingBlockId } from "./identity";
import { captureReferenceChangeCount, pushReferenceChangeNotice, pushToast } from "../../toasts";
import { parserReady, removalRefs, soleBlockMacro } from "../../text/parse";
import { outlineIdentityClaims, type PasteIdLookup } from "./paste";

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
  // One rule with `tine delete` (tine_outline::outline::removal_refs): a reference removed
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


/** Supply graph identity context; insertion and duplicate handling live in Rust. `edited` names a block
 *  whose text a same-gesture edit is about to write (see `PendingEdit`): the kernel reads that text. */
function importedOutlineChange(anchor: string, nodes: OutlineNode[], place: OutlinePlace, host: OutlineHostRule, lookup?: PasteIdLookup, edited?: { id: string; raw: string }) {
  const ids = lookup?.asked ?? outlineIdentityClaims(nodes, formatForBlock(anchor));
  const live_ids = [...(lookup?.held ?? []), ...loadedHolders(ids)];
  return outlineChange({ verb: "insert_outline", place, blocks: nodes, live_ids, host }, [doc.byId[anchor].page], edited);
}

type SetRawOptions = { timetracking?: boolean; markerBaseline?: string; step?: Parameters<typeof pushRawUndo>[2] };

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
        graphConfig().enable_timetracking,
        graphConfig().logbook_with_second_support,
      );
}

/** An edit to a block's text that the editor has decided on but not written:
 *  `raw` is the block's raw once `write` has run. A structural gesture that
 *  edits the text it acts on (Enter over a selection, the multiline exit's
 *  trim of a trailing blank line) computes the kernel's answer from `raw` and
 *  calls `write` only when the kernel answers, so a refused gesture leaves the
 *  editor and the document as they were. */
export interface PendingEdit { raw: string; editorText?: string; write(): void }

// Foreground reads yield to input within the current edit. Written opens
// additionally yield to a new edit intent, including a refused one.
let typingRevision = 0;
export function captureTyping(scope: "typing" | "intent" = "typing") {
  const revision = typingRevision;
  const intent = scope === "intent" ? captureEditIntent() : undefined;
  return () => revision === typingRevision && (!intent || intent());
}

/** Undefined outside the edit, null for a live editor with no authored address. */
export function editingAddress(id: string): string | null | undefined {
  return id === editingId() ? authoredBlockId(id) : undefined;
}

export function setRaw(id: string, raw: string, opts?: SetRawOptions) {
  if (!blockWritable(id)) return;
  const prev = doc.byId[id].raw;
  const page = loadedPage(doc.byId[id].page);
  if (page?.kind === "page" && page.roots[0] === id
      && (doc.byId[id].originatedFromPageHeader || (!page.preBlock && isPropertiesOnly(prev)))
      && readPropertyValue(prev, "title") !== readPropertyValue(raw, "title")) {
    noteTitleIdentityIntent(page.name);
  }
  const next = rawToWrite(id, raw, opts);
  if (next !== prev && editingId() === id) typingRevision++;
  pushRawUndo(id, prev, opts?.step);
  setDoc("byId", id, "raw", next);
  markDirty(doc.byId[id].page, "save-block");
}

/** Begins an edit of `id` that the returned function cancels: the text of now is back, and Undo no longer knows the edit. */
export function beginCancelableEdit(id: string): () => void {
  const { raw } = doc.byId[id], dropSteps = captureRawSteps(id);
  return () => {
    if (!blockWritable(id)) return;
    const step = dropSteps() ? "none" : "typing";
    if (doc.byId[id].raw !== raw) setRaw(id, raw, { timetracking: false, step });
  };
}

export function insertEmptyChildBlock(parentId: string, at: number): string | null {
  const parent = doc.byId[parentId];
  if (!parent || !blockWritable(parentId) || at < 0 || at > parent.children.length) return null;
  const change = outlineChange({ verb: "insert_empty_child", parent: parentId, at }, [parent.page]);
  if ("refused" in change) {
    if (change.refused === "depth_cap") pushToast(msg("blocks-outline-is-too-deep-to-insert-a-child"), "error");
    return null;
  }
  commitOutlineChange(change, `insert-child:${parentId}`, [parent.page]);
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

/** Reorder or redistribute the existing children of the listed parents. */
export function replaceChildOrders(nextByParent: Record<string, readonly string[]>): boolean {
  const orders = Object.entries(nextByParent);
  if (!orders.length) return false;
  const pages = orders.flatMap(([parentId]) => (doc.byId[parentId] ? [doc.byId[parentId].page] : []));
  const change = outlineChange({ verb: "replace_child_orders", orders }, pages);
  if ("refused" in change) {
    if (change.refused === "depth_cap") pushToast(msg("blocks-outline-is-too-deep-to-move"), "error");
    return false;
  }
  commitOutlineChange(change, "replace-child-orders");
  return true;
}

/** Append parsed outline blocks as children of `parentId`; null means empty,
 *  read-only, missing parent, over-depth or kernel refusal. Shared by editor and sheet paste. */
export function insertOutlineChildren(parentId: string, nodes: OutlineNode[]): string | null {
  return insertedBlock(insertOutlineWithEdit(parentId, nodes, null, "paste-children", "children"));
}

/** Enter: split the block at `offset`, a caret in the editor's visible text
 *  (under the editor's hide policy). The kernel's `split` owns the rule
 *  (outline::split): hidden props stay with the original block, a split at the
 *  head inserts an empty block before it, and GH #361's line boundary becomes the
 *  block separator. Returns false when the outline cap refuses a child.
 *
 *  `pending` is an edit to this block's text that belongs to the same gesture
 *  (the selection Enter deletes, in both editors: OG 6e7afa8eb editor.cljs
 *  `compute-fst-snd-block-text`). The kernel splits the text `pending` leaves;
 *  `pending.write` runs once the kernel has answered, in the same undo unit as
 *  the patch. A refusal or a parser failure writes nothing. The live text can
 *  still show hidden rows or display properties in their authored order.
 *  `occurrenceCollapsed` carries the active embed's fold. The grid moves the
 *  tail to a plain first child through the same cut. */
export function splitBlock(
  id: string,
  offset: number,
  forceChild: boolean = false,
  keepStartInScope: boolean = false,
  editingSurface: string | null = null,
  hiddenProperties: HidePolicy = BUILTIN_HIDE,
  pending?: PendingEdit,
  occurrenceCollapsed?: boolean,
  intent?: "tail_to_first_child",
  editorText?: string,
  afterApplyInUnit?: () => boolean,
) {
  const node = doc.byId[id];
  if (!node || !blockWritable(id)) return;
  const raw = pending?.raw ?? node.raw, format = formatForBlock(id);
  const draft = pending?.editorText ?? editorText;
  const live = draft !== undefined && draft !== splitProps(raw, hiddenProperties, format).visible ? draft : undefined;
  const change = outlineChange({
    verb: "split",
    key: id,
    raw_offset: visibleOffsetToRawByte(live ?? raw, offset, live === undefined ? hiddenProperties : hideKeys([]), format),
    force_child: forceChild,
    children_visible: node.children.length > 0 && !(occurrenceCollapsed ?? fileFold.drawn(id, node.collapsed)),
    keep_start_in_scope: keepStartInScope, intent, editor_text: live,
  }, [node.page], pending && { id, raw: pending.raw }, hiddenProperties);
  if ("refused" in change) {
    if (change.refused !== "depth_cap") return;
    pushToast(msg("blocks-outline-is-too-deep-to-insert-a-child"), "error");
    return false;
  }
  // With `pending` the gesture is one undo unit: one Undo restores the selected text and the single block.
  const enter = change.focus && admitEditing(change.focus.key, change.focus.editorOffset ?? 0, editingSurface, "enter-split");
  if (change.focus && !enter) return false;
  let unitOk = true;
  commitOutlineChange(
    change, "split", [node.page], undefined, enter ?? undefined, undefined,
    pending && (() => pending.write()),
    afterApplyInUnit && (() => (unitOk = afterApplyInUnit())),
  );
  if (!unitOk) return false;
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
  reparentEditingBlock(change, "indent", pageName, admitEditing(editId, caretOffset, editingSurface));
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
function reparentEditingBlock(change: OutlineChange, tag: string, pageName: string, handoff?: () => void): void {
  if (!handoff) return;
  let ownsMove = false;
  try {
    commitOutlineChange(change, tag, [pageName], undefined, undefined, (apply) => {
      ownsMove = !isBlockMoving();
      if (ownsMove) setBlockMoving(true, change.pages[0].name);
      batch(() => { apply(); handoff(); });
    });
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
  const change = outlineChange({ verb: "outdent", keys: [id], logical: graphConfig().logical_outdenting }, [node.page]);
  if ("refused" in change) return;
  reparentEditingBlock(change, "outdent", node.page, admitEditing(editId, caretOffset, editingSurface));
}

/** Backspace at offset 0: merge into the previous visible block (same page). */
export function mergeWithPrev(
  id: string,
  scope: OutlineScope | null = null,
  editingSurface: string | null = null,
): boolean {
  if (!blockWritable(id)) return false;
  const prev = prevVisible(id, scope, "merge");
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
  const next = nextVisible(id, scope, "merge");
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
  const enter = change.focus && admitEditing(change.focus.key, change.focus.editorOffset ?? 0, editingSurface);
  if (change.focus && !enter) return false;
  commitOutlineChange(change, notice.tag, [pageName], undefined, enter ?? undefined);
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
 *  through here. The kernel can reuse an empty host when the gesture allows it and sees `edit.raw` before anything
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
  place: "before" | "after" | "children",
  hostRule: OutlineHostRule = "keep",
  lookup?: PasteIdLookup,
): EditedInsert {
  const host = doc.byId[id];
  // Read-only gate at the choke point: file drops (and any future caller) must not mutate a page the
  // round-trip self-check marked read-only (Phase-6 review finding, validated).
  if (!nodes.length || !host || !blockWritable(id)) return { refused: "refused" };
  if (!fitsUnderDepthCap(depthOf(id) + (place === "children" ? 1 : 0), nodes)) return { refused: "too_deep" };
  const at: OutlinePlace = place === "children" ? { at: "last_child", key: id } : { at: place === "after" ? "after" : "before", key: id };
  const change = importedOutlineChange(id, nodes, at, hostRule, lookup, edit ? { id, raw: edit.raw } : undefined);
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

/** An editor gesture's outline with its text edit: a template completed from the slash menu or a
 *  multi-line paste. The outline goes in as the block's last children when `children`, else in place of
 *  a block the edit leaves empty and childless (OG 6e7afa8eb `insert-blocks!` `replace-empty-target?`,
 *  for both gestures), else after it. `hide` is the editor's hide policy: the block is empty when its
 *  edited text shows nothing under it. Without one only a blank text is, so a template keeps a block that
 *  holds hidden properties (an `id::` another block references) and goes after it. A refusal the user has
 *  not been told about shows `tooDeep` or `refused` as the one error toast. Returns the block to focus,
 *  or null when nothing changed. Cost: `insertOutlineWithEdit`'s. */
export function insertEditorOutline(
  id: string,
  nodes: OutlineNode[],
  edit: PendingEdit,
  tag: string,
  opts: { children?: boolean; hide?: HidePolicy; lookup?: PasteIdLookup; tooDeep: Msg; refused: Msg },
): string | null {
  const result = insertOutlineWithEdit(id, nodes, edit, tag, opts.children ? "children" : "after", opts.hide ? "if_empty" : "if_blank", opts.lookup);
  if ("inserted" in result) return result.inserted;
  if (result.refused !== "told") pushToast(result.refused === "too_deep" ? opts.tooDeep : opts.refused, "error");
  return null;
}

export function removalExit(change: OutlineChange, reason: "delete-selection" | "delete-block") {
  const active = editingId();
  return active && change.pages.some(page => page.deleted.includes(active)) ? admitExit(reason) : () => {};
}

/** Commits a deletion: closes the sidebar cards of every block it removes, then
 *  leaves the editor it held. The one place that says which cards a deletion closes. */
export function commitRemoval(change: OutlineChange, tag: string, pages: string[], exit: () => void): void {
  const removed = new Set<string>();
  for (const patch of change.pages) for (const key of patch.deleted) {
    removed.add(key);
    const durable = existingBlockId(doc.byId[key].raw, formatForBlock(key));
    if (durable) removed.add(durable);
  }
  commitOutlineChange(change, tag, pages, undefined, () => {
    sidebar?.removeBlocks(removed);
    exit();
  });
}

/** Remove a block and its subtree (outline::delete). Returns false when refused. */
export function deleteBlock(id: string): boolean {
  if (!blockWritable(id)) return false;
  const pageName = doc.byId[id].page;
  const change = outlineChange({ verb: "delete", keys: [id] }, [pageName]);
  if ("refused" in change) return false;
  const exit = removalExit(change, "delete-block");
  if (!exit) return false;
  const notice = prepareReferenceChangeNotice([id], true);
  commitRemoval(change, notice.tag, [pageName], exit);
  notice.show();
  return true;
}

/** The one seeder of an empty page's first block: the phantom empty bullet of a
 *  page with no body (a file with none, a page with no file, a page emptied of its
 *  last block by an explicit "Delete block", which bypasses the Backspace
 *  last-block guard), which would otherwise have nothing to type into. An editable
 *  blank root that is deliberately NOT marked dirty, so — like a brand-new day — it
 *  shows a bullet to write in but only persists to disk once the user actually
 *  types (the edit path marks it dirty then); saving it untouched writes no body
 *  ({@link lonePlaceholder}). Returns the new id, or null if the page is missing,
 *  read-only, or already non-empty. */
export function ensureEmptyBlock(pageName: SlotName, opts: { afterProperties?: boolean } = {}): string | null {
  const page = loadedPage(pageName);
  if (!page || !pageWritable(pageName)) return null;
  const onlyPropertyRoot =
    opts.afterProperties === true &&
    page.format === "md" &&
    page.roots.length === 1 &&
    isPropertiesOnly(doc.byId[page.roots[0]]?.raw ?? "");
  if (page.roots.length && !onlyPropertyRoot) return null;
  const id = freshId();
  editPages([pageName], (s) => {
    s.byId[id] = { id, raw: "", collapsed: false, parent: null, page: pageName, children: [], ...newMarks() };
    s.pages[s.pages.findIndex((p) => p.name === pageName)].roots.push(id);
  });
  return id;
}


/** Page-embed bodies share the host's ordinary, persisted outline fold. */
export function blockHasPageEmbed(id: string): boolean {
  const n = doc.byId[id];
  if (!n) return false;
  const macro = soleBlockMacro(n.raw, formatForBlock(id));
  return !!macro && builtin_macro(macro.name) === "embed" && embedPageTarget(macro.args.join(", ")) !== null;
}

/** A block whose body folds with its outline bullet even without children: a
 *  page embed, or a block holding a query (OG editor.cljs `collapsable?`: a
 *  block with a query macro is collapsable, and query.cljs `custom-query*`
 *  hides the results of a collapsed block; GH #619 c6). */
export function blockHasFoldableBody(id: string): boolean {
  const n = doc.byId[id];
  if (!n) return false;
  return n.children.length > 0 || blockHasPageEmbed(id) || blockHasQueryBody(id) || shownBody(n.raw, formatForBlock(id)).title !== null;
}

/** A query host, `{{query}}` or `#+BEGIN_QUERY`: its results are the body a fold hides (OG `custom-query*`). */
export function blockHasQueryBody(id: string): boolean {
  const n = doc.byId[id];
  if (!n || !parserReady()) return false;
  return n.raw.includes("{{") && queryMacroExtent(n.raw) !== null || shownBody(n.raw, formatForBlock(id)).queryContainer !== null;
}

/** Explicitly collapse or expand a block (no-op if it has no foldable body or is
 *  already in the requested state). */
export function setCollapsed(id: string, collapsed: boolean) {
  if (blockHasFoldableBody(id)) writeFoldBatch([id], collapsed, "collapse");
}
