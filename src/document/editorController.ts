import { onDocumentChange } from "./changeNotice";
import { batch, createComputed, createRoot, createSignal, untrack } from "solid-js";
import { ChangeKeyRegistry } from "../changeKeyRegistry";
import { renderedBlocks, revealEditingBlock } from "../modeHooks";
import { clearOnBindingInvalidated } from "../binding";
import type { EditorFocusMissed } from "../interface/ipc.gen";

// Where to put the caret when a block starts editing. Either a concrete offset
// (clicks, splits, most callers) OR a column descriptor for cross-block Up/Down
// navigation: land `col` chars into the target's first source line (Down) or
// last visual row (Up), resolved against the TARGET's own editor value/layout
// so hidden props, calc/annotation blocks, and soft-wrapped lines land correctly.
// Where layout is unavailable, Up falls back to the last source line.
// Structural edits keep the same editor projection, so a selection is expressed
// in textarea coordinates (unlike numeric raw-block targets) (#519).
export type EditorSelection = {
  start: number; end: number; direction: "forward" | "backward" | "none";
  /** Visible-source body start, retaining code mode across a structural remount. */
  codeBodyStart?: number;
};
/** The mouse press that opens the editor. The editor takes it over as its own press; `offset` names the text to open
 *  (a code block's own body or the source around it), and the caret where the editor has no layout; null when the press
 *  names no character. `side`: of that place, the one the pressed character is on. `settle` puts the row back under the pointer once the editor that was open is gone; `top` tells
 *  where the new editor draws the pressed character. `moved`: far enough from the press to be a drag. */
type OpeningPress = { press: MouseEvent; offset: number | null; side: 1 | -1; settle: (top?: () => number | undefined) => void; over: () => boolean; moved: (to: MouseEvent) => boolean; /** How far what was pressed is scrolled sideways. */ across: number };
export type CaretPos = number | { col: number; edge: "first" | "last" } | EditorSelection | OpeningPress;

type EndEditReason =
  | "blur"
  | "delete-block"
  | "delete-selection"
  | "drag-start"
  | "external-reload"
  | "graph-switch"
  | "page-navigation"
  | "query-builder"
  | "redo"
  | "rendered-selection"
  | "select-block"
  | "sidebar-collapse"
  | "undo";

const [editingId, setEditingId] = createSignal<string | null>(null);
const editorMembers = new ChangeKeyRegistry();
createRoot(() => {
  let previous: string | null = null;
  createComputed(() => {
    const next = editingId();
    batch(() => {
      if (previous !== null) editorMembers.advance(previous);
      if (next !== null) editorMembers.advance(next);
    });
    previous = next;
  });
});

/** Block identity only; occurrence/surface arbitration remains with the caller. */
export function isEditingId(id: string): boolean {
  editorMembers.read(id);
  return untrack(editingId) === id;
}
// Which on-screen <Block> instance owns the active editor. One block uuid can
// render in several places at once (main view + sidebar + query result); without
// this they'd all mount a textarea for the same node and fight over its value.
// null = unscoped (e.g. keyboard nav) - any instance of editingId may edit.
const [editingOwner, setEditingOwner] = createSignal<string | null>(null);
// Optional surface scope for a structural edit whose destination Block instance
// does not exist yet (for example Enter inside an embed creates a new block).
// `editingOwner` cannot name that future instance, so the caller can instead
// bind the editor to the current stable SurfaceContext key.
const [editingSurface, setEditingSurface] = createSignal<string | null>(null);
const [caretTarget, setCaretTarget] = createSignal<{ id: string; offset: CaretPos; typed: string | null } | null>(null);
let editIntentRevision = 0;

/** Async navigation may complete only until the next edit intent, even when
 * that intent targets the very same block and occurrence. */
export function captureEditIntent(): () => boolean {
  const revision = editIntentRevision;
  const current = captureEditInstance();
  const focusedSurface = activeSurface();
  return () => editIntentRevision === revision && current() && activeSurface() === focusedSurface;
}

export function captureEditInstance() {
  const id = editingId();
  const owner = editingOwner();
  const surface = editingSurface();
  return () => editingId() === id && editingOwner() === owner && editingSurface() === surface;
}

// Surface-aware edit focus. A block uuid can render in SEVERAL surfaces at once
// (the main pane and each right-sidebar item). `activeSurface` tracks which
// surface's editor currently holds the caret (noted on textarea focus). An
// UNSCOPED edit (owner=null - a split or keyboard nav) mounts an editor in EVERY
// surface that renders the new block, and each one's onMount would call focus();
// without arbitration the main pane wins and the caret "disappears" out of the
// sidebar. So we stamp the new block id with the surface that had the caret, and
// only that surface focuses it (see Block's onMount). Scoped edits (owner set on
// click) only ever mount one instance, so they need no stamp.
const [activeSurface, setActiveSurface] = createSignal<string | null>(null);
const pendingFocusSurface = new Map<string, string>();

// A refused editor commit must be resolved before a mode change can unmount
// its only live buffer. The mounted editor owns and releases its guard.
const editExitGuards = new Set<() => boolean>();
clearOnBindingInvalidated(() => editExitGuards.clear());
export function registerEditExitGuard(guard: () => boolean): () => void {
  editExitGuards.add(guard);
  return () => editExitGuards.delete(guard);
}
const canExitEdit = () => [...editExitGuards].every(guard => guard());
// Native property inputs hold a draft outside the document. Editor handoffs
// must commit it before replacing/focusing another editor, even without blur.
const editEntryGuards = new Set<() => boolean>();
export function registerEditEntryGuard(guard: () => boolean): () => void {
  editEntryGuards.add(guard);
  return () => editEntryGuards.delete(guard);
}
/** Asks every open property draft to commit: `false` when one refuses. A guard can
 *  commit its own draft, and a plan based on the old rows must never be applied, so a
 *  caller that planned before asking goes on only at "same". */
export function prepareEditEntry(): "same" | "changed" | false {
  let answer: "same" | "changed" = "same";
  const stop = editEntryGuards.size ? onDocumentChange(() => { answer = "changed"; }) : undefined;
  try {
    for (const guard of editEntryGuards) if (!guard()) return false;
    return answer;
  } finally { stop?.(); }
}

export interface HistoryEditorContext {
  blockId: string;
  selectionStart: number;
  selectionEnd: number;
  /** Visible-source body start when code editing was chosen; absent for source. */
  codeBodyStart?: number;
  /** The block's text these offsets count in, where another program changed it since: the editor moves them. */
  before?: string;
  owner: string | null;
  surface: string;
}

interface HistoryEditorTarget {
  blockId: string;
  owner: string | null;
  surface: string;
  element: () => Element;
  selection: () => { start: number; end: number; codeBodyStart?: number };
  focused?: () => boolean;
  focus: () => void; // with the editor's own caret, without scrolling
}

const historyEditorTargets = new Set<HistoryEditorTarget>();
const [pendingHistoryEditorRestore, setPendingHistoryEditorRestore] =
  createSignal<HistoryEditorContext | null>(null);

export { pendingHistoryEditorRestore };


let lastHeld: HistoryEditorTarget | undefined; // the editor that had the keyboard last

export function registerHistoryEditorTarget(target: HistoryEditorTarget): () => void {
  historyEditorTargets.add(target);
  const element = target.element(), held = () => { lastHeld = target; };
  element.addEventListener("focusin", held);
  return () => {
    element.removeEventListener("focusin", held);
    historyEditorTargets.delete(target);
    if (lastHeld === target) lastHeld = undefined;
  };
}

/** The block editors that are open now, each with the block it edits and where it is drawn. */
export const openEditors = (): readonly { blockId: string; element: () => Element }[] => [...historyEditorTargets];

/** Of the open editors of the edited block: the one that has the keyboard or had it last, else the one where the edit
 *  was asked. */
function currentEditor(): HistoryEditorTarget | undefined {
  const blockId = editingId(), owner = editingOwner(), surface = activeSurface();
  const candidates = [...historyEditorTargets].filter((target) => target.blockId === blockId);
  const here = (target: HistoryEditorTarget) => !surface || target.surface === surface;
  return candidates.find((target) => target.focused?.()) ?? candidates.find((target) => target === lastHeld)
    ?? candidates.find((target) => target.owner === owner && here(target)) ?? candidates.find(here) ?? candidates[0];
}

/** Gives the keyboard to the edited block's editor, which keeps its own caret, or to `otherwise` when no block is edited.
 *  Opens none; returns the editor's element when an editor took it. */
export function returnKeyboard(otherwise?: HTMLElement | null): Element | undefined {
  const target = currentEditor();
  if (target) target.focus();
  else if (otherwise?.isConnected) otherwise.focus({ preventScroll: true });
  return target?.element();
}

/** Capture the active textarea's exact selection when available. The controller
 * owns this bridge because a block can have several mounted surface instances. */
export function captureHistoryEditorContext(): HistoryEditorContext | null {
  const blockId = editingId();
  if (!blockId) return null;
  const owner = editingOwner();
  const surface = activeSurface();
  const target = currentEditor();
  let start = 0;
  let end = 0;
  let codeBodyStart: number | undefined;
  if (target) {
    try {
      const selection = target.selection();
      start = Math.max(0, Math.trunc(selection.start));
      end = Math.max(start, Math.trunc(selection.end));
      codeBodyStart = selection.codeBodyStart;
    } catch {
      // A target can unmount between the edit signal read and selection read.
    }
  } else {
    const caret = caretTarget();
    if (caret?.id === blockId && typeof caret.offset === "number") start = end = caret.offset;
  }
  const targetSurface = target?.surface ?? editingSurface() ?? surface;
  if (!targetSurface) return null;
  const context: HistoryEditorContext = {
    blockId,
    selectionStart: start,
    selectionEnd: end,
    owner: target?.owner ?? owner,
    surface: targetSurface,
  };
  if (codeBodyStart !== undefined) context.codeBodyStart = codeBodyStart;
  return context;
}

/** Queue a surface-scoped editor reopen after data replay or navigation. The caller validates
 * block existence and supplies the restored text length; this controller clamps
 * the request before any textarea sees it. */
export function restoreHistoryEditorContext(
  context: HistoryEditorContext,
  restoredTextLength: number | null,
): boolean {
  if (restoredTextLength === null || restoredTextLength < 0) {
    setPendingHistoryEditorRestore(null);
    return false;
  }
  const end = Math.min(Math.max(0, context.selectionEnd), restoredTextLength);
  const start = Math.min(Math.max(0, context.selectionStart), end);
  const pending = { ...context, selectionStart: start, selectionEnd: end };
  const reopen = requestEditing(context.blockId, start, null, context.surface, true);
  if (!reopen) return false;
  setPendingHistoryEditorRestore(pending);
  pendingFocusSurface.set(context.blockId, context.surface);
  reopen();
  return true;
}

/** With `before`, for the editor of any surface: the plain caret request does not say which text it counts in. */
export function takeHistoryEditorSelectionFor(
  blockId: string,
  surface: string,
): { start: number; end: number; codeBodyStart?: number; before?: string } | null {
  const pending = pendingHistoryEditorRestore();
  if (!pending || pending.blockId !== blockId || pending.surface !== surface && pending.before === undefined) return null;
  setPendingHistoryEditorRestore(null);
  return { start: pending.selectionStart, end: pending.selectionEnd, codeBodyStart: pending.codeBodyStart, before: pending.before };
}

export { activeSurface, editingId, editingOwner, editingSurface };

/** The caret `startEditing` last asked for, until an editor takes it (`takeCaretFor`). A new request is a
 *  new object, also for the block an editor already edits. */
export const caretRequest = caretTarget;

export function takeCaretFor(id: string): CaretPos | null {
  const t = caretTarget();
  if (t && t.id === id) {
    setCaretTarget(null);
    return t.offset;
  }
  return null;
}

/** The surface that should take the caret for `id`: the stamped one, else for an
 *  unscoped edit the active one. Undefined: no constraint, focus normally. */
export function focusSurfaceFor(id: string): string | undefined {
  return pendingFocusSurface.get(id) ?? (editingOwner() === null ? activeSurface() ?? undefined : undefined);
}

export function clearFocusSurface(id: string) {
  pendingFocusSurface.delete(id);
}

export function noteSurfaceFocused(surfaceKey: string) {
  setActiveSurface(surfaceKey);
}

type FocusCheck = (id: string, entry: EditorFocusMissed["entry"], guard: EditorFocusMissed["guard"],
  targets: ReadonlySet<Pick<HistoryEditorTarget, "blockId" | "focused">>) => void;
let checkEditorFocus: FocusCheck | undefined;
let editingStarted: ((owner: string | null) => void) | undefined;
export function installEditEffects(check: FocusCheck, started: NonNullable<typeof editingStarted>) {
  checkEditorFocus = check;
  editingStarted = started;
}

/** An edit begun by typing over a block: the editor that takes the request replaces its text with this. */
type TypedText = { typed: string };

/** `offset` null, from a press that names no character of the block: at its end. */
export function startEditing(id: string, offset: CaretPos | TypedText | null = 0, owner: string | null = null, surface: string | null = null,
  preserve = false, entry: EditorFocusMissed["entry"] = "other") {
  requestEditing(id, offset, owner, surface, preserve, entry)?.();
}

/** Check before the synchronous document change. Apply after it, inside its original batch. */
export function admitEditing(id: string, offset: CaretPos, surface: string | null, entry?: EditorFocusMissed["entry"]) {
  return requestEditing(id, offset, null, surface, false, entry, () => prepareEditEntry() === "same");
}

function requestEditing(
  id: string,
  offset: CaretPos | TypedText | null = 0,
  owner: string | null = null,
  surface: string | null = null,
  preserveHistoryRestore = false,
  entry: EditorFocusMissed["entry"] = "other",
  admit: () => unknown = prepareEditEntry,
) {
  // Even a refused newer request supersedes pending async navigation.
  editIntentRevision++;
  // Resolve a refused commit first, then commit a property input's draft.
  const guard = !canExitEdit() ? "exit-guard" : !admit() ? "entry-guard" : "none";
  checkEditorFocus?.(id, entry, guard, historyEditorTargets);
  if (guard !== "none") return;
  return () => {
    revealEditingBlock?.(id);
    if (!preserveHistoryRestore) setPendingHistoryEditorRestore(null);
    // Latch the block so that when editing ends its body renders eagerly (no
    // deferred raw-text placeholder frame on blur). A just-created block goes
    // straight to the editor and is never rendered through AstBody first, so without
    // this it would briefly show its raw text on blur while the IntersectionObserver
    // catches up. See AstBody / src/lazyObserve.ts (P1 lazy body).
    renderedBlocks.add(id);
    editingStarted?.(owner);

    // Set the editing signals atomically. `editing()` (Block.tsx) depends on BOTH
    // editingId AND editingOwner; without batching, an unscoped nav (owner=null) from a
    // previously-clicked block (editingOwner non-null) leaves a one-flush intermediate
    // window where the target's editing() is still false - so it renders its Rendered
    // view (incl. a SCHEDULED/DEADLINE date chip) for a frame before the editor mounts.
    // In WebKitGTK that intermediate chip-bearing state drops focus, so ArrowDown/Up into
    // a scheduled block lost the caret. batch() collapses the setters into one flush so
    // the target goes Rendered->Editor directly, matching the working direct-click path.
    const typed = typeof offset === "object" && offset && "typed" in offset ? offset.typed : null;
    batch(() => {
      setCaretTarget({ id, offset: typed !== null ? 0 : (offset as CaretPos | null) ?? Infinity, typed });
      if (owner === null) {
        // Unscoped: pin the caret to the surface that currently has it, so the new
        // block doesn't get its focus stolen by another surface rendering the same id.
        const s = activeSurface();
        if (s) pendingFocusSurface.set(id, s);
        else pendingFocusSurface.delete(id);
      } else {
        // Scoped to one rendered instance (a click) -> exactly one editor mounts; drop
        // any stale stamp so it focuses immediately.
        pendingFocusSurface.delete(id);
      }
      setEditingId(id);
      setEditingOwner(owner);
      setEditingSurface(owner === null ? surface : null);
    });
  };
}

export function endEdit(reason: EndEditReason) {
  admitExit(reason)?.();
}

export function admitExit(_reason: EndEditReason) {
  editIntentRevision++;
  return canExitEdit() ? retireEdit : undefined;
}

function retireEdit() {
  batch(() => {
    setPendingHistoryEditorRestore(null);
    setEditingId(null);
    setEditingOwner(null);
    setEditingSurface(null);
  });
}

export function endEditForSurface(reason: EndEditReason, surfaceKey: string) {
  if (!editingId()) return;
  const active = activeSurface();
  if (!active || active === surfaceKey) endEdit(reason);
}
