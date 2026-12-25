import { type PageKind, type Format } from "../types";
import { createStore, produce, reconcile, unwrap } from "solid-js/store";
import { batch, createRoot, createMemo, createSignal, untrack } from "solid-js";
import { ChangeKeyRegistry } from "../changeKeyRegistry";
import { existingBlockId } from "../blockIdentity";
import { graphConfig } from "../graphSession";
import { graphConfigUnreadable } from "../graphConfig";
import { bindLivePage, exactAuthoredId, ownerFilePath, type BoundPage, type LivePagePostings } from "../names";
import { page_file_format } from "../interface/wasm/lsdoc_wasm.js";
import { childrenSheetConfig, facetsOf, flushFacetOwners } from "../text";
import { beginResultsChange } from "./queryResultsEpoch";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated } from "../binding";
import { pageIdentityKey } from "../pageIdentity";
import { blockRegions, initParser, parserReady, pasteIds } from "../text/parse";

type PageKey = ReturnType<typeof pageIdentityKey>;
/** The name a loaded page is held under. Plain strings pass; an identity key, which can mean another page, does not. */
export type SlotName = string & Partial<Record<Exclude<keyof PageKey, keyof string>, never>>;

export interface Node {
  id: string;
  raw: string;
  /** Raw bytes from the loaded DTO; unchanged blocks keep their trailing space on save. */
  loadedRaw?: string;
  /** The page clock when another program's text last gave this block another text, or left open whether it is the block
   * that was shown (`givenAt`), and when it last changed what stands below it (`underAt`). `marksOf` decides both; whoever
   * waited compares them with the clock at its start (`stands`). What the user does moves neither. */
  givenAt?: number;
  underAt?: number;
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
  /** The page clock when the page came into memory. */
  loadedAt?: number;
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

/** Apply one edit to its named pages, or replace the document for whole-snapshot history. */
export function editPages(pages: readonly SlotName[] | null, write: (state: DocState) => void): void {
  writeDocument(pages, false, [produce<DocState>(write)]);
}

let writeSeq = 0;
export const documentWriteCount = (): number => writeSeq;

function writeDocument(pages: readonly string[] | null, wholePages: boolean, args: unknown[]): void {
  writeSeq++;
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
              pageInstanceTokens.set(page, nextPageInstance++);
              setPageStructureRevisions(page, (v) => (v ?? 0) + 1);
            }
          } else {
            authoredIdentityPages.clear();
            if (typeof args[0] === "object") pageInstanceTokens.clear();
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
export function pageRoots(name: SlotName): readonly string[] { return loadedPage(name)?.roots ?? []; }
export function feedNames(): readonly string[] { return doc.feed; }
export function isLoaded(): boolean { return doc.loaded; }

// GH #248: references and zoom routes need authored-ID precedence and ambiguity
// checks, but must not walk the page on every render/input. Index membership
// once, then maintain only the edited node's claim at the shared write boundary.
// This is scoped to reachable outline nodes, just like the former resolver walk
// (pre-blocks and orphan store entries are not authored claimants).
interface AuthoredIdentityPage {
  byNode: Map<string, string | null>;
  claims: Map<string, Set<string>>;
  changes: ChangeKeyRegistry;
}
const authoredIdentityPages = new Map<string, AuthoredIdentityPage>();
let nextPageInstance = 1;
const pageInstanceTokens = new Map<string, number>();
const [bindingEpoch, setBindingEpoch] = createSignal(0);
clearOnBindingInvalidated(() => {
  authoredIdentityPages.clear();
  pageInstanceTokens.clear();
  setBindingEpoch((v) => v + 1);
});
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

function nodeAuthoredId(raw: string, id: string): string | null {
  const authored = existingBlockId(raw, formatForBlock(id));
  return authored === null ? null : exactAuthoredId(authored);
}

function updateAuthoredIdentity(id: string): void {
  const node = doc.byId[id];
  const index = node && authoredIdentityPages.get(node.page);
  if (!index || !index.byNode.has(id)) return;
  const before = index.byNode.get(id)!;
  const after = nodeAuthoredId(node.raw, id);
  if (before === after) return;
  if (before !== null) {
    const claims = index.claims.get(before)!;
    claims.delete(id);
    if (claims.size === 0) index.claims.delete(before);
  }
  if (after !== null) {
    const claims = index.claims.get(after) ?? new Set<string>();
    claims.add(id);
    index.claims.set(after, claims);
  }
  index.byNode.set(id, after);
  if (before !== null) index.changes.advance(before);
  if (after !== null) index.changes.advance(after);
}

/** Bind the live exact-claim postings of one loaded page instance for
 *  `names.exactClaims` (B1). Invalidated on reload, replacement, eviction,
 *  retirement, or graph switch; raw edits update only the affected ID keys. */
export function bindPageClaims(
  page: string,
  pageKind: PageKind,
  path?: string,
): BoundPage | null {
  const owner = loadedPage(page);
  if (!owner || owner.kind !== pageKind || (path !== undefined && owner.id !== path)) {
    return null;
  }
  const binding = captureBinding();
  let token = pageInstanceTokens.get(page);
  if (token === undefined) {
    token = nextPageInstance++;
    pageInstanceTokens.set(page, token);
  }
  const capturedToken = token;
  const isCurrent = (): boolean => {
    bindingEpoch();
    identityStructureRevision();
    void pageStructureRevisions[page];
    if (!bindingCurrent(binding)) return false;
    if (pageInstanceTokens.get(page) !== capturedToken) return false;
    const live = loadedPage(page);
    return !!live && live.kind === pageKind && (path === undefined || live.id === path);
  };
  const postings: LivePagePostings = {
    read(identity) {
      if (!isCurrent()) return undefined;
      let index = authoredIdentityPages.get(page);
      if (!index) {
        index = untrack(() => {
          const next: AuthoredIdentityPage = { byNode: new Map(), claims: new Map(), changes: new ChangeKeyRegistry() };
          const stack = [...(loadedPage(page)?.roots ?? [])];
          while (stack.length) {
            const id = stack.pop()!;
            if (next.byNode.has(id)) continue;
            const node = doc.byId[id];
            if (!node || node.page !== page) continue;
            const authored = nodeAuthoredId(node.raw, id);
            next.byNode.set(id, authored);
            if (authored !== null) {
              const claims = next.claims.get(authored) ?? new Set<string>();
              claims.add(id);
              next.claims.set(authored, claims);
            }
            stack.push(...node.children);
          }
          authoredIdentityPages.set(page, next);
          return next;
        });
      }
      index.changes.read(identity);
      const claims = index.claims.get(identity);
      if (!claims || claims.size === 0) return { kind: "zero" };
      if (claims.size === 1) return { kind: "one", block: claims.values().next().value! };
      return { kind: "many" };
    },
  };
  return bindLivePage({
    page,
    pageKind,
    ...(path !== undefined ? { path } : {}),
    postings,
  });
}

const holderPages = new Map<string, Map<string, readonly string[]>>();
const holderClaims = new WeakMap<ReturnType<typeof blockRegions>, readonly string[]>();
const holderCounts = new Map<string, number>();
const pendingHolderBlocks = new Set<string>();
let pendingHolderPages: Set<string> | null = null;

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
  if (!pages) {
    clearHolderIndex();
  } else for (const page of pages) {
    if (page === undefined) continue;
    for (const ids of holderPages.get(page)?.values() ?? []) countHolders(ids, -1);
    holderPages.delete(page);
    if (loadedPage(page)) pendingHolderPages?.add(page); else pendingHolderPages?.delete(page);
  }
}

function indexLoadedHolder(key: string, node: Node): void {
  const format = formatForPage(node.page);
  const regions = blockRegions(node.raw, format);
  let claims = holderClaims.get(regions);
  if (!claims) holderClaims.set(regions, claims = regions.properties.length ? pasteIds([{ raw: node.raw, children: [] }], format) ?? [] : []);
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
 *  last read, with a working-set rebuild after a whole reset or a large burst of text edits. */
export function loadedHolders(ids: readonly string[]): Set<string> {
  if (!ids.length) return new Set();
  return untrack(() => {
    const { byId, pages } = unwrap(doc);
    for (const name of pendingHolderPages ?? pages.map(page => page.name)) {
      const stack = [...(unwrap(loadedPage(name))?.roots ?? [])];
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
// linear `find` in `loadedPage`/`formatForPage`/`mainPages` (per-block render hot
// path, ~7×/page render) into an O(1) lookup. Readers subscribe per name to a
// token naming that page's record, not to its position: evicting the oldest page
// shifts every later page's position, and position subscribers would all re-run,
// once per mounted reference group, on every eviction while scrolling (GH #886).
// Field reads (roots/preBlock/format) stay fine-grained on the record itself.
// Prefix keys so Solid's reserved property keys remain ordinary page names.
const recordTokens = new WeakMap<object, { token: number; name: string; key: PageKey | null }>();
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
let pageNamesByKey = new Map<PageKey, string[]>();
let pageNamesByPath = new Map<string, string>();
let nativePageKeysReady = false;
/** Republish names, positions and record tokens. `setDoc` calls this inside the
 *  write's own batch, so a reader learns of a replaced or removed record in the
 *  same update as the rest of the write (a lagging memo let a block's memo run
 *  against its deleted node before the owning list disposed it). */
function publishPageIndex(): void {
  const positions: Record<string, number> = {};
  const tokens: Record<string, number> = {};
  const names = new Map<PageKey, string[]>();
  const paths = new Map<string, string>();
  const nativeReady = parserReady();
  doc.pages.forEach((page, i) => {
    const key = `page:${page.name}`;
    const record = recordIdentity(page);
    positions[key] = i;
    tokens[key] = record.token;
    if (nativeReady) {
      record.key ??= pageIdentityKey(page.name);
      names.set(record.key, [...names.get(record.key) ?? [], page.name]);
      // A sum, so a second file of the name reaches readers of the key too.
      tokens[`identity:${record.key}`] = (tokens[`identity:${record.key}`] ?? 0) + record.token;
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

/** The page held under exactly this name: takes a page's own name, the one a block (`node.page`), an edit, a capture
 *  or a route is on. For a name someone wrote (a link, a tag) it finds nothing: ask `loadedPageByKey`. Ready before the parser. O(1). */
export function loadedPage(name: SlotName): ReadonlyFeedPage | undefined {
  const key = `page:${name}`;
  void pageRecordByName[key];
  const i = pagePositions[key];
  return i === undefined ? undefined : untrack(() => doc.pages[i]);
}

/** The pages shown in the main content area, in feed order. Memoized: the O(feed)
 *  resolve runs once per structural change, not on each of its ~7 calls per render. */
export const mainPages = createRoot(() =>
  createMemo((): readonly ReadonlyFeedPage[] => {
    return doc.feed.map(loadedPage).filter(page => page !== undefined);
  })
);

function loadedPagesByKey(key: PageKey): ReadonlyFeedPage[] {
  if (!nativePageKeysReady) untrack(publishPageIndex);
  void pageRecordByName[`identity:${key}`];
  return (pageNamesByKey.get(key) ?? []).map(loadedPage).filter(page => page !== undefined);
}

/** The loaded page a written name means, by its identity key. Where two loaded files share the name it is the
 *  one the names owner opens, so an icon and a click agree. O(1). */
export function loadedPageByKey(key: PageKey): ReadonlyFeedPage | undefined {
  const pages = loadedPagesByKey(key);
  if (pages.length < 2) return pages[0];
  const owner = ownerFilePath(pages[0].name);
  return pages.find(page => page.id === owner) ?? pages.at(-1);
}

/** Every loaded page a native publication's keys name, O(keys), with no page I/O.
 * Cold Capture can seed text before wasm: its first lookup awaits the parser
 * and derives those loaded names' keys once, O(loaded names). Warm membership
 * writes carry the cached native keys. Initialization failures reject. */
export async function readLoadedPublicationPages(keys: readonly string[]): Promise<ReadonlyFeedPage[]> {
  if (!keys.length || !doc.pages.length) return [];
  if (!nativePageKeysReady) {
    await initParser();
    publishPageIndex();
  }
  return keys.flatMap(key => loadedPagesByKey(key as PageKey));
}

/** Resolve a physical owner in the same loaded membership index, O(1). */
export function loadedPageByPath(path: string): ReadonlyFeedPage | undefined {
  const name = pageNamesByPath.get(path);
  return name === undefined ? undefined : loadedPage(name);
}

/** Record the file a new page got. The page is written in that file's format from then on. */
export function setPageId(name: string, id: string): void {
  const i = pagePositions[`page:${name}`];
  if (i !== undefined) setDoc("pages", i, { id, format: page_file_format(id) as Format });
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
    const p = loadedPage(name);
    if (p?.format && (!kind || p.kind === kind)) return p.format;
    const owner = ownerFilePath(name, kind);
    if (owner) return page_file_format(owner) as Format;
  }
}

/** Like {@link formatForPage} but keyed by a block id (→ its page). */
export function formatForBlock(id: string | undefined): Format {
  return formatForPage(id ? doc.byId[id]?.page : undefined);
}

export function blockIsGridView(id: string | undefined): boolean {
  const n = id ? doc.byId[id] : undefined;
  return !!n && childrenSheetConfig(facetsOf(n.raw, formatForBlock(id)).properties, n.raw).view === "grid";
}

// One opaque-sheet answer per live node and format, memoized on the node so a
// keystroke re-reads only the edited block's facets, and a reader (the
// feed-wide visible order) reruns only when the answer flips (og C, I-25). The
// memo tracks nothing but its node's `raw`, so an evicted or replaced node
// takes its memo with it: the WeakMap holds it by the node, and the unowned
// root registers it with no long-lived owner or signal.
const opaqueSheetMemo = new WeakMap<Node, { format: Format; view: () => string | null }>();

/** Whether a sheet (with `only`, that sheet view) draws this block's children in place of the outline
 *  ({@link childrenSheetConfig}: a query's table or board draws its results, not the children). */
export function blockIsOpaqueSheetView(id: string | undefined, only?: "table"): boolean {
  const n = id ? doc.byId[id] : undefined;
  if (!n) return false;
  const format = formatForBlock(id);
  let entry = opaqueSheetMemo.get(n);
  if (!entry || entry.format !== format) {
    const memo = createRoot(() => createMemo(() => {
      const { view } = childrenSheetConfig(facetsOf(n.raw, format).properties, n.raw);
      return view === "grid" || view === "table" || view === "board" ? view : null;
    }));
    entry = { format, view: memo };
    opaqueSheetMemo.set(n, entry);
  }
  const view = entry.view();
  return only ? view === only : view !== null;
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
