export { linkAuxClick, linkMouseDown, open, routedPage, whereOf, type OpenTarget, type Where } from "./open";
export { admitWrittenRoute, adoptPageRead, followChangedIdentity } from "./writtenAdmission";
export { createPinnedPathRecovery, refusedPageOpen, type PinnedPathRefusal } from "./pinnedPathRecovery";
/** The focused pane's router: the current window's, or `windowId`'s. */
export { focusedRouter as current } from "./panes";
export { activePane, installPaneFocusTracking } from "./panes";
export { installMouseHistory } from "./mouseHistory";
export { scheduleSessionSave } from "../sessionPersistence";
export { decodeNavIntent, navDirectionForKey, type NavDirection } from "./navProtocol";
export { openJournalDay, openJournalsFromClick, openTodayInSidebar, readJournalTarget } from "./journalsNavigation";
export { requestAppQuit } from "./appQuit";
export { observeViewportWindow } from "./viewportWindow";
export { installSessionActivity } from "./sessionActivity";
export { createSafeCloseCoordinator } from "./safeClose";
export { subscribeCurrentPage } from "./currentPage";
export {
  applyParsedSession, buildPersistedSession, discardWorkspaceRestoreEvidence, hasRestoredSession,
  installWorkspacePersistence, installWorkspaceWindowSession, parsePersistedSession, prepareWorkspaceRecovery, setSessionWorkspaceId,
  type ParsedWindow, type PersistedSession, type WindowGeometry, type WorkspaceWindowSession,
} from "./session";
export { tabDepths } from "./tabTree";
export { appBackAvailable, dispatchAppBack } from "./appBack";
export { createAndroidRootCloseCoordinator, exitAndroidActivity, installAndroidBackHandler } from "./androidBack";
export { blockLink, graphLink, pageLink, parseAppRoute, parseTineLink, type AppRoute } from "./deepLinks";

/** What the rest of the window reads from the router and the pane layout: routes, tabs, panes and their verbs. */
export { type PaneRouter, type PaneSnapshot, type Tab, flushSession, makeQueryRoute, pageTargetFromFeedPage, pageTargetFromRoute, resetTabsToJournals, resolveRouteBlock, restoreSession, routeTitle, sameRoute } from "./router";
export { type LayoutNode, adjustPaneSize, allPaneIds, closePane, createWindowLayout, currentLayoutWindowId, dropWindowLayout, firstPaneId, focusPane, focusedPaneId, installWorkspaceWindowCloser, layoutHasMultiplePanes, layoutPaneIds, layoutRoot, mainRouter, moveActiveTabInDirection, moveTabToPane, moveTabToSeamSplit, moveTabToSplitPane, openPdf, openPdfNotes, paneRouter, removePageTargetAcrossPanes, resetPaneLayoutToSingle, restorePaneLayout, rewritePageTargetAcrossPanes, rewritePagesAcrossPanes, setSplitRatio, splitPane, splitPaneAtSeam, splitRootAtEdge, togglePaneMaximize, visibleLayoutNode, windowOfPane } from "./panes";
export { captureReadingViewport, readingScrollerSelector } from "./readingViewportAnchor";
