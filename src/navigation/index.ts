// The one door that opens a page or a block somewhere: here, in a new tab (foreground or background), in the
// other pane, or in the right sidebar. Every link, menu item and command that opens a page or block at a
// destination calls `open`; the router, pane and sidebar verbs behind it are its backends. `current()` is the
// focused pane's router, the one answer to which pane is current.
//
// GH #283: ONE modified-click decision (`whereOf`), used by every surface that opens something (links,
// references, query and search results, the switcher's click and Enter, Favorites, Recent, namespaces, the
// calendar, Journals, Conflicts, crumbs, the reference count badge). A surface passes its pointer or key event:
//
//   plain click or Enter             → here (the surface's ordinary navigation, or its own action);
//   Shift+click                      → right sidebar (Tine's convention);
//   Ctrl(Win/Linux)/Cmd(macOS)+click → background tab;
//   middle-click, any modifiers      → background tab;
//   Alt+click                        → the other pane (GH #438).
//
// A surface that cannot open somewhere names the destinations it `allows`; any other modified click there means
// "here". A middle press keeps its background tab (a surface with nothing to open there ignores it).
//
// The Alt destination is the fourth step of GH #288's switcher ladder: Search and Quick Switcher rows long
// opened the other pane on Alt+click/Alt+Enter, and ordinary links had no mouse+modifier route to it after #283
// gave Ctrl/Cmd+click to background tabs. Interfaces stay modifier-free: there is no setting for this contract.
//
// Modifier precedence mirrors the switcher's guard chain (GH #288): a PURE Shift keeps the sidebar and a PURE
// Ctrl/Cmd keeps the background tab; Alt claims every chord it participates in (Shift+Alt and Ctrl+Alt
// included), and combined modifiers without Alt (shift+ctrl) keep plain-click meaning, so no novel chord shadows
// the established ones.
//
// GH #207 made the two halves around the click decision equally shared: `linkMouseDown` (the
// default-suppression a gesture needs BEFORE the click finishes) and `linkAuxClick` (the completed middle-click).
// Surfaces that skipped either half showed browser autoscroll / PRIMARY-paste or plain-click-only behavior
// instead of the contract.
import { blockRef, node } from "../document";
import { resolvePageTarget } from "../pageTargetResolution";
import type { PaneRouter } from "./router";
import { blockPageTarget, type PageTarget, type Route } from "../routeTypes";
export { pageTarget } from "../routeTypes";
import { focusedRouter, openRouteInOtherPane } from "./panes";
import { openBlockInSidebar, openPageInSidebar } from "../ui";
import { refClickZoom } from "../copySettings";

/** Where an open lands: in place, a new foreground tab, a new background tab, the other pane, the right sidebar. */
type Where = "here" | "tab" | "background" | "pane" | "sidebar";
/** A page, or a block on it when `block` is set (`blockPos` names an ID-less block by position). */
type OpenTarget = PageTarget & { block?: string; blockPos?: number[] };
/** A view that is not a page: the journals feed, the conflict queue, All pages, Namespaces, All graphs, a query. */
type ViewRoute = Extract<Route, { kind: "journals" | "conflicts" | "all-pages" | "namespaces" | "all-graphs" | "query" }>;
interface OpenOptions {
  /** The pane router a site's "here" and "tab" use; the focused pane when absent. */
  router?: PaneRouter;
  /** The pane an other-pane open is taken from; the focused pane when absent. */
  source?: string;
  /** How a block opens here: zoomed in (default), in place in its page, or as the ref-click-zoom setting says. */
  show?: "zoom" | "in-page" | "ref";
  /** "here" only: skip the pin redirect and tab reuse, as the router's own `inPlace` (the journals feed may still move to the pane that shows it). */
  inPlace?: boolean;
}

/** The destination a gesture means ("tab" is never a gesture): a click's or a key press's modifiers, and for a
 *  pointer its button. `allows` names the destinations the surface can open (all when absent); a modified click
 *  meaning another one opens here. `anyShift`: every Shift chord means the sidebar, not only a pure Shift
 *  (Logseq's Journals Shift-click, GH #1050). */
function whereOf(e: Pick<MouseEvent, "shiftKey" | "ctrlKey" | "metaKey" | "altKey"> & { button?: number },
  opts: { allows?: readonly Where[]; anyShift?: boolean } = {}): Exclude<Where, "tab"> {
  if (e.button === 1) return "background";
  const where = e.shiftKey && (opts.anyShift || !e.ctrlKey && !e.metaKey && !e.altKey) ? "sidebar"
    : !e.shiftKey && (e.ctrlKey || e.metaKey) && !e.altKey ? "background" : e.altKey ? "pane" : "here";
  return !opts.allows || opts.allows.includes(where) ? where : "here";
}

/** Suppress middle-button autoscroll and PRIMARY-paste (GH #207). Links also suppress Shift-range
 *  selection (GH #42). The Journals toolbar controls keep the browser's Shift default (GH #1050). */
function linkMouseDown(e: Pick<MouseEvent, "shiftKey" | "button" | "preventDefault">, suppressShiftSelection = true): void {
  if (e.button === 1 || (suppressShiftSelection && e.shiftKey)) e.preventDefault();
}

/** The auxclick half: a completed middle-click resolves to the background-tab destination on EVERY
 *  internal-link surface (GH #207). `openBackground` is the surface's own tab-opening action. Returns true when
 *  the event was consumed, so surfaces that also stopPropagation can do so conditionally. */
function linkAuxClick(e: Pick<MouseEvent, "button" | "preventDefault">, openBackground: () => void): boolean {
  if (e.button !== 1) return false;
  e.preventDefault();
  openBackground();
  return true;
}

/** Open a page, a block or a view at `where`. A string is a loaded block's id (one no longer loaded opens nothing). The target passes through with the
 *  fields the caller gives; a page target (no block) opens under the name `resolvePageTarget` gives (a
 *  fixed point, so a caller that resolved first gets the same name); a block target is never renamed. A background tab always opens in the
 *  focused pane, not necessarily the one holding the link (GH #87; pane focus tracking keeps the active
 *  pane across a middle-button press). Synchronous. Opening a block in the sidebar, a tab or the other pane
 *  writes nothing: OG stamps an `id::` only when a reference is created, and an ID-less block travels by
 *  position (`blockPos`, GH #623). An in-page block open may later save the ancestors it expands. */
function open(target: OpenTarget | string, where?: Where, opts?: OpenOptions): void;
function open(target: ViewRoute, where?: Exclude<Where, "sidebar">, opts?: OpenOptions): void;
function open(target: OpenTarget | ViewRoute | string, where: Where = "here", opts: OpenOptions = {}): void {
  // "here" and "tab" use the site's pane; a background tab always the focused one (GH #87).
  const router = () => (where === "here" || where === "tab") && opts.router || focusedRouter();
  if (typeof target !== "string" && !("name" in target)) {
    if (where === "here") router().openRoute(target, opts);
    else if (where === "pane") openRouteInOtherPane(target, opts.source);
    else router().openInNewTab(target, where === "tab");
    return;
  }
  const t = typeof target === "string" ? loadedBlock(target) : target;
  if (!t) return;
  const { block: locator, blockPos, ...page } = t;
  if (!locator) {
    if (where === "here" && opts.inPlace) router().openPageTarget(page, { inPlace: true });
    else if (where === "here") router().openPageTarget(page);
    else if (where === "sidebar") openPageInSidebar(page);
    else if (where === "pane") openRouteInOtherPane({ kind: "page", ...page }, opts.source);
    else router().openInNewTab({ kind: "page", ...resolvePageTarget(page) }, where === "tab");
    return;
  }
  const pos = blockPos ? { blockPos } : {};
  const block = { ...page, block: locator };
  const inPage = () => (opts.show === "ref" ? !refClickZoom() : opts.show === "in-page");
  if (where === "sidebar") openBlockInSidebar({ uuid: locator, page: page.name, pageKind: page.pageKind, path: page.path, blockPos });
  else if (where === "here" && inPage()) router().openPageAtBlock(block);
  else if (where === "here") router().zoomToBlock(block);
  else if (where === "pane") openRouteInOtherPane({ kind: "page", ...block, ...pos }, opts.source);
  else router().openInNewTab({ kind: "page", ...block, ...pos }, where === "tab");
}

function loadedBlock(id: string): OpenTarget | null {
  if (!node(id)) return null;
  const ref = blockRef(id);
  return blockPageTarget(ref, ref.uuid);
}

/** The page route of the focused pane, or of a route snapshot the caller already read. O(1), no I/O. */
function routedPage(route: Route = focusedRouter().route()): Extract<Route, { kind: "page" }> | undefined {
  return route.kind === "page" ? route : undefined;
}

export { linkAuxClick, linkMouseDown, open, routedPage, whereOf, type OpenTarget, type Where };
/** The focused pane's router: the current window's, or `windowId`'s. */
export { focusedRouter as current } from "./panes";
export { activePane, installPaneFocusTracking } from "./panes";
export { installMouseHistory } from "./mouseHistory";
export { resolvePageTarget };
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
export { blockLink, graphLink, isTineLinkId, pageLink, parseAppRoute, parseTineLink, type AppRoute } from "./deepLinks";

/** What the rest of the window reads from the router and the pane layout: routes, tabs, panes and their verbs. */
export { type PaneRouter, type PaneSnapshot, type Tab, flushSession, makeQueryRoute, pageTargetFromFeedPage, pageTargetFromRoute, pageTargetMatchesLoaded, resetTabsToJournals, resolveRouteBlock, restoreSession, routeTitle, sameRoute } from "./router";
export { type LayoutNode, adjustPaneSize, allPaneIds, closePane, createWindowLayout, currentLayoutWindowId, dropWindowLayout, firstPaneId, focusPane, focusedPaneId, installWorkspaceWindowCloser, layoutHasMultiplePanes, layoutPaneIds, layoutRoot, mainRouter, moveActiveTabInDirection, moveTabToPane, moveTabToSeamSplit, moveTabToSplitPane, openPdf, openPdfNotes, paneRouter, removePageTargetAcrossPanes, resetPaneLayoutToSingle, restorePaneLayout, rewritePageTargetAcrossPanes, rewritePagesAcrossPanes, setSplitRatio, splitPane, splitPaneAtSeam, splitRootAtEdge, togglePaneMaximize, visibleLayoutNode, windowOfPane } from "./panes";
