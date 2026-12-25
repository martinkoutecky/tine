/** Which handler a key or a paste goes to: the window's capture-phase ladder (the IME and held-handoff guards, the
 * blank-space selection's keys, Escape's layers, pane select, Back and Forward, the cell and block selections' keys,
 * Select All, the rendered-selection handoff, the editor's own keys and the global command list), the paste route to
 * the sheet, and the pointer and focus listeners that retire a blank-space selection or remember an outline hit for
 * the next Select All. `installDispatch` registers them on every Tine window and returns their disposer. */
import { imeOwnsKey, shortcutKey } from "../base/shortcutKey";
import { isTauri } from "../interface";
import { msg } from "../i18n";
import { pushToast } from "../toasts";
import { blockIsGridView, buildClipboardPayload, node as docNode, visibleOrder, editingId, startEditing } from "../document";
import { restoreDrawerFocus, dismissMobileDrawer, exitFocusMode, focusMode, openSwitcher } from "../ui";
import { closePane, current as currentRouter, decodeNavIntent, focusPane, focusedPaneId, layoutPaneIds, layoutRoot, splitPane, splitPaneAtSeam, splitRootAtEdge } from "../navigation";
import { markCommandConsumer, runCommand } from "./commandRegistry";
markCommandConsumer();
import { copyBlockOutline } from "./clipboard";
import { cutBlocks } from "./cut";
import { ctrlArrowAlias } from "./ctrlArrowAlias";
import { documentOf, onEachWindow, queryAllWindows, selectionOf } from "../windowRealm";
import { boxOwnsInput, dismissTopTransient, modalOpenIn, type BoxLayer } from "./transientLayers";
import { createOutlinePresses } from "./outlinePress";
import { enterPaneSelect, exitPaneSelect, movePaneSelection, paneSel, previousPaneSelectionTarget, rememberBlockSelectionForPaneReturn, takeBlockSelectionForPaneReturn } from "./paneSelect";
import { blankOutlineSelection, canExtendSelection, selectionClaim, hasSelection, moveSelection, cycleSelectionTasks, enterSelectionDocument, expandBlockSelection,
  moveSelectionItems, indentSelection, outdentSelection, deleteSelection, selectionMarkdown, clearSelection, selectedIds,
  topSelected, releaseBlankSelection, paneSurface, selectBlock, selectionScope, singleSelectedId, selectionStands } from "./selection";
import { cellSel } from "./cellSelection";
import { commandAt, commandFor, eventToChord, hasTextCaret, hasTypingHistory, HISTORY_COMMANDS, isKeybindingsSuspended, isMac, isModifierKey,
  isPermittedTabGesture, isWebviewReloadChord, releaseSuperKey, textFieldOf, trackSuperKey, typingChord, type Chord, type Claim, type KeyContext } from "./keys";

// The key that handed a rendered selection to its editor, while it is held:
// its auto-repeat must not reach the editor that just opened and delete the
// selection the user has not seen yet. Set only by a consumed handoff; cleared
// by that key's keyup, a window blur, or a keydown of any other key.
let heldHandoffKey: string | null = null;

/** The global keydown handler's first step: true when `e` is the held handoff
 *  key's auto-repeat, which is then consumed and stopped before any editor. O(1). */
function swallowHeldHandoffRepeat(e: KeyboardEvent): boolean {
  if (heldHandoffKey === null) return false;
  if (e.key === heldHandoffKey && e.repeat) {
    e.preventDefault();
    e.stopImmediatePropagation();
    return true;
  }
  heldHandoffKey = null;
  return false;
}

/** Window keyup (capture) and blur listener ending the hold. O(1). */
export function releaseHeldHandoffKey(e: Event): void {
  if (e.type !== "keyup" || (e as KeyboardEvent).key === heldHandoffKey) heldHandoffKey = null;
}

function focusedGridSurface(gridId: string): string | null {
  const paneId = focusedPaneId(), expected = paneSurface(paneId);
  if (typeof document === "undefined") return expected;
  const esc = (value: string) =>
    typeof CSS !== "undefined" && CSS.escape ? CSS.escape(value) : value.replace(/["\\]/g, "\\$&");
  const pane = queryAllWindows<HTMLElement>(`[data-pane-id="${esc(paneId)}"]`);
  if (!pane) return expected;
  const surfaces = new Set(
    [...pane.querySelectorAll<HTMLElement>(`.sheet-grid[data-sheet-grid-id="${esc(gridId)}"][data-sheet-surface-id]`)]
      .map((grid) => grid.dataset.sheetSurfaceId)
      .filter((surface): surface is string => !!surface)
  );
  return surfaces.size === 1 ? [...surfaces][0] : null;
}

function editSelectedGridChild(id: string, caret: "start" | "end"): boolean {
  const scope = selectionScope();
  // A cell scope excludes its fixed host; an ordinary zoom includes its root.
  if (!scope?.forceExpandedRoot || scope.roots.includes(scope.forceExpandedRoot)) return false;
  return !!runCommand<boolean>("sheet/edit-selected-grid-child", {
    id, caret, forceExpandedRoot: scope.forceExpandedRoot, focusedGridSurface,
  });
}

export function editSelectedBlock(): boolean {
  const id = singleSelectedId();
  if (!id || !docNode(id)) return false;
  if (editSelectedGridChild(id, "start")) return true;
  clearSelection();
  startEditing(id);
  return true;
}

export function enterPaneSelectFromFocus(): void {
  const ids = layoutPaneIds();
  const focused = focusedPaneId();
  enterPaneSelect(ids.includes(focused) ? focused : ids[0] ?? "main");
}

function firstVisibleBlockInFocusedPane(): string | null {
  const currentRoute = currentRouter().route();
  return currentRoute.kind === "page"
    ? visibleOrder(currentRoute.name)[0] ?? null
    : visibleOrder()[0] ?? null;
}

function restoreBlockSelectionAfterPaneReturn(previous: string | null): void {
  if (hasSelection()) return;
  const target = previous && docNode(previous) ? previous : firstVisibleBlockInFocusedPane();
  if (target) selectBlock(target, null, paneSurface(focusedPaneId()));
}

// Materialize a split at the selected seam/edge. Two flavors (Martin's Jul 8
// ruling): Enter = a plain MIRROR split (the new pane keeps the duplicated
// content, no dialog — the quick "same thing side by side"); typing = an
// embryo split with the switcher prefilled with the typed char (the quick
// "open/create THAT page in a new split"; embryo mode already hides commands).
function materializePaneSelection(prefill: string | null): void {
  const target = paneSel();
  if (!target || target.kind === "pane") return;
  const source = previousPaneSelectionTarget() ?? focusedPaneId();
  const paneId =
    target.kind === "seam"
      ? splitPaneAtSeam(target.path, source)
      : target.kind === "pane-edge"
        ? // Split ONLY that pane, new pane on the chosen side.
          splitPane(target.paneId, target.side === "left" || target.side === "right" ? "row" : "col", {
            position: target.side === "left" || target.side === "top" ? "before" : "after",
          })
        : splitRootAtEdge(target.side, source);
  if (!paneId) return;
  exitPaneSelect();
  if (prefill === null) focusPane(paneId); // mirror split — done
  else openSwitcher({ mode: "embryo", paneId, prefill });
}

// Exported for src/navModel.contract.test.ts — the shared nav-model invariants
// (ADR 0034) drive this handler and the sheet's handleCellSelectionKey with the
// same key sequences.
export function handlePaneSelectKey(e: KeyboardEvent): boolean {
  const target = paneSel();
  if (!target) return false;
  if (commandFor(e, "window") === "go/search") {
    if (target.kind !== "pane") {
      materializePaneSelection("");
      return true;
    }
    exitPaneSelect();
    return false;
  }
  const intent = decodeNavIntent(e);
  if (!intent) return false;
  switch (intent.kind) {
    case "extend":
    case "step": {
      const next = movePaneSelection(layoutRoot(), intent.dir);
      if (next.kind === "pane") focusPane(next.paneId);
      return true;
    }
    case "dismiss": {
      const previous = takeBlockSelectionForPaneReturn();
      exitPaneSelect();
      restoreBlockSelectionAfterPaneReturn(previous);
      return true;
    }
    case "activate":
      if (target.kind === "pane") {
        const previous = takeBlockSelectionForPaneReturn();
        exitPaneSelect();
        focusPane(target.paneId);
        restoreBlockSelectionAfterPaneReturn(previous);
      } else {
        materializePaneSelection(null);
      }
      return true;
    case "remove":
      if (target.kind !== "pane") return false;
      if (closePane(target.paneId)) enterPaneSelect(focusedPaneId());
      return true;
    case "overtype":
      if (target.kind !== "pane") materializePaneSelection(intent.char);
      return true;
  }
}

function isOutlineBlockEditorTarget(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  return el?.tagName === "TEXTAREA" && el.classList?.contains?.("block-editor") === true
    || !!el?.closest?.('[data-block-editor="cm6"]');
}

function writeSelectionToClipboard(cut: boolean, blank: object | null = null): void {
  if (cut && !selectionStands("tree")) return;
  const ids = selectedIds();
  // Nothing left to copy (its roots disappeared): an empty Cut must not remove a later selection.
  if (!ids.length) return void (blank && clearSelection());
  const text = selectionMarkdown();
  if (cut) {
    const owns = selectionClaim();
    void cutBlocks(ids, text, () => owns() ? selectionMarkdown() : "", () => deleteSelection())
      .catch(() => pushToast(msg("commands-couldn-t-cut-selection-clipboard-write-failed"), "error"))
      .finally(() => releaseBlankSelection(blank));
  } else {
    void copyBlockOutline("copy", text, buildClipboardPayload(ids))
      .catch(() => pushToast(msg("commands-couldn-t-copy-selection-clipboard-write-failed"), "error"));
    if (blank) clearSelection();
  }
}

// Keyboard handling while in block-selection mode (no editor focused).
function handleSelectionKey(e: KeyboardEvent, cmd: Claim | null): boolean {
  const cmdId = cmd?.id ?? null;
  if (cmdId === "editor/edit-selected-block") return editSelectedBlock();
  if (e.key === "Escape") return clearSelection(), true;
  if (cmdId === "editor/cycle-todo") return cycleSelectionTasks(), true;
  if (cmdId === "editor/outdent") return outdentSelection(), true;
  if (cmdId === "editor/indent") return indentSelection(), true;
  if (cmdId === "editor/move-block-down") return moveSelectionItems(1), true;
  if (cmdId === "editor/move-block-up") return moveSelectionItems(-1), true;
  if (cmd?.rank === 0) return false;
  if (e.key === "Enter" || e.key === "ArrowRight") {
    const ids = topSelected();
    const gridId = ids.length === 1 && blockIsGridView(ids[0]) ? ids[0] : null;
    if (gridId) {
      const surface = focusedGridSurface(gridId);
      if (surface !== null && runCommand<boolean>("sheet/enter-grid-edit", gridId, surface)) return true;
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

/** The command this chord completes, alone or as the last of a sequence; null while it may still begin one. */
type Typed = (ctx: KeyContext, chord: Chord, one?: Claim | "prefix" | null) => Claim | null;

/** A key pressed while `box` is on top: copying the chosen blocks, a command of the window (`overBoxes`), or one the box
 *  takes. In a text field a typed letter is no command, as everywhere. */
function keyInBox(e: KeyboardEvent, box: BoxLayer, typed: Typed): boolean {
  const chord = eventToChord(e), doc = documentOf(e), field = textFieldOf(e.target);
  if (chord.mod && chord.key === "c" && !chord.shift && !chord.alt && !field && !selectionOf(e)?.toString()) {
    enterSelectionDocument(doc);
    if (hasSelection()) return writeSelectionToClipboard(false), true;
  }
  const claim = typed(field ? "editor" : "window", chord);
  if (!claim || claim.scope !== "global") return false;
  if (claim.overBoxes) return claim.run!(), true;
  return !!box.runs?.(claim.id, () => claim.run!());
}

/** Install the dispatcher on every Tine window over the ranked binding table installed in `keys.ts`. Returns a disposer. */
export function installDispatch(): () => void {
  let seq: Chord[] = [];
  let seqTimer: ReturnType<typeof setTimeout> | null = null;
  const single: [Chord] = [{ mod: false, ctrl: false, shift: false, alt: false, meta: false, key: "" }];
  const outlines = createOutlinePresses(() => !paneSel());
  const resetSeq = () => {
    seq = [];
    if (seqTimer) clearTimeout(seqTimer);
    seqTimer = null;
  };

  const typed: Typed = (ctx, chord, one = commandAt(ctx, [chord])) => {
    seq.push(chord);
    if (seqTimer) clearTimeout(seqTimer);
    seqTimer = setTimeout(resetSeq, 800);
    const match = seq.length === 1 ? one : commandAt(ctx, seq);
    if (match === "prefix") return null;
    if (!match) { if (one === "prefix") seq = [chord]; else resetSeq(); return null; }
    resetSeq();
    return match;
  };

  const handler = (e: KeyboardEvent) => {
    if (swallowHeldHandoffRepeat(e)) return; // ahead of every editor
    // An open box has the keys, an input method's too; Escape goes to it below, through the layers.
    const box = e.key === "Escape" || isKeybindingsSuspended() ? undefined : boxOwnsInput(e);
    // IME composition owns Escape.  It must not fall through to a transient,
    // shortcut recorder, editor, or pane handler.
    if (imeOwnsKey(e)) return;
    // GH #797: never let the webview reload the app on a stray key. The key still
    // dispatches below, so a command the user bound to it (the editor's
    // Comment, or Reload window) runs; with nothing bound it does nothing.
    if (isTauri() && isWebviewReloadChord(e)) e.preventDefault();
    // Ignore bare modifier presses (incl. Super/Windows).
    if (isModifierKey(e)) return;
    if (box) {
      if (keyInBox(e, box, typed)) e.preventDefault();
      return;
    }
    const chord = eventToChord(e);
    const field = textFieldOf(e.target);
    const editing = field !== null || isOutlineBlockEditorTarget(e.target);
    const modKey = chord.mod && !chord.shift && !chord.alt && !chord.ctrl && !chord.meta ? chord.key : "";
    const doc = documentOf(e);
    enterSelectionDocument(doc);
    const selectionKeys = !modalOpenIn(doc) && !editing;
    const extending = e.shiftKey && /^Arrow(Up|Down)$/.test(ctrlArrowAlias(e).key);
    const selecting = () => selectionKeys && (extending ? canExtendSelection() : hasSelection());
    const ctx: KeyContext = editing ? "editor" : selecting() ? "selection" : "window";
    const hit = outlines.take(doc, modKey === "a");
    const blank = blankOutlineSelection();
    const blankClipboard = modKey === "c" || modKey === "x";
    const blankDelete = (e.key === "Delete" || e.key === "Backspace")
      && !e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey;
    const suspended = isKeybindingsSuspended();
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
      if (cellSel() && runCommand<boolean>("sheet/cell-selection-key", e)) {
        e.preventDefault();
        resetSeq();
        return;
      }
      if (hasSelection()) {
        if (commandFor(e, ctx) === "editor/edit-selected-block" && editSelectedBlock()) {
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

    if (editing && typingChord(chord) && !hasTypingHistory) {
      if (isOutlineBlockEditorTarget(e.target) && isPermittedTabGesture(e, chord)) e.preventDefault();
      resetSeq(); return;
    }
    // Cell-selection mode keys (no editor focused). Ahead of Back and Forward: an edit on its way
    // to a cell has every key.
    if (selectionKeys && cellSel()) {
      if (runCommand<boolean>("sheet/cell-selection-key", e)) {
        e.preventDefault();
        resetSeq();
        return;
      }
    }

    single[0] = chord;
    const one = commandAt(ctx, single), history = typeof one === "object" && one && HISTORY_COMMANDS.has(one.id) ? one : null;
    // GH #1040: on macOS Option+Left/Right (default rank 1) is text-field word motion; saved keys (rank 0) and
    // Cmd+[ / ] aliases (rank 2) still navigate.
    if (history && isMac && history.rank === 1 && hasTextCaret(e.target)) { resetSeq(); return; }
    if (history) { e.preventDefault(); resetSeq(); history.run!(); return; }

    if (modKey === "a") {
      if (field && !isOutlineBlockEditorTarget(e.target)) {
        if (blank) clearSelection();
        resetSeq();
        return;
      }
      const owner = selectionKeys && !editingId() ? hit?.() : undefined;
      if (selectionKeys && (blank || owner)) {
        if (blank || (owner?.outline && expandBlockSelection(owner.outline))) {
          selectionOf(e)?.removeAllRanges();
          e.preventDefault();
        } else clearSelection(); // a hit with no live rows never leaves another outline selected

        resetSeq();
        return;
      }
    }

    if (blank && selectionKeys && (blankClipboard || blankDelete)) {
      if (blankClipboard) writeSelectionToClipboard(modKey === "x", blank);
      else deleteSelection();
      e.preventDefault();
      resetSeq();
      return;
    }

    // Block-selection mode keys (no editor focused).
    if (selecting() && handleSelectionKey(e, typeof one === "object" ? one : null)) {
      e.preventDefault(); resetSeq(); return;
    }

    // Delete/Backspace over a RENDERED (not-editing) text selection opens the
    // block's editor with that range selected; without this the
    // keypress reaches no editor and dies silently.
    if (selectionKeys && (e.key === "Delete" || e.key === "Backspace") && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey
        && runCommand<boolean>("render/open-selection", () => { heldHandoffKey = e.key; })) {
      e.preventDefault();
      resetSeq();
      return;
    }

    if (editing && typingChord(chord)) {
      if (isOutlineBlockEditorTarget(e.target) && isPermittedTabGesture(e, chord)) e.preventDefault();
      resetSeq(); return;
    }

    const match = typed(ctx, chord, one);
    if (!match || match.scope !== "global") return;
    if (match.id === "go/find-in-page" && currentRouter().route().kind === "pdf") return;
    e.preventDefault();
    match.run!();
  };

  // Track the Super key's held state separately (e.metaKey is unreliable here).
  // Runs even while the dispatcher is suspended (shortcut recording) so a
  // Super+key chord can be captured.
  const superTracker = (e: KeyboardEvent) => trackSuperKey(e);
  const clearSuper = () => releaseSuperKey();
  // Input that no key announces: a soft keyboard, an input method, a paste from a menu.
  const inputHandler = (e: Event) => void boxOwnsInput(e);
  const pasteHandler = (e: ClipboardEvent) => {
    if (boxOwnsInput(e)) return;
    enterSelectionDocument(documentOf(e));
    if (modalOpenIn(documentOf(e)) || textFieldOf(e.target) || isOutlineBlockEditorTarget(e.target)) return;
    if (!cellSel()) return;
    if (runCommand<boolean>("sheet/paste-event", e)) e.preventDefault();
  };
  return onEachWindow((win) => {
    const detachOutlinePresses = outlines.attach(win);
    win.addEventListener("keydown", handler, true);
    win.addEventListener("beforeinput", inputHandler, true);
    win.addEventListener("paste", pasteHandler, true);
    win.addEventListener("keydown", superTracker, true);
    win.addEventListener("keyup", superTracker, true);
    win.addEventListener("blur", clearSuper);
    return () => {
      detachOutlinePresses();
      win.removeEventListener("keydown", handler, true);
      win.removeEventListener("beforeinput", inputHandler, true);
      win.removeEventListener("paste", pasteHandler, true);
      win.removeEventListener("keydown", superTracker, true);
      win.removeEventListener("keyup", superTracker, true);
      win.removeEventListener("blur", clearSuper);
    };
  });
}
