import { EditorSelection } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import type { OutlineScope, PendingEdit } from "../document";
import { editingId, type EditorSelection as CaretSelection } from "../document";
import { isPermittedTabGesture, isTabLikeEvent, rowPosition, selectAtPosition, type EditorNavigationKey, type FoldView, type RowHost, type SheetCellCtx } from "../actions";
import { editorCommandTable } from "./editorCommands";
import { BUILTIN_HIDE, SHEET_CELL_HIDE, type Edit, type HidePolicy } from "../text";
import { cellHost } from "./hosts";
import { cm6ArrowLeave } from "./cm6ArrowLeave";
import { navigateBlockHorizontal, navigateBlockVertical } from "./editorNavigation";
import { deleteEmptyCodeKey, outlineKeyIntent, type KeySplice, type StructuralWriters } from "./keyIntent";

interface StructureContext {
  cell?: SheetCellCtx | null;
  id: string;
  surface: string;
  scope: OutlineScope | null;
  format: "md" | "org";
  current(): boolean;
  composing(): boolean;
  view(): EditorView | undefined;
  capture: boolean;
  /** The formatting edit path (`cm6Formatting`). */
  edit(edit: Edit): void;
  closeCompletion(): void;
  commit(text: string): void;
  /** The write `commit(text)` would make, decided but not made. */
  stage(text: string): PendingEdit;
  /** Taking `from..to` out of the editor and the block, decided but not made. */
  deleteSelection(v: EditorView, from: number, to: number): PendingEdit;
  /** Visible-source body start, or null in source mode. O(1). */
  code(): number | null;
  calc(): boolean;
  annotation(): boolean;
  /** The editor's text holds the block's LOGBOOK ("Edit clock entries"). */
  logbook: boolean;
  /** The policy that made the editor's text. */
  hide(): HidePolicy;
  viewPrev(): string | null;
  viewNext(): string | null;
  embedExit: { hostBlockId: string; hostSurface: string; firstRoot(): string | undefined; rowHost?(id: string): RowHost | null } | null;
  collapse: FoldView | null;
  /** The writers this editor's deleting keys may call (`structuralWriters`). */
  writers: StructuralWriters;
}

/** CM owns text/visual rows; document commands own outline topology and writes.
 * The boundary receives the same occurrence and navigation context as Editor. */
export function cm6Structure(ctx: StructureContext) {
  const editSurface = () => ctx.surface.startsWith("embed:") ? ctx.surface : null;
  const navSurface = () => ctx.surface.startsWith("ref:") || ctx.surface.startsWith("embed:") ? ctx.surface : null;
  // Where this row sits: a whole-block embed's root row stands for its host
  // (D-20261030-EMB), as the textarea's `position()` in Block.tsx.
  const position = () => rowPosition(ctx.embedExit?.rowHost, ctx.id, ctx.scope, ctx.surface);
  const selection = (v: EditorView): CaretSelection => {
    const s = v.state.selection.main;
    return { start: s.from, end: s.to, direction: s.empty ? "none" : s.anchor > s.head ? "backward" : "forward", codeBodyStart: ctx.code() ?? undefined };
  };
  const softNewline = (v: EditorView) => {
    v.dispatch(v.state.replaceSelection("\n"), { scrollIntoView: true, userEvent: "input" });
    return true;
  };
  const atEdge = (v: EditorView, forward: boolean, last = v.state.doc.length) => {
    const s = v.state.selection.main;
    return v.moveToLineBoundary(EditorSelection.cursor(s.head), forward).head === (forward ? last : 0);
  };
  const restore = (v: EditorView, s: CaretSelection) => {
    if (!ctx.current() || !v.dom.isConnected || editingId() !== ctx.id) return;
    const end = Math.min(s.end, v.state.doc.length), start = Math.min(s.start, end);
    v.dispatch({ selection: s.direction === "backward" ? EditorSelection.single(end, start) : EditorSelection.single(start, end) });
    v.focus();
    // A DOM reorder can clear the browser's range before its selectionchange arrives. CM still holds
    // the old range then, so the dispatch above writes nothing, and the late selectionchange would read
    // the cleared range back (whether it comes before or after the next frame). Write the range here.
    const range = v.dom.ownerDocument.getSelection(), main = v.state.selection.main;
    if (!range || !v.hasFocus) return;
    const anchor = v.domAtPos(main.anchor), head = v.domAtPos(main.head);
    if (range.anchorNode !== anchor.node || range.anchorOffset !== anchor.offset
      || range.focusNode !== head.node || range.focusOffset !== head.offset) {
      range.setBaseAndExtent(anchor.node, anchor.offset, head.node, head.offset);
    }
  };
  const spliceKey = (v: EditorView, { from, to, insert, caret }: KeySplice, userEvent: "input" | "delete.backward") =>
    v.dispatch({ changes: { from, to, insert }, selection: { anchor: caret }, userEvent });
  const keyMode = { format: () => ctx.format, calc: ctx.calc, code: () => ctx.code() !== null };
  const keyRow = { id: ctx.id, scope: ctx.scope, rowHost: ctx.embedExit?.rowHost };
  const view = () => ctx.view()!;
  const commands = editorCommandTable({
    ...keyMode, ...keyRow, cell: ctx.cell, surface: ctx.surface, embedExit: ctx.embedExit, collapse: ctx.collapse, capture: ctx.capture,
    current: ctx.current, ready: () => ctx.current() && !!ctx.view()?.dom.isConnected && !ctx.composing(),
    element: () => view().dom, text: () => view().state.doc.toString(), selection: () => selection(view()),
    commit: ctx.commit, edit: ctx.edit, closeCompletion: ctx.closeCompletion,
    splice: edit => spliceKey(view(), edit, "input"), softNewline: () => softNewline(view()),
    atEdge: dir => atEdge(view(), dir > 0),
    restoreMoved: s => { const v = view(); return settled => {
      const active = v.dom.ownerDocument.activeElement;
      // A DOM reorder can clear the browser range while retaining focus. CM's
      // observer reconciles that range on its frame; restore both state and DOM.
      if (settled || active === v.contentDOM || active === v.dom.ownerDocument.body) restore(v, s);
    }; },
  });
  const outlineKeys = (v: EditorView) => ({
    ...keyMode, ...keyRow, surface: editSurface(), navigationSurface: navSurface(),
    hide: () => cellHost().gridNestedBlock(ctx.id, ctx.cell) ? SHEET_CELL_HIDE : ctx.hide(), emptyHide: BUILTIN_HIDE,
    collapse: ctx.collapse, annotation: ctx.annotation,
    commit: ctx.commit, stage: ctx.stage, deleteSelection: (from: number, to: number) => ctx.deleteSelection(v, from, to),
    softNewline: () => softNewline(v),
    splice: (edit: KeySplice, action: "input" | "delete.backward") => spliceKey(v, edit, action),
    caret(offset: number, afterMerge?: boolean) {
      if (!afterMerge || ctx.current()) v.dispatch({ selection: { anchor: offset } });
    },
    writers: ctx.writers, checkCalcDraft: true, claimProtectedEdge: true,
  });
  const vertical = (v: EditorView, forward: boolean) => {
    const s = v.state.selection.main;
    if (!s.empty || !atEdge(v, forward, forward ? cellHost().downEnd(ctx.id, ctx.cell, v.state.doc.toString(), s.head) : undefined)) return false;
    const col = s.head - v.moveToLineBoundary(s, false).head;
    return navigateBlockVertical(forward, col, col, {
      id: ctx.id, surface: ctx.surface, navigationSurface: navSurface(), scope: ctx.scope, embedExit: ctx.embedExit,
      viewPrev: ctx.viewPrev, viewNext: ctx.viewNext, text: () => v.state.doc.toString(), commit: ctx.commit,
      editor: () => v.contentDOM, current: editor => ctx.current() && editor === v.contentDOM,
    });
  };
  const keydown = (e: EditorNavigationKey, v: EditorView) => {
    if (!ctx.current()) return false;
    if (isTabLikeEvent(e) && !isPermittedTabGesture(e)) return false;
    const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
    const s = v.state.selection.main;
    // An editor open for its clock entries joins no blocks: the key at that edge is used up.
    if (ctx.logbook && plain && s.empty && (e.key === "Backspace" && s.head === 0 || e.key === "Delete" && s.head === v.state.doc.length)) return true;
    if (e.key === "Enter" || e.key === "Backspace" || e.key === "Delete") {
      const read = () => ({ raw: v.state.doc.toString(), start: s.from, end: s.to });
      if (e.key === "Backspace" && plain && s.empty && v.state.doc.length === 0 && !ctx.annotation()
        && deleteEmptyCodeKey(e, () => "", { id: ctx.id, scope: ctx.scope ?? null, surface: editSurface(), code: keyMode.code })) return true;
      return outlineKeyIntent(e, read, outlineKeys(v));
    }
    if (plain && e.key === "Escape") { selectAtPosition(position()); return true; }
    if (plain && !e.shiftKey && s.empty) {
      const leave = cm6ArrowLeave(e.key, v);
      if (leave && navigateBlockHorizontal(leave, ctx.viewPrev, ctx.viewNext, navSurface())) return true;
      if (e.key === "ArrowUp" || e.key === "ArrowDown") return vertical(v, e.key === "ArrowDown");
    }
    return false;
  };
  return { commands, keydown };
}
