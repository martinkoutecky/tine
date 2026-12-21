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
import { blockRef, installShareReveal, node } from "../document";
import { captureEditIntent, captureTyping } from "../editorController";
import { latestOwner } from "../owned";
import { fromRow, isGuide, resolveForPlacement } from "../names";
import type { PaneRouter } from "./router";
import type { PageTarget, Route } from "./routeTypes";
import { focusedRouter, openRouteInOtherPane } from "./panes";
import { openWrittenSidebar, openBlockInSidebar, openSidebarTarget } from "../ui";
import { admitWrittenRoute } from "./writtenAdmission";
import { reportUiFailure } from "../uiFailure";
import { refClickZoom } from "../prefs/state";

/** Where an open lands: in place, a new foreground tab, a new background tab, the other pane, the right sidebar. */
type Where = "here" | "tab" | "background" | "pane" | "sidebar";
/** A page, or a block on it when `block` is set (`blockPos` names an ID-less block by position). */
type OpenTarget = PageTarget & { block?: string; blockPos?: number[] };
/** A view that is not a page: the journals feed, the conflict queue, All pages, Namespaces, All graphs, a query. */
type ViewRoute = Extract<Route, { kind: "journals" | "conflicts" | "all-pages" | "namespaces" | "all-graphs" | "query" }>;
interface OpenOptions {
  /** The pane router a site's "here" and "tab" use; the focused pane when absent. */
  router?: PaneRouter;
  /** Focus at the background gesture, when admission waits for a host read. */
  backgroundRouter?: PaneRouter;
  /** The pane an other-pane open is taken from; the focused pane when absent. */
  source?: string;
  /** Spelling behind a rendered link, before display resolution. Only for a written page reference. */
  written?: string;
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
 *  fields the caller gives; a selected page opens under the name `resolvePageTarget` gives (a
 *  fixed point, so a caller that resolved first gets the same name); a block target is never renamed. A background tab always opens in the
 *  focused pane, not necessarily the one holding the link (GH #87, pane focus tracking keeps the active
 *  pane across a middle-button press). Written names may wait for a host read. Opening a block in the sidebar, a tab or the other pane
 *  writes nothing: OG stamps an `id::` only when a reference is created, and an ID-less block travels by
 *  position (`blockPos`, GH #623). An in-page block open may later save the ancestors it expands. */
function open(target: Favorite, where: Exclude<Where, "tab">): Promise<boolean>;
function open(target: OpenTarget | string, where?: Where, opts?: OpenOptions): void;
function open(target: ViewRoute, where?: Exclude<Where, "sidebar">, opts?: OpenOptions): void;
function open(target: OpenTarget | ViewRoute | Favorite | string, where: Where = "here", opts: OpenOptions = {}): void | Promise<boolean> {
  if (typeof target !== "string" && "favorite" in target) return openFavorite(target, where);
  // "here" and "tab" use the site's pane; a background tab always the focused one (GH #87).
  const router = () => (where === "here" || where === "tab") && opts.router ||
    where === "background" && opts.backgroundRouter || focusedRouter();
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
    if (opts.written !== undefined && !isGuide(opts.written)) {
      void openWritten(opts.written, where, opts.source).catch(error => reportUiFailure("page-refresh", error));
      return;
    }
    if (where === "here" && opts.inPlace) router().openPageTarget(page, { inPlace: true });
    else if (where === "here") router().openPageTarget(page);
    else if (where === "sidebar") openSidebarTarget(resolveForPlacement(page));
    else if (where === "pane") openRouteInOtherPane({ kind: "page", ...page }, opts.source);
    else router().openInNewTab({ kind: "page", ...resolveForPlacement(page) }, where === "tab");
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

/** Background creation never selects a file. Reuse an identical spelling only for a plain open. */
async function openWritten(name: string, where: Where, source?: string): Promise<boolean> {
  const router = focusedRouter();
  if (where === "sidebar") {
    openWrittenSidebar(name);
    return true;
  }
  if (where === "pane") return !!openRouteInOtherPane({ kind: "written", text: name }, source);
  if (where === "background" || where === "tab") {
    router.openInNewTab({ kind: "written", text: name }, where === "tab");
    return true;
  }
  if (router.reusePendingWritten(name)) return true;
  const tab = router.activeTab();
  const intent = router.routeIntentRevision();
  const route = router.route();
  // A prior pending request may finish within this same visit. Changing
  // tab, moving in history, replacing the request or starting an edit wins.
  const live = latestOwner(router, "foreground-open", captureTyping(), captureEditIntent(), () =>
    focusedRouter() === router && router.activeId() === tab.id && router.activeTab().pos === tab.pos &&
    router.routeIntentRevision() === intent && router.ownsWrittenSource(route));
  let opened = false;
  await admitWrittenRoute(name, live, (route, admitted) => {
    router.openWrittenPage(route, admitted, "here");
    opened = true;
  }, () => {});
  return opened;
}

type Favorite = { favorite: string; pageKind: PageTarget["pageKind"] };

async function openFavorite({ favorite: name, pageKind }: Favorite, where: Where): Promise<boolean> {
  if (!isGuide(name)) return openWritten(name, where);
  open(fromRow({ name, pageKind }), where);
  return true;
}

function loadedBlock(id: string): OpenTarget | null {
  if (!node(id)) return null;
  const ref = blockRef(id);
  return fromRow({ name: ref.page, pageKind: ref.pageKind, path: ref.path, block: ref.uuid });
}
installShareReveal((day, block) => open({ ...day, block }, "here", { show: "in-page" }));

/** The page route of the focused pane, or of a route snapshot the caller already read. O(1), no I/O. */
function routedPage(route: Route = focusedRouter().route()): Extract<Route, { kind: "page" }> | undefined {
  return route.kind === "page" ? route : undefined;
}

export { linkAuxClick, linkMouseDown, open, routedPage, whereOf, type OpenTarget, type Where };
