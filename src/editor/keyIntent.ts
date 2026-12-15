import { cellOwner, isPermittedTabGesture } from "../actions";
import { listLineAt } from "../render/blockParts";
import {
  bodyNeighbor, bodyScopeOf, deleteBlock, exitMultilineBlock, indentBlock, insertOutlineAfter,
  node, outdentBlock, pageByName, removeOwnNumberedList, setRaw, splitBlock, stopOwnNumberedListOnEmptyEnter,
  type OutlineScope, type PendingEdit,
} from "../document";
import { startEditing, type EditorSelection } from "../editorController";
import { msg } from "../i18n";
import type { SheetCellCtx } from "../sheet";
import {
  gridEditKey, gridNestedBlock, type StructuralWriters, appendSheetCellChild, sheetFaceGridId,
  sheetOutlineNeighbor, cellBlockId, cellSurfaceKey, moveCellAfterEdit, selectCellAfterEdit,
  selectTopRowSeamAfterEdit,
} from "../sheet";
import {
  caretInDisplayMath, caretInFence, caretOnOpeningFence, caretOnPropertyLine, isEditorEmpty,
  isPropertiesOnly, multilineExitTrim, SHEET_CELL_HIDE, splitProps, type HidePolicy,
} from "../text";
import { pushToast } from "../toasts";
import { autoPairing, documentMode, docModeEnterForNewBlock } from "../ui";
import type { CollapseSurfaceApi } from "../render";
import { rowPosition, type RowHost } from "../render/block/embedRowHost";
import { hostFolded } from "../components/macroFold";
import { isAnnotationBlock } from "./annotation";
import { calcSource } from "./calc";
import { codeBodyExitTrim } from "./codeFence";
import { splitBlockInView } from "./splitBlockInView";
import { pairOnBackspace } from "./typingRules";

export type KeySplice = { from: number; to: number; insert: string; caret: number };
type SheetEdge = { move: "left" | "right" | "up" | "down"; col: number };
type KeyBuffer = { raw: string; start: number; end: number };
export type KeyMode = {
  format(): "md" | "org";
  code(): boolean;
  calc(): boolean;
};

const plain = (e: KeyboardEvent) => !e.ctrlKey && !e.metaKey && !e.altKey;

type OutlineRow = {
  id: string;
  scope: OutlineScope | null;
  rowHost?: (id: string) => RowHost | null;
};

type OutlineKeys = KeyMode & OutlineRow & {
  surface: string | null;
  navigationSurface: string | null;
  hide(): HidePolicy;
  emptyHide?: HidePolicy;
  collapse: CollapseSurfaceApi | null;
  annotation(): boolean;
  commit(raw: string): void;
  stage(raw: string): PendingEdit;
  deleteSelection(start: number, end: number): PendingEdit;
  softNewline(): boolean;
  splice(edit: KeySplice, action: "input" | "delete.backward"): void;
  caret(offset: number, afterMerge?: boolean): void;
  writers: StructuralWriters;
  nativeCalcNewline?: boolean;
  checkCalcDraft?: boolean;
  flushDomDraft?: (raw: string) => void;
  claimProtectedEdge?: boolean;
};

/** A navOnly display-list scope never acts as a merge/structural topology. */
function structural(scope: OutlineScope | null | undefined): OutlineScope | null {
  return scope?.navOnly ? null : scope ?? null;
}

/** Empty projected code takes the delete door instead of joining its wrapper. */
export function deleteEmptyCodeKey(e: KeyboardEvent, raw: string, ctx: {
  id: string; scope: OutlineScope | null; surface: string | null; code(): boolean;
}): boolean {
  const { id, surface } = ctx, scope = structural(ctx.scope);
  if (e.key !== "Backspace" || !plain(e) || raw !== "" || !ctx.code()
    || node(id).children.length || bodyScopeOf(id) === undefined) return false;
  e.preventDefault();
  const currentPage = node(id).page;
  const adjacent = [bodyNeighbor(id, -1, scope), bodyNeighbor(id, 1, scope)].find(key => key && node(key)?.page === currentPage);
  if (adjacent) { deleteBlock(id); startEditing(adjacent, 0, null, surface); }
  else setRaw(id, "", { timetracking: false });
  return true;
}

function literalEnterKind(raw: string, start: number, format: "md" | "org", mode: KeyMode) {
  if (mode.calc()) return "calc";
  if (mode.code()) return "code";
  if (caretInFence(raw, start, format)) return "fence";
  if (caretInDisplayMath(raw, start, format)) return "math";
  return caretOnOpeningFence(raw, start, format) ? "opening" : null;
}

function enterOutline({ raw, start, end }: KeyBuffer, ctx: OutlineKeys): boolean {
  const { id, scope, surface } = ctx;
  const collapsed = surface ? hostFolded(ctx.collapse, id) : undefined;
  const host = collapsed && start === end && end === raw.length ? ctx.rowHost?.(id)?.id : undefined;
  if (host || (ctx.annotation() && !(ctx.nativeCalcNewline && ctx.calc()))) {
    if (host) ctx.flushDomDraft?.(raw);
    else ctx.commit(raw);
    const added = insertOutlineAfter(host || id, [{ raw: "", children: [] }]);
    if (added) startEditing(added, 0, null, host ? null : surface);
    return true;
  }
  const format = ctx.format(), literal = literalEnterKind(raw, start, format, ctx);
  const current = node(id), page = pageByName(current.page);
  const properties = page?.format === "md" && page.roots[0] === id && (current.originatedFromPageHeader
    || (!page.preBlock && (isPropertiesOnly(raw) || (raw.endsWith("\n") && isPropertiesOnly(raw.slice(0, -1))))));
  const kind = literal && literal !== "opening" ? literal : properties ? "properties" : null;
  if (kind && start === end) {
    const trimmed = kind === "code" ? codeBodyExitTrim(raw, start) : multilineExitTrim(raw, start, kind, format);
    if (trimmed !== null) {
      // The staged trim and the sibling share one undo unit. A refused insert keeps the text.
      const added = exitMultilineBlock(id, ctx.stage(trimmed));
      if (added) startEditing(added, 0, null, surface);
      return true;
    }
  }
  if (properties && caretOnPropertyLine(raw, start)) return ctx.softNewline();
  if (literal === "calc" && ctx.nativeCalcNewline) return false;
  if (literal) return ctx.softNewline();
  if (stopOwnNumberedListOnEmptyEnter(id, raw)) { ctx.caret(0); return true; }
  const line = ctx.checkCalcDraft && calcSource(raw) !== null ? null : listLineAt(raw, start, format);
  if (line) {
    const marker = /\d/.test(line.marker) ? parseInt(line.marker) + 1 + line.marker.replace(/\d+/, "") : line.marker;
    const insert = "\n" + line.indent + marker + " " + (line.hasCheckbox ? "[ ] " : "");
    ctx.splice({ from: start, to: start, insert, caret: start + insert.length }, "input");
    return true;
  }
  const replacement = start === end ? undefined : ctx.deleteSelection(start, end);
  if (!replacement) ctx.commit(raw);
  splitBlockInView(id, start, scope, ctx.navigationSurface, ctx.hide(), replacement, ctx.collapse, collapsed, raw);
  return true;
}

/** Dispatch the outline verb after engine-specific completion and command handling. */
export function outlineKeyIntent(e: KeyboardEvent, read: () => KeyBuffer, ctx: OutlineKeys): boolean {
  const { key } = e;
  if (!plain(e)) return false;
  if (key === "Enter") {
    const newline = documentMode() && !docModeEnterForNewBlock();
    return e.shiftKey !== newline ? ctx.softNewline() : enterOutline(read(), ctx);
  }
  if (key !== "Backspace" && key !== "Delete") return false;
  const { raw, start, end } = read();
  if (start !== end) return false;
  const back = key === "Backspace", edge = back ? start === 0 : start === raw.length;
  if (!back && !edge) return false;
  if (edge && ctx.annotation()) return false;
  const { id, scope, surface, writers } = ctx;
  const structuralScope = structural(scope);
  const code = ctx.code(), calc = ctx.calc(), format = ctx.format();
  if (back) {
    const pair = pairOnBackspace(raw, start, e, autoPairing());
    if (pair) {
      ctx.splice({ from: 0, to: raw.length, insert: pair.text, caret: pair.start }, "delete.backward");
      return true;
    }
  }
  const rawCalc = ctx.checkCalcDraft && !code && !calc && calcSource(raw) !== null;
  if (back) {
    const line = code || calc || rawCalc ? null : listLineAt(raw, start, format);
    if (line && start === line.lineStart + line.prefixLen) {
      ctx.splice({ from: line.lineStart, to: start, insert: "", caret: line.lineStart }, "delete.backward");
      return true;
    }
  }
  if (!edge) return false;
  if (code || calc || bodyScopeOf(id) === undefined) return !!ctx.claimProtectedEdge;
  if (rawCalc) return false;
  if (back) {
    if (removeOwnNumberedList(id)) { ctx.caret(0); return true; }
    ctx.flushDomDraft?.(raw);
    if (writers.mergeWithPrev(id, structuralScope, surface)) return true;
    const current = node(id), next = bodyNeighbor(id, 1, structuralScope);
    return !!(current && !current.children.length && next && node(next)?.page === current.page
      && isEditorEmpty(current.raw, ctx.emptyHide ?? ctx.hide(), format) && writers.deleteEmptyLeaf(id, next, surface));
  }
  const next = bodyNeighbor(id, 1, structuralScope);
  if (!next) return false;
  const nextRaw = node(next)?.raw ?? "";
  if (isAnnotationBlock(nextRaw, format) || calcSource(nextRaw) !== null) return false;
  ctx.flushDomDraft?.(raw);
  if (!writers.mergeWithNext(id, structuralScope, surface)) return false;
  ctx.caret(start, true);
  return true;
}

/** Tab's indent/outdent command first checks for a nudge of the local list line. */
export function indentKeyIntent(out: boolean, raw: string, selection: EditorSelection, ctx: KeyMode & OutlineRow & {
  cell?: SheetCellCtx | null; surface: string | null;
  commit(raw: string): void;
  splice(edit: KeySplice, action: "input"): void;
}): boolean {
  const format = ctx.format(), start = selection.start;
  const line = ctx.code() || ctx.calc() ? null : listLineAt(raw, start, format);
  if (line && (format === "org" || line.lineStart > 0) && (!out || line.indent.length > 0)) {
    const removed = out ? Math.min(2, line.indent.length) : 0;
    const caret = out ? Math.max(line.lineStart, start - removed) : start + 2;
    ctx.splice({ from: line.lineStart, to: line.lineStart + removed, insert: out ? "" : "  ", caret }, "input");
    return true;
  }
  const { id, scope } = rowPosition(ctx.rowHost, ctx.id, ctx.scope, ctx.surface ?? undefined);
  if (out ? scope?.forceExpandedRoot === node(id)?.parent : !gridNestedBlock(ctx.id, ctx.cell) && !scope?.navOnly && scope?.roots.includes(id)) return true;
  ctx.commit(raw);
  if (out) outdentBlock(id, selection, ctx.surface, ctx.id);
  else if (indentBlock(id, selection, ctx.surface, ctx.id) === false) pushToast(msg("editor-block-outline-is-too-deep-to-indent"), "error");
  return true;
}

/** Decide the cell verb from the editor's visual edge. Grid outlines keep their existing owner. */
export function sheetKeyIntent(e: KeyboardEvent, ctx: KeyBuffer & KeyMode & {
  id: string; cell: SheetCellCtx; grid: boolean; command: string | null;
  commit(raw: string): void; softNewline(): void; cancel(): void;
  hide(): HidePolicy; deleteSelection(start: number, end: number): PendingEdit;
  edge(): SheetEdge | null;
}): boolean {
  const { id, cell, raw, start, end, commit } = ctx;
  if (ctx.grid) {
    const edge = ctx.edge();
    return gridEditKey(e, { id, cell, command: ctx.command, raw, start, end, commit, softNewline: ctx.softNewline,
      literal: () => literalEnterKind(raw, start, ctx.format(), ctx) !== null,
      splitTail: () => splitBlock(id, start, false, false, null, ctx.hide(), ctx.deleteSelection(start, end), undefined, "tail_to_first_child"),
      edge: edge?.move ?? null, col: edge?.col ?? 0 });
  }
  const open = (key: string, offset: number) => startEditing(key, offset, cellOwner(cell));
  if (e.key === "Enter" && e.altKey && !e.ctrlKey && !e.metaKey) {
    e.preventDefault();
    commit(raw);
    const child = appendSheetCellChild(cellBlockId(cell) ?? id);
    if (child) open(child, 0);
    return true;
  }
  if (isPermittedTabGesture(e)) {
    e.preventDefault(); commit(raw); moveCellAfterEdit(cell, e.shiftKey ? "tab-back" : "tab-forward"); return true;
  }
  if (!plain(e)) return false;
  if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); commit(raw); selectCellAfterEdit(cell); return true; }
  if (e.key === "Escape") { e.preventDefault(); ctx.cancel(); selectCellAfterEdit(cell); return true; }
  if (e.key === "Backspace" && start === 0 && end === 0) return true;
  if (e.shiftKey || start !== end) return false;
  const edge = ctx.edge();
  if (!edge) return false;
  e.preventDefault();
  const { move } = edge;
  if (move === "left" || move === "right") {
    commit(raw); moveCellAfterEdit(cell, e.key === "ArrowLeft" ? "left" : "right"); return true;
  }
  const nextGrid = move === "down" ? sheetFaceGridId(id) : null;
  commit(raw);
  if (nextGrid) selectTopRowSeamAfterEdit(nextGrid, 0, cellSurfaceKey(cell.gridId, cell.surfaceId));
  else {
    const host = cellBlockId(cell);
    const next = host && (move === "down" || id !== host) ? sheetOutlineNeighbor(id, host, move === "up" ? -1 : 1) : null;
    if (next) open(next, move === "up" ? splitProps(node(next)?.raw ?? "", SHEET_CELL_HIDE).visible.length : 0);
    else moveCellAfterEdit(cell, move);
  }
  return true;
}
