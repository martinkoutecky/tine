export { linkAuxClick, linkMouseDown, open, routedPage, whereOf, type OpenTarget, type Where } from "./open";
export { admitWrittenRoute, adoptPageRead, followChangedIdentity, followFileInViews } from "./writtenAdmission";
export { createPinnedPathRecovery, refusedPageOpen, type PinnedPathRefusal } from "./pinnedPathRecovery";
/** The focused pane's router: the current window's, or `windowId`'s. */
export { focusedRouter as current } from "./panes";
export { activePane, installPaneFocusTracking } from "./panes";
export { installMouseHistory } from "./mouseHistory";
export { PaneContext } from "./paneContext";
export { decodeNavIntent, navDirectionForKey, type NavDirection } from "./navProtocol";
export { openJournalDay, openJournalsFromClick, readJournalTarget } from "./journalsNavigation";
export { requestAppQuit } from "./appQuit";
export { observeViewportWindow } from "./viewportWindow";
export { installSessionActivity } from "./sessionActivity";
export { createSafeCloseCoordinator } from "./safeClose";
export { subscribeCurrentPage } from "./currentPage";
export {
  applyParsedSession, buildPersistedSession, followPagesInRetained, followPagesInSession, hasRestoredSession,
  installWorkspacePersistence, installWorkspaceWindowSession, parsePersistedSession, prepareWorkspaceRecovery, setSessionWorkspaceId,
  type ParsedWindow, type PersistedSession, type WorkspaceWindowSession,
} from "./session";
export { configuredHomePage, goHome, openConfiguredHomePage } from "./homePage";
export { appBackAvailable, dispatchAppBack } from "./appBack";
export { createAndroidRootCloseCoordinator, exitAndroidActivity, installAndroidBackHandler } from "./androidBack";
export { blockLink, graphLink, pageLink } from "./deepLinks";
export { PageLoadError } from "./PageLoadError";

/** What the rest of the window reads from the router and the pane layout: routes, tabs, panes and their verbs. */
export { type PaneRouter, type PaneSnapshot, type Tab, flushSession, makeQueryRoute, pageTargetFromFeedPage, pageTargetFromRoute, resetTabsToJournals, resolveRouteBlock, restoreSession, routeTitle, sameRoute } from "./router";
export { type LayoutNode, adjustPaneSize, allPaneIds, canCloseTab, closePane, createWindowLayout, currentLayoutWindowId, dropWindowLayout, firstPaneId, focusPane, focusedPaneId, installWorkspaceWindowCloser, layoutHasMultiplePanes, layoutPaneIds, layoutRoot, moveActiveTabInDirection, moveTab, openPdf, openPdfNotes, paneRouter, removePageTargetAcrossPanes, resetPaneLayoutToSingle, restorePaneLayout, rewritePageTargetAcrossPanes, rewritePagesAcrossPanes, setSplitRatio, splitPane, splitPaneAtSeam, splitRootAtEdge, tabsOf, togglePaneMaximize, visibleLayoutNode } from "./panes";
export { holdReadingPlace } from "./readingPlace";
export { focusedSurfaceOwner } from "./focusedSurface";
export { pdfNavigationIntent } from "./pdfNavigation";
export { isHomeRouteName } from "./homePage";
export { parseExternalLink } from "./deepLinks";
export { withFileConsent } from "./fileConsent";
export { openOutboundLink, reportLinkOpenFailure } from "./outboundLink";
export { openWrittenLink } from "./writtenLink";
export { computePaneGeometry, inDirection, nearestPaneInDirection, type PaneDirection, type PaneEdgeSide } from "./paneGeometry";
