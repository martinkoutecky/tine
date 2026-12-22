/** The document module: the frontend's loaded pages, every edit to them, undo,
 * and their persistence. This file is the only door; production code outside
 * src/document imports from here (guard: boundary.guard.test.ts).
 * SURFACE.txt lists every export; new exports after batch 02b need a `# why:` justification.
 *
 * Reading. `existingBlockId(raw, format, facts?)` reads authored identity from
 * an exact buffer; editor facts take precedence and mismatched facts throw.
 * O(block bytes): loaded parser-owned absence avoids a parse; unknown/possible
 * identity uses cached parser regions. Callers need no knowledge of the seeds.
 * `node(id)`, `childIds`, `pageRoots`, `loadedPage`, `feedNames`,
 * `isLoaded` read the live Solid store on each call. Call them inside a tracking
 * scope (JSX, memo, effect) to re-render on change; a value read once in setup
 * is a snapshot, not a subscription. Returned values are readonly.
 * `loadedPage` reads an exact slot. `pageByName` also accepts native identity
 * matches once the parser is available.
 * `loadRoutedPage` admits the first routed graph page and enables saves even
 * when no journal feed has loaded; O(blocks of that page), and an unsafe
 * replacement leaves the current edit intact. Satellite/scratch loads use
 * `ensurePageLoaded` and cannot enable persistence.
 *
 * Editing. Change a page only through an intent exported here (`setRaw`,
 * `splitBlock`, `moveBlocksRelative`, `setBlockProperty`, ...). An intent updates the
 * model and marks the page dirty; user edits also record undo (`ensureBlockId`
 * stamps an id without undo). `withUndoUnit` groups the synchronous mutations
 * of its callback into one undo step; it does not span awaits. A new intent
 * lives in the matching `edits/*.ts` file. In-memory-only changes (no save, no undo):
 * `revealNode` (expand for find) and the page-header edit begin/finish pair.
 * `lookupOutlinePasteIds` asks the host about the incoming ID claims in batches
 * of up to 128. It returns null when the target changes and treats uncertain
 * IDs as held on lookup failure. The insert checks loaded holders and applies
 * the kernel's answer in the same synchronous edit.
 * `blockPositionRef` and `settleBlockRef` let a saved session name an ID-less
 * zoomed block by position: navigation never writes an `id::`. `persistBlockRefTarget`
 * stamps the target ID and edits the source only once the target's published
 * bytes carry that ID (STEP3 §8, Q2). A crash between the two may leave an
 * unreferenced ID, never a dangling reference. Failure returns null or false.
 * Cost is one target save, plus a page lookup when the target is not loaded.
 * `ensurePagePropertyOnKeyPage` writes a property declaration on its normalized
 * key page: one page read, then one guarded page edit. It rejects
 * graph changes, conflicts and read-only pages; callers report the error.
 *
 * `journalDraft` observes one page's editor, instance and file revision in O(1);
 * a `held` draft proves nothing about who wrote its text.
 *
 * Saving. The graph's page host (tine-store `page_host`) owns every page
 * write; `host/wiring.ts` is this window's client of it and the only caller of
 * the `page_*` commands (I-1). Pages are sent as whole-page snapshots, never
 * as operations. Each edit specifies its kind. The client sends the page
 * after a short debounce on the version its text was installed at, and the
 * host saves it and answers. A crash-recovery draft exists only while the page
 * is conflicted, its save failed, or a host operation holds it; an ordinary edit
 * that a whole-app crash beats its save is not recovered (storage contract).
 * Input on a page whose file changed meanwhile becomes a conflict the host
 * reports; `resolveConflict` sends Keep mine on the disk state the conflict
 * showed, or takes the host's text for Use disk. A block entering editing
 * opens its page in the host (`bindHost` binds the window after a graph load).
 * After explicit draft adoption, `bindHost({ refreshLoaded: true })` also takes
 * fresh host text for loaded view-only pages, including unpublished conflicts;
 * one temporary Open/Close per loaded graph page, with input already frozen.
 * Multi-page intents that move blocks between pages run `persistTransfer`: the
 * pages freeze, their input drains, and one host move per source carries the
 * blocks; a crash between moves can leave a block in both pages, never in
 * neither (§8). Other multi-page intents are independent page edits.
 * `flushPage` / `flushAll` wait until the host published the input (`settle`).
 * An incomplete page-header draft remains unsent without an autosave toast;
 * exiting that editor reports invalid syntax once. Creating a page file goes
 * through `createPage`, which refuses locally with a typed `CreatePageRefusal`,
 * distinct from a disk conflict (an existing file). Kinds are O(1) bookkeeping
 * per edit and no disk bytes.
 *
 * Outside changes. A page the host holds for this window takes disk changes
 * as host mail: its text when it is clean and unheld, a reported conflict over
 * input. `applyGraphChange` handles one watcher event for other pages using
 * `reloadDisposition`: an own-save echo keeps content and undo; a clean page
 * reloads, unless it is being edited or moved (then the change is deferred);
 * a clean removed page that is not being edited leaves its route;
 * results that land after a graph switch are dropped (I-20). This module never imports the router: route
 * and feed effects go through handlers the app installs
 * (`installExternalChangeUiHandler`, `installAliasDraftRouteHandler`,
 * `installHistoryRouteContextAdapter`). An effective title change uses the
 * exact physical path to rekey navigation, loaded page ownership and its save
 * baseline in that order. The UI installs `installPageIdentityNavigation`;
 * rekeying refuses a name collision or an unsafe external reload.
 * `applyGraphChangesBulk` applies a checkout-sized batch with one revision
 * bump, at most one feed restart and one summary toast. With "always ask"
 * (conflictPolicy.ts) the one silent case, a loaded clean page, is held for its
 * bar instead; `deliverPendingChanges` is the focus-return sweep.
 * Own publication summaries refresh loaded unheld physical owners through
 * the same safe-reload gate, bypassing the outside-change policy. Working-set
 * read admission uses local generations, with one bounded reread; see
 * `docs/storage-contract.md`. */
export { onDocumentChange, type DocumentChange } from "./changeNotice";
export { holdsDayDestination, journalFeedDestination, loadedDayDestination, sameDayDestination, selectedJournalDay, writtenProposal, type DayDestination, type PageFollower, type PageLocation, type RenameTarget } from "./dayDestination";
export { blockIsGridView, blockIsOpaqueSheetView, collapseEpochOf, node, onBlockRawChanged, onPageRawChanged, someBlockInTrees, childIds, pageRoots, loadedPage, loadedPageByPath, feedNames, isLoaded, formatForBlock, formatForPage, mainPages, pageByName, pageReadOnly, sourceFormatForPage } from "./model";
export type { ReadonlyFeedPage as FeedPage, ReadonlyNode as Node } from "./model";
export { trackAssetWrite } from "./assetWrites";
export { applyLiveResolution, bindHost, conflictReason, conflicts, consumedAnswer, createPage, CreatePageRefusal, deliverPendingChanges, flushAll, flushAllUnsettled, flushPage, installAliasDraftRouteHandler, isConflicted, journalDraft, liveConflictDraft, isDirty, isSaving, onHostPageReady, readUnsavedReport, resolveConflict, subscribeOwnerFlush, watchCapture, type UnsavedEntry, type UnsavedReport, type UnsavedState } from "./host/wiring";
export { applyGraphChange, applyGraphChangesBulk, installExternalChangeUiHandler } from "./external";
export { admitRead } from "./readAdmission";
export { evictIfNeeded } from "./workingSet";
export { admitPageFile, admitSelectedJournalDay, appendFeed, deletePage, ensurePageLoaded, journalFeedTarget, journalWorkingPage, loadFeed, loadGuidePages, loadedJournalDestinations, loadRoutedPage, pageLoadRefusalMessage, pinPageNearViewport, pinPageWhileDrafting, registerPaneRouteProvider, registerSelectedRootsProvider, reportPageLoadRefusal, resetStore, restoreTodayJournalInFeed, type PageLoadRefusal } from "./workingSet";
export { followPageIdentity, installRenameRefreshHandler, renamePageOnDisk } from "./graphRewrite";
export { graphRewriteFrozen, tryFreezeGraphRewrite } from "./graphRewriteState";
export { emptyPage, formatOfFile, captureEmptyPage, favoritesArrangementPage, favoritesArrangementBlocks, journalSectionsPage, exportsPage, queryBlockRaw, resolveGuideBlockRef, resolveGuidePageDto, captureScratchPage, journalTemplatePage, demoJournalPage, queryWorkspacePage } from "./convert";
export { depthOf, depthsOf, nextVisible, prevVisible, selectionOrder, visibleOrder, visibleOrder as pageVisibleOrder } from "./tree";
export { commentsFirst } from "./commentOrder";
export { bodyScopeOf, commentBodyChildren, commentMessageIds, commentThreadVisibleOrder, datedThreadRoot, hasMessageDate, isCommentId, threadRootOf, threadRootsOf } from "./commentThreads";
export type { OutlineScope } from "./tree";
export { historyReplaying, installHistoryRouteContextAdapter, redo, toggleUndoRedoMode, undo, undoTopTag, withUndoUnit } from "./history";
export { captureTyping, editingAddress, blockHasFoldableBody, blockHasPageEmbed, blockHasQueryBody, canIndentBlock, deleteBlock, ensureEmptyBlock, exitMultilineBlock, indentBlock, insertEmptyChildBlock, insertOutlineAfter, insertOutlineBefore, insertSiblingAfterSubtree, insertOutlineChildren, insertEditorOutline, mergeWithNext, mergeWithPrev, outdentBlock, replaceChildOrders, rawToWrite, revealNode, setCollapsed, setRaw, splitBlock } from "./edits/blocks";
export type { PendingEdit } from "./edits/blocks";
export type { HeadingState } from "./edits/properties";
export { reportQueryFoldOption, storedFold } from "./edits/queryFoldOption";
export { seenPageSnapshot } from "./seenSnapshot";
export { pasteClipboardPayload, lookupOutlinePasteIds, type PasteIdLookup } from "./edits/paste";
export { appendToTodayJournal, appendQueryBlock, captureToPage } from "./edits/capture";
export { installShareReveal, listShareIntake } from "./edits/share";
export { beginPageHeaderEdit, blockPageReadOnly, blockProperty, blockWritable, pageEditable, propertyHomeEditable, collapsibleDescendantIds, expandAncestors, finishPageHeaderEdit, isOwnNumberedList, makeOwnNumberedList, orderedListMarker, pageAliasNames, pageHeaderProperties, pageOpening, promotePagePreamble, readPageProperties, readPageProperty, readSchedule, removeOwnNumberedList, setBlockProperty, setCellProperty, setCollapsedDeep, setCollapsedTrees, setEmbedRootFold, setHeading, setPageProperty, setSchedule, stopOwnNumberedListOnEmptyEnter, toggleBlockProperty, toggleListItemAtIndex, toggleOwnNumberedList, writeFoldBatch } from "./edits/properties";
export { ensurePagePropertyOnKeyPage } from "./edits/propertyDeclaration";
export { blockExternalId, blockPositionRef, blockRef, ensureBlockId, existingBlockId, isBlockRefUuid, persistBlockRefTarget, resolveBlockRef, settleBlockRef } from "./edits/identity";
export { blockSubtreeMarkdown, buildClipboardPayload, dashedOutlineBlockLines, exportNodesFor, type ExportNode } from "./edits/serialize";
export { pasteAsLinkEdit } from "./edits/pasteAsLink";
export { ResultWriteTargetContext, liveWriteTarget, noticeChangedResults, resolveResultRow, type ResultRow } from "./resultWriteTarget";
export { cycleTasks, deleteRoots, indentRoots, mergeBlocks, outdentRoots, setHeadings } from "./edits/manyBlocks";
export { extendFeedForScroll, isBlockMoving, moveBlocksRelative, moveBlockFeed, moveItem, moveRoots, nextVisibleOrExtend, setFeedExtender, withBlockMoving } from "./edits/moves";
export { installPageIdentityNavigation, rekeyPageIdentityByPath } from "./workingSet";
export { outlineKnown, pageInstanceGeneration } from "./instance";
export { retireFeedPages } from "./workingSet";
export { carryUnfinished, dayMovePlan, moveDayBlocks } from "./edits/carry";
export { cancelClipboardCutGrant, clearClipboardPayload, clipboardWriteRevision, peekClipboardPayload, type ClipboardPayloadData, type ClipboardPayloadSlot } from "./clipboardSlot";
export { blockNodeBinding } from "./nodeBinding";
export { annotationInfo, annotationInfoForBlock, isAnnotationBlock, pdfAssetFile, pdfFileForPage, resolveAnnotationPdf } from "./annotation";
export { propertyEditorSession } from "./propertySession";
export { ResultsTicket } from "./queryResultsEpoch";
export { activeSurface, captureEditInstance, captureEditIntent, captureHistoryEditorContext, caretRequest, clearFocusSurface, editingId, editingOwner, editingSurface, endEdit, endEditForSurface, focusSurfaceFor, isEditingId, noteSurfaceFocused, prepareEditEntry, registerEditEntryGuard, registerEditExitGuard, registerHistoryEditorTarget, restoreHistoryEditorContext, startEditing, takeCaretFor, takeHistoryEditorSelectionFor, type CaretPos, type EditorSelection, installEditEffects } from "./editorController";
export { installSidebar } from "./sidebar";
