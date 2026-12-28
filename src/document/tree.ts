import { fileFold } from "../modeHooks";
import { doc, blockIsOpaqueSheetView, mainPages, formatForBlock } from "./model";
import { createRoot, createMemo, createComputed, createSignal, mapArray, untrack } from "solid-js";
import { isEditorEmpty, BUILTIN_HIDE } from "../text";
import { visibleChildren } from "./commentOrder";
import { bodyScopeOf, threadRootOf, threadRootsOf } from "./commentThreads";

// ---------------------------------------------------------------------------
// Tree helpers
// ---------------------------------------------------------------------------

export function rootsOf(id: string): string[] {
  const n = doc.byId[id];
  if (n.parent !== null) return doc.byId[n.parent].children;
  const p = doc.pages.find((x) => x.name === n.page);
  return p ? p.roots : [];
}

/** Whether the block's children are hidden in the view `scope` describes: folded (the
 * scope's fold override, else never for a force-expanded root, else the durable flag) or shown
 * as an opaque Sheet view (grid/table/board) instead of as rows. The one answer visible
 * traversals share. O(1); the Sheet answer is read only for an unfolded parent. */
export function hidesChildrenInView(id: string, scope?: OutlineScope | null): boolean {
  const node = doc.byId[id];
  if (!node?.children.length) return false;
  const folded = scope?.collapsed?.(id, node.collapsed) ?? (id !== scope?.forceExpandedRoot && fileFold.drawn(id, node.collapsed));
  return folded || blockIsOpaqueSheetView(id);
}

// One append order for an outline or a sequence of its already walked feed
// segments. Index only the latter, retaining the last duplicate there.
function collect(ids: readonly string[], scope?: OutlineScope, order: string[] = [], index?: Map<string, number>): string[] {
  for (const id of ids) {
    const node = index ? undefined : doc.byId[id];
    if (!node && scope) continue;
    index?.set(id, order.length);
    order.push(id);
    if (node?.children.length && !hidesChildrenInView(id, scope)) {
      collect(visibleChildren(node.children), scope, order);
    }
  }
  return order;
}

/** Main-view navigation order and id→index map; no I/O. Each feed page owns its
 * visible traversal, so a node replacement/fold walks only that page. Plain
 * typing observes only the node's opaque-sheet answer. Page owners are disposed
 * on feed departure; satellite pages never participate.
 * The flat O(visible feed blocks) answer is materialized only on request after
 * an order/membership change, and shared until the next such change. Delivery
 * with no navigation reader never assembles the unchanged pages' rows. */
export const visibleData = createRoot(() => {
  let cached: { order: string[]; index: Map<string, number> } | undefined;
  const [revision, setRevision] = createSignal(0);
  const invalidate = () => { cached = undefined; setRevision(v => v + 1); };
  const pages = mapArray(mainPages, page => {
    const order = createMemo((previous: string[] | undefined) => {
      const next = collect(page.roots);
      return previous && previous.length === next.length && previous.every((id, i) => id === next[i]) ? previous : next;
    });
    createComputed(() => { order(); invalidate(); });
    return order;
  });
  createComputed(() => { pages(); invalidate(); });
  return () => {
    revision();
    return cached ??= untrack(() => {
      const index = new Map<string, number>();
      const order: string[] = [];
      for (const page of pages()) collect(page(), undefined, order, index);
      return { order, index };
    });
  };
});

// A display list has its own folds. Only stepping on a source page reveals
// the ancestor path (#766), never a selection or an opaque sheet.
export function visibleOrder(outline?: string | OutlineScope, revealId?: string): string[] {
  if (outline === undefined) return visibleData().order;
  if (typeof outline !== "string") return collect(outline.roots, outline);
  const roots = doc.pages.find(p => p.name === outline)?.roots;
  if (!roots) return [];
  if (!revealId) return collect(roots);
  const ancestors = new Set<string>();
  for (let at = doc.byId[revealId]?.parent; at && !ancestors.has(at); at = doc.byId[at]?.parent) ancestors.add(at);
  return collect(roots, { roots, collapsed: (id, stored) => !ancestors.has(id) && fileFold.drawn(id, stored) });
}

/** Model-only description of the outline currently rendered around a block.
 * Zoom uses a single root whose durable collapse is overridden for this view.
 *
 * Reference/query/embed groups render an ARBITRARY display list of roots
 * (backlink hits, query results) that is not the outline. Such a scope is
 * `navOnly`: arrow navigation and view-local selection read it, but structural
 * mutations (merges/indents/moves) must NOT treat the display list as the
 * outline — they fall back to page order instead (master GH #341). */
export interface OutlineScope {
  roots: readonly string[];
  forceExpandedRoot?: string;
  /** A secondary surface's collapse contract, so the scoped visible order
   * mirrors what is rendered rather than the durable `node.collapsed` flags. */
  collapsed?: (id: string, stored: boolean) => boolean;
  navOnly?: boolean;
  /** O(1) result-root membership for child splits (OG editor.cljs outliner-insert-block!); head placement stays kernel-owned. */
  splitAsChild?: (id: string) => boolean;
  /** A child was put under `id`: opens it where this outline holds that fold itself (a zoom's or a card's top block). */
  showChildOf?: (id: string) => void;
}

type Shown = { order: string[]; at?: number };

function shown(id: string, scope: OutlineScope | null, purpose: "select" | "step"): Shown {
  // Retain selection's page dependency even when scoped. Steps read the
  // source only on a feed miss.
  const page = purpose === "select" ? doc.byId[id]?.page : undefined;
  if (scope) return { order: visibleOrder(scope) };
  const feed = visibleData(), at = feed.index.get(id);
  if (at !== undefined) return { order: feed.order, at };
  const source = purpose === "step" ? doc.byId[id]?.page : page || undefined;
  return { order: source === undefined ? [] : visibleOrder(source, purpose === "step" ? id : undefined) };
}

/** The only trailing-block reuse candidate for a rendered outline boundary.
 * The caller must supply the actual page or zoom scope so journal days cannot
 * cross-select each other. A collapsed parent and an opaque Sheet host remain
 * visible terminal rows, but ordinary children mean neither is a body leaf. */
export function trailingVisibleEmptyLeaf(scope: OutlineScope): string | null {
  const id = visibleOrder(scope).reverse().find(id => threadRootOf(id) === null);
  if (!id) return null;
  const node = doc.byId[id];
  if (!node || node.children.some(child => threadRootOf(child) === null)) return null;
  const format = formatForBlock(id);
  return isEditorEmpty(node.raw, BUILTIN_HIDE, format) ? id : null;
}

// A command cannot merge display neighbours. A body stays in its own
// message. A normal arrow from a thread may still leave it.
type Step = "body" | "merge" | ((id: string) => boolean);

function neighbor(id: string, direction: -1 | 1, scope: OutlineScope | null, mode?: Step): string | null {
  // An ordinary body and an arrow outside a thread skip exactly the same
  // rows. Only a message needs a different root and an owner check.
  const bounded = mode === "body" || mode === "merge";
  if (mode === "merge" && scope?.navOnly) scope = null;
  const owner = bounded ? bodyScopeOf(id) : null;
  if (owner === undefined) return null;
  if (owner) scope = { ...scope, roots: doc.byId[owner].children };
  const free = !mode && threadRootOf(id) !== null;
  const row = shown(id, scope, "step"), order = row.order;
  let at = row.at ?? order.indexOf(id);
  if (at < 0) return null;
  for (at += direction; at >= 0 && at < order.length; at += direction) {
    const candidate = order[at];
    if (typeof mode === "function" ? mode(candidate) : owner
      ? bodyScopeOf(candidate) === owner : free || threadRootOf(candidate) === null) return candidate;
  }
  return null;
}

export function prevVisible(id: string, scope: OutlineScope | null = null, mode?: Step): string | null {
  return neighbor(id, -1, scope, mode);
}

export function nextVisible(id: string, scope: OutlineScope | null = null, mode?: Step): string | null {
  return neighbor(id, 1, scope, mode);
}

export function depthOf(id: string): number {
  return readDepth(id);
}

type DepthBatch = { depths: Map<string, number>; path: string[] };

function readDepth(id: string, batch?: DepthBatch): number {
  let d = -1;
  for (let at: string | null = id; at !== null; at = doc.byId[at]?.parent ?? null) {
    const known = batch?.depths.get(at);
    if (known !== undefined) { d += known + 1; break; }
    batch?.path.push(at);
    d++;
  }
  if (batch) {
    let depth = d;
    for (const at of batch.path) batch.depths.set(at, depth--);
    batch.path.length = 0;
  }
  return d;
}

/** Source depths aligned with rows in any order. O(rows + distinct ancestors),
 * no I/O; the temporary parent answers are discarded when the call returns. */
export function depthsOf(ids: readonly string[]): number[] {
  const batch: DepthBatch = { depths: new Map(), path: [] };
  return ids.map(id => readDepth(id, batch));
}

/** Visible order to resolve a block SELECTION against. The journals feed lives in
 *  visibleData(); a routed single page is loaded via ensurePageLoaded and is NOT in
 *  doc.feed, so its blocks aren't in visibleOrder() — fall back to that block's own
 *  page order, mirroring prevVisible/nextVisible. Without this, block-select (Esc,
 *  Arrow, Shift+Arrow) is dead on any routed page / reference / embed. */
export function selectionOrder(id: string | null, scope: OutlineScope | null): string[] {
  if (!id) return [];
  const { order } = shown(id, scope, "select");
  return untrack(() => {
    if (threadRootOf(id) !== null) return order;
    const threads = threadRootsOf(order);
    return order.filter(at => threads.get(at) === null);
  });
}
