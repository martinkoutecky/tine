// Edit-mode caret moves in a grid (GH #874): one routing module for both block editors
// (CM6 and the textarea), so the two never drift. Table title cells and board cards keep
// today's sheet keys; only cells of a `tine.view:: grid` edit like an outline.
import { batch } from "solid-js";
import { blockIsGridView, blockIsOpaqueSheetView, deleteBlock, formatForBlock, node, splitBlock, type OutlineScope, editingId, editingOwner, startEditing, takeCaretFor, type CaretPos } from "../document";
import { cellOwner, copyIn, folded, isPermittedTabGesture, sheetSurfaceKey, type SheetCellCtx } from "../actions";
import { registerCellHost, type SheetKeyCtx } from "../editor";
import { HIDE_ALL, SHEET_CELL_HIDE, splitProps } from "../text";
import { canConvertPipeTableToGrid, convertPipeTableToGrid } from "./conversions";
import { gridEntry, gridNeighbour, type GridMove, type GridTarget } from "./gridNeighbour";
import { appendSheetCellChild, structuralSheetPasteNode, wrapCompactGridCell } from "./mutations";
import { sheetFaceGridId, sheetOutlineNeighbor } from "./outlineNavigation";
import { cellBlockId, moveCellAfterEdit, selectCellAfterEdit, selectTopRowSeamAfterEdit, setCellSel } from "./selection";

/** True for a cell of a grid view, the only sheet surface that edits like an outline. */
export function editsLikeOutline(cell: SheetCellCtx): boolean {
  return blockIsGridView(cell.gridId);
}

/** Opens the editor at a resolved target: a grid cell (selected, then edited) or an outline block. */
export function openGridTarget(target: GridTarget, surfaceId?: string): void {
  const caret: CaretPos = target.caret === "start" ? 0 : target.caret === "end" ? Number.MAX_SAFE_INTEGER : target.caret;
  if (target.cell) {
    // Selecting first mounts a cell outside the grid's render window (visibility hook)
    // and keeps the cell selection on the edited cell, as a click does.
    setCellSel(target.cell);
    startEditing(target.blockId, caret, cellOwner(target.cell));
  } else {
    startEditing(target.blockId, caret, null, surfaceId ?? null);
  }
}

/**
 * Moves the caret from `blockId` (edited in grid cell `cell`) in reading order. The caller
 * has already committed the editor's text. Returns false when the move has nowhere to go;
 * the key is then still the grid's (the caret stays put).
 */
export function moveInGridEdit(blockId: string, cell: SheetCellCtx, move: GridMove, col = 0): boolean {
  const target = gridNeighbour(blockId, cell, move, col);
  if (!target) return false;
  openGridTarget(target, cell.surfaceId);
  return true;
}

/** A cell's child outline is a complete selection/merge scope, excluding the fixed cell text. */
export function gridOutlineScope(cell: SheetCellCtx): OutlineScope {
  return { get roots() { return [...(node(cellBlockId(cell) ?? "")?.children ?? [])]; }, forceExpandedRoot: cellBlockId(cell) ?? undefined };
}

const structureCommands = new Set([
  "editor/comment", "editor/indent", "editor/outdent", "editor/move-block-up", "editor/move-block-down",
  "editor/select-block-up", "editor/select-block-down", "editor/select-all", "editor/new-sibling-after-subtree",
]);

/** Bounds the outline verbs before either editor dispatches them. */
export function gridBlocksCommand(id: string, cell: SheetCellCtx, command: string): boolean {
  if (!editsLikeOutline(cell)) return structureCommands.has(command);
  const host = cellBlockId(cell);
  if (id === host) return structureCommands.has(command);
  if (command === "editor/move-block-up" || command === "editor/move-block-down") {
    // The outline mover can cross a child-list edge into a parent's sibling.
    // At the cell's own child-list boundary that would move into another cell.
    if (node(id)?.parent !== host) return false;
    const siblings = node(host!)?.children ?? [];
    return command.endsWith("up") ? siblings[0] === id : siblings.at(-1) === id;
  }
  return false;
}

/** Document outline commands publish their focus with ordinary outline ownership.
 * Reattach that focus to this cell in the same reactive batch, before either editor
 * remounts. Selection commands end editing and retain their cell-bounded scope. */
export function runGridOutline<T>(cell: SheetCellCtx | null | undefined, action: () => T): T {
  if (!cell || !editsLikeOutline(cell)) return action();
  return batch(() => {
    const result = action();
    const id = editingId();
    if (id && editingOwner() === null) {
      let parent: string | null = id;
      const host = cellBlockId(cell);
      while (parent && parent !== host) parent = node(parent)?.parent ?? null;
      if (parent === host) {
        const caret = takeCaretFor(id) ?? 0;
        setCellSel(cell);
        startEditing(id, caret, cellOwner(cell));
      }
    }
    return result;
  });
}

export function gridNestedBlock(id: string, cell: SheetCellCtx | null | undefined): boolean {
  return !!cell && editsLikeOutline(cell) && id !== cellBlockId(cell);
}

/** Removes the cell block's first child when it is empty (whitespace-only text, no children),
 * then runs `after`, as one undo unit (as the grid Enter). `host`'s own text is never written.
 * A cell that hosts a grid, table or board renders its children as that sheet's rows, not as
 * its outline (the sheet-view answer the renderer uses), so none of them is removed.
 * Deciding reads `host` and its first child only. */
function removeEmptyFirstChild(host: string, after?: () => void): void {
  if (blockIsOpaqueSheetView(host)) return;
  const k = node(host).children[0];
  const child = k ? node(k) : undefined;
  if (!child || child.raw.trim() !== "" || child.children.length) return;
  batch(() => {
    if (deleteBlock(k)) after?.();
  });
}

/** Shared grid key policy. Editors supply their own visual-edge measurements;
 * unhandled keys continue through the ordinary outline editor, within its cell scope. */
export function gridEditKey(e: KeyboardEvent, ctx: {
  id: string; cell: SheetCellCtx; command: string | null; raw: string; start: number; end: number;
  commit(raw: string): void; softNewline(): void; edge: GridMove | null; col: number;
  literal(): boolean; splitTail(afterApply?: () => boolean): unknown;
}): boolean {
  const { id, cell, command, raw, start, end, commit } = ctx;
  const host = cellBlockId(cell), nested = id !== host;
  const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
  if (plain && e.key === "Escape") {
    commit(raw);
    selectCellAfterEdit(cell);
    return true;
  }
  if (isPermittedTabGesture(e) && !nested) {
    commit(raw);
    moveInGridEdit(id, cell, e.shiftKey ? "tab-back" : "tab-forward");
    return true;
  }
  if (!nested && e.key === "Enter" && !e.ctrlKey && !e.metaKey) {
    if (e.shiftKey || ctx.literal()) { ctx.softNewline(); return true; }
    // Alt+Enter is an alias. The compact-grid wrapper keeps its rows intact;
    // the new text child precedes that hosted grid, as it does any other child.
    batch(() => ctx.splitTail(blockIsGridView(id) ? () => wrapCompactGridCell(id, true) !== null : undefined));
    return true;
  }
  if (plain && start === end) {
    if (e.key === "Backspace" && start === 0 && !nested) return true;
    // The cell text and its first child never merge. An empty first child goes:
    // Backspace at its start, or Delete at the end of the cell text.
    if (e.key === "Backspace" && start === 0 && node(id)?.parent === host && node(host!)?.children[0] === id) {
      // A non-blank buffer composes to a non-blank raw: refuse without writing.
      if (raw.trim() !== "") return true;
      commit(raw);
      removeEmptyFirstChild(host!, () => openGridTarget({ blockId: host!, cell, caret: "end" }));
      return true;
    }
    if (e.key === "Delete" && end === raw.length && !nested) {
      if (!folded(copyIn(null, id))) removeEmptyFirstChild(id);
      return true;
    }
    if (!e.shiftKey && ctx.edge) {
      commit(raw);
      moveInGridEdit(id, cell, ctx.edge, ctx.col);
      return true;
    }
  }
  return !!command && gridBlocksCommand(id, cell, command);
}

/** Caret-only outline entry; block selection continues to see an opaque grid. */
export function enterGridEdit(gridId: string, surfaceId: string): boolean {
  const target = gridEntry(gridId, "above", 0, surfaceId);
  if (!target) return false;
  openGridTarget(target, surfaceId);
  return true;
}

function sheetCellKey(e: KeyboardEvent, ctx: SheetKeyCtx): boolean {
  const { id, cell, start, end, commit, read: raw } = ctx;
  if (ctx.grid) {
    const edge = ctx.edge();
    return gridEditKey(e, { id, cell, command: ctx.command, raw: raw(), start, end, commit, softNewline: ctx.softNewline,
      literal: () => ctx.literal(raw()),
      splitTail: (afterApply) => splitBlock(id, start, false, false, null, ctx.hide(), ctx.deleteSelection(start, end), undefined, "tail_to_first_child", undefined, afterApply),
      edge: edge?.move ?? null, col: edge?.col ?? 0 });
  }
  const open = (key: string, offset: number) => startEditing(key, offset, cellOwner(cell));
  if (e.key === "Enter" && e.altKey && !e.ctrlKey && !e.metaKey) {
    e.preventDefault();
    commit(raw());
    const child = appendSheetCellChild(cellBlockId(cell) ?? id);
    if (child) open(child, 0);
    return true;
  }
  if (isPermittedTabGesture(e)) {
    e.preventDefault(); commit(raw()); moveCellAfterEdit(cell, e.shiftKey ? "tab-back" : "tab-forward"); return true;
  }
  if (e.ctrlKey || e.metaKey || e.altKey) return false;
  if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); commit(raw()); selectCellAfterEdit(cell); return true; }
  if (e.key === "Escape") { e.preventDefault(); ctx.cancel(); selectCellAfterEdit(cell); return true; }
  if (e.key === "Backspace" && start === 0 && end === 0) return true;
  if (e.shiftKey || start !== end) return false;
  const edge = ctx.edge();
  if (!edge) return false;
  e.preventDefault();
  const { move } = edge;
  if (move === "left" || move === "right") {
    commit(raw()); moveCellAfterEdit(cell, e.key === "ArrowLeft" ? "left" : "right"); return true;
  }
  const nextGrid = move === "down" ? sheetFaceGridId(id) : null;
  commit(raw());
  if (nextGrid) selectTopRowSeamAfterEdit(nextGrid, 0, sheetSurfaceKey(cell.gridId, cell.surfaceId));
  else {
    const host = cellBlockId(cell);
    const next = host && (move === "down" || id !== host) ? sheetOutlineNeighbor(id, host, move === "up" ? -1 : 1) : null;
    if (next) open(next, move === "up" ? splitProps(node(next)?.raw ?? "", SHEET_CELL_HIDE).visible.length : 0);
    else moveCellAfterEdit(cell, move);
  }
  return true;
}

/** Property lines below a sheet's title are not on the way down: ArrowDown enters the sheet, or moves on in it,
 *  as from a block without them. A collapsed grid has nowhere to go, so its lines stay reachable. */
function downEnd(id: string, cell: SheetCellCtx | null | undefined, text: string, caret: number): number {
  const title = !!cell && id === cellBlockId(cell) || blockIsGridView(id) && !(node(id) && folded(copyIn(null, id)));
  const end = text.indexOf("\n", caret);
  return title && end >= 0 && splitProps(text, HIDE_ALL, formatForBlock(id)).visible === text.slice(0, end)
    ? end : text.length;
}

registerCellHost({
  editsLikeOutline, gridBlocksCommand, gridNestedBlock, gridOutlineScope, runGridOutline, structuralSheetPasteNode, downEnd,
  tableToGrid: (id) => canConvertPipeTableToGrid(id) ? () => { convertPipeTableToGrid(id); } : null,
  enterGridFromOutline: (id, side, col, surface, nav, commit) => {
    const entry = gridEntry(id, side, col, surface);
    if (!entry) return false;
    commit(); openGridTarget(entry, nav); return true;
  },
  sheetKey: sheetCellKey,
});
