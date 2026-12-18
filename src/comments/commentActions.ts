// Creating a margin comment (vision §3.7): Ctrl/Cmd+R in the block editor, or
// the palette's "Comment on selection". A comment is an ordinary child block
// appended after the parent's existing children (thread order = document order),
// written through the document door's own child insert and raw setter as one
// undo step: no new write path.

import { batch } from "solid-js";
import { blockWritable, deleteBlock, formatForBlock, insertEmptyChildBlock, node as docNode, setRaw, setBlockProperty, threadRootOf, withUndoUnit, type Node } from "../document";
import { editingId, endEdit, startEditing } from "../editorController";
import { focusedEditorCommandBridge } from "../editorCommandBridge";
import { graphScopedSignal, refuseStaleWrite } from "../binding";
import { anchorQuote, commentRaw, replyRaw, normalizeQuoteText, quoteSelectorFor, quoteSelectorOf, stampCommentDate, COMMENT_RESOLVED_KEY, type QuoteSelector } from "./comments";
import { locateRenderedSelection, type LocatedRenderedSelection } from "../render";
import { facetsOf } from "../render/facets";
import { splitProps, BUILTIN_HIDE } from "../text";
import { pushToast } from "../toasts";
import { msg, t } from "../i18n";
import { revealCommentMargin, hasPendingReplyDraft } from "./commentMargin";
import { commentAuthorName } from "./commentIdentity";
import { runWithCommentName } from "./commentNamePrompt";
import { selectionOf } from "../windowRealm";
import { cellOwner, cellSel, copyIn, setFolds } from "../actions";
import { editsLikeOutline, setCellSel, type SheetCellCtx } from "../sheet";
import type { Format } from "../types";
import { lastCommentOnPassage } from "./commentGroups";
import { focusCommentReply } from "./commentReplyFocus";
import { threadResolved } from "./commentResolution";

/** Fold the passage's thread roots in one existing document transaction. */
export function collapseComments(id: string): void {
  const parent = docNode(id);
  if (parent) setFolds(parent.children.filter(child => threadRootOf(child) === child).map(child => copyIn(null, child)), true, "collapse-descendants");
}

/** Resolution belongs to the outermost root and the ordinary property door. */
export function setThreadResolved(commentId: string, resolved: boolean): void {
  const root = threadRootOf(commentId);
  if (!root || !blockWritable(root) || threadResolved(root) === resolved) return;
  if (resolved && hasPendingReplyDraft([root])) { pushToast(msg("comment-margin-draft-pending"), "warn"); return; }
  endEdit("page-navigation");
  if (editingId() !== null) return;
  batch(() => withUndoUnit("comment:resolve", [docNode(root)!.page], () => {
    setBlockProperty(root, COMMENT_RESOLVED_KEY, resolved ? "true" : null);
  }));
}

interface CommentFocus { surface: string | null; cell?: SheetCellCtx | null }

/** Publish structure and quote metadata together before opening the editor. */
function appendQuotedComment(destination: Node, selector: QuoteSelector, format: Format, focus: CommentFocus | undefined, reopen: boolean): string | null {
  return batch(() => {
    const id = withUndoUnit("comment:create", [destination.page], () => {
      const id = insertEmptyChildBlock(destination.id, destination.children.length);
      if (!id) return null;
      setRaw(id, stampCommentDate(commentRaw(selector, format, commentAuthorName()), format), { timetracking: false });
      if (reopen && threadResolved(destination.id)) setBlockProperty(destination.id, COMMENT_RESOLVED_KEY, null);
      return id;
    });
    if (!id) return null;
    revealCommentMargin();
    if (focus) {
      const grid = focus.cell && editsLikeOutline(focus.cell) ? focus.cell : null;
      const owner = grid && cellOwner(grid);
      const selected = grid && cellSel(grid.gridId);
      if (grid && (selected?.kind !== "cell" || cellOwner(selected) !== owner)) setCellSel(grid);
      startEditing(id, 0, owner, focus.surface);
    }
    return id;
  });
}

/** Append the quoted selection, or focus the last reply composer on its passage. */
export function createComment(parentId: string, text: string, start: number, end: number, focus?: CommentFocus): string | null {
  const parent = docNode(parentId);
  if (!parent || !blockWritable(parentId)) return null;
  const format = formatForBlock(parentId);
  const root = threadRootOf(parentId, format);
  const selector = quoteSelectorFor(text, start, end, parent.raw, format);
  if (focus && !root) {
    const last = lastCommentOnPassage(parent, selector, format);
    if (last) return batch(() => {
      endEdit("page-navigation");
      revealCommentMargin();
      focusCommentReply(last, focus.surface, false, true);
      return last;
    });
  }
  return appendQuotedComment(root ? docNode(root)! : parent, selector, format, focus, root !== null);
}

/** Ctrl/Cmd+R in the block editor `ref`: commit its text, then comment on the
 * selection (the whole block when nothing is selected). */
export function commentFromEditor(id: string, ref: Pick<HTMLTextAreaElement, "value" | "selectionStart" | "selectionEnd">, commit: (text: string) => void, surface: string | null, cell?: SheetCellCtx | null): void {
  const { value, selectionStart, selectionEnd } = ref;
  commit(value);
  openSelectedComment({ blockId: id, text: value, start: selectionStart, end: selectionEnd, cell, committed: { raw: docNode(id)?.raw, surface } });
}

/** Explicit New thread preserves the group's passage and appends a separate
 * root through the same document door as every comment creation. */
export function appendThreadForPassage(commentId: string, surface: string | null = null): string | null {
  const comment = docNode(commentId), format = formatForBlock(commentId);
  const selector = comment && quoteSelectorOf(facetsOf(comment.raw, format).properties);
  const parent = comment?.parent ? docNode(comment.parent) : null;
  if (!parent || !selector || !blockWritable(parent.id)) return null;
  const anchor = anchorQuote(parent.raw, selector, format);
  if (anchor.kind !== "range" && anchor.kind !== "whole") return null;
  // New roots obey the same context-to-uniqueness writer as editor selections,
  // including when the source thread is legacy text without context properties.
  const freshSelector = anchor.kind === "range"
    ? quoteSelectorFor(parent.raw, anchor.start, anchor.end, parent.raw, format) : selector;
  const parentRaw = parent.raw;
  const sourceRaw = comment.raw;
  let id: string | null = null;
  runWithCommentName(() => {
    if (docNode(parent.id) !== parent || parent.raw !== parentRaw || docNode(commentId) !== comment || comment.raw !== sourceRaw) return pushToast(msg("comment-block-changed"), "warn");
    id = appendQuotedComment(parent, freshSelector, format, { surface }, false);
  });
  return id;
}

/** A composer draft is local UI state until it has content. Commit the child
 * and its body together through the ordinary document door, in one undo unit. */
export function submitReply(commentId: string, text: string): string | null {
  const comment = docNode(commentId);
  if (!text.trim() || !comment || !blockWritable(commentId)
    || threadRootOf(commentId, formatForBlock(commentId)) === null) return null;
  const root = docNode(threadRootOf(commentId, formatForBlock(commentId))!)!;
  let id: string | null = null;
  batch(() => withUndoUnit("comment:reply", [comment.page], () => {
    id = insertEmptyChildBlock(root.id, root.children.length);
    if (id) {
      const author = commentAuthorName();
      const metadata = author ? replyRaw(formatForBlock(commentId), author) : "";
      setRaw(id, text + stampCommentDate(metadata || "\n", formatForBlock(commentId)), { timetracking: false });
      if (threadResolved(root.id)) setBlockProperty(root.id, COMMENT_RESOLVED_KEY, null);
    }
  }));
  return id;
}

/** Ctrl/Cmd+R in a nonempty reply draft follows the same quoted-child action
 * as the block editor. Persist the draft and quoted child as one undo unit. */
export function commentFromReplyDraft(commentId: string, text: string, start: number, end: number, surface: string | null): string | null {
  const comment = docNode(commentId);
  if (!comment || !text.trim()) return null;
  let reply: string | null = null;
  withUndoUnit("comment:reply", [comment.page], () => {
    reply = submitReply(commentId, text);
    if (reply && !createComment(reply, text, start, end, { surface })) startEditing(reply, start, null, surface);
  });
  return reply;
}

/** The document door removes the complete subtree and owns its single undo
 * step. End an editor within that subtree before its nodes disappear. */
export function deleteComment(commentId: string): void {
  if (!blockWritable(commentId)) return;
  if (threadRootOf(commentId, formatForBlock(commentId)) === null) return;
  for (let id = editingId(); id !== null; id = docNode(id)?.parent ?? null) {
    if (id === commentId) { endEdit("delete-block"); break; }
  }
  deleteBlock(commentId);
}

// The palette closes the editor before its command runs (opening it blurs the
// textarea), so the selection is taken when the palette opens. Graph-scoped: a
// graph switch clears it, and the command refuses a block whose text changed.
interface CommentSelection {
  blockId: string;
  text: string;
  start: number;
  end: number;
  cell?: SheetCellCtx | null;
  committed?: { raw: string | undefined; surface: string | null };
}
const [paletteSelection, setPaletteSelection] = graphScopedSignal<CommentSelection>();
// Whether a selection was remembered at all (names no graph content), so a
// selection that a graph switch cleared is refused rather than reported missing.
let selectionRemembered = false;

/** Called as the switcher or command palette opens. */
export function rememberEditorSelectionForPalette(): void {
  const bridge = focusedEditorCommandBridge();
  const selection = bridge?.textSelection?.();
  selectionRemembered = !!(bridge && selection);
  setPaletteSelection(bridge && selection ? { blockId: bridge.blockId, ...selection, cell: bridge.cell } : null);
}

/** "Comment on selection" from the palette. */
export function commentOnPaletteSelection(): void {
  const remembered = selectionRemembered;
  selectionRemembered = false;
  // Refusal scenario (I-20): the graph was switched while the palette was open,
  // so the remembered block belongs to a graph that is no longer bound.
  if (remembered && paletteSelection() === null) return refuseStaleWrite(t("comment-stale-write-what"));
  const held = paletteSelection();
  setPaletteSelection(null);
  if (held) openSelectedComment(held);
  else pushToast(msg("comment-select-first"), "warn");
}

// --- the right-click route: text selected in a block's rendered view --------
// The block menu (right-click on rendered text) offers "Comment on selection"
// when words of that block are selected. The editor keeps its native text menu
// (cut, copy, paste, spelling), so there Ctrl/Cmd+R and the palette are the routes.

const renderedCells = new WeakMap<Element, () => SheetCellCtx | undefined>();

/** Associate a grid body's rendered selection with its mounted cell. */
export function noteRenderedCommentCell(body: Element, cell: () => SheetCellCtx | undefined): void {
  renderedCells.set(body, cell);
}

/** Keep selected rendered words through the comment name prompt. A block ID
 * restricts capture to the live selection in that block's context menu. */
export function captureRenderedCommentSelection(selection: string | LocatedRenderedSelection | null): CommentSelection | null {
  const target = typeof selection === "string" ? locateRenderedSelection(selectionOf(), { blockId: selection }) : selection;
  if (!target?.hasSelectedText) return null;
  const { blockId, raw, format, start, end } = target;
  const { visible: text } = splitProps(raw, BUILTIN_HIDE, format);
  const body = target.root.parentElement;
  return normalizeQuoteText(text.slice(start, end)) ? { blockId, text, start, end, cell: body ? renderedCells.get(body)?.() : undefined } : null;
}

/** Open a comment only while the captured range still names the source text. */
export function openSelectedComment({ blockId, text, start, end, cell, committed }: CommentSelection): void {
  runWithCommentName(() => {
    const raw = docNode(blockId)?.raw;
    const current = committed ? raw === committed.raw
      : raw !== undefined && splitProps(raw, BUILTIN_HIDE, formatForBlock(blockId)).visible === text;
    if (!current) return pushToast(msg("comment-block-changed"), "warn");
    if (!createComment(blockId, text, start, end, { surface: committed?.surface ?? null, cell })) pushToast(msg("comment-block-cannot-take"), "warn");
  });
}
