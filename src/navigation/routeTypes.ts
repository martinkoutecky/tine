import type { DisplayDraft as QueryDisplayDraft, FriendlyPageMatchScope, ViewKind } from "../interface/ipc.gen";
import type { BrandedPageTarget } from "../names";
import type { PageFollower, PageLocation, RenameTarget } from "../document";

export type { PageFollower, PageLocation, RenameTarget };
/** The page address supplied to a route, including any file or day the caller holds. */
export type PageTarget = BrandedPageTarget;

export type QueryPresentation = ViewKind;

export interface QueryRoute {
  kind: "query";
  id: string;
  sourceKind: "search" | "dsl";
  source: string;
  presentation: QueryPresentation;
  /** Each family inherits `presentation` until its own choice is set. */
  pagePresentation?: QueryPresentation;
  blockPresentation?: QueryPresentation;
  /** A present draft, including `{}`, replaces that family's inherited display. */
  pageDisplay?: QueryDisplayDraft;
  blockDisplay?: QueryDisplayDraft;
  /** Omitted means the historical names/aliases-only page membership. */
  pageMatchScope?: FriendlyPageMatchScope;
  /** A query opened from a block that asks for "Pages and blocks" shows both families; omitted
   *  means the query's own anchor decides which one is shown (dsl workspaces only). */
  resultKinds?: "pages-and-blocks";
}

/** What a PDF view can show, and so what a PDF tab may hold: the viewer, the router and the session ask here. */
export const PDF_VIEW = {
  maxPages: 5000,
  zoom: (scale: number) => Math.min(4, Math.max(0.2, scale)),
  /** The page and zoom of `state` as a view can show them; a page it cannot is left out. */
  place(state: { page?: unknown; scale?: unknown }): { page?: number; scale?: number } {
    const page = Number.isSafeInteger(state.page) ? state.page as number : 0;
    const scale = typeof state.scale === "number" && Number.isFinite(state.scale) ? state.scale : 0;
    return { ...(page > 0 && page <= PDF_VIEW.maxPages ? { page } : {}),
      ...(scale > 0 ? { scale: PDF_VIEW.zoom(scale) } : {}) };
  },
};

/** One reader tab. viewId identifies the tab's view, while filename identifies
 * the asset; page and scale are saved per view in the graph session. */
export interface PdfRoute {
  kind: "pdf";
  viewId: string;
  filename: string;
  label: string;
  page?: number;
  scale?: number;
}

/** A bad saved PDF tab stays closable without discarding its containing pane. */
export interface InvalidRoute {
  kind: "invalid";
  title: string;
  message: string;
}

export type Route =
  | { kind: "journals" }
  /** The Concord overview: a view of the derived conflict queue, never a file. */
  | { kind: "conflicts" }
  /** The full All Pages list: a view of the page inventory, never a file. */
  | { kind: "all-pages" }
  /** The full Namespaces tree: a view of the page-name inventory, never a file. */
  | { kind: "namespaces" }
  | { kind: "all-graphs" }
  | QueryRoute
  | PdfRoute
  | InvalidRoute
  /** No page commands can target this spelling until activation selects a destination. */
  | { kind: "written"; text: string }
  | (PageLocation & {
    kind: "page";
    block?: string;
    /** Sibling-index path to `block`, saved in a session for an ID-less block (navigation
     * never writes an `id::`); resolved by position on restore, then settled into `block`. */
    blockPos?: number[];
  });

/** A persisted sibling-index path (`blockPos`), or null when malformed. Bounded so
 * a hostile or corrupt session cannot make a restore walk an enormous path. */
export function parseBlockPos(raw: unknown): number[] | null {
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > 256) return null;
  return raw.every((n) => Number.isSafeInteger(n) && n >= 0 && n <= 1_000_000) ? raw.slice() as number[] : null;
}

export type QueryRoutePatch = Partial<Pick<QueryRoute,
  "source" | "sourceKind" | "presentation" | "pageMatchScope" | "pagePresentation" | "blockPresentation" | "pageDisplay" | "blockDisplay">>;
export interface RouteStateHandler<R = Route, P = unknown> { normalize: (raw: Record<string, unknown>) => R | null; apply: (current: R, patch: P) => R | null; }
const routeStateHandlers: Record<string, RouteStateHandler<any, any>> = Object.create(null);
export function registerRouteState<K extends Route["kind"], P = unknown>(kind: K, handler: RouteStateHandler<Extract<Route, { kind: K }>, P>): void { routeStateHandlers[kind] = handler; }
export function routeStateHandler<K extends Route["kind"]>(kind: K): RouteStateHandler<Extract<Route, { kind: K }>, any> | undefined { return routeStateHandlers[kind]; }
export type ExternalPdfRead = (signal: AbortSignal) => Promise<Uint8Array>;
export type NavigationNotice =
  | { readonly kind: "reveal-block"; readonly blockId: string; readonly view?: Element | null; readonly drawn?: boolean } | { readonly kind: "pane-focus-changed"; readonly paneId: string }
  | { readonly kind: "pane-pointerdown" } | { readonly kind: "feed-top"; readonly paneId: string } | { readonly kind: "authorize-external-pdf"; readonly viewId: string; readonly filename: string; readonly read: ExternalPdfRead };
const navigationListeners: ((notice: NavigationNotice) => void)[] = [];
export function onNavigationNotice(listener: (notice: NavigationNotice) => void): () => void {
  navigationListeners.push(listener);
  return () => { const i = navigationListeners.indexOf(listener); if (i >= 0) navigationListeners.splice(i, 1); };
}
export function notifyNavigation(notice: NavigationNotice): void { for (const listener of [...navigationListeners]) listener(notice); }
let splitAnchorProvider: () => string | null = () => null;
export function installSplitAnchorProvider(provider: () => string | null): void { splitAnchorProvider = provider; }
export function takeSplitAnchor(): string | null { return splitAnchorProvider(); }
