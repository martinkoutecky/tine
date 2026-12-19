/** The window's actions module: which shown rows are selected and the writes
 * over that selection. focusedSurface, focusFullscreen and blockLinkCopy have
 * separate entry points to avoid startup cycles with navigation and backend.
 * src/document never imports src/actions
 * (`npm run check:window`). SURFACE.txt lists every export; a name not on
 * SURFACE_BASE.txt needs a `# why:` justification.
 *
 * `selectedIds()` returns the complete subtree closure of the selection in
 * display order, including folded descendants. O(1) cached read, O(selected
 * blocks) to materialize after endpoint/tree changes. `singleSelectedId()`
 * returns the sole selected subtree root, or null for several roots.
 * `topSelected()` returns those selected roots, O(1) cached read; operations
 * that move/delete subtrees or enter an editor use it to address each unit once.
 * `commandTargetIds(top)` reads the selection (roots when top), else a live edit or
 * nothing, at the same cost as the selection read. `menuTargetIds(id)` scans the
 * selected IDs for membership in a multi-selection, otherwise returning [id].
 * `selectionMarkdown()` returns public clipboard Markdown in selected-root
 * order, always including descendants. O(selected subtree bytes);
 * an empty selection returns an empty string; no save or undo side effects.
 * `ownSelectionSurface(key, route?, parent?)` attaches selection to a rendered
 * lifetime under a Solid owner. Route change/unmount retires only its selection
 * and nested surfaces. O(1) registration/retirement plus selection notifications,
 * no I/O. `selectBlock`/`selectBlockSubtree` carry O(nesting) ancestry once; their optional
 * surface key defaults to the initiating editor's active surface; a pane's
 * outline has the key `paneSurface(paneId)`.
 * `blankOutlineSelection()` identifies the short-lived blank-space selection
 * in O(1). It lets gesture dispatch retire it without changing ordinary ranges.
 *
 * The writes (`cycleSelectionTasks`, `indentSelection`, `outdentSelection`,
 * `deleteSelection`, `mergeSelection`, `setSelectionHeading`,
 * `moveSelectionItems`) read the selection here and hand the blocks to the
 * document's verbs; `headingTargets(pointerId)` names the blocks a heading
 * command acts on.
 *
 * The cell selection: `cellSel(gridId?)` is the selected cells (a cell, range or seam) or null; with a grid id it
 * wakes only that grid's readers. `selectCells(sel)` installs one: the block selection is cleared and the edit ends
 * first. `replaceCellSelection` re-anchors it with no transition, `clearCellSelection` and `resetCellSelection`
 * clear it. A block selection clears it. `cellOwner(cell)` is a cell's edit owner key: an edit that starts under
 * an owner without its `sheet:` prefix clears the cell selection. `cellIsSelected`, `cellIsInRange` and `cellIsInLegacyRange` say which
 * cells a grid draws as selected; each wakes only that grid's readers.
 * `sheetSurfaceKey` names a grid on a host. `enclosingSheetSurface` unwraps one matching grid or returns
 * the input. `editingInSheet` checks a view's edit prefix. All three cost O(key length).
 *
 * Which command a key names: `installBindings(commands, overrides)` builds the one ranked binding table;
 * `commandFor(e, ctx)` and `editorCommandFor(e)` resolve a single chord against it,
 * `eventToBindingString` names an event as a binding, `shortcutBindingsConflict` compares two bindings, and
 * `isTabLikeEvent`, `isPermittedTabGesture` and `isWebviewReloadChord` classify an event.
 * `textFieldOf(target)` finds a form field or editing host in O(DOM depth); `hasTextCaret(target)`
 * checks for a text caret at the target, with an O(DOM depth) attribute fallback.
 *
 * Which handler a key or a paste goes to: `installDispatch(shell)` registers the ladder on
 * every window, with the handlers of the layers above this module handed in; `setKeybindingsSuspended` pauses
 * it while Settings records a binding.
 *
 * Press actions classify the input and target in O(DOM depth). The rendered
 * surface applies its edit, reveal, control or drag action. Outline bindings
 * register in O(1) and qualify empty-space clicks for Select All. */
export { ownSelectionSurface, selectionScope, selectedIds, singleSelectedId, isSelected, selectBlock, clearSelection,
  extendSelectionTo, hasSelection, blankOutlineSelection, selectionClaim, moveSelection, selectBlockSubtree,
  expandBlockSelection, topSelected, selectionMarkdown, type OutlineSelectionTarget } from "./selection";
export { cycleSelectionTasks, indentSelection, outdentSelection, deleteSelection, mergeSelection, moveSelectionItems,
  setSelectionHeading, headingTargets, commandTargetIds, menuTargetIds, paneSurface, surfacePane, selectCells } from "./selection";
export { cellSel, replaceCellSelection, clearCellSelection, resetCellSelection } from "./cellSelection";
export { cellOwner, cellIsSelected, cellIsInLegacyRange, cellIsInRange } from "./cellSelection";
export { sheetSurfaceKey, editingInSheet, enclosingSheetSurface } from "./cellSelection";
export { installBindings, commandFor, editorCommandFor, eventToBindingString, shortcutBindingsConflict, isTabLikeEvent,
  isPermittedTabGesture, isWebviewReloadChord, textFieldOf, hasTextCaret, type KeyContext } from "./keys";
export { installDispatch, setKeybindingsSuspended } from "./dispatch";
export { movedPastOutlinePress, primaryPress, sheetControlAt, sidebarControlAt, takeBulletPress, takePreviewPress, takeTextPress } from "./press";
export { bindLiveOutlineSelection, bindOutlineSelection, createOutlineOwner, OutlineBlankOwner, registerOutlineBlankZone } from "./outlinePress";
export { installTextareaPrimarySelectionGuard, PRIMARY_SELECTION_GUARD_PLACEHOLDER } from "./textareaPrimarySelection";
export { installMiddleClickPasteGuard } from "./middleClickPaste";
export { scrollHome, startEdgeAutoscroll, viewportPoint, type EdgeAutoscroll, EDGE_ZONE_PX, PRESS_ZONE_PX } from "./edgeAutoscroll";
export { dropSelection, setDragSelectionSuppressed } from "./dragSelectionGuard";
export { attachBlockSwipe, swipeDisabledByTags, type BlockSwipeAction } from "./blockSwipe";
export { bulkCollapseTarget } from "./collapseToggle";
export { createNearBlockMount } from "./createNearBlockMount";
export { flashTaskToggle } from "./justToggled";
export { paneSel, samePaneTarget, enterPaneSelect, exitPaneSelect, movePaneSelection, previousPaneSelectionTarget,
  nearestPane, nearestPaneInDirection, readingOrderPanes, takeBlockSelectionForPaneReturn, type PaneDirection } from "./paneSelect";
export { installEdgeSwipe } from "./edgeSwipe";
export { createCollapsedRevision } from "./collapsedRevision";
export { bindingAlternatives, shortcutValue } from "./shortcutBindings";
export { clearResultFolds, copiesIn, copyIn, embedView, fileView, folded, resultView, setFolds, type FoldCopy, type FoldView } from "./fold";
export { focusPageTrailing } from "./pageTrailing";
export { beginRowReorderDrag, rowReorderClickSuppressed, type RowDropTarget, type RowReorderOptions } from "./rowReorder";
export { beginDrag, beginEditGesture, bulletDragMoved, dragId, dropInd } from "./blockGestures";
export { followBlockSwipe, swipeRefNames, wireBlockSwipe, type BlockRowSwipeDeps } from "./blockSwipeWiring";
export { LONG_PRESS_DELAY, LONG_PRESS_MOVE_TOLERANCE, createLongPress, dispatchLongPressContextMenu, isLongPressContextMenu, type LongPressHandlers } from "./longPress";
export { RowPosition, bindRowHost, bindRowPosition, rowHostOf, rowPosition, rowPositionOf, selectAtPosition, type RowHost } from "./embedRowHost";
export { applySheetViewSlashAction } from "./sheetViewSlash";
export { selectionToolbarPlacement, trackSelectionToolbarHeight } from "./selectionToolbarPlacement";
export { focusableElements, trapTab } from "./focusableElements";
export { zoomInOnTarget, zoomOutOneLevel } from "./zoomCommands";
