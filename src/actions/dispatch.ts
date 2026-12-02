/** Which handler a key or a paste goes to: the window's capture-phase ladder (the IME and held-handoff guards, the
 * blank-space selection's keys, Escape's layers, pane select, Back and Forward, the cell and block selections' keys,
 * Select All, the rendered-selection handoff, the editor's own keys and the global command list), the paste route to
 * the sheet, and the pointer and focus listeners that retire a blank-space selection or remember an outline hit for
 * the next Select All. `installDispatch` registers them on every Tine window and returns their disposer. The handlers
 * of the layers above this module (the shell's drawer, focus mode, pane select and router, the sheet's keys and paste,
 * the editor's handoff) are handed in by the shell as a `DispatchShell`. */
import { shortcutKey } from "../shortcutKey";
import type { ShortcutBinding } from "../shortcutBindings";
import { isTauri } from "../backend";
import { msg } from "../i18n";
import { pushToast } from "../toasts";
import { blockIsGridView, buildClipboardPayload } from "../document";
import { editingId, startEditing } from "../editorController";
import { copyBlockOutline } from "../clipboard";
import { cutBlocks } from "../cut";
import { ctrlArrowAlias } from "../ctrlArrowAlias";
import { documentOf, isElementNode, onEachWindow, selectionOf } from "../windowRealm";
import { dismissTopTransient, topTransientLayer } from "../transientLayers";
import { outlineSelectionAt, selectAllDialogs, selectAllFields } from "../outlineSelectionTarget";
import { paneSel, rememberBlockSelectionForPaneReturn } from "../paneSelect";
import { blankOutlineSelection, selectionClaim, hasSelection, moveSelection, cycleSelectionTasks, expandBlockSelection,
  moveSelectionItems, indentSelection, outdentSelection, deleteSelection, selectionMarkdown, clearSelection, selectedIds,
  topSelected } from "./selection";
import { cellSel, outlinedGridSelectionId } from "./cellSelection";
import { chordEq, eventToChord, isMac, isModifierKey, isPermittedTabGesture, isWebviewReloadChord, matchesCommand,
  releaseSuperKey, trackSuperKey, type Chord } from "./keys";

/** What the shell hands the dispatcher: the handlers of the layers above src/actions, each called where the ladder
 * reaches it. */
export interface DispatchShell {
  swallowHeldHandoffRepeat(e: KeyboardEvent): boolean;
  openRenderedSelectionInEditor(key: string): boolean;
  dismissMobileDrawer(reason: "escape"): boolean;
  restoreDrawerFocus(reason: "escape"): void;
  handlePaneSelectKey(e: KeyboardEvent): boolean;
  enterPaneSelectFromFocus(): void;
  focusMode(): boolean;
  exitFocusMode(): Promise<void>;
  handleCellSelectionKey(e: KeyboardEvent): boolean;
  handleSheetPasteEvent(e: ClipboardEvent): boolean;
  editSelectedBlock(): boolean;
  editSelectedGridChild(id: string, caret: "start" | "end"): boolean;
  focusedGridSurface(gridId: string): string | null;
  enterGridEdit(gridId: string, surface: string): boolean;
  currentRouter(): { goBack(): void; goForward(): void; route(): { kind: string } };
  DRAG_THRESHOLD_PX: number;
}

// When true, the global dispatcher ignores all keys — used while the Settings
// modal is recording a new binding so chords like "mod+k" get captured instead
// of firing their command.
let suspended = false;
export function setKeybindingsSuspended(b: boolean) {
  suspended = b;
}

function isEditableTarget(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  if (!el) return false;
  const tag = el.tagName;
  return tag === "TEXTAREA" || tag === "INPUT" || el.isContentEditable
    || !!el.closest?.('[data-block-editor="cm6"]');
}

const CARET_INPUT_TYPES = new Set(["text", "search", "url", "tel", "email", "password", "number"]);

/** A field with a text caret: a textarea, a text-like input, or editable content
 *  (CodeMirror's). The target itself, not its editor wrapper: a button inside an
 *  editor has no caret. */
const HISTORY_COMMANDS = ["go/backward", "go/forward"];

function isTextCaretTarget(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  if (!el?.tagName) return false;
  if (el.tagName === "TEXTAREA") return true;
  if (el.tagName === "INPUT") return CARET_INPUT_TYPES.has((el as HTMLInputElement).type);
  // isContentEditable, with the nearest contenteditable attribute where it is missing.
  return el.isContentEditable ?? (el.closest?.("[contenteditable]")?.getAttribute("contenteditable") ?? "false") !== "false";
}

function isOutlineBlockEditorTarget(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  return el?.tagName === "TEXTAREA" && el.classList?.contains?.("block-editor") === true
    || !!el?.closest?.('[data-block-editor="cm6"]');
}

function writeSelectionToClipboard(cut: boolean, blank: object | null = null): void {
  const ids = selectedIds();
  // Nothing left to copy (its roots disappeared): an empty Cut must not remove a later selection.
  if (!ids.length) return void (blank && clearSelection());
  const text = selectionMarkdown();
  if (cut) {
    const owns = selectionClaim();
    void cutBlocks(ids, text, () => owns() ? selectionMarkdown() : "", () => deleteSelection())
      .catch(() => pushToast(msg("commands-couldn-t-cut-selection-clipboard-write-failed"), "error"))
      .finally(() => { if (blank && blank === blankOutlineSelection()) clearSelection(); });
  } else {
    void copyBlockOutline("copy", text, buildClipboardPayload(ids))
      .catch(() => pushToast(msg("commands-couldn-t-copy-selection-clipboard-write-failed"), "error"));
    if (blank) clearSelection();
  }
}

// Keyboard handling while in block-selection mode (no editor focused).
function handleSelectionKey(e: KeyboardEvent, shell: DispatchShell): boolean {
  const { editSelectedBlock, editSelectedGridChild, focusedGridSurface, enterGridEdit } = shell;
  if (matchesCommand(e, "editor/edit-selected-block")) return editSelectedBlock();
  if (e.key === "Escape") return clearSelection(), true;
  // Resolve the configured command before generic Enter handling. This keeps
  // Ctrl/Cmd+Enter (and user remaps) in block-selection mode instead of opening
  // the last selected block's editor.
  if (matchesCommand(e, "editor/cycle-todo")) return cycleSelectionTasks(), true;
  if (matchesCommand(e, "editor/outdent")) return outdentSelection(), true;
  if (matchesCommand(e, "editor/indent")) return indentSelection(), true;
  if (matchesCommand(e, "editor/move-block-down")) return moveSelectionItems(1), true;
  if (matchesCommand(e, "editor/move-block-up")) return moveSelectionItems(-1), true;
  if (e.key === "Enter" || e.key === "ArrowRight") {
    const ids = topSelected();
    const gridId = ids.length === 1 && blockIsGridView(ids[0]) ? ids[0] : ids.length === 0 ? outlinedGridSelectionId() : null;
    if (gridId) {
      const surface = focusedGridSurface(gridId);
      if (surface !== null && enterGridEdit(gridId, surface)) return true;
    }
    if (ids.length === 1 && editSelectedGridChild(ids[0], "end")) return true;
  }
  const arrow = ctrlArrowAlias(e).key; // GH #986: Ctrl+P / Ctrl+N are Up / Down
  if (arrow === "ArrowDown") return moveSelection(1, e.shiftKey), true;
  if (arrow === "ArrowUp") return moveSelection(-1, e.shiftKey), true;
  if (e.key === "Backspace" || e.key === "Delete") return deleteSelection(), true;
  const mod = isMac ? e.metaKey : e.ctrlKey;
  if (mod && shortcutKey(e) === "c") return writeSelectionToClipboard(false), true;
  if (mod && shortcutKey(e) === "x") return writeSelectionToClipboard(true), true;
  if (mod && !e.shiftKey && !e.altKey && shortcutKey(e) === "a") return expandBlockSelection(), true;
  if (e.key === "Enter") {
    const ids = topSelected();
    const last = ids[ids.length - 1];
    if (last && !editSelectedGridChild(last, "end")) startEditing(last, 1e9);
    return true;
  }
  return false;
}

/** Install the dispatcher on every Tine window: `commands` is the global dispatch list `installBindings` returned,
 * `overrides` the user's bindings it was built from. Returns a disposer. */
export function installDispatch(commands: { id: string; chords: Chord[]; hidden?: () => boolean; run?: () => void }[],
  overrides: Record<string, ShortcutBinding>, shell: DispatchShell): () => void {
  const { swallowHeldHandoffRepeat, openRenderedSelectionInEditor, dismissMobileDrawer, restoreDrawerFocus,
    handlePaneSelectKey, enterPaneSelectFromFocus, focusMode, exitFocusMode, handleCellSelectionKey, handleSheetPasteEvent,
    editSelectedBlock, currentRouter, DRAG_THRESHOLD_PX } = shell;
  let seq: Chord[] = [];
  let seqTimer: ReturnType<typeof setTimeout> | null = null;
  const outlineHits = new WeakMap<Document, NonNullable<ReturnType<typeof outlineSelectionAt>>>();
  const resetSeq = () => {
    seq = [];
    if (seqTimer) clearTimeout(seqTimer);
    seqTimer = null;
  };

  const handler = (e: KeyboardEvent) => {
    if (swallowHeldHandoffRepeat(e)) return; // ahead of every editor
    // IME composition owns Escape.  It must not fall through to a transient,
    // shortcut recorder, editor, or pane handler.
    if (e.isComposing || e.keyCode === 229) return;
    // GH #797: never let the webview reload the app on a stray key. The key still
    // dispatches below, so a command the user bound to it (the editor's
    // Comment, or Reload window) runs; with nothing bound it does nothing.
    if (isTauri() && isWebviewReloadChord(e)) e.preventDefault();
    // Ignore bare modifier presses (incl. Super/Windows).
    if (isModifierKey(e)) return;
    const chord = eventToChord(e);
    const editing = isEditableTarget(e.target);
    const modKey = chord.mod && !chord.shift && !chord.alt && !chord.ctrl && !chord.meta ? chord.key : "";
    const doc = documentOf(e);
    const hit = modKey === "a" ? outlineHits.get(doc) : undefined;
    outlineHits.delete(doc);
    const blank = blankOutlineSelection();
    const blankClipboard = modKey === "c" || modKey === "x";
    const blankDelete = (e.key === "Delete" || e.key === "Backspace")
      && !e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey;
    if (blank && (editing || suspended || !(modKey === "a" || blankClipboard || blankDelete))) clearSelection();
    // Native buttons own activation even when a block selection is still present (GH #879).
    if ((e.key === "Enter" || e.key === " ") && !e.ctrlKey && !e.metaKey && !e.altKey
        && (e.target as HTMLElement | null)?.tagName === "BUTTON") {
      resetSeq(); return;
    }

    // Escape, in priority order, so focus mode peels off one layer at a time
    // (Logseq-like): overlays first; then if editing a block's text let the
    // editor exit text-editing (don't exit focus yet); then a selected block
    // deselects (and in focus mode that same Esc exits focus); else exit focus.
    // Net: editing → Esc (to block-select) → Esc (exit focus) = twice, not once.
    if (e.key === "Escape") {
      if (dismissTopTransient("escape")) {
        e.preventDefault(); e.stopImmediatePropagation(); resetSeq(); return;
      }
      if (dismissMobileDrawer("escape")) {
        restoreDrawerFocus("escape");
        e.preventDefault(); e.stopImmediatePropagation(); resetSeq(); return;
      }
      if (blank) {
        e.preventDefault(); resetSeq(); return;
      }
      // Settings shortcut recording suspends only the ordinary shortcut/editor/
      // pane ladder. Escape's transient/drawer prefix above remains available,
      // but an unconsumed Escape must be stopped at capture so it cannot reach a
      // target-local editor handler.
      if (suspended) {
        e.preventDefault(); e.stopImmediatePropagation(); resetSeq(); return;
      }
      if (paneSel() && !editing && handlePaneSelectKey(e)) {
        e.preventDefault(); resetSeq(); return;
      }
      if (editing) return; // defer to the editor's own Esc (capture phase)
      if (cellSel() && handleCellSelectionKey(e)) {
        e.preventDefault();
        resetSeq();
        return;
      }
      if (hasSelection()) {
        if (matchesCommand(e, "editor/edit-selected-block") && editSelectedBlock()) {
          e.preventDefault(); resetSeq(); return;
        }
        const previous = topSelected().at(-1) ?? null;
        if (!focusMode()) rememberBlockSelectionForPaneReturn(previous);
        clearSelection();
        // Martin's 2-rung ladder (Jul 8): block-select climbs STRAIGHT to
        // pane-select — the old "cleared but nothing selected" state between
        // them was an invisible dead rung. Focus mode still peels first.
        if (focusMode()) void exitFocusMode();
        else enterPaneSelectFromFocus();
        e.preventDefault();
        resetSeq();
        return;
      }
      if (focusMode()) {
        void exitFocusMode();
        e.preventDefault();
        resetSeq();
        return;
      }
      enterPaneSelectFromFocus();
      e.preventDefault();
      resetSeq();
      return;
    }

    // Settings shortcut recording still declines non-Escape input so its own
    // capture listener can record ordinary chords.
    if (suspended) return;

    // !editing guard: pane-select must NEVER eat ordinary keys while a text
    // field has focus. Escape itself was handled after transient/drawer.
    if (paneSel() && !editing && handlePaneSelectKey(e)) {
      e.preventDefault();
      resetSeq();
      return;
    }

    // GH #1040: on macOS Option+Left/Right is a text field's word motion. Back
    // and Forward's default keys leave a field with a text caret alone, before
    // either dispatch path below (this test, the global list) can take them. A
    // chord the user saved for Back or Forward still navigates, also when it is
    // the other one's default key. The Cmd+[ / ] aliases are not touched here.
    if (isMac && isTextCaretTarget(e.target)
        && HISTORY_COMMANDS.some((id) => matchesCommand(e, id))
        && !HISTORY_COMMANDS.some((id) => id in overrides && matchesCommand(e, id))) {
      resetSeq();
      return;
    }

    // Browser-style history nav, handled BEFORE the while-editing guard so
    // Alt+Left / Alt+Right work from inside a block too (like a browser navigating
    // from a focused field). preventDefault stops the textarea's own alt-arrow.
    if (matchesCommand(e, "go/backward")) {
      e.preventDefault();
      resetSeq();
      currentRouter().goBack();
      return;
    }
    if (matchesCommand(e, "go/forward")) {
      e.preventDefault();
      resetSeq();
      currentRouter().goForward();
      return;
    }

    // Cell-selection mode keys (no editor focused).
    if (!editing && cellSel()) {
      if (handleCellSelectionKey(e)) {
        e.preventDefault();
        resetSeq();
        return;
      }
    }

    if (modKey === "a") {
      const target = e.target;
      const field = isElementNode(target) && target.closest(selectAllFields);
      const owner = !editing && !editingId() ? hit?.() : undefined;
      if (field && !isOutlineBlockEditorTarget(target)) {
        if (blank) clearSelection();
        resetSeq();
        return;
      }
      if (owner) {
        const dialog = isElementNode(target) && target.closest(selectAllDialogs);
        const top = topTransientLayer()?.root?.();
        if ((dialog && !dialog.contains(owner.host)) || (top?.matches(selectAllDialogs) && !top.contains(owner.host))) {
          resetSeq();
          return;
        }
      }
      if (!editing && (blank || owner)) {
        if (blank || (owner?.outline && expandBlockSelection(owner.outline))) {
          selectionOf(e)?.removeAllRanges();
          e.preventDefault();
        } else clearSelection(); // a hit with no live rows never leaves another outline selected

        resetSeq();
        return;
      }
    }

    if (blank && !editing && (blankClipboard || blankDelete)) {
      if (blankClipboard) writeSelectionToClipboard(modKey === "x", blank);
      else deleteSelection();
      e.preventDefault();
      resetSeq();
      return;
    }

    // Block-selection mode keys (no editor focused).
    if (!editing && hasSelection()) {
      if (handleSelectionKey(e, shell)) {
        e.preventDefault();
        resetSeq();
        return;
      }
    }

    // Delete/Backspace over a RENDERED (not-editing) text selection opens the
    // block's editor with that range selected; without this the
    // keypress reaches no editor and dies silently.
    if (!editing && (e.key === "Delete" || e.key === "Backspace") && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey
        && openRenderedSelectionInEditor(e.key)) {
      e.preventDefault();
      resetSeq();
      return;
    }

    // While typing, only modifier chords are eligible (so "g j" doesn't fire).
    // Alt counts as a modifier here (GH #461): Chrome and VS Code fire Alt
    // shortcuts with a text field focused. Only `scope: "global"` commands with
    // a `run` are matched below, so the editor's own bare-Alt bindings are
    // untouched, and an Alt chord nothing is bound to still reaches the textarea
    // unprevented (dead keys and Option-composed characters keep working).
    if (editing && !chord.mod && !chord.ctrl && !chord.alt) {
      // Cancel GTK/browser focus traversal on Tab/Shift+Tab in the capture
      // phase (WebKitGTK grabs it before an outline editor can), but still let
      // that editor receive its owned gesture. Native form controls retain
      // their browser focus traversal and blur behavior.
      if (isOutlineBlockEditorTarget(e.target) && isPermittedTabGesture(e, chord)) e.preventDefault();
      resetSeq();
      return;
    }

    seq.push(chord);
    if (seqTimer) clearTimeout(seqTimer);
    seqTimer = setTimeout(resetSeq, 800);

    for (const cmd of commands) {
      // A hidden command keeps no live shortcut: Settings and conflict checks omit it (#927).
      if (cmd.hidden?.()) continue;
      const cs = cmd.chords;
      if (cs.length > seq.length) continue;
      const tail = seq.slice(seq.length - cs.length);
      if (cs.every((c, i) => chordEq(c, tail[i]))) {
        if (cmd.id === "go/find-in-page" && currentRouter().route().kind === "pdf") {
          resetSeq();
          return;
        }
        e.preventDefault();
        resetSeq();
        cmd.run!();
        return;
      }
    }
  };

  // Track the Super key's held state separately (e.metaKey is unreliable here).
  // Runs even while the dispatcher is suspended (shortcut recording) so a
  // Super+key chord can be captured.
  const superTracker = (e: KeyboardEvent) => trackSuperKey(e);
  const clearSuper = () => releaseSuperKey();
  const pasteHandler = (e: ClipboardEvent) => {
    if (isEditableTarget(e.target)) return;
    if (!cellSel()) return;
    if (handleSheetPasteEvent(e)) e.preventDefault();
  };
  return onEachWindow((win) => {
    const retireBlankSelection = () => {
      outlineHits.delete(win.document);
      if (blankOutlineSelection()) clearSelection();
    };
    // A click is a blank hit only if its primary press started on the clicked element
    // and never moved beyond the drag threshold or was cancelled (GH #793).
    let press: { id: number; at: EventTarget | null; up?: EventTarget | null; x: number; y: number; moved: boolean } | undefined;
    const modified = (e: MouseEvent) => e.button !== 0 || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey;
    const pressed = (e: PointerEvent) => {
      retireBlankSelection();
      press = { id: e.pointerId, at: e.target, x: e.clientX, y: e.clientY, moved: modified(e) };
    };
    const released = (e: PointerEvent) => {
      if (!press || e.pointerId !== press.id) return;
      moving(e);
      // Pointer capture can retarget the release; ask where it physically happened
      // (nothing there, e.g. outside the view, is no match).
      const at = documentOf(e);
      press.up = at.elementFromPoint ? at.elementFromPoint(e.clientX, e.clientY) : e.target;
      if (modified(e)) press.moved = true;
    };
    const moving = (e: PointerEvent) => {
      if (press && !press.moved && e.pointerId === press.id) {
        press.moved = Math.abs(e.clientX - press.x) > DRAG_THRESHOLD_PX || Math.abs(e.clientY - press.y) > DRAG_THRESHOLD_PX;
      }
    };
    const unpress = () => { if (press) press.moved = true; };
    const rememberOutlineHit = (e: MouseEvent) => {
      retireBlankSelection();
      const at = e.target, p = press;
      press = undefined;
      if (p && (p.moved || p.at !== at || p.up !== at)) return;
      if (e.button !== 0 || !isElementNode(at) || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey || paneSel()) return;
      // Click follows native focus routing. The hit is used by the next key only.
      const hit = outlineSelectionAt(at);
      if (hit) outlineHits.set(win.document, hit);
    };
    win.addEventListener("pointerdown", pressed, true);
    win.addEventListener("pointermove", moving, { capture: true, passive: true });
    win.addEventListener("pointerup", released, true);
    win.addEventListener("pointercancel", unpress, true);
    win.addEventListener("dragstart", unpress, true);
    win.addEventListener("focusin", retireBlankSelection, true);
    win.addEventListener("focusout", retireBlankSelection, true);
    win.addEventListener("wheel", retireBlankSelection, { capture: true, passive: true });
    win.addEventListener("click", rememberOutlineHit, true);
    win.addEventListener("blur", retireBlankSelection);
    win.addEventListener("keydown", handler, true);
    win.addEventListener("paste", pasteHandler, true);
    win.addEventListener("keydown", superTracker, true);
    win.addEventListener("keyup", superTracker, true);
    win.addEventListener("blur", clearSuper);
    return () => {
      win.removeEventListener("pointerdown", pressed, true);
      win.removeEventListener("pointermove", moving, true);
      win.removeEventListener("pointerup", released, true);
      win.removeEventListener("pointercancel", unpress, true);
      win.removeEventListener("dragstart", unpress, true);
      win.removeEventListener("focusin", retireBlankSelection, true);
      win.removeEventListener("focusout", retireBlankSelection, true);
      win.removeEventListener("wheel", retireBlankSelection, true);
      win.removeEventListener("click", rememberOutlineHit, true);
      win.removeEventListener("blur", retireBlankSelection);
      retireBlankSelection();
      win.removeEventListener("keydown", handler, true);
      win.removeEventListener("paste", pasteHandler, true);
      win.removeEventListener("keydown", superTracker, true);
      win.removeEventListener("keyup", superTracker, true);
      win.removeEventListener("blur", clearSuper);
    };
  });
}
