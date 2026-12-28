import { t as translate } from "../i18n";
import { revealOutlineBlock } from "./outlineViewport";
// Tab-based routing with per-tab navigation history. Each tab holds a back/
// forward stack of routes; the active tab's current route drives the page view.
// Middle-click opens links in a new tab. The whole tab session is persisted, so
// relaunching restores every tab in order, with its zoom state, and the same tab
// focused. Outside src/navigation/ the focused pane's router is read as `current()`.

import { batch, createMemo, createRoot, createSignal, type Accessor } from "solid-js";
import { pushRecent } from "../ui";
import { GUIDE_DISPLAY_PREFIX, fromFile, fromRow, highlightAssetOrName, isGuide, resolveForPlacement, sameDestination } from "../names";
import { scheduleSessionSave as persist, sessionPersistence } from "./sessionPersistence";
import { resolveBlockRef, settleBlockRef, expandAncestors, extendFeedForScroll } from "../document";
import { backend } from "../interface";
import { graphOwner, readOwned } from "../owned";
import { renderedBlocks } from "../modeHooks";
import { navReuseTabs } from "../prefs/state";
import { isMobilePlatform } from "../nativeChrome";
import type { PageKind } from "../types";
import { retirePdfNavigationIntent } from "./pdfNavigation";
import { PDF_VIEW, notifyNavigation, routeStateHandler, type PageFollower, type PageLocation, type PageTarget, type QueryPresentation, type QueryRoute, type QueryRoutePatch, type PdfRoute, type Route } from "./routeTypes";
import { mainWindow } from "../windowRealm";
import { readingPlaceOf, restoreReadingPlace, type ReadingPlace } from "./readingPlace";
import {
  moveTabOutOfGroup as treeMoveOutOfGroup, moveTabSubtree, removeTabPromoting,
  rootSlot, setTabCollapsed as treeSetCollapsed, settleTabTree,
} from "./tabTree";

/** One logical page plus its optional concrete graph-relative file owner. */

type BlockTarget = PageTarget & { block: string };

export function pageTargetFromRoute(route: Route): PageTarget | null {
  if (route.kind !== "page") return null;
  const { block: _block, blockPos: _blockPos, ...target } = fromRow(route);
  return target;
}

export function pageTargetFromFeedPage(page: { name: string; kind: PageKind; id?: string }): PageTarget {
  return page.id ? fromFile(page.id, page.name, page.kind) : fromRow({ name: page.name, pageKind: page.kind });
}

export interface Tab {
  id: string;
  // Navigation history (back/forward stack) and the cursor into it.
  history: Route[];
  pos: number;
  pinned: boolean;
  /** The tab this one is nested under (same pane), or null for a root. The tab
   *  array is the tree in depth-first order (T1/T2, src/navigation/tabTree.ts). */
  parent: string | null;
  /** Hides this tab's descendants in the sidebar Tabs list only (GH #704). */
  collapsed: boolean;
}

export interface SerializedTab {
  history: Route[];
  pos: number;
  pinned: boolean;
  /** Index of the parent tab in the same snapshot (always earlier); omitted
   *  for a root, so a session without nesting is byte-identical to v1. */
  parent?: number;
  /** Present (true) only for a collapsed tab that has children. */
  collapsed?: true;
}

export interface PaneSnapshot {
  tabs: SerializedTab[];
  activeIndex: number;
  scrolls?: (number | null)[];
}

export interface AdoptedTab {
  history: Route[];
  pos: number;
  pinned: boolean;
  scroll: number | null;
}

export interface PaneRouter {
  paneId: string;
  /** The pane closed: drop its browser history entries. O(entries). */
  retireMobileHistory(): void;
  /** O(1) read of this pane's session-local foreground navigation revision.
   * Foreground routes, history, tab activation and closing the active tab advance it. Background
   * tab creation or closure, page-target rewrites/removals, route replacement, query edits
   * and session reset do not. It is neither persisted nor shared across windows. */
  routeIntentRevision(): number;
  tabs: Accessor<Tab[]>;
  activeId: Accessor<string>;
  setScrollerElement(el: HTMLElement | null): void;
  /** The element that scrolls this pane, while it has one. */
  scroller(): HTMLElement | null;
  activeTab(): Tab;
  tabRoute(t: Tab): Route;
  route(): Route;
  /** Whether the shown page is the one `target` opens; zooming into it changes nothing. A day without a file is its
   *  name, for a target that holds no path: its proposed path is no file a name could own. */
  shows(target: PageTarget): boolean;
  restoreScrollFor(r: Route): void;
  /** Record the currently displayed route as a real foreground activation.
   *  Session restore/preload deliberately do not call this boundary. */
  activateCurrentRoute(): void;
  openWrittenPage(r: Extract<Route, { kind: "page" }>, admitted: boolean, where: "replace" | "here"): void;
  admitting(r: Route): boolean;
  ownsWrittenSource(r: Route): boolean;
  reusePendingWritten(name: string): boolean;
  openPageTarget(target: PageTarget, opts?: { inPlace?: boolean }): void;
  /** Navigate this pane to a route that is not a page (a PDF tab reads no file until mounted). Cost O(tabs). */
  openRoute(route: Exclude<Route, { kind: "page" | "invalid" }>, opts?: { inPlace?: boolean }): void;
  /** Save the active reader's page/zoom in its route; invalid values are ignored. */
  updateActivePdfViewState(state: { page?: number; scale?: number }): void;
  /** Close the reader tab, returning through history or Journals if needed. */
  closePdf(): Promise<boolean>;
  updateActiveQuery(patch: QueryRoutePatch): void;
  settleActiveBlock(): void;
  replaceActiveRoute(route: Route): void;
  resetTabsToJournals(): void;
  /** Show `shown` in place of the current entry, without history (the layout's one-feed settlement). */
  showInstead(shown: Route): void;
  /** Zoom the active tab out to its whole page (a no-op off a page). */
  zoomOut(): void;
  zoomToBlock(target: BlockTarget): void;
  openPageAtBlock(target: BlockTarget): void;
  openInNewTab(r: Route, foreground?: boolean): void;
  rewritePageTarget(from: PageLocation, to: PageLocation): void;
  rewritePages(follow: PageFollower): void;
  removePageTarget(target: PageLocation, deletedPath?: string): void;
  canGoBack(): boolean;
  canGoForward(): boolean;
  goBack(): void;
  goForward(): void;
  setActiveTab(id: string): void;
  closeActiveTab(): void;
  closeTab(id: string): Promise<void>;
  reopenClosedTab(): void;
  activateAdjacentTab(dir: 1 | -1): void;
  activateNextTab(): void;
  activatePrevTab(): void;
  togglePin(id: string): void;
  reorderTab(dragId: string, targetId: string): void;
  moveTabToIndex(tabId: string, index: number): void;
  /** Sidebar tree drag (GH #704): move the tab and its subtree right before
   *  `beforeId` (null: the end) at `depth`, clamped to what the slot allows. */
  moveTabInTree(tabId: string, beforeId: string | null, depth: number): void;
  /** "Move out of group": one level up, right after the parent's subtree. */
  moveTabOutOfGroup(tabId: string): void;
  setTabCollapsed(tabId: string, collapsed: boolean): void;
  extractTabForAdoption(id: string): { tab: AdoptedTab; emptied: boolean } | null;
  extractActiveTabForAdoption(): { tab: AdoptedTab; emptied: boolean } | null;
  adoptTab(tab: AdoptedTab, foreground?: boolean, index?: number): void;
  snapshot(): PaneSnapshot;
  restoreSnapshot(snapshot: PaneSnapshot): boolean;
  duplicateActiveSnapshot(): PaneSnapshot;
  scheduleSessionSave(): void;
  flushSession(): Promise<void>;
  restoreSession(): Promise<void>;
}

export function tabRoute(t: Tab): Route {
  return t.history[t.pos];
}

export function routeTitle(r: Route): string {
  if (r.kind === "journals") return translate("navigation-prose-journals");
  if (r.kind === "conflicts") return translate("navigation-prose-conflicts");
  if (r.kind === "all-pages") return translate("navigation-prose-all-pages");
  if (r.kind === "namespaces") return translate("sidebar-namespaces-title");
  if (r.kind === "all-graphs") return translate("command-go-all-graphs");
  if (r.kind === "pdf") return r.label.trim() || r.filename;
  if (r.kind === "written") return r.text;
  if (r.kind === "invalid") return r.title;
  if (r.kind === "query") {
    const source = r.source.trim().replace(/\s+/g, " ");
    return source ? translate("navigation-prose-search-source", { source: source.slice(0, 36) + (source.length > 36 ? "…" : "") }) : translate("navigation-prose-search");
  }
  if (r.name === `${GUIDE_DISPLAY_PREFIX}Tine Guide`) return translate("navigation-prose-guide");
  if (isGuide(r.name)) return r.name.slice(GUIDE_DISPLAY_PREFIX.length);
  return highlightAssetOrName(r.name);
}

/** The live store key of the block a page route zooms into, or null while it is not
 * loaded or no longer found. A saved ID-less zoom resolves by its position path; a
 * runtime key stays valid after a reference stamps an `id::` on the block. */
export function resolveRouteBlock(r: Route): string | null {
  if (r.kind !== "page" || !r.block) return null;
  return resolveBlockRef({
    uuid: r.block,
    page: r.name,
    pageKind: r.pageKind,
    ...(r.path ? { path: r.path } : {}),
    ...(r.blockPos ? { blockPos: r.blockPos } : {}),
  }, { navigation: true });
}

export function sameRoute(a: Route, b: Route): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === "journals" || a.kind === "conflicts" || a.kind === "all-pages" || a.kind === "namespaces" || a.kind === "all-graphs") return true;
  if (a.kind === "query") return a.id === (b as QueryRoute).id;
  if (a.kind === "pdf") return a.viewId === (b as PdfRoute).viewId;
  // An unadmitted request has no stable destination. A fresh request for
  // the same spelling must run the loader again, including after failure.
  if (a.kind === "invalid" || a.kind === "written") return a === b;
  const bb = b as typeof a;
  return (
    a.name === bb.name && a.pageKind === bb.pageKind && a.block === bb.block && a.path === bb.path
    && a.day === bb.day && a.proposed === bb.proposed
  );
}

type ReuseTarget = Route | { admitted: Route } | { written: string } | { pdfFile: string } | { notesPage: string };

/** Find the first reusable current entry in strip order. Cost is O(tabs), with no I/O. */
export function findReusableTab(tabs: readonly Tab[], target: ReuseTarget): Tab | undefined {
  return tabs.find((tab) => {
    const route = tabRoute(tab);
    // A window inventory can still point another name at this file after
    // an external retitle. Reuse must preserve the exact host answer.
    if ("admitted" in target) return sameRoute(route, target.admitted);
    if ("written" in target) return route.kind === "written" && route.text === target.written;
    if ("pdfFile" in target) return route.kind === "pdf" && route.filename === target.pdfFile;
    if ("notesPage" in target) return route.kind === "page" && route.pageKind === "page" && route.name === target.notesPage;
    return sameDestination(route, target, sameRoute);
  });
}

const CLOSED_CAP = 10;
const MOBILE_HISTORY_STATE = { tineRouter: true };
let queryRouteCounter = 0;
let pdfViewCounter = 0;

/** Mint a tab-local PDF view ID, avoiding IDs already restored in a session. */
export function mintPdfViewId(used: ReadonlySet<string> = new Set()): string {
  let id: string;
  do { id = `pdf-${Date.now().toString(36)}-${(++pdfViewCounter).toString(36)}`; }
  while (used.has(id));
  return id;
}

/** Construct a PDF route without reading or changing the graph. */
export function makePdfRoute(filename: string, label: string, state: {
  page?: number; scale?: number; viewId?: string;
} = {}): PdfRoute {
  return { kind: "pdf", viewId: state.viewId ?? mintPdfViewId(), filename, label, ...PDF_VIEW.place(state) };
}

function duplicateRoute(route: Route): Route {
  return route.kind === "pdf" ? { ...route, viewId: mintPdfViewId() } : { ...route };
}

export function makeQueryRoute(
  source: string,
  presentation: QueryPresentation = "search",
  sourceKind: QueryRoute["sourceKind"] = "search"
): QueryRoute {
  queryRouteCounter += 1;
  return {
    kind: "query",
    id: `query-${Date.now().toString(36)}-${queryRouteCounter.toString(36)}`,
    sourceKind,
    source,
    presentation,
  };
}

/** RECENT is a graph-global MRU of pages the user actually brought to the
 *  foreground, not a log of route objects that happened to be constructed. */
function promoteRecentRoute(r: Route): void {
  if (r.kind !== "page" || isGuide(r.name)) return;
  const { name, pageKind, path, proposed } = r;
  pushRecent({ name, pageKind, ...(path && !proposed ? { path } : {}) });
}

let lastTabCloseHandler: (paneId: string) => boolean = () => false;
let navigationInterceptor: (paneId: string, route: Route, opts: { sticky?: boolean }) => boolean =
  () => false;

export function installLastTabCloseHandler(handler: (paneId: string) => boolean) {
  lastTabCloseHandler = handler;
}

export function installNavigationInterceptor(
  handler: (paneId: string, route: Route, opts: { sticky?: boolean }) => boolean
) {
  navigationInterceptor = handler;
}

/** The Journals feed another pane of the same window has on screen: `reveal` brings it forward, `standIn` is
 *  what a pane that may not show a second one shows instead. */
export interface FeedElsewhere { reveal(): void; standIn(): Route }
let feedElsewhere: (paneId: string) => FeedElsewhere | null = () => null;

export function installFeedRule(handler: (paneId: string) => FeedElsewhere | null) {
  feedElsewhere = handler;
}

/** A router's end of the browser history bridge. */
interface MobileHistoryBridge {
  /** Its in-app Back asked for this pop. */
  requested(): boolean;
  /** Take the pop; false when the router has nothing to go back to. */
  pop(): boolean;
}

/** Who pushed each browser history entry this window made, oldest first. The
 *  browser has ONE history for all panes, so one listener hands each pop to
 *  one pane: the one that asked for it, else the pane whose navigation it undoes. */
const mobileHistoryEntries: MobileHistoryBridge[] = [];
let mobileHistoryListening = false;

function listenForMobileHistory(): void {
  if (mobileHistoryListening) return;
  mobileHistoryListening = true;
  window.addEventListener("popstate", () => {
    const requester = [...mobileHistoryEntries].reverse().find((entry) => entry.requested());
    if (requester) {
      mobileHistoryEntries.splice(mobileHistoryEntries.lastIndexOf(requester), 1);
      requester.pop();
      return;
    }
    while (mobileHistoryEntries.length) {
      if (mobileHistoryEntries.pop()!.pop()) return;
    }
  });
}

export function createPaneRouter(paneId = "main"): PaneRouter {
  let counter = 0;
  let intentRevision = 0;
  let admitting: Route | undefined;
  const routeIntentRevision = () => intentRevision;
  const newId = () => `tab-${counter++}`;

  // Start on a single journals tab. The saved session (if any) is loaded
  // asynchronously from the backend by restoreSession(), called once at startup
  // before first paint - see main.tsx. The structured session round-trips through
  // an atomic backend file rather than being tied to one WebView's localStorage.
  const [tabs, setTabs] = createSignal<Tab[]>([
    { id: newId(), history: [{ kind: "journals" }], pos: 0, pinned: false, parent: null, collapsed: false },
  ]);
  const [activeId, setActiveId] = createSignal<string>(tabs()[0].id);
  // A return to the same history entry is a fresh visit even if the intermediate
  // view never finished loading. Background tab changes retain the current visit.
  const routeVisit = createRoot(() => createMemo<{ route: Route; activated?: true; admittedFrom?: Route }>((previous) => {
    const next = tabRoute(activeTab());
    return previous?.route === next ? previous : { route: next };
  }));

  // Recently-closed tabs (most-recent last), for Ctrl+Shift+T "reopen closed tab".
  // In-memory only - like a browser, a reopen doesn't survive a restart (the whole
  // session is restored from disk on launch anyway). Capped so it can't grow without
  // bound over a long session.
  const closedTabs: { history: Route[]; pos: number }[] = [];

  // ---- per-route scroll restoration (Firefox-style) ------------------------
  //
  // Remember where this pane's scroller was when we LEAVE a history entry, and
  // put it back when that entry is shown again (Alt+back/forward, or switching
  // tabs). Keyed by the route OBJECT in the tab's history array: that reference
  // is stable across goBack/goForward (only `pos` moves), while a freshly-pushed
  // route has no saved offset - so a forward navigation to a new page still
  // starts at the top, and only a return to a previously-seen entry restores its
  // scroll.
  const scrollByRoute = new WeakMap<Route, number>();
  const anchorByRoute = new WeakMap<Route, ReadingPlace>();
  // The active history entry changes before its asynchronous view is laid out.
  // Snapshots must not save that loading view's zero over the returning entry.
  let scrollOwner: ReturnType<typeof routeVisit> | null = routeVisit();
  let unclaim: (() => void) | undefined; // an interrupted restore's one pending claim of the next scroll
  let scrollerElement: HTMLElement | null = null;

  let mobileHistoryDepth = 0;
  let mobileHistoryBackPending = false;
  let handlingMobilePopState = false;
  let pdfViewStateSaveTimer: ReturnType<typeof setTimeout> | undefined;
  function setScrollerElement(el: HTMLElement | null) {
    if (scrollerElement !== el) scrollOwner = null;
    scrollerElement = el;
  }

  function activeTab(): Tab {
    return tabs().find((t) => t.id === activeId()) ?? tabs()[0];
  }

  /** The only writer of this pane's tabs and selection. A window shows one Journals feed (ADR 0032), so a change
   *  that would put a second one on screen is checked here, not at each gesture:
   *  "ask"     - the change is not made, the open feed is brought forward, and the answer is false;
   *  "standIn" - the pane has to move (close, delete, Back, Forward), so the shown entry becomes the feed's stand-in;
   *  "replace" - a wholesale replacement; the layout commit that follows settles it.
   *  `intent` marks a navigation, which retires the reads of the view being left. */
  function commit(next: Tab[], active = activeId(), how: "ask" | "standIn" | "replace" = "ask", intent = false): boolean {
    const showsFeed = (list: Tab[], id: string) => tabRoute(list.find((t) => t.id === id) ?? list[0]).kind === "journals";
    const other = how !== "replace" && showsFeed(next, active) && !showsFeed(tabs(), activeId())
      ? feedElsewhere(paneId) : null;
    if (other && how === "ask") {
      other.reveal();
      return false;
    }
    if (intent) intentRevision++;
    batch(() => {
      setTabs(other ? withShown(next, active, other.standIn()) : next);
      setActiveId(active);
    });
    return true;
  }

  /** `list` with the entry tab `id` shows replaced by `shown`. */
  function withShown(list: Tab[], id: string, shown: Route): Tab[] {
    return list.map((tab) => {
      if (tab.id !== id) return tab;
      const history = [...tab.history];
      history[tab.pos] = shown;
      return { ...tab, history };
    });
  }

  /** Add an arriving tab selected; unselected when it would be a second feed. */
  function arrive(next: Tab[], id: string): boolean {
    if (commit(next, id, "ask", true)) return true;
    commit(next);
    return false;
  }

  /** Show `shown` in place of the current entry: the layout commit's answer to a second feed. */
  function showInstead(shown: Route) {
    commit(withShown(tabs(), activeTab().id, shown), activeId(), "replace");
  }

  function route(): Route {
    return routeVisit().route;
  }

  function activateCurrentRoute(): void {
    routeVisit().activated = true;
    promoteRecentRoute(route());
  }

  function mobileHistoryAvailable(): boolean {
    return (
      isMobilePlatform &&
      typeof window !== "undefined" &&
      !!window.history &&
      typeof window.history.pushState === "function" &&
      typeof window.history.back === "function" &&
      typeof mainWindow.addEventListener === "function"
    );
  }

  function mainScroller(): HTMLElement | null {
    // A pane without a scroller (a PDF) has none: never another pane's.
    return scrollerElement?.isConnected ? scrollerElement : null;
  }

  /** Record the current scroll offset against the active tab's current route.
   *  Called right before any navigation that leaves the current entry. */
  function rememberScroll() {
    const el = mainScroller();
    if (!el) return;
    const visit = routeVisit();
    if ((visit.route.kind === "page" || visit.route.kind === "journals") && visit !== scrollOwner) return;
    const route = visit.route;
    scrollByRoute.set(route, el.scrollTop);
    const anchor = readingPlaceOf(el);
    if (anchor) anchorByRoute.set(route, anchor);
    else anchorByRoute.delete(route);
  }

  function applyRouterBack() {
    rememberScroll(); // save this entry's scroll before stepping back
    const next = tabs().map((t) => (t.id === activeId() ? { ...t, pos: t.pos - 1 } : t));
    commit(next, activeId(), "standIn");
    activateCurrentRoute();
    persist();
  }

  const mobileHistoryBridge: MobileHistoryBridge = {
    requested: () => mobileHistoryBackPending,
    pop() {
      if (mobileHistoryDepth > 0) mobileHistoryDepth--;
      mobileHistoryBackPending = false;
      if (!canGoBack()) return false;
      handlingMobilePopState = true;
      try {
        goBack();
      } finally {
        handlingMobilePopState = false;
      }
      return true;
    },
  };

  /** The pane closed: its entries stop answering Back and stop retaining it. */
  function retireMobileHistory() {
    for (let i = mobileHistoryEntries.length - 1; i >= 0; i--) {
      if (mobileHistoryEntries[i] === mobileHistoryBridge) mobileHistoryEntries.splice(i, 1);
    }
  }

  function pushMobileHistoryEntry() {
    if (!mobileHistoryAvailable() || !canGoBack()) return;
    listenForMobileHistory();
    try {
      window.history.pushState(MOBILE_HISTORY_STATE, "", window.location?.href);
      mobileHistoryDepth++;
      mobileHistoryEntries.push(mobileHistoryBridge);
    } catch {
      // History is best-effort: if a WebView refuses pushState, router navigation still works.
    }
  }

  function requestMobileHistoryBack(): boolean {
    if (!mobileHistoryAvailable() || handlingMobilePopState || mobileHistoryDepth <= 0) {
      return false;
    }
    if (mobileHistoryBackPending) return true;
    mobileHistoryBackPending = true;
    try {
      window.history.back();
      return true;
    } catch {
      mobileHistoryBackPending = false;
      return false;
    }
  }

  /** Restore the saved place for a route once its content has rendered, as a reveal of the reader's place
   *  (`revealPlace`): the row that was first in view wins over the pixel offset once it exists, since rows above
   *  it may have changed height; a deep offset in feed days not loaded yet pulls more in. A route with no saved
   *  offset (a new page) goes to the top. Once placed, the hold keeps it (GH #848). */
  function restoreScrollFor(r: Route) {
    if (typeof requestAnimationFrame === "undefined") return; // no-DOM (unit tests)
    const visit = routeVisit();
    const entry = visit.route;
    if (!sameRoute(entry, r)) return;
    const currentGraph = graphOwner();
    const tabId = activeId();
    // The visit, not the intent revision: an unrelated tab change must not cancel the pursuit and leave it unowned.
    const current = () => currentGraph() && activeId() === tabId
      && routeVisit() === visit && sameRoute(route(), r);
    const target = scrollByRoute.get(entry) ?? 0;
    const place = anchorByRoute.get(entry);
    const el = mainScroller();
    if (!el) return;
    unclaim?.();
    unclaim = undefined;
    restoreReadingPlace(el, place, target, current, extendFeedForScroll, placed => {
      if (placed && current()) scrollOwner = visit;
      // A gesture hands the view to the reader; only a scroll it causes makes this the reader's position, so a
      // navigation click or Alt+Left does not save the still-loading view over the saved offset.
      else if (current()) {
        unclaim?.();
        const claim = () => { unclaim = undefined; if (current()) scrollOwner = visit; };
        el.addEventListener("scroll", claim, { once: true, passive: true });
        unclaim = () => el.removeEventListener("scroll", claim);
      }
    });
  }

  // Navigate the active tab to a new route, pushing it onto the history stack
  // (dropping any forward entries - standard browser behaviour). Re-navigating to
  // the current route is a no-op so the back stack doesn't fill with duplicates.
  //
  // Reuse unresolved tabs only by exact spelling.
  // A concrete destination (including PDF notes) needs an admitted route.
  function reuse(target: ReuseTarget) {
    if (!navReuseTabs()) return false;
    const existing = findReusableTab(tabs(), target);
    if (!existing) return false;
    if (existing.id !== activeId()) {
      setActiveTab(existing.id);
      pushMobileHistoryEntry();
    } else if ("written" in target) {
      intentRevision++;
      replaceActiveRoute({ ...tabRoute(existing) });
    }
    return true;
  }

  // User navigations (`opts.sticky`) first reuse an already-open exact route when
  // that preference is on. Sticky (pinned) tabs otherwise stay on their content:
  // a pinned active tab opens the destination in a NEW foreground tab instead of
  // replacing the pinned view. Zoom (zoomToBlock) navigates in place, so it doesn't
  // pass `sticky`. Programmatic resets (graph switch, post-delete) pass `inPlace`
  // to force the active tab regardless of pin or reuse.
  function navigate(r: Route, opts: { sticky?: boolean; admitted?: boolean } = {}) {
    if (navigationInterceptor(paneId, r, opts)) return;
    // A Journals press on the feed means "today" (GH #1084). Only a user's navigation: an app-made one (inPlace)
    // never moves the reader (GH #987). Before tab reuse, so the press moves no tab.
    if (opts.sticky && r.kind === "journals" && sameRoute(route(), r)) return showFeedTop();
    rememberScroll(); // capture where we are before leaving this entry
    const active = activeTab();
    if (opts.sticky && reuse(opts.admitted ? { admitted: r } : r)) return;
    if (sameRoute(tabRoute(active), r)) return;
    if (opts.sticky && active.pinned) {
      openInNewTab(r, true);
      return;
    }
    const next = tabs().map((t) => {
      if (t.id !== activeId()) return t;
      if (sameRoute(tabRoute(t), r)) return t;
      const history = [...t.history.slice(0, t.pos + 1), r];
      return { ...t, history, pos: history.length - 1 };
    });
    if (!commit(next, activeId(), "ask", true)) return;
    activateCurrentRoute();
    persist();
    pushMobileHistoryEntry();
  }

  /** Scroll the shown feed back to today. The edit ends first, saved as when the view is left. */
  function showFeedTop() {
    const el = mainScroller();
    if (!el || !el.scrollTop) return;
    notifyNavigation({ kind: "feed-top", paneId });
    el.scrollTop = 0;
  }

  function openPageTarget(target: PageTarget, opts: { inPlace?: boolean } = {}) {
    navigate({ kind: "page", ...resolveForPlacement(target) }, { sticky: !opts.inPlace });
  }

  function openRoute(r: Exclude<Route, { kind: "page" | "invalid" }>, opts: { inPlace?: boolean } = {}) {
    navigate(r, { sticky: !opts.inPlace });
  }

  function updateActivePdfViewState(state: { page?: number; scale?: number }) {
    const current = route();
    if (current.kind !== "pdf") return;
    const next = { ...current, ...PDF_VIEW.place(state) };
    if (next.page === current.page && next.scale === current.scale) return;
    commit(withShown(tabs(), activeId(), next));
    clearTimeout(pdfViewStateSaveTimer);
    pdfViewStateSaveTimer = setTimeout(persist, 750);
  }

  async function closePdf(): Promise<boolean> {
    if (route().kind !== "pdf") return false;
    if (tabs().length > 1) { await closeTab(activeId()); return true; }
    if (activeTab().pos > 0) { goBack(); return true; }
    if (lastTabCloseHandler(paneId)) return true;
    replaceActiveRoute({ kind: "journals" });
    return true;
  }

  function replaceActiveRoute(nextRoute: Route) {
    // Resolving a restored tab is not itself a foreground gesture.
    const promote = route().kind !== "written" || nextRoute.kind !== "page" || routeVisit().activated;
    rememberScroll();
    if (!commit(withShown(tabs(), activeId(), nextRoute))) return;
    if (promote) activateCurrentRoute();
    persist();
  }

  function updateActiveQuery(
    patch: QueryRoutePatch
  ) {
    const current = route();
    if (current.kind !== "query") return;
    const next = routeStateHandler("query")?.apply(current, patch) ?? null;
    if (!next) return;
    commit(withShown(tabs(), activeId(), next));
    persist();
  }

  /** A restored zoom names its block by position; once the page is loaded, swap the
   * position for the block's live key (in place, no history entry, no reload) so later
   * sibling edits cannot move the zoom. No-op for any other route. */
  function settleActiveBlock() {
    const current = route();
    if (current.kind !== "page" || !current.blockPos || !current.block) return;
    const settled = settleBlockRef({
      uuid: current.block, page: current.name, pageKind: current.pageKind,
      ...(current.path ? { path: current.path } : {}),
      blockPos: current.blockPos,
    });
    if (!settled || settled.blockPos) return;
    const { blockPos: _drop, ...rest } = current;
    const next: Route = { ...rest, block: settled.uuid };
    commit(withShown(tabs(), activeId(), next));
    persist();
  }

  /** Collapse the whole tab session down to a single fresh Journals tab and focus
   *  it. Used on a genuine graph SWITCH: every existing tab's history (and any
   *  pin/zoom) points at pages from the OLD graph that don't exist in the new one,
   *  so they're discarded wholesale rather than remapped - mirroring OG, which
   *  keeps one graph open at a time and reloads the whole workspace on switch. */
  function resetTabsToJournals() {
    clearTimeout(pdfViewStateSaveTimer);
    pdfViewStateSaveTimer = undefined;
    for (const tab of tabs()) for (const entry of tab.history) {
      if (entry.kind === "pdf") retirePdfNavigationIntent(entry.viewId);
    }
    const id = newId();
    commit([{ id, history: [{ kind: "journals" }], pos: 0, pinned: false, parent: null, collapsed: false }], id, "replace");
    persist();
  }

  /** Zoom out: stay on the current page, drop the block. (No-op off a page.) */
  function zoomOut() {
    const r = route();
    if (r.kind === "page") navigate({ kind: "page", ...pageTargetFromRoute(r)! });
  }

  /** Zoom the active tab into a block named by its page target, loaded or not (GH #708). Zoom is part of the
   *  route, so it joins the per-tab back/forward history and a block can be opened pre-zoomed in its own tab;
   *  it navigates to the block's OWN page, in place (no pin or reuse redirect). Zooming never writes: OG stamps
   *  an `id::` only when a reference is created, so an ID-less block is named by its runtime key here and by its
   *  position path in the saved session (blockPositionRef, GH #623). */
  function zoomToBlock(target: BlockTarget) {
    navigate({ kind: "page", ...target });
  }

  /** Open a page and scroll the given block into view (block search results jump
   *  to the specific block, not just the page top). */
  function openPageAtBlock(target: BlockTarget) {
    const liveId = () => resolveBlockRef({
      uuid: target.block,
      page: target.name,
      pageKind: target.pageKind,
      ...(target.path ? { path: target.path } : {}),
    }, { navigation: true });
    // Pre-latch the target so its body renders eagerly (not as a deferred raw-text
    // placeholder) - a heavy target (table/image) then lands at its true height
    // instead of growing after the scroll. See AstBody / docs/adr (P1 lazy body).
    renderedBlocks.add(liveId() ?? target.block);
    const { block: _block, ...page } = target;
    openPageTarget(page);
    const currentGraph = graphOwner();
    const tabId = activeId();
    const intent = routeIntentRevision();
    const openedRoute = route();
    const current = () => currentGraph() && activeId() === tabId
      && routeIntentRevision() === intent && sameRoute(route(), openedRoute);
    // Let the page render, then scroll + briefly highlight the target block.
    let tries = 0;
    const tick = () => {
      if (!current()) return;
      const id = liveId();
      if (id) {
        renderedBlocks.add(id);
        // A collapsed parent renders no children at all, so without this the
        // query below can never match and the poll times out silently (GH #258).
        // Inside the poll because the page load is async.
        expandAncestors(id);
      }
      const scroller = mainScroller();
      const row = `.ls-block[data-block-id="${id}"]`;
      if (id) revealOutlineBlock(id, scroller, true); // GH #845: a comment link shows a hidden margin
      const el = id ? scroller?.querySelector(row) ?? scroller?.ownerDocument.querySelector(`.comment-thread-popup ${row}`) : null;
      if (el) {
        el.scrollIntoView({ block: "center", behavior: "smooth" });
        el.classList.add("block-flash");
        setTimeout(() => el.classList.remove("block-flash"), 1200);
      } else if (tries++ < 20) {
        setTimeout(tick, 50);
      }
    };
    setTimeout(tick, 60);
  }

  function openInNewTab(r: Route, foreground = false) {
    if (foreground && navigationInterceptor(paneId, r, {})) return;
    // Open a new tab. Default is *background* (no focus switch) - matches a
    // browser's middle-click. `foreground` is used by the sticky-tab redirect, so
    // a click on a pinned tab lands you on the new tab. New tabs are unpinned, so
    // appending keeps the pinned-left invariant (all pinned precede all unpinned).
    const id = newId();
    const next = [...tabs(), { id, history: [r], pos: 0, pinned: false, parent: null, collapsed: false }];
    if (!foreground) commit(next);
    else if (arrive(next, id)) activateCurrentRoute();
    persist();
  }

  const targetIdentityMatches = (route: Route, target: PageLocation) =>
    route.kind === "page" && route.name === target.name && route.pageKind === target.pageKind
      && (target.path !== undefined ? route.path === target.path : route.path === undefined);

  /** Point every history entry (open and closed tabs) that shows a page `follow` moved at its new place.
   *  It is the same entry: it keeps its scroll place. */
  function shows(target: PageTarget): boolean {
    const r = route();
    if (r.kind !== "page") return false;
    const shown = r.proposed && !target.path ? { name: r.name, pageKind: r.pageKind } : { ...r, block: undefined, blockPos: undefined };
    return sameDestination<Route>({ ...shown, kind: "page" }, { kind: "page", ...target }, sameRoute);
  }

  function rewritePages(follow: PageFollower) {
    const ownedScroll = scrollOwner === routeVisit();
    const rewrite = (r: Route): Route => {
      if (r.kind !== "page") return r;
      const to = follow(r);
      if (!to) return r;
      const next: Route = { kind: "page", path: undefined, ...to, block: r.block, blockPos: r.blockPos };
      const top = scrollByRoute.get(r), place = anchorByRoute.get(r);
      if (top !== undefined) scrollByRoute.set(next, top);
      if (place) anchorByRoute.set(next, place);
      return next;
    };
    commit(tabs().map((tab) => ({ ...tab, history: tab.history.map(rewrite) })));
    for (const closed of closedTabs) closed.history = closed.history.map(rewrite);
    if (ownedScroll) scrollOwner = routeVisit();
    persist();
  }

  function rewritePageTarget(from: PageLocation, to: PageLocation) {
    rewritePages((page) => targetIdentityMatches({ kind: "page", ...page }, from) ? to : null);
  }

  function removePageTarget(target: PageLocation, deletedPath?: string) {
    const fallback: Route = { kind: "journals" };
    const removed = (route: Route) => targetIdentityMatches(route, target)
      || (deletedPath !== undefined && route.kind === "page" && route.path === deletedPath);
    const kept = tabs().map((tab) => {
      const history = tab.history.filter((r) => !removed(r));
      if (!history.length) return { ...tab, history: [fallback], pos: 0 };
      const removedBefore = tab.history.slice(0, tab.pos + 1).filter(removed).length;
      const pos = Math.min(Math.max(0, tab.pos - removedBefore), history.length - 1);
      return { ...tab, history, pos };
    });
    commit(kept, activeId(), "standIn");
    for (let i = closedTabs.length - 1; i >= 0; i--) {
      const closed = closedTabs[i];
      closed.history = closed.history.filter((r) => !removed(r));
      if (!closed.history.length) closedTabs.splice(i, 1);
      else closed.pos = Math.min(closed.pos, closed.history.length - 1);
    }
    activateCurrentRoute();
    persist();
  }

  // ---- back / forward ----

  function canGoBack(): boolean {
    return activeTab().pos > 0;
  }

  function canGoForward(): boolean {
    const t = activeTab();
    return t.pos < t.history.length - 1;
  }

  function goBack() {
    if (!canGoBack()) return;
    intentRevision++;
    if (requestMobileHistoryBack()) return;
    applyRouterBack();
  }

  function goForward() {
    if (!canGoForward()) return;
    intentRevision++;
    rememberScroll(); // save this entry's scroll before stepping forward
    const next = tabs().map((t) => (t.id === activeId() ? { ...t, pos: t.pos + 1 } : t));
    commit(next, activeId(), "standIn");
    activateCurrentRoute();
    persist();
    pushMobileHistoryEntry();
  }

  function setActiveTab(id: string) {
    const next = tabs().find((t) => t.id === id);
    if (!next || next.id === activeId()) return;
    if (navigationInterceptor(paneId, tabRoute(next), {})) return;
    rememberScroll(); // save the outgoing tab's scroll so switching back restores it
    if (!commit(tabs(), id, "ask", true)) return;
    activateCurrentRoute();
    persist();
  }

  /** Close the currently-active tab (Ctrl+W). No-op when it's the only tab. */
  function closeActiveTab() {
    void closeTab(activeId());
  }

  async function closeTab(id: string) {
    const owner = graphOwner();
    let list = tabs();
    if (list.length === 1) {
      if (route().kind !== "journals" && lastTabCloseHandler(paneId)) return;
      return; // feed pane keeps its last tab
    }
    const t = list.find((x) => x.id === id);
    // Pinned = sticky = "I want to keep this": confirm before closing, so an
    // accidental Ctrl+W (or middle-click) doesn't drop it. Uses the GTK dialog
    // (backend.confirm), NOT window.confirm - the latter silently returns true in
    // this WebKitGTK build, so the tab would close without ever asking. Unpinned
    // tabs skip the await and close synchronously (no behaviour change there).
    if (t?.pinned) {
      const confirmation = await readOwned(owner, backend().confirm(translate("router-close-pinned-tab", { title: String(routeTitle(tabRoute(t))) }), { okLabel: translate("confirm-close-tab"), cancelLabel: translate("confirm-keep-open") }));
      if (confirmation.kind === "stale" || !confirmation.value) return;
    }
    if (!owner()) return;
    list = tabs();
    if (list.length === 1 || !list.some((current) => current.id === id && current === t)) return;
    // persist() below invalidates session restore on every close. Only
    // closing the foreground tab ends its read and saves scroll for reopen.
    if (activeId() === id) {
      intentRevision++;
      rememberScroll();
    }
    const idx = list.findIndex((x) => x.id === id);
    // Its children stay open and move up one level, in place (GH #704).
    const next = removeTabPromoting(list, id);
    // Remember the closed tab (its full history + position) so Ctrl+Shift+T can
    // reopen it. Most-recent last; cap the stack.
    if (t) {
      for (const entry of t.history) if (entry.kind === "pdf") retirePdfNavigationIntent(entry.viewId);
      closedTabs.push({ history: t.history, pos: t.pos });
      if (closedTabs.length > CLOSED_CAP) closedTabs.shift();
    }
    const closedShown = activeId() === id;
    commit(next, closedShown ? next[Math.max(0, idx - 1)].id : activeId(), "standIn");
    if (closedShown) activateCurrentRoute();
    persist();
  }

  /** Reopen the most-recently-closed tab (Ctrl+Shift+T), restoring its full
   *  back/forward history and the entry it was on, and focusing it. No-op if no
   *  tab has been closed this session (the stack is in-memory only). */
  function reopenClosedTab() {
    const last = closedTabs.pop();
    if (!last || !last.history.length) return;
    const id = newId();
    const pos = Math.min(Math.max(0, last.pos | 0), last.history.length - 1);
    // New tabs are unpinned, so appending preserves the pinned-left invariant.
    if (arrive([...tabs(), { id, history: last.history, pos, pinned: false, parent: null, collapsed: false }], id)) {
      activateCurrentRoute();
    }
    persist();
  }

  /** Activate the next (dir=1) / previous (dir=-1) tab in strip order, wrapping
   *  around - browser-style Ctrl+PgDn / Ctrl+PgUp. No-op with a single tab. */
  function activateAdjacentTab(dir: 1 | -1) {
    const list = tabs();
    if (list.length < 2) return;
    const i = list.findIndex((t) => t.id === activeId());
    const next = list[(i + dir + list.length) % list.length];
    setActiveTab(next.id);
  }
  const activateNextTab = () => activateAdjacentTab(1);
  const activatePrevTab = () => activateAdjacentTab(-1);

  /** Toggle pin on a tab and move it to the pinned/unpinned boundary: pinning a
   *  tab slides it to the right end of the pinned group (rightmost pinned);
   *  unpinning slides it to the left end of the unpinned group. Both land it at the
   *  same spot - the boundary - which is what the OG plugin does on double-click. */
  function togglePin(id: string) {
    const list = tabs();
    const t = list.find((x) => x.id === id);
    if (!t) return;
    // A pinned tab is a root and never a parent (T2): pinning a nested tab
    // lifts it out, and its children move up one level where they stand.
    const updated = { ...t, pinned: !t.pinned, parent: null, collapsed: false };
    const rest = list.filter((x) => x.id !== id)
      .map((x) => (x.parent === id ? { ...x, parent: t.parent } : x));
    const pinned = rest.filter((x) => x.pinned);
    const unpinned = rest.filter((x) => !x.pinned);
    commit(settleTabTree([...pinned, updated, ...unpinned]));
    persist();
  }

  /** Move a tab to a strip index (an insertion boundary in the current list),
   *  then re-assert the pinned-left invariant (a cross-group drag snaps back to
   *  its own group). The tab's subtree moves with it; it keeps its parent when
   *  the boundary allows that, else it takes the shallowest legal depth, so a
   *  flat strip drag never nests a tab by itself (GH #704). */
  function editTree(edit: (list: Tab[]) => Tab[]) {
    const list = tabs();
    const next = edit(list);
    if (next !== list) { commit(next); persist(); }
  }
  const moveTabToIndex = (dragId: string, index: number) => editTree((list) =>
    moveTabSubtree(list, dragId, list[Math.min(Math.max(0, index | 0), list.length)]?.id ?? null, "flat"));
  const moveTabInTree = (tabId: string, beforeId: string | null, depth: number) =>
    editTree((list) => moveTabSubtree(list, tabId, beforeId, depth));
  const moveTabOutOfGroup = (tabId: string) => editTree((list) => treeMoveOutOfGroup(list, tabId));
  const setTabCollapsed = (tabId: string, collapsed: boolean) =>
    editTree((list) => treeSetCollapsed(list, tabId, collapsed));

  /** Move the dragged tab to the position of the target tab. */
  function reorderTab(dragId: string, targetId: string) {
    if (dragId === targetId) return;
    const list = tabs();
    const to = list.findIndex((t) => t.id === targetId);
    if (to < 0) return;
    moveTabToIndex(dragId, to);
  }

  function extractTabForAdoption(id: string): { tab: AdoptedTab; emptied: boolean } | null {
    const list = tabs();
    const active = activeTab();
    const moving = list.find((t) => t.id === id);
    if (!moving) return null;
    if (list.length === 1 && tabRoute(moving).kind === "journals") return null;
    if (active?.id === moving.id) rememberScroll();
    const moved: AdoptedTab = {
      history: moving.history,
      pos: moving.pos,
      pinned: moving.pinned,
      scroll: scrollByRoute.get(tabRoute(moving)) ?? null,
    };
    if (list.length === 1) {
      const id = newId();
      commit([{ id, history: [{ kind: "journals" }], pos: 0, pinned: false, parent: null, collapsed: false }], id, "standIn");
      persist();
      return { tab: moved, emptied: true };
    }
    const idx = list.findIndex((t) => t.id === moving.id);
    // The tab leaves alone; its children stay here, one level up, in place.
    const next = removeTabPromoting(list, moving.id);
    commit(next, activeId() === moving.id ? next[Math.max(0, idx - 1)].id : activeId(), "standIn");
    persist();
    return { tab: moved, emptied: false };
  }

  function extractActiveTabForAdoption(): { tab: AdoptedTab; emptied: boolean } | null {
    return extractTabForAdoption(activeId());
  }

  function adoptTab(tab: AdoptedTab, foreground = true, index?: number) {
    if (!tab.history.length) return;
    const id = newId();
    const pos = Math.min(Math.max(0, tab.pos | 0), tab.history.length - 1);
    const adopted: Tab = { id, history: tab.history, pos, pinned: tab.pinned, parent: null, collapsed: false };
    if (typeof tab.scroll === "number" && tab.scroll > 0) scrollByRoute.set(adopted.history[pos], tab.scroll);
    const list = [...tabs()];
    // An arriving tab is a root: a drop inside a group lands after that group.
    const to = typeof index === "number" ? rootSlot(list, index) : list.length;
    list.splice(to, 0, adopted);
    const arriving = settleTabTree(list);
    if (!foreground) commit(arriving);
    else if (arrive(arriving, id)) activateCurrentRoute();
    persist();
  }

  function snapshot(): PaneSnapshot {
    const list = tabs();
    rememberScroll();
    const indexOf = new Map(list.map((t, i) => [t.id, i] as const));
    return {
      tabs: list.map((t) => {
        const tab: SerializedTab = { history: t.history, pos: t.pos, pinned: t.pinned };
        const parent = t.parent === null ? undefined : indexOf.get(t.parent);
        if (parent !== undefined) tab.parent = parent;
        if (t.collapsed) tab.collapsed = true;
        return tab;
      }),
      activeIndex: Math.max(0, list.findIndex((t) => t.id === activeId())),
      scrolls: list.map((t) => scrollByRoute.get(t.history[t.pos]) ?? null),
    };
  }

  function parseSnapshot(s: PaneSnapshot): { tabs: Tab[]; active: number } | null {
    const scrolls = Array.isArray(s?.scrolls) ? s.scrolls : [];
    const restored: Tab[] = [];
    // Snapshot index -> restored id, for the parent links (an index that is not
    // an earlier, restored tab makes the child a root; settleTabTree then drops
    // any link T1/T2 forbid, so a corrupt tree restores flat, never refused).
    const idAt: (string | undefined)[] = [];
    (s?.tabs ?? []).forEach((t, i) => {
      if (!t || !Array.isArray(t.history) || t.history.length === 0) return;
      const pos = Math.min(Math.max(0, t.pos | 0), t.history.length - 1);
      const parentIndex = t.parent;
      const parent = typeof parentIndex === "number" && Number.isInteger(parentIndex) && parentIndex >= 0 && parentIndex < i
        ? idAt[parentIndex] ?? null : null;
      const tab: Tab = { id: newId(), history: t.history, pos, pinned: !!t.pinned, parent, collapsed: t.collapsed === true };
      idAt[i] = tab.id;
      restored.push(tab);
      const sc = scrolls[i];
      if (typeof sc === "number" && sc > 0) scrollByRoute.set(tab.history[pos], sc);
    });
    if (!restored.length) return null;
    const activeTabId = restored[Math.min(Math.max(0, s.activeIndex | 0), restored.length - 1)].id;
    const ordered = settleTabTree(restored);
    const active = Math.max(0, ordered.findIndex((t) => t.id === activeTabId));
    return { tabs: ordered, active };
  }

  function restoreSnapshot(s: PaneSnapshot): boolean {
    const parsed = parseSnapshot(s);
    if (!parsed) return false;
    commit(parsed.tabs, parsed.tabs[parsed.active].id, "replace");
    return true;
  }

  function duplicateActiveSnapshot(): PaneSnapshot {
    rememberScroll();
    const active = activeTab();
    return {
      tabs: [{ history: active.history.map(duplicateRoute), pos: active.pos, pinned: active.pinned }],
      activeIndex: 0,
      scrolls: [scrollByRoute.get(active.history[active.pos]) ?? null],
    };
  }

  async function flushSession(): Promise<void> {
    await sessionPersistence.flush();
  }

  async function restoreSession(): Promise<void> {
    await sessionPersistence.restore();
  }

  return {
    paneId,
    retireMobileHistory,
    routeIntentRevision,
    tabs,
    activeId,
    setScrollerElement,
    scroller: mainScroller,
    activeTab,
    tabRoute,
    route,
    shows,
    restoreScrollFor,
    activateCurrentRoute,
    openWrittenPage(r, admitted, where) {
      if (admitted) admitting = r;
      try {
        if (where === "here") navigate(r, { sticky: true, admitted: true });
        else {
          const source = route();
          replaceActiveRoute(r);
          if (route() === r) routeVisit().admittedFrom = source;
        }
      }
      finally { admitting = undefined; }
    },
    ownsWrittenSource: r => route() === r || routeVisit().admittedFrom === r,
    admitting: r => !!admitting && sameRoute(r, admitting),
    reusePendingWritten: name => reuse({ written: name }),
    openPageTarget,
    openRoute,
    updateActivePdfViewState,
    closePdf,
    updateActiveQuery,
    settleActiveBlock,
    replaceActiveRoute,
    showInstead,
    resetTabsToJournals,
    zoomOut,
    zoomToBlock,
    openPageAtBlock,
    openInNewTab,
    rewritePageTarget,
    rewritePages,
    removePageTarget,
    canGoBack,
    canGoForward,
    goBack,
    goForward,
    setActiveTab,
    closeActiveTab,
    closeTab,
    reopenClosedTab,
    activateAdjacentTab,
    activateNextTab,
    activatePrevTab,
    togglePin,
    reorderTab,
    moveTabToIndex,
    moveTabInTree,
    moveTabOutOfGroup,
    setTabCollapsed,
    extractTabForAdoption,
    extractActiveTabForAdoption,
    adoptTab,
    snapshot,
    restoreSnapshot,
    duplicateActiveSnapshot,
    scheduleSessionSave: persist,
    flushSession,
    restoreSession,
  };
}

export const mainPaneRouter = createPaneRouter("main");

export function resetTabsToJournals() {
  mainPaneRouter.resetTabsToJournals();
}

export function flushSession(): Promise<void> {
  return mainPaneRouter.flushSession();
}

export function restoreSession(): Promise<void> {
  return mainPaneRouter.restoreSession();
}
