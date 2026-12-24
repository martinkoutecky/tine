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
 * `ownSelectionSurface(key, route?, parent?, options?)` registers a view.
 * PageView supplies route equality and an embed its source observer. A
 * block selection ends with any registered ancestor. A sheet uses the
 * outermost place and its route. Registration costs O(1), plus notifications.
 * `selectBlock` and `selectBlockSubtree` capture O(nesting) ancestry once.
 * The default is the active editor surface. Pane keys use `paneSurface(paneId)`.
 * `blankOutlineSelection()` identifies the short-lived blank-space selection
 * in O(1). It lets gesture dispatch retire it without changing ordinary ranges.
 *
 * The writes (`cycleSelectionTasks`, `indentSelection`, `outdentSelection`,
 * `deleteSelection`, `mergeSelection`, `setSelectionHeading`,
 * `moveSelectionItems`) read the selection here and hand the blocks to the
 * document's verbs; `commandTargetIds(false, pointerId)` names the blocks a heading
 * command acts on.
 *
 * The cell selection: `cellSel(gridId?)` is the selected cells (a cell, range or seam) or null; with a grid id it
 * wakes only that grid's readers. `selectCells(sel)` installs one: the block selection is cleared and the edit ends
 * first. A registered cell survives redraw under the same place and route. Departure ends it, and so does an
 * enclosing embed's text leaving its block or page property. Initial capture costs O(nesting).
 * `replaceCellSelection` re-anchors it with no transition. `clearCellSelection` clears it. A block selection
 * clears it. `cellOwner(cell)` is a cell's edit owner key: an edit that starts under
 * an owner without its `sheet:` prefix clears the cell selection. `cellIsSelected`, `cellIsInRange` and `cellIsInLegacyRange` say which
 * cells a grid draws as selected; each wakes only that grid's readers.
 * `sheetSurfaceKey` names a grid on a host, `querySurfaceKey` the sheet of one query there. `enclosingSheetSurface`
 * unwraps the query and one matching grid. `editingInSheet` checks a view's edit prefix. All cost O(key length).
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
 * Where a floating piece stands in the visible window: `floatingPosition` answers once for a piece against an
 * anchor, `holdFloating` places a fixed box and keeps it reachable until stopped, `fitTooltip` places a hover
 * label, and `placePopover` is their above-or-below arithmetic.
 *
 * Press actions classify the input and target in O(DOM depth). The rendered
 * surface applies its edit, reveal, control or drag action. Outline bindings
 * register in O(1) and qualify empty-space clicks for Select All. */
export { ownSelectionSurface, selectionScope, selectedIds, singleSelectedId, isSelected, selectBlock, clearSelection,
  extendSelectionTo, hasSelection, blankOutlineSelection, moveSelection, selectBlockSubtree,
  expandBlockSelection, topSelected, selectionMarkdown } from "./selection";
export { cycleSelectionTasks, indentSelection, outdentSelection, deleteSelection, mergeSelection, moveSelectionItems,
  setSelectionHeading, commandTargetIds, paneSurface, surfacePane, selectCells, clearCellSelection } from "./selection";
export { cellSel, replaceCellSelection, type CellSel, type ColSeamSel, type RangeSel, type RowSeamSel, type SheetCellCtx, type SheetPoint, type SheetSel } from "./cellSelection";
export { cellOwner, cellIsSelected, cellIsInLegacyRange, cellIsInRange } from "./cellSelection";
export { sheetSurfaceKey, querySurfaceKey, editingInSheet, enclosingSheetSurface } from "./cellSelection";
export { commandFor, editorCommandFor, eventToBindingString, shortcutBindingsConflict, isTabLikeEvent,
  isPermittedTabGesture, isWebviewReloadChord, setKeybindingsSuspended, textFieldOf, hasTextCaret } from "./keys";
export { primaryPress, sheetControlAt, sidebarControlAt, takeBulletPress, takeTextPress } from "./press";
export { bindLiveOutlineSelection, bindOutlineSelection, createOutlineOwner, OutlineBlankOwner, registerOutlineBlankZone } from "./outlinePress";
export { installMiddleClickPasteGuard } from "./middleClickPaste";
export { dropSelection, setDragSelectionSuppressed } from "./dragSelectionGuard";
export { attachBlockSwipe } from "./blockSwipe";
export { bulkCollapseTarget } from "./collapseToggle";
export { createNearBlockMount } from "./createNearBlockMount";
export { flashTaskToggle } from "./justToggled";
export { paneSel, samePaneTarget, exitPaneSelect, takeBlockSelectionForPaneReturn } from "./paneSelect";
export { installEdgeSwipe } from "./edgeSwipe";
export { createCollapsedRevision } from "./collapsedRevision";
export { fitTooltip, floatingPosition, holdFloating, placePopover } from "./floating";
export { bindingAlternatives, shortcutValue } from "./shortcutBindings";
export { clearResultFolds, copiesIn, copyIn, embedView, fileView, folded, resultView, setFolds, type FoldCopy, type FoldView } from "./fold";
export { focusPageTrailing } from "./pageTrailing";
export { beginRowReorderDrag, rowReorderClickSuppressed, type RowDropTarget } from "./rowReorder";
export { beginDrag, beginEditGesture, bulletDragMoved, dragId, dropInd } from "./blockGestures";
export { followBlockSwipe } from "./blockSwipeWiring";
export { LONG_PRESS_DELAY, createLongPress, isLongPressContextMenu } from "./longPress";
export { bindRowHost, bindRowPosition, rowPosition, rowPositionOf, selectAtPosition, type RowHost } from "./embedRowHost";
export { installBlockSelectionDrag } from "./blockDrag";
export { copyRich, normalizeClipboardText, readClipboardText, writeClipboardAssetFile, writeClipboardImage, writeClipboardText, writeClipboardTextStrict } from "./clipboard";
export { bindCollapseCommandSurface, collapseCommandRow, queryResultFolds, queryResultLists, registerQueryResultFold, registerQueryResultList, type QueryResultList } from "./collapseCommandSurface";
export { opensRowContextMenu, shouldOpenBlockContextMenu, shouldOpenTextContextMenu } from "./contextMenuPolicy";
export { ctrlArrowAlias, editorKey, type EditorNavigationKey, type EditorOriginalKey } from "./ctrlArrowAlias";
export { blurFocusedEditor, dispatchFocusedEditorCommand, focusedEditorCommandBridge, registerFocusedEditorCommandBridge, type MobileEditorCommandId } from "./editorCommandBridge";
export { focusableElements, trapTab } from "./focusableElements";
export { focusOnMount } from "./focusOnMount";
export { dismissOnOutsidePointer, dismissTopTransient, overlayWindowId, registerModalLayer, registerTransientLayer, topTransientLayer, type TransientLayer } from "./transientLayers";
export { selectionActionLabel } from "./SelectionActionLabel";
export { SELECTION_ACTIONS, type SelectionAction, essentialSelectionActions, secondarySelectionActions } from "./selectionActions";
export { registerCommands, registerDynamicCommands, registerMenuSection, type CommandRegistry, type DynamicCommand, type DynamicCommandSource, type MenuActionItem } from "./commandRegistry";
