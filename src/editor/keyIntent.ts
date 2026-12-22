import { copyIn, folded, rowPosition, type FoldView, type RowHost, type SheetCellCtx } from "../actions";
import {
  nextVisible, prevVisible, bodyScopeOf, deleteBlock, exitMultilineBlock, indentBlock, insertOutlineAfter,
  isAnnotationBlock, mergeWithNext, mergeWithPrev, node, onDocumentChange, outdentBlock, loadedPage, prepareEditEntry,
  removeOwnNumberedList, setRaw, stopOwnNumberedListOnEmptyEnter,
  type OutlineScope, type PendingEdit,
} from "../document";
import { startEditing, type EditorSelection } from "../document";
import { msg } from "../i18n";
import { caretInDisplayMath, caretInFence, caretOnOpeningFence, caretOnPropertyLine, isEditorEmpty, isPropertiesOnly, listLineAt, multilineExitTrim, type HidePolicy, calcSource } from "../text";
import { pushToast } from "../toasts";
import { autoPairing, documentMode, docModeEnterForNewBlock } from "../ui";
import { codeBodyExitTrim } from "./codeFence";
import { cellHost } from "./hosts";
import { splitBlockInView } from "./splitBlockInView";
import { pairOnBackspace } from "./typingRules";

/** The outline writers a deleting key at an editor's edge may call. */
export interface StructuralWriters {
  mergeWithPrev: typeof mergeWithPrev;
  mergeWithNext: typeof mergeWithNext;
  /** Deletes the empty leaf `id` and edits `focus` at its start. False when refused. */
  deleteEmptyLeaf(id: string, focus: string, surface: string | null): boolean;
}

const outlineWriters: StructuralWriters = {
  mergeWithPrev,
  mergeWithNext,
  deleteEmptyLeaf(id, focus, surface) {
    let changed = false;
    const stop = onDocumentChange(() => { changed = true; });
    try {
      if (!prepareEditEntry() || changed) return false;
    } finally { stop(); }
    if (!deleteBlock(id)) return false;
    startEditing(focus, 0, null, surface);
    return true;
  },
};
const refusingWriters: StructuralWriters = { mergeWithPrev: () => false, mergeWithNext: () => false, deleteEmptyLeaf: () => false };

export function structuralWriters(ctx: { records: boolean }): StructuralWriters {
  return ctx.records ? refusingWriters : outlineWriters;
}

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
  collapse: FoldView | null;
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

/** Empty projected code takes the delete door instead of joining its wrapper. */
export function deleteEmptyCodeKey(e: KeyboardEvent, read: () => string, ctx: {
  id: string; scope: OutlineScope | null; surface: string | null; code(): boolean;
}): boolean {
  const { id, surface, scope } = ctx;
  if (e.key !== "Backspace" || !plain(e) || !ctx.code() || read() !== ""
    || node(id).children.length || bodyScopeOf(id) === undefined) return false;
  e.preventDefault();
  const currentPage = node(id).page;
  const adjacent = [prevVisible(id, scope, "merge"), nextVisible(id, scope, "merge")].find(key => key && node(key)?.page === currentPage);
  if (adjacent) { if (deleteBlock(id)) startEditing(adjacent, 0, null, surface); }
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
  const collapsed = surface ? folded(copyIn(ctx.collapse, id)) : undefined;
  const host = collapsed && start === end && end === raw.length ? ctx.rowHost?.(id)?.id : undefined;
  if (host || (ctx.annotation() && !(ctx.nativeCalcNewline && ctx.calc()))) {
    if (host) ctx.flushDomDraft?.(raw);
    else ctx.commit(raw);
    const added = insertOutlineAfter(host || id, [{ raw: "", children: [] }]);
    if (added) startEditing(added, 0, null, host ? null : surface);
    return true;
  }
  const format = ctx.format(), literal = literalEnterKind(raw, start, format, ctx);
  const current = node(id), page = loadedPage(current.page);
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
    const current = node(id), prev = prevVisible(id, scope, "merge");
    if (prev && current && node(prev)?.page === current.page) {
      return writers.mergeWithPrev(id, scope, surface);
    }
    const next = nextVisible(id, scope, "merge");
    return !!(current && !current.children.length && next && node(next)?.page === current.page
      && isEditorEmpty(current.raw, ctx.emptyHide ?? ctx.hide(), format) && writers.deleteEmptyLeaf(id, next, surface));
  }
  const next = nextVisible(id, scope, "merge");
  if (!next) return false;
  const nextRaw = node(next)?.raw ?? "";
  if (isAnnotationBlock(nextRaw, format) || calcSource(nextRaw) !== null) return false;
  ctx.flushDomDraft?.(raw);
  if (!writers.mergeWithNext(id, scope, surface)) return false;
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
  if (out ? scope?.forceExpandedRoot === node(id)?.parent : !cellHost().gridNestedBlock(ctx.id, ctx.cell) && !scope?.navOnly && scope?.roots.includes(id)) return true;
  ctx.commit(raw);
  if (out) outdentBlock(id, selection, ctx.surface, ctx.id);
  else if (indentBlock(id, selection, ctx.surface, ctx.id) === false) pushToast(msg("editor-block-outline-is-too-deep-to-indent"), "error");
  return true;
}

/** Decide the cell verb from the editor's visual edge. Grid outlines keep their existing owner. */
export function sheetKeyIntent(e: KeyboardEvent, ctx: { start: number; end: number; read(): string } & KeyMode & {
  id: string; cell: SheetCellCtx; grid: boolean; command: string | null;
  commit(raw: string): void; softNewline(): void; cancel(): void;
  hide(): HidePolicy; deleteSelection(start: number, end: number): PendingEdit;
  edge(): SheetEdge | null;
}): boolean {
  let cached: string | undefined;
  const raw = () => cached ??= ctx.read();
  return cellHost().sheetKey(e, {
    ...ctx, read: raw, literal: text => literalEnterKind(text, ctx.start, ctx.format(), ctx) !== null,
  });
}
