import { type PageKind, type Format } from "../types";
import { createStore, produce, reconcile, unwrap } from "solid-js/store";
import { batch, createRoot, createMemo, createSignal, untrack } from "solid-js";
import { ChangeKeyRegistry } from "../changeKeyRegistry";
import { existingBlockId } from "../blockIdentity";
import { graphConfig } from "../graphSession";
import { graphConfigUnreadable } from "../graphConfig";
import { ownerPath, resolvedTarget } from "../pageIndex";
import { page_file_format } from "../render/wasm/lsdoc_wasm.js";
import { sheetConfigFromRaw } from "../sheet/config";
import { beginResultsChange } from "../queryResultsEpoch";
import { clearOnBindingInvalidated } from "../binding";
import { flushFacetOwners } from "../render/seededFacets";
import { knownIdentityAbsent } from "../render/facets";
import { pageIdentityKey } from "../pageIdentity";
import { blockRegions, initParser, parserReady, pasteIds, primaryBlockIds } from "../render/parse";

export interface Node {
  id: string;
  raw: string;
  /** Raw bytes from the loaded DTO; unchanged blocks keep their trailing space on save. */
  loadedRaw?: string;
  collapsed: boolean;
  parent: string | null; // null = a root of its page
  page: string; // owning page name
  children: string[];
  /** Frontend-only editing provenance for an existing unbulleted Markdown page
   * header. Spread-based undo snapshots retain it; DTO serialization consumes
   * it and never sends it over the wire. */
  originatedFromPageHeader?: boolean;
  /** On a header root `beginPageHeaderEdit` made: the page's opening text,
   * the parser's range when the editor began. While this root is the header
   * the pre-block holds only what followed it, and nothing splits that again. */
  headerOpening?: string | null;
}

export interface FeedPage {
  name: string;
  kind: PageKind;
  title: string;
  preBlock: string | null;
  roots: string[];
  /** On-disk format (drives org vs markdown inline rendering). */
  format: Format;
  /** True for an org page Tine can't round-trip — shown but not editable. */
  readOnly: boolean;
  /** Bundled in-app Guide page: read-only and ephemeral. */
  guide: boolean;
  /** Concrete file identity returned by the backend; absent until first save. */
  id?: string;
  day?: number;
  proposalPath?: string;
}

export interface DocState {
  byId: Record<string, Node>;
  // The working set: every page currently loaded in the frontend — the main
  // view's pages PLUS any page a satellite surface (sidebar, query result,
  // embed) has pulled in on demand. All share one `byId` keyed by stable block
  // uuid, so a block rendered in two places is the SAME node and edits to it
  // propagate everywhere via SolidJS reactivity (OG's "everything is a block",
  // adapted to lazy loading — the Rust cache is the full graph DB).
  pages: FeedPage[];
  // Page names the MAIN content area shows, in order (a single page, or the
  // journals feed). Retired feed days retain only their name and UI geometry.
  feed: string[];
  loaded: boolean;
}

const [doc, writeDoc] = createStore<DocState>({ byId: {}, pages: [], feed: [], loaded: false });
export { doc };
/** Invalidate before structural working-set mutations, including producer-based
 * insert/delete/move/paste/undo and page replacement/rename. Raw-only typing and
 * folds leave mounted live objects intact; the host gate covers publication. */
let hydrating = 0;
/** Working-set hydration that cannot change what an existing live node means: a
 * first load adds new nodes, and eviction removes whole pages (their rows then
 * fail to resolve). Neither invalidates other results, so an open Table-cell
 * draft survives browsing. Replacing a loaded page is not hydration. */
export function hydrateWorkingSet<T>(write: () => T): T {
  hydrating++;
  try { return write(); } finally { hydrating--; }
}
// BIGLOAD-090b: the one per-block raw-change notification. A block's raw
// changes only through setDoc's field form or `writeRaw` inside a producer
// (rawFunnel.guard.test.ts), so an outline window keeps one listener, not one
// tracked computation per row. Replacing or removing a node is structure, which
// readers observe through `node(id)`.
const rawListeners = new Map<string, Set<(id: string) => void>>();
let producedRaw: string[] = [];
/** Calls `fn(id)` after each committed raw write to a member; returns the
 * unsubscribe. Owners replace their registration when membership changes. */
export function onBlockRawChanged(fn: (id: string) => void, ids: Iterable<string>): () => void {
  const members = new Set(ids);
  for (const id of members) {
    let listeners = rawListeners.get(id);
    if (!listeners) rawListeners.set(id, listeners = new Set());
    listeners.add(fn);
  }
  return () => {
    for (const id of members) {
      const listeners = rawListeners.get(id);
      listeners?.delete(fn);
      if (listeners?.size === 0) rawListeners.delete(id);
    }
  };
}
// The same notification for owners that follow every block of whole pages
// (comment membership, GH #891 review round 3): one registration per page
// instead of one per block, so a structural rescan re-registers nothing per row.
const pageRawListeners = new Map<string, Set<(id: string) => void>>();
/** Calls `fn(id)` after each committed raw write to a block of one of `pages`;
 * returns the unsubscribe. Same funnel and timing as `onBlockRawChanged`. */
export function onPageRawChanged(fn: (id: string) => void, pages: Iterable<string>): () => void {
  const members = new Set(pages);
  for (const page of members) {
    let listeners = pageRawListeners.get(page);
    if (!listeners) pageRawListeners.set(page, listeners = new Set());
    listeners.add(fn);
  }
  return () => {
    for (const page of members) {
      const listeners = pageRawListeners.get(page);
      listeners?.delete(fn);
      if (listeners?.size === 0) pageRawListeners.delete(page);
    }
  };
}
/** The only in-place raw assignment for document drafts. */
export function writeRaw(state: DocState, id: string, raw: string): void {
  state.byId[id].raw = raw;
  producedRaw.push(id);
}
type FieldValue<T> = T | ((previous: T) => T);
export function setDoc(state: Partial<DocState>): void;
export function setDoc<K extends keyof DocState>(key: K, value: DocState[K]): void;
export function setDoc(key: "byId", id: string, value: Node | undefined): void;
export function setDoc<K extends keyof Node>(key: "byId", id: string, field: K, value: FieldValue<Node[K]>): void;
export function setDoc(key: "pages", at: number, value: Partial<FeedPage>): void;
export function setDoc<K extends keyof FeedPage>(key: "pages", at: number | ((page: FeedPage) => boolean), field: K, value: FieldValue<FeedPage[K]>): void;
export function setDoc(...args: unknown[]): void { writeDocument(null, false, args); }

/** Apply one edit to its named pages, or replace the document for whole-snapshot history.
 * A scoped restore can report "orphaned" when it may leave blocks outside any page tree. */
export function editPages(pages: readonly string[] | null, write: (state: DocState) => void | "orphaned"): void {
  writeDocument(pages, false, [produce<DocState>(state => {
    if (write(state) === "orphaned") loadedHoldersMayBeOrphaned = true;
  })]);
}

function writeDocument(pages: readonly string[] | null, wholePages: boolean, args: unknown[]): void {
  const fieldOnly = args.length === 4 && ((args[0] === "byId" && ["raw", "loadedRaw", "collapsed"].includes(String(args[2])))
    || (args[0] === "pages" && ["preBlock", "title"].includes(String(args[2]))));
  const structural = !fieldOnly && args[0] !== "feed" && args[0] !== "loaded";
  batch(() => {
    const finish = hydrating || !structural ? null : beginResultsChange();
    try {
      const block = structural && args[0] === "byId" && typeof args[1] === "string" ? args[1] : undefined;
      const oldPage = block === undefined ? undefined : unwrap(doc.byId)[block]?.page;
      producedRaw = [];
      (writeDoc as (...args: unknown[]) => void)(...args);
      flushFacetOwners();
      const rawField = args.length === 4 && args[0] === "byId" && args[2] === "raw" && typeof args[1] === "string";
      const changedRaw = rawField ? [args[1] as string] : producedRaw;
      producedRaw = [];
      untrack(() => {
        if (structural) {
          publishPageIndex();
          if (typeof args[0] === "object") loadedHoldersMayBeOrphaned = false;
          const page = args[0] === "pages" && typeof args[1] === "number" ? doc.pages[args[1]]?.name
            : block === undefined ? undefined : unwrap(doc.byId)[block]?.page;
          invalidateLoadedHolders(pages ?? (page === undefined && oldPage === undefined ? null : [oldPage, page]));
        }
        for (const id of changedRaw) pendingHolderBlocks.add(id);
        if (pendingHolderBlocks.size > 512) invalidateLoadedHolders(null);
        for (const id of changedRaw) {
          for (const listener of rawListeners.get(id) ?? []) listener(id);
          const page = pageRawListeners.size ? doc.byId[id]?.page : undefined;
          if (page !== undefined) for (const listener of pageRawListeners.get(page) ?? []) listener(id);
        }
        if (rawField) {
          updateAuthoredIdentity(args[1] as string);
        } else if (structural) {
          // Producers can replace/reparent/remove arbitrary nodes. Rebuild on
          // the next lookup, never on ordinary raw-only typing or folding.
          if (wholePages && pages) {
            // GH #886: admitting, replacing or evicting whole pages changes only
            // those pages' trees. Clearing every page's index made each mounted
            // reference group rebuild its source's claims per page load, so a
            // scroll through N groups did N x N work.
            for (const page of pages) {
              authoredIdentityPages.delete(page);
              setPageStructureRevisions(page, (v) => (v ?? 0) + 1);
            }
          } else {
            authoredIdentityPages.clear();
            setIdentityStructureRevision(v => v + 1);
          }
        }
      });
    }
    finally {
      // A whole-state reset is complete here (workingSet.resetStore); edit
      // producers stay pending through their following markDirty call.
      if (finish) { if (typeof args[0] === "object") finish(); else queueMicrotask(finish); }
    }
  });
}

// Monotonic per-block count of SOURCE collapse writes (writeCollapsed and the
// descendants batch). Query bulk-fold requests capture these generations so a
// delayed result cannot apply an old fold over a newer source change (GH #792).
// Never persisted; cleared with the working set. Embeds follow source folds.
const [collapseEpochState, setCollapseEpochState] = createStore<{ byId: Record<string, number> }>({ byId: {} });
export const collapseEpochOf = (id: string): number => collapseEpochState.byId[id] ?? 0;
export function bumpCollapseEpochs(ids: readonly string[]): void {
  setCollapseEpochState("byId", produce((epochs) => {
    for (const id of ids) epochs[id] = (epochs[id] ?? 0) + 1;
  }));
}
export const clearCollapseEpochs = (): void => setCollapseEpochState("byId", {});

export type ReadonlyNode = Readonly<Omit<Node, "children">> & { readonly children: readonly string[] };
export type ReadonlyFeedPage = Readonly<Omit<FeedPage, "roots">> & { readonly roots: readonly string[] };

/** Effective read-only presentation: the store's graph restriction plus the
 * page's intrinsic round-trip restriction. O(1), reactive, no page reload. */
export function pageReadOnly(page: ReadonlyFeedPage | undefined): boolean {
  return graphConfigUnreadable() || !!page?.readOnly;
}

/** Live document queries. Each call reads the Solid store in the caller's tracking scope. */
export function node(id: string): ReadonlyNode { return doc.byId[id]; }
export function childIds(id: string): readonly string[] { return doc.byId[id]?.children ?? []; }
export function pageRoots(name: string): readonly string[] { return pageByName(name)?.roots ?? []; }
export function loadedPage(name: string): ReadonlyFeedPage | undefined { return pageByName(name); }
export function feedNames(): readonly string[] { return doc.feed; }
export function isLoaded(name?: string): boolean { return name === undefined ? doc.loaded : !!pageByName(name); }

// GH #248: references and zoom routes need authored-ID precedence and ambiguity
// checks, but must not walk the page on every render/input. Index membership
// once, then maintain only the edited node's claim at the shared write boundary.
// This is scoped to reachable outline nodes, just like the former resolver walk
// (pre-blocks and orphan store entries are not authored claimants).
interface AuthoredIdentityPage {
  byNode: Map<string, readonly string[]>;
  claims: Map<string, Set<string>>;
  changes: ChangeKeyRegistry;
}
const authoredIdentityPages = new Map<string, AuthoredIdentityPage>();
clearOnBindingInvalidated(() => authoredIdentityPages.clear());
const [identityStructureRevision, setIdentityStructureRevision] = createSignal(0);
const [pageStructureRevisions, setPageStructureRevisions] = createStore<Record<string, number | undefined>>({});
/** Add, replace or remove only the whole pages in
 * `pages` (read after the write, so a producer may fill the array as it goes).
 * Their authored-identity indexes rebuild; other pages' do not. Only page
 * admission, reload, forget and eviction use this: an edit producer can move
 * nodes between pages and keeps the global invalidation. */
export function writeWholePages(pages: readonly string[], write: (state: DocState) => void): void {
  writeDocument(pages, true, [produce(write)]);
}
/** Moves on every write that can change any page's structure (each setDoc write
 * except the raw/loadedRaw/collapsed/preBlock/title fields, feed and loaded),
 * except whole-page admission, reload, forget and eviction (`writeWholePages`),
 * which publish the affected pages' own structure revisions. */
export const structureRevision = (): number => identityStructureRevision();
/** Whether `test` holds for some block in the trees under `roots`; stops at the
 * first. Reads plain nodes untracked and tracks the roots' owning pages plus
 * unscoped structural edits, with no per-block subscriptions (BIGLOAD-090b). */
export function someBlockInTrees(roots: readonly string[], test: (n: ReadonlyNode) => boolean): boolean {
  structureRevision();
  // The roots and nodes are read plain and untracked: a page of 2000 roots costs no
  // proxy reads and no subscriptions; only the pages' structure revisions are tracked.
  const byId = unwrap(doc.byId);
  const plainRoots = unwrap(roots);
  const pages = untrack(() => new Set(plainRoots.map(id => byId[id]?.page).filter((page): page is string => page !== undefined)));
  for (const page of pages) void pageStructureRevisions[page];
  return untrack(() => {
    const visit = (ids: readonly string[]): boolean => {
      for (const id of ids) {
        const n = byId[id];
        if (n && (test(n) || visit(n.children))) return true;
      }
      return false;
    };
    return visit(plainRoots);
  });
}

const EMPTY_IDENTITY_KEYS: readonly string[] = [];
const primaryIdentityCache = new WeakMap<ReturnType<typeof blockRegions>, readonly string[]>();

function hasLoneCr(raw: string): boolean {
  for (let i = raw.indexOf("\r"); i !== -1; i = raw.indexOf("\r", i + 1)) {
    if (raw.charCodeAt(i + 1) !== 0x0a) return true;
  }
  return false;
}

function canonicalSingleAsciiId(value: string): string | null {
  let start = 0;
  let end = value.length;
  while (start < end && (value.charCodeAt(start) === 0x20 || value.charCodeAt(start) === 0x09)) start++;
  while (end > start && (value.charCodeAt(end - 1) === 0x20 || value.charCodeAt(end - 1) === 0x09)) end--;
  if (start === end) return null;
  for (let i = start; i < end; i++) {
    const c = value.charCodeAt(i);
    if (c < 0x21 || c > 0x7e || (c >= 0x41 && c <= 0x5a)) return null;
  }
  return value.slice(start, end);
}

function authoredIdentityKeys(raw: string, format: Format): readonly string[] {
  const loneCr = hasLoneCr(raw);
  if (!loneCr && knownIdentityAbsent(raw, format)) return EMPTY_IDENTITY_KEYS;
  const regions = blockRegions(raw, format);
  if (!loneCr) {
    const cached = primaryIdentityCache.get(regions);
    if (cached) return cached;
  }
  let primaryIds = 0;
  for (const p of regions.properties) if (p.primary && p.key.toLowerCase() === "id") primaryIds++;
  if (primaryIds === 0 && !loneCr) {
    primaryIdentityCache.set(regions, EMPTY_IDENTITY_KEYS);
    return EMPTY_IDENTITY_KEYS;
  }
  if (primaryIds === 1 && !loneCr && regions.id) {
    const canonical = canonicalSingleAsciiId(regions.id.value);
    if (canonical !== null) {
      const keys = [canonical];
      primaryIdentityCache.set(regions, keys);
      return keys;
    }
  }
  const exact = existingBlockId(raw, format);
  const normalized = primaryBlockIds(raw, format);
  const keys = exact !== null && !normalized.includes(exact)
    ? [exact, ...normalized]
    : normalized.length ? normalized : EMPTY_IDENTITY_KEYS;
  if (!loneCr) primaryIdentityCache.set(regions, keys);
  return keys;
}

function updateAuthoredIdentity(id: string): void {
  const node = doc.byId[id];
  const index = node && authoredIdentityPages.get(node.page);
  if (!index || !index.byNode.has(id)) return;
  const before = index.byNode.get(id)!;
  const after = authoredIdentityKeys(node.raw, formatForBlock(id));
  if (before.length === after.length && before.every((k, i) => k === after[i])) return;
  for (const key of before) {
    if (after.includes(key)) continue;
    const claims = index.claims.get(key);
    if (claims) {
      claims.delete(id);
      if (claims.size === 0) index.claims.delete(key);
    }
    index.changes.advance(key);
  }
  for (const key of after) {
    if (before.includes(key)) continue;
    const claims = index.claims.get(key) ?? new Set<string>();
    claims.add(id);
    index.claims.set(key, claims);
    index.changes.advance(key);
  }
  index.byNode.set(id, after);
}

/** All reachable authored claimants, including duplicates. Reactive to ID and
 * structural changes; ordinary body edits update just one index entry. */
export function authoredBlockClaims(page: string, identity: string): ReadonlySet<string> | undefined {
  identityStructureRevision();
  void pageStructureRevisions[page];
  let index = authoredIdentityPages.get(page);
  if (!index) {
    index = untrack(() => {
      const next: AuthoredIdentityPage = { byNode: new Map(), claims: new Map(), changes: new ChangeKeyRegistry() };
      const stack = [...(pageByName(page)?.roots ?? [])];
      while (stack.length) {
        const id = stack.pop()!;
        if (next.byNode.has(id)) continue;
        const node = doc.byId[id];
        if (!node || node.page !== page) continue;
        const authored = authoredIdentityKeys(node.raw, formatForBlock(id));
        next.byNode.set(id, authored);
        for (const key of authored) {
          const claims = next.claims.get(key) ?? new Set<string>();
          claims.add(id);
          next.claims.set(key, claims);
        }
        stack.push(...node.children);
      }
      authoredIdentityPages.set(page, next);
      return next;
    });
  }
  index.changes.read(identity);
  return index.claims.get(identity);
}

const holderPages = new Map<string, Map<string, readonly string[]>>();
const holderClaims = new WeakMap<ReturnType<typeof blockRegions>, readonly string[]>();
const holderCounts = new Map<string, number>();
const pendingHolderBlocks = new Set<string>();
let pendingHolderPages: Set<string> | null = null;
let loadedHoldersMayBeOrphaned = false;

function clearHolderIndex(): void {
  holderPages.clear();
  holderCounts.clear();
  pendingHolderBlocks.clear();
  pendingHolderPages = null;
}
clearOnBindingInvalidated(clearHolderIndex);

function countHolders(ids: readonly string[], delta: number): void {
  for (const id of ids) {
    const count = (holderCounts.get(id) ?? 0) + delta;
    if (count) holderCounts.set(id, count); else holderCounts.delete(id);
  }
}

function invalidateLoadedHolders(pages: readonly (string | undefined)[] | null): void {
  if (!pages || (pages.length && loadedHoldersMayBeOrphaned)) {
    clearHolderIndex();
  } else for (const page of pages) {
    if (page === undefined) continue;
    for (const ids of holderPages.get(page)?.values() ?? []) countHolders(ids, -1);
    holderPages.delete(page);
    if (pageByName(page)) pendingHolderPages?.add(page); else pendingHolderPages?.delete(page);
  }
}

function indexLoadedHolder(key: string, node: Node): void {
  const format = formatForPage(node.page);
  const regions = blockRegions(node.raw, format);
  let claims = holderClaims.get(regions);
  if (!claims) {
    const raw = node.raw.includes("\r")
      ? node.raw.split("\r\n").map(line => line.replaceAll("\r", "\n")).join("\r\n")
      : node.raw;
    claims = regions.properties.length || raw !== node.raw
      ? pasteIds([{ raw, children: [] }], format) ?? []
      : [];
    holderClaims.set(regions, claims);
  }
  const normalized = key.toLowerCase();
  const ids = key === normalized ? claims : [...claims, normalized];
  let page = holderPages.get(node.page);
  countHolders(page?.get(key) ?? [], -1);
  if (ids.length) {
    if (!page) holderPages.set(node.page, page = new Map());
    page.set(key, ids);
    countHolders(ids, 1);
  } else if (page?.delete(key) && !page.size) holderPages.delete(node.page);
}

/** Which IDs a loaded block holds now, by runtime key or any parser-accepted ID row,
 *  case-insensitively. Synchronous, including unsaved edits in this window. Cost is O(ids)
 *  plus the blocks on structurally changed pages and individually edited blocks since the
 *  last read, with a working-set rebuild after a whole reset,
 *  a large burst of text edits, or a structural edit after history has orphaned blocks. */
export function loadedHolders(ids: readonly string[]): Set<string> {
  if (!ids.length) return new Set();
  return untrack(() => {
    const { byId, pages } = unwrap(doc);
    if (!pendingHolderPages && loadedHoldersMayBeOrphaned) {
      for (const [key, node] of Object.entries(byId)) if (node) indexLoadedHolder(key, node);
    } else {
      for (const name of pendingHolderPages ?? pages.map(page => page.name)) {
        const stack = [...(unwrap(pageByName(name))?.roots ?? [])];
        while (stack.length) {
          const key = stack.pop()!;
          const node = byId[key];
          if (node?.page !== name) continue;
          indexLoadedHolder(key, node);
          for (const child of node.children) stack.push(child);
        }
      }
      if (pendingHolderPages) for (const key of pendingHolderBlocks) {
        const node = byId[key];
        if (node && !pendingHolderPages.has(node.page)) indexLoadedHolder(key, node);
      }
    }
    (pendingHolderPages ??= new Set()).clear();
    pendingHolderBlocks.clear();
    return new Set(ids.filter(id => {
      const normalized = id.toLowerCase();
      return holderCounts.has(normalized) || (Object.hasOwn(byId, normalized) && byId[normalized]);
    }));
  });
}

/** Does any candidate collide with a live identity, or with another candidate?
 *  A moved payload that repeats an id (redo history can carry preserved ids from
 *  an older snapshot) is refused just as a live collision is. */
export function hasLoadedIdentityCollision(incomingIds: readonly string[]): boolean {
  const seen = new Set<string>();
  for (const id of incomingIds) {
    const normalized = id.toLowerCase();
    if (seen.has(normalized)) return true;
    seen.add(normalized);
  }
  return loadedHolders(incomingIds).size > 0;
}


// name → index into `doc.pages`, rebuilt only when the working set's membership
// changes (add / remove / rename / evict), NOT on a keystroke. Turns the O(pages)
// linear `find` in `pageByName`/`formatForPage`/`mainPages` (per-block render hot
// path, ~7×/page render) into an O(1) lookup. Readers subscribe per name to a
// token naming that page's record, not to its position: evicting the oldest page
// shifts every later page's position, and position subscribers would all re-run,
// once per mounted reference group, on every eviction while scrolling (GH #886).
// Field reads (roots/preBlock/format) stay fine-grained on the record itself.
// Prefix keys so Solid's reserved property keys remain ordinary page names.
const recordTokens = new WeakMap<object, { token: number; name: string; key: string | null }>();
let nextRecordToken = 0;
const recordIdentity = (page: FeedPage) => {
  const raw = unwrap(page);
  let record = recordTokens.get(raw);
  if (!record || record.name !== page.name) {
    record = { token: record?.token ?? ++nextRecordToken, name: page.name, key: null };
    recordTokens.set(raw, record);
  }
  return record;
};
const [pageRecordByName, setPageRecordByName] = createStore<Record<string, number | undefined>>({});
let pagePositions: Record<string, number> = {};
let pageNamesByKey = new Map<string, string>();
let pageNamesByPath = new Map<string, string>();
let nativePageKeysReady = false;
/** Republish names, positions and record tokens. `setDoc` calls this inside the
 *  write's own batch, so a reader learns of a replaced or removed record in the
 *  same update as the rest of the write (a lagging memo let a block's memo run
 *  against its deleted node before the owning list disposed it). */
function publishPageIndex(): void {
  const positions: Record<string, number> = {};
  const tokens: Record<string, number> = {};
  const names = new Map<string, string>();
  const paths = new Map<string, string>();
  const nativeReady = parserReady();
  doc.pages.forEach((page, i) => {
    const key = `page:${page.name}`;
    const record = recordIdentity(page);
    positions[key] = i;
    tokens[key] = record.token;
    if (nativeReady) {
      record.key ??= pageIdentityKey(page.name);
      names.set(record.key, page.name);
    }
    const path = page.id ?? page.proposalPath;
    if (path) paths.set(path, page.name);
  });
  pagePositions = positions;
  pageNamesByKey = names;
  pageNamesByPath = paths;
  nativePageKeysReady = nativeReady;
  setPageRecordByName(reconcile(tokens));
}

/** The loaded record named by `key`, subscribing only to that name's record. */
function keyedPage(key: string): FeedPage | undefined {
  void pageRecordByName[key];
  const i = pagePositions[key];
  return i === undefined ? undefined : untrack(() => doc.pages[i]);
}

/** The pages shown in the main content area, in feed order. Memoized: the O(feed)
 *  resolve runs once per structural change, not on each of its ~7 calls per render. */
export const mainPages = createRoot(() =>
  createMemo((): readonly ReadonlyFeedPage[] => {
    return doc.feed
      .map((n) => keyedPage(`page:${n}`))
      .filter(Boolean) as FeedPage[];
  })
);

/** A loaded page record by name (anywhere in the working set), or undefined. */
export function pageByName(name: string): ReadonlyFeedPage | undefined {
  return keyedPage(`page:${name}`);
}

/** Loaded targets of native publication keys, O(keys), with no page I/O.
 * Cold Capture can seed text before wasm: its first lookup awaits the parser
 * and derives those loaded names' keys once, O(loaded names). Warm membership
 * writes carry the cached native keys. Initialization failures reject. */
export async function readLoadedPublicationPages(keys: readonly string[]): Promise<ReadonlyFeedPage[]> {
  if (!keys.length || !doc.pages.length) return [];
  if (!nativePageKeysReady) {
    await initParser();
    publishPageIndex();
  }
  return keys.flatMap(key => {
    const name = pageNamesByKey.get(key);
    const page = name === undefined ? undefined : pageByName(name);
    return page ? [page] : [];
  });
}

/** Resolve a physical owner in the same loaded membership index, O(1). */
export function loadedPageByPath(path: string): ReadonlyFeedPage | undefined {
  const name = pageNamesByPath.get(path);
  return name === undefined ? undefined : pageByName(name);
}

/** Record the identity chosen for a new page after its first successful save. */
export function setPageId(name: string, id: string): void {
  const i = pagePositions[`page:${name}`];
  if (i !== undefined) setDoc("pages", i, "id", id);
}

/** Attach the day handle to the already loaded copy of this exact file. */
export function setPageDay(name: string, day: number, proposalPath: string | undefined): void {
  const i = pagePositions[`page:${name}`];
  if (i !== undefined) setDoc("pages", i, { day, proposalPath });
}

/** Set loaded page `name`'s kind when it holds file `id` and differs. O(1). */
export function setPageKind(name: string, id: string, kind: PageKind): void {
  const i = pagePositions[`page:${name}`];
  if (i !== undefined && doc.pages[i].id === id && doc.pages[i].kind !== kind) setDoc("pages", i, "kind", kind);
}

/** Source format for a loaded page or its physical owner in the shared inventory.
 *  Only an unknown/new page falls back to the graph's preferred format. */
export function formatForPage(name: string | undefined, kind?: PageKind, path?: string): Format {
  return sourceFormatForPage(name, kind, path) ?? graphConfig().preferred_format;
}

/** Read the supplied result format or resolve it in O(1) from a path or name.
 * A name without a loaded page or inventory owner has no source format yet. */
export function sourceFormatForPage(name: string | undefined, kind?: PageKind, path?: string, format?: Format): Format | undefined {
  if (format) return format;
  if (path) return page_file_format(path) as Format;
  if (name) {
    const p = pageByName(name);
    if (p?.format && (!kind || p.kind === kind)) return p.format;
    const owner = ownerPath(kind ? resolvedTarget(name, kind) : resolvedTarget(name) ?? resolvedTarget(name, "journal"));
    if (owner) return page_file_format(owner) as Format;
  }
}

/** Like {@link formatForPage} but keyed by a block id (→ its page). */
export function formatForBlock(id: string | undefined): Format {
  return formatForPage(id ? doc.byId[id]?.page : undefined);
}

export function blockIsGridView(id: string | undefined): boolean {
  const n = id ? doc.byId[id] : undefined;
  return !!n && sheetConfigFromRaw(n.raw, formatForBlock(id)).view === "grid";
}

// One opaque-sheet answer per live node and format, memoized on the node so a
// keystroke re-reads only the edited block's facets, and a reader (the
// feed-wide visible order) reruns only when the answer flips (og C, I-25). The
// memo tracks nothing but its node's `raw`, so an evicted or replaced node
// takes its memo with it: the WeakMap holds it by the node, and the unowned
// root registers it with no long-lived owner or signal.
const opaqueSheetMemo = new WeakMap<Node, { format: Format; isOpaque: () => boolean }>();

export function blockIsOpaqueSheetView(id: string | undefined): boolean {
  const n = id ? doc.byId[id] : undefined;
  if (!n) return false;
  const format = formatForBlock(id);
  let entry = opaqueSheetMemo.get(n);
  if (!entry || entry.format !== format) {
    const isOpaque = createRoot(() => createMemo(() => {
      const view = sheetConfigFromRaw(n.raw, format).view;
      return view === "grid" || view === "table" || view === "board";
    }));
    entry = { format, isOpaque };
    opaqueSheetMemo.set(n, entry);
  }
  return entry.isOpaque();
}

let idCounter = 0;
export function freshId(): string {
  return `b${Date.now().toString(36)}-${idCounter++}`;
}
/** The outline kernel's source of fresh keys: the same scheme as {@link freshId}.
 *  Advance it with {@link keysUsed} by the `Change`'s `keys_used`. */
export function keySource(): { prefix: string; next: number } {
  return { prefix: `b${Date.now().toString(36)}-`, next: idCounter };
}
export function keysUsed(count: number): void {
  idCounter += count;
}
