import { revealOutlineBlock } from "./outlineViewport";
import { revealFindSheetBlock } from "./sheet";
import { batch, createMemo, createRoot, createSignal, onCleanup, untrack, type Accessor } from "solid-js";
import { mainPages, loadedPage, feedNames, revealNode, resolveBlockRef, onBlockRawChanged, node as docNode } from "./document";
import { renderedBlockText, type RenderedTextOptions } from "./render/renderedText";
import { renderedBlocks } from "./lazyObserve";
import { createPendingFindHosts } from "./inpageFindHosts";
import type { Format } from "./types";
import { focusedPaneId, layoutPaneIds, visibleLayoutNode, paneRouter, sameRoute } from "./navigation";
import { bindingCurrent, captureBinding, stillBound, type Binding } from "./binding";
import { searchSubstringSpans } from "./query";
import { rightSidebar, rightSidebarOpen, sidebarItemKey, searchRemoveAccents, typographyMode } from "./ui";
import { activeDocument, activeElement, activeWindow, bodyOf, createRangeIn, isElementNode, isElementTag, selectionOf, queryAllWindows, queryAllWindowsAll, registeredWindows, requestFrame, viewportOf, windowOf } from "./windowRealm";

export interface InPageFindMatch {
  blockId: string;
  /** Owning pane or sidebar item; distinguishes repeated content across views. */
  scopeId?: string;
  /** Present for visible non-outline surfaces such as query rows and references. */
  surfaceId?: string;
  dom?: true;
  /** Require body equality after falling through a row without its own
   * text. null rejects a badge-shifted count on any DOM-only row. */
  fallbackBody?: string | null;
  ordinalInBlock: number;
  start: number;
  end: number;
}

type FindOccurrence = InPageFindMatch & { findScope: string; raw?: string };
type FindPub = { readonly brand: unique symbol; intent: number; active: FindOccurrence | null; drawn: boolean;
  shifted?: { ids: ReadonlySet<string>; binding: Binding; request: symbol } };

const FIND_HIGHLIGHT = "tine-find";
const FIND_ACTIVE_HIGHLIGHT = "tine-find-active";
const RENDERED_TEXT_CACHE_LIMIT = 4096;
const HIGHLIGHT_BLOCK_CHUNK_SIZE = 40;
const FIND_BLOCK_SELECTOR = blockSelector();

function findBlockTextRoot(element: HTMLElement): HTMLElement | null {
  // An editing copy may have no read root of its own. Its expanded
  // descendants and sheet fields must never lend it their text.
  const root = element.querySelector<HTMLElement>(element.matches(".sheet-title-cell") ? ".sheet-cell-body" : ".block-content");
  return root?.closest(".ls-block[data-block-id],.sheet-cell[data-block-id]") === element ? root : null;
}

/** GH #935. Reference panels (Linked and Unlinked References, a block's reference
 * panel) mount their groups while the reader scrolls, so counting what happened
 * to be mounted made the total grow silently. They are a separate scope: Find
 * counts the page's own content, names the panels it leaves out, and hands the
 * query to the panel's own search, which covers every group. A panel marks its
 * root with this attribute (value: its kind) plus the page it belongs to. */
export const FIND_REFERENCES_ATTR = "data-inpage-find-references";
export const FIND_REFERENCES_PAGE_ATTR = "data-inpage-find-references-page";
/** Set on a panel that is known to hold no references: nothing to offer a search of. */
export const FIND_REFERENCES_EMPTY_ATTR = "data-inpage-find-references-empty";
const FIND_REFERENCES_SELECTOR = `[${FIND_REFERENCES_ATTR}]`;

// What Find counts from the DOM. A structural memo can run before Solid removes
// a retired day's DOM; the loaded-page lookup owns membership, including for its
// displayed query rows. Reference panels are never counted (above).
// False excludes the copy. Null keeps a mounted row without a read root
// (for instance while editing). Only a read root can supply text or paint.
function findContentRoot(element: HTMLElement, source: "outline" | "display" | "surface"): HTMLElement | null | false {
  if (element.closest(FIND_REFERENCES_SELECTOR)) return false;
  if (source !== "surface" && element.closest("[data-inpage-find-surface]")) return false;
  const day = element.closest<HTMLElement>("[data-feed-day]")?.dataset.feedDay;
  if (day !== undefined && !loadedPage(day)) return false;
  if (source === "surface") return element;
  const root = findBlockTextRoot(element);
  return source === "display" && root?.matches(".macro-host") ? false : root;
}

interface RenderedTextCacheEntry {
  raw: string;
  format: Format;
  text: string;
}

const renderedTextOptions: RenderedTextOptions = {
  typographicGlyphs: false,
  stripLinks: false,
  removeTags: false,
  removeProperties: false,
};

const renderedTextCache = new Map<string, RenderedTextCacheEntry>();

function cachedRenderedBlockText(blockId: string, raw: string, format: Format): string {
  const cached = renderedTextCache.get(blockId);
  if (cached && cached.raw === raw && cached.format === format) {
    renderedTextCache.delete(blockId);
    renderedTextCache.set(blockId, cached);
    return cached.text;
  }
  const text = renderedBlockText(raw, format, renderedTextOptions);
  renderedTextCache.set(blockId, { raw, format, text });
  while (renderedTextCache.size > RENDERED_TEXT_CACHE_LIMIT) {
    const oldest = renderedTextCache.keys().next().value;
    if (oldest === undefined) break;
    renderedTextCache.delete(oldest);
  }
  return text;
}

/** The text find searches for one block: what the block shows, uncached. Replace
 *  re-renders a candidate raw with it to prove an edit lands on the occurrence
 *  find showed (src/inpageReplace.ts). O(block bytes), one parse. */
export function inPageFindRenderedText(raw: string, format: Format): string {
  return renderedBlockText(raw, format, renderedTextOptions);
}

/** The cached form of {@link inPageFindRenderedText} that the match walk reads. */
export function inPageFindBlockText(blockId: string, raw: string, format: Format): string {
  return cachedRenderedBlockText(blockId, raw, format);
}

export function clearInPageFindRenderedTextCacheForTests() {
  renderedTextCache.clear();
}

const state = createRoot(() => {
  const [open, setOpen] = createSignal(false);
  const [query, setQuery] = createSignal("");
  const [activeIndex, setActiveIndex] = createSignal(-1);
  const [focusRequest, setFocusRequest] = createSignal(0);
  const [preserveEditorBlur, setPreserveEditorBlur] = createSignal(false);
  const [paneId, setPaneId] = createSignal<string | null>(null);
  const [surfaceRevision, setSurfaceRevision] = createSignal(0);
  const [scopeRevision, setScopeRevision] = createSignal(0);
  const [panelRevision, setPanelRevision] = createSignal(0);
  const pendingHosts = createPendingFindHosts(() => {
    scopeRevision();
    return open() ? findScopes().map(scope => ({ ...scope, element: findScopeElement(scope.id) })) : [];
  });
  const matches = createLiveMatches(() => open() ? query() : "", surfaceRevision, scopeRevision);
  // Next keeps the query's drawings. Changing the query or visiting
  // another tab starts a new request even on a return to the same page.
  const request = createMemo(() => {
    if (!open()) return null;
    const pane = currentFindPaneId(), router = paneRouter(pane);
    return { query: query(), pane, tab: router.activeId(), route: router.route(), id: Symbol() };
  }, undefined, { equals: (a, b) => a === b || !!a && !!b && a.query === b.query
    && a.pane === b.pane && a.tab === b.tab && sameRoute(a.route, b.route) });
  const matchesByKey = createMemo(() => {
    const groups = new Map<string, { match: InPageFindMatch; matchIndex: number }[]>();
    matches().forEach((match, matchIndex) => {
      const key = matchKey(match);
      const value = { match, matchIndex };
      const group = groups.get(key);
      if (group) group.push(value); else groups.set(key, [value]);
    });
    return groups;
  });
  const referencePanels = createMemo(() => {
    scopeRevision(); panelRevision();
    if (!open() || !query().trim()) return [];
    const byKind = new Map<InPageFindReferenceKind, Set<string>>();
    for (const id of new Set(findScopes().map(scope => scope.id))) {
      for (const panel of findScopeElement(id)?.querySelectorAll<HTMLElement>(FIND_REFERENCES_SELECTOR) ?? []) {
        if (panel.hasAttribute(FIND_REFERENCES_EMPTY_ATTR)) continue;
        const kind = panel.getAttribute(FIND_REFERENCES_ATTR) as InPageFindReferenceKind;
        const pages = byKind.get(kind) ?? new Set<string>();
        pages.add(panel.getAttribute(FIND_REFERENCES_PAGE_ATTR) ?? "");
        byKind.set(kind, pages);
      }
    }
    return (["linked", "unlinked", "block"] as const)
      .filter(kind => byKind.has(kind)).map(kind => ({ kind, pages: [...byKind.get(kind)!] }));
  });
  return {
    open, setOpen,
    query, setQuery,
    activeIndex, setActiveIndex,
    focusRequest, setFocusRequest,
    preserveEditorBlur, setPreserveEditorBlur,
    paneId, setPaneId,
    surfaceRevision, setSurfaceRevision,
    scopeRevision, setScopeRevision,
    panelRevision, setPanelRevision,
    matches, matchesByKey, referencePanels, pendingHosts, request,
  };
});

/** Index the reachable outline on structural/query changes. A raw notification
 * searches only that block; unchanged spans do not invalidate the answer.
 * Materializing a changed answer visits matching blocks, never nonmatches. */
function createLiveMatches(query: Accessor<string>, surfaceRevision: Accessor<number>, scopeRevision: Accessor<number>): Accessor<InPageFindMatch[]> {
  type Entry = { id: string; scopeId: string; scopeIndex: number; format: Format; order: number; matches: InPageFindMatch[] };
  const [revision, setRevision] = createSignal(0);
  const read = (entry: Entry, q: string, accents: boolean) => {
    const block = docNode(entry.id);
    if (!block) return [];
    return findTextOccurrences(cachedRenderedBlockText(entry.id, block.raw, entry.format), q, accents)
      .map((span, ordinalInBlock) => ({ blockId: entry.id, scopeId: entry.scopeId, ordinalInBlock, ...span }));
  };
  const outline = createMemo(() => {
    scopeRevision();
    const q = query().trim();
    const accents = searchRemoveAccents();
    const byId = new Map<string, Entry[]>();
    const matching = new Set<Entry>();
    const scopes = q ? findScopes() : [];
    let order = 0;
    for (const [scopeIndex, scope] of scopes.entries()) {
      const visit = (ids: readonly string[]) => {
        for (const id of ids) {
          const block = docNode(id);
          if (!block) continue;
          const entry: Entry = { id, scopeId: scope.id, scopeIndex, format: scope.format, order: order++, matches: [] };
          entry.matches = untrack(() => read(entry, q, accents));
          if (entry.matches.length) matching.add(entry);
          const entries = byId.get(id);
          if (entries) entries.push(entry); else byId.set(id, [entry]);
          visit(block.children);
        }
      };
      visit(scope.roots);
    }
    const index = { q, accents, byId, matching, scopes };
    onCleanup(onBlockRawChanged(id => {
      let changed = false;
      for (const entry of index.byId.get(id) ?? []) {
        const next = read(entry, index.q, index.accents);
        if (next.length === entry.matches.length && next.every((span, i) =>
          span.start === entry.matches[i].start && span.end === entry.matches[i].end)) continue;
        entry.matches = next;
        if (next.length) index.matching.add(entry); else index.matching.delete(entry);
        changed = true;
      }
      if (changed) setRevision(value => value + 1);
    }, byId.keys()));
    return index;
  });
  return createMemo(() => {
    const index = outline();
    revision(); surfaceRevision();
    const entries = [...index.matching].sort((a, b) => a.order - b.order);
    const out: InPageFindMatch[] = [];
    const scanned = new Set<string>();
    for (const [scopeIndex, scope] of index.scopes.entries()) {
      // Entries are in outline order, including duplicate journal scopes.
      for (const entry of entries) if (entry.scopeIndex === scopeIndex) out.push(...entry.matches);
      if (scanned.has(scope.id)) continue;
      scanned.add(scope.id);
      const element = findScopeElement(scope.id);
      // GH #876: embeds and query tables display blocks outside the page's own
      // tree. Add each displayed block the outline index did not walk, once.
      // Sheet cells share the block identity, not a second synthetic surface.
      const shown = new Set<string>();
      const missingRoot = new Set<string>();
      for (const block of element?.querySelectorAll<HTMLElement>(FIND_BLOCK_SELECTOR) ?? []) {
        const id = block.dataset.blockId;
        if (!id || index.byId.has(id) || shown.has(id)) continue;
        const root = findContentRoot(block, "display");
        if (root === false) continue;
        if (!root) { missingRoot.add(id); continue; }
        shown.add(id);
        const { parts, text } = textPartsForRoot(root);
        const hits = findTextOccurrences(text, index.q, index.accents);
        if (!hits.length) continue;
        const body = countedBody(root, parts, text, hits, index.q, index.accents);
        const fallbackBody = body === null || missingRoot.has(id) ? body : undefined;
        hits.forEach((match, ordinalInBlock) => {
          out.push({ blockId: id, scopeId: scope.id, ordinalInBlock, dom: true, fallbackBody, ...match });
        });
      }
      for (const surface of element?.querySelectorAll<HTMLElement>("[data-inpage-find-surface]") ?? []) {
        const surfaceId = surface.dataset.inpageFindSurface;
        if (!surfaceId || !findContentRoot(surface, "surface")) continue;
        findTextOccurrences(searchableTextForRoot(surface), index.q, index.accents).forEach((match, ordinalInBlock) => {
          out.push({ blockId: `surface:${surfaceId}`, scopeId: scope.id, surfaceId, ordinalInBlock, ...match });
        });
      }
    }
    return out;
  });
}

let restoreFocusEl: HTMLElement | null = null;
let revealToken = 0;
let highlightToken = 0;
let overlayRoot: HTMLDivElement | null = null;
let surfaceObserver: MutationObserver | null = null;
let surfaceObserverFrame: (() => void) | undefined;

export const inPageFindOpen = state.open;
/** Whether typographic glyphs are drawn now, in the reading view and the editor. While Find is open they are not:
 * its index and its highlighter both count source text, and with a glyph drawn they would name different
 * occurrences, so Replace could write one that is not highlighted. Read it inside tracked drawing. */
export const glyphsShown = () => typographyMode() === "render" && !state.open();
export const inPageFindQuery = state.query;
export const inPageFindActiveIndex = state.activeIndex;
export const inPageFindFocusRequest = state.focusRequest;
/** In-outline embed/query hosts whose rendered content is not all searched yet.
 * O(1); maintained independently of the query on scope, edit and mount changes. */
export const inPageFindPendingHosts = state.pendingHosts.count;

/** Count shared retired days once, even when several visible panes show Journals.
 * Find walks loaded roots only and never reads an unloaded day. */
export function inPageFindRetiredDays(): number {
  if (!layoutPaneIds(visibleLayoutNode()).some(id => paneRouter(id).route().kind === "journals")) return 0;
  return feedNames().reduce((count, name) => count + (loadedPage(name) ? 0 : 1), 0);
}

export type InPageFindReferenceKind = "linked" | "unlinked" | "block";

/** The reference panels Find leaves out of its count (GH #935), by kind, with
 * the pages they belong to: only panels that show at least one group, and only
 * while a query is active, since without a query there is no count to qualify.
 * O(panels in the searched views); recomputed when a panel or a group of one
 * mounts or unmounts, never when a group's rows change. */
export function inPageFindReferencePanels(): { kind: InPageFindReferenceKind; pages: string[] }[] {
  return state.referencePanels();
}

export function inPageFindPreservesEditorBlur(): boolean {
  return state.preserveEditorBlur();
}

/** Non-overlapping original UTF-16 ranges using the caller's graph fold policy.
 * Empty query has no matches. The mapped substring scan costs O(text × query),
 * with constant-time deduplication per candidate span. */
export function findTextOccurrences(text: string, query: string, removeAccents: boolean): { start: number; end: number }[] {
  if (!query) return [];
  const out: { start: number; end: number }[] = [];
  for (const span of searchSubstringSpans(text, query, Number.POSITIVE_INFINITY, removeAccents)) {
    if (!out.length || span.start >= out[out.length - 1].end) out.push(span);
  }
  return out;
}

export function inPageFindMatches(): InPageFindMatch[] {
  return state.matches();
}

let publication = { intent: -1, active: null, drawn: false } as FindPub;
export const findCountsForTests = { paints: 0, copies: 0, mounted: 0, scans: 0 };

/** Last completed paint or clear, possibly stale. O(1). */
export function findPub(): FindPub { return publication; }

export function shiftedByBadge(blockId: string) {
  const { shifted } = publication;
  return shifted && shifted.ids.has(blockId) && shifted.request === state.request()?.id && bindingCurrent(shifted.binding);
}

function occurrenceNow(): FindOccurrence | null {
  const match = inPageFindMatches()[state.activeIndex()];
  if (!match) return null;
  const { scopeId, surfaceId, blockId, ordinalInBlock, start, end, dom, fallbackBody } = match;
  return { findScope: currentFindPaneId(), scopeId, surfaceId, blockId, ordinalInBlock, start, end, dom, fallbackBody,
    raw: surfaceId ? undefined : docNode(blockId)?.raw };
}

function sameMatch(a: InPageFindMatch, b?: InPageFindMatch) {
  return !!b && a.scopeId === b.scopeId && a.surfaceId === b.surfaceId && a.blockId === b.blockId
    && a.ordinalInBlock === b.ordinalInBlock && a.start === b.start && a.end === b.end;
}

function sameOccurrence(a: FindOccurrence | null, b: FindOccurrence | null) {
  return a === b || !!a && !!b && sameMatch(a, b) && a.findScope === b.findScope && a.raw === b.raw
    && a.dom === b.dom && a.fallbackBody === b.fallbackBody;
}

function findMembershipSettled() { return !!surfaceObserver && !surfaceObserverFrame; }

// A row can stay mounted while editing or deferred. A macro host and rows
// outside Find's content cannot stand in for a removed DOM-only result.
function mountedCopy(row: HTMLElement) {
  return findContentRoot(row, "display") !== false;
}

function mountedRow(match: InPageFindMatch) {
  findCountsForTests.mounted++;
  const scope = findScopeElement(match.scopeId ?? currentFindPaneId());
  return Array.from(scope?.querySelectorAll<HTMLElement>(blockSelector(match.blockId)) ?? []).some(mountedCopy);
}

/** Replace All scans the pane once at the first DOM-only hit. Check the
 * copies of each requested id once and cache the result for this click. */
export function mountedRowsInScope(scopeId: string) {
  let copies: Map<string, HTMLElement[] | boolean> | undefined;
  return (id: string) => {
    findCountsForTests.mounted++;
    if (!copies) {
      findCountsForTests.scans++;
      copies = new Map();
      for (const row of findScopeElement(scopeId)?.querySelectorAll<HTMLElement>(FIND_BLOCK_SELECTOR) ?? []) {
        const key = row.dataset.blockId!;
        const rows = copies.get(key);
        if (Array.isArray(rows)) rows.push(row);
        else copies.set(key, [row]);
      }
    }
    const rows = copies.get(id);
    if (!Array.isArray(rows)) return !!rows;
    const mounted = rows.some(mountedCopy);
    copies.set(id, mounted);
    return mounted;
  };
}

/** A new activation may precede its paint. Otherwise compare one occurrence, including its raw. */
export function findTargetChanged(pub: FindPub, match?: InPageFindMatch) {
  return (match?.dom && (!findMembershipSettled() || !mountedRow(match)))
    || (pub.intent === revealToken && !sameOccurrence(pub.active, occurrenceNow()));
}

function notesPaneId(id: string | null): string {
  const ids = layoutPaneIds();
  return id && ids.includes(id) ? id : ids[0] ?? "main";
}

function currentFindPaneId(): string {
  return notesPaneId(state.paneId() ?? focusedPaneId());
}

/** The pane find was opened in: the only scope replace edits (GH #208). */
export function inPageFindPaneScopeId(): string {
  return currentFindPaneId();
}

/** Visible layout order, then mounted sidebar stack order;
 * outlines retain lazy/collapsed descendants so Find can reveal them. */
function findScopes(): { id: string; roots: readonly string[]; format: Format }[] {
  const scopes: { id: string; roots: readonly string[]; format: Format }[] = [];
  for (const id of layoutPaneIds(visibleLayoutNode())) {
    const r = paneRouter(id).route();
    const pages = r.kind === "journals" ? mainPages() : r.kind === "page" ? [loadedPage(r.name)].filter((p) => !!p) : [];
    for (const page of pages) {
      const root = r.kind === "page" && r.block ? resolveBlockRef({ uuid: r.block, page: r.name, pageKind: r.pageKind, path: r.path }, { navigation: true }) : null;
      scopes.push({ id, roots: root ? [root] : page.roots, format: page.format });
    }
    // Non-outline panes (Search, etc.) opt rendered rows in via surface ids.
    if (!pages.length) scopes.push({ id, roots: [], format: "md" });
  }
  if (rightSidebarOpen()) for (const item of rightSidebar()) {
    if (item.collapsed || (item.kind === "page" && item.written)) continue;
    const id = `sidebar:${sidebarItemKey(item)}`;
    if (!findScopeElement(id)) continue;
    // A review query shows result rows, not an outline: it opts them in by surface id, like Search.
    if (item.kind === "query") { scopes.push({ id, roots: [], format: "md" }); continue; }
    const page = loadedPage(item.kind === "page" ? item.name : item.page);
    if (!page || (item.path && page.id !== item.path)) continue;
    const root = item.kind === "block" ? resolveBlockRef(item, { navigation: true }) : null;
    scopes.push({ id, roots: item.kind === "block" ? root ? [root] : [] : page.roots, format: page.format });
  }
  return scopes;
}

export function openInPageFind() {
  // Capture before the find input takes focus. Test line breaks before trimming:
  // even a selection ending at the next line's start is a multiline selection.
  const active = activeElement();
  const input = isElementTag(active, "textarea") || isElementTag(active, "input")
    ? active as HTMLTextAreaElement | HTMLInputElement : null;
  const selection = input
    ? input.value.slice(input.selectionStart ?? 0, input.selectionEnd ?? 0)
    : selectionOf()?.toString() ?? "";
  const seed = /[\r\n\u2028\u2029]/.test(selection) ? "" : selection.trim();
  if (typeof document !== "undefined") restoreFocusEl = activeElement() as HTMLElement | null;
  batch(() => {
    state.setPaneId(notesPaneId(focusedPaneId()));
    state.setPreserveEditorBlur(true);
    state.setOpen(true);
    if (seed) state.setQuery(seed);
    state.setFocusRequest((n) => n + 1);
  });
  queueMicrotask(observeCurrentFindSurfaces);
  if (state.query().trim()) activateInPageFindIndex(seed ? 0 : Math.max(0, state.activeIndex()));
}

export function closeInPageFind(opts: { restoreFocus?: boolean } = {}) {
  revealToken++;
  const restoreFocus = opts.restoreFocus !== false;
  const target = restoreFocusEl;
  restoreFocusEl = null;
  batch(() => {
    state.setOpen(false);
    state.setActiveIndex(-1);
    state.setPaneId(null);
  });
  clearInPageFindHighlights();
  disconnectFindSurfaceObserver();
  if (!restoreFocus) {
    state.setPreserveEditorBlur(false);
    return;
  }
  queueMicrotask(() => {
    const fallback = activeDocument().querySelector(".block-editor") as HTMLElement | null;
    const el = target?.isConnected ? target : fallback;
    el?.focus?.({ preventScroll: true });
    state.setPreserveEditorBlur(false);
  });
}

export function setInPageFindQuery(query: string) {
  state.setQuery(query);
  const matches = inPageFindMatches();
  if (!matches.length) {
    revealToken++;
    state.setActiveIndex(-1);
    clearInPageFindHighlights();
    return;
  }
  activateInPageFindIndex(0, matches);
}

export function stepInPageFind(delta: 1 | -1) {
  const matches = inPageFindMatches();
  if (!matches.length) return;
  const cur = state.activeIndex();
  const base = cur >= 0 ? cur : delta > 0 ? -1 : 0;
  activateInPageFindIndex(base + delta, matches);
}

export function activateInPageFindIndex(index: number, matches = inPageFindMatches()) {
  if (!matches.length) {
    revealToken++;
    state.setActiveIndex(-1);
    clearInPageFindHighlights();
    return;
  }
  const next = ((index % matches.length) + matches.length) % matches.length;
  state.setActiveIndex(next);
  const token = ++revealToken;
  const binding = captureBinding();
  const paneId = currentFindPaneId();
  const tabId = paneRouter(paneId).activeId();
  const route = paneRouter(paneId).route();
  void revealInPageFindMatch(matches[next]).then(() => {
    if (token === revealToken && state.open() && stillBound(binding)
      && currentFindPaneId() === paneId && paneRouter(paneId).activeId() === tabId
      && sameRoute(paneRouter(paneId).route(), route))
      refreshInPageFindHighlights();
  });
}

function expandAncestorsForFind(blockId: string) {
  let parent = docNode(blockId)?.parent ?? null;
  while (parent !== null) {
    const n = docNode(parent);
    if (!n) return;
    if (n.collapsed) revealNode(parent);
    parent = n.parent;
  }
}

function blockSelector(id?: string): string {
  const attr = id === undefined ? "[data-block-id]" : blockAttribute(id);
  return `.ls-block${attr},.sheet-cell${attr}:not(.sheet-field-cell)`;
}

function blockAttribute(id: string) {
  const esc = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(id) : id.replace(/"/g, '\\"');
  return `[data-block-id="${esc}"]`;
}

function paneSelector(id: string): string {
  const esc = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(id) : id.replace(/"/g, '\\"');
  return id.startsWith("sidebar:") ? `[data-sidebar-surface="${esc}"]` : `[data-pane-id="${esc}"]`;
}

function surfaceSelector(id: string): string {
  const esc = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(id) : id.replace(/"/g, '\\"');
  return `[data-inpage-find-surface="${esc}"]`;
}

/** Resolve a rendered block in its pane or sidebar item. O(DOM in that view),
 * returning null while a lazy block is unmounted; callers reveal/wait first. */
export function inPageFindBlockElement(id: string, scopeId = currentFindPaneId()): HTMLElement | null {
  return queryAllWindows<HTMLElement>(paneSelector(scopeId))?.querySelector(blockSelector(id)) as HTMLElement | null;
}

/** First eligible copy drawing this ordinal, including offscreen copies. */
function activeDrawing(match: InPageFindMatch, paintPane?: string) {
  const scope = findScopeElement(match.scopeId ?? currentFindPaneId());
  const selector = match.surfaceId ? surfaceSelector(match.surfaceId) : blockSelector(match.blockId);
  const check = paintPane && match.scopeId === paintPane && !match.surfaceId;
  for (const element of scope?.querySelectorAll<HTMLElement>(selector) ?? []) {
    findCountsForTests.copies++;
    const root = findContentRoot(element, match.surfaceId ? "surface" : match.dom ? "display" : "outline");
    if (!root) continue;
    const hits = textRanges(root, state.query(), check ? match.ordinalInBlock : undefined);
    const range = hits.ranges[match.ordinalInBlock];
    if (range) return { element, range, hits };
  }
  return null;
}

function disconnectFindSurfaceObserver() {
  surfaceObserver?.disconnect();
  surfaceObserver = null;
  surfaceObserverFrame?.();
  surfaceObserverFrame = undefined;
}

function observeCurrentFindSurfaces() {
  disconnectFindSurfaceObserver();
  if (!state.open() || typeof MutationObserver === "undefined") return;
  // The body of the window that holds the find pane (OG-MULTIWINDOW P1).
  const win = findWindow();
  const pane = win.document.body;
  const Observer = (win as Window & typeof globalThis).MutationObserver ?? MutationObserver;
  let scopesChanged = false, surfacesChanged = false, panelsChanged = false;
  let pendingRecords: MutationRecord[] = [];
  surfaceObserver = new Observer((records) => {
    if (records.every((record) => {
      const target = isElementNode(record.target) ? record.target : record.target.parentElement;
      if (target?.closest(".inpage-find-overlays,.inpage-find-bar")) return true;
      return record.type === "childList" && [...record.addedNodes, ...record.removedNodes].every((node) =>
        isElementNode(node) && node.matches(".inpage-find-overlays,.inpage-find-bar"));
    })) return;
    pendingRecords.push(...records);
    for (const record of records) {
      const target = isElementNode(record.target) ? record.target : record.target.parentElement;
      if (record.type === "attributes" && record.attributeName === FIND_REFERENCES_EMPTY_ATTR) { panelsChanged = true; continue; }
      surfacesChanged ||= !target?.closest(FIND_REFERENCES_SELECTOR)
        && !!target?.closest(`${FIND_BLOCK_SELECTOR},[data-inpage-find-surface],[data-find-host]`);
      for (const node of [...record.addedNodes, ...record.removedNodes]) {
        if (!isElementNode(node)) continue;
        const contains = (selector: string) => node.matches(selector) || !!node.querySelector(selector);
        scopesChanged ||= contains("[data-sidebar-surface],[data-pane-id]");
        surfacesChanged ||= !target?.closest(FIND_REFERENCES_SELECTOR) && !node.closest(FIND_REFERENCES_SELECTOR)
          && contains(`${FIND_BLOCK_SELECTOR},[data-inpage-find-surface],[data-find-host]`);
        panelsChanged ||= contains(FIND_REFERENCES_SELECTOR);
      }
    }
    if (surfaceObserverFrame) return;
    surfaceObserverFrame = requestFrame(pane, () => {
      surfaceObserverFrame = undefined;
      batch(() => {
        if (scopesChanged) state.setScopeRevision(revision => revision + 1);
        if (surfacesChanged) state.setSurfaceRevision(revision => revision + 1);
        if (panelsChanged) state.setPanelRevision(revision => revision + 1);
        state.pendingHosts.refresh(pendingRecords);
      });
      pendingRecords = [];
      scopesChanged = surfacesChanged = panelsChanged = false;
      const matches = inPageFindMatches();
      if (!matches.length) state.setActiveIndex(-1);
      else if (state.activeIndex() < 0 || state.activeIndex() >= matches.length) state.setActiveIndex(0);
      refreshInPageFindHighlights();
    });
  });
  surfaceObserver.observe(pane, { childList: true, subtree: true, characterData: true, attributes: true,
    attributeFilter: [FIND_REFERENCES_EMPTY_ATTR, "data-find-answered", "data-find-source-mounted"] });
  state.setScopeRevision(revision => revision + 1);
  state.setSurfaceRevision((revision) => revision + 1);
  state.setPanelRevision(revision => revision + 1);
}

function animationFrame(): Promise<void> {
  return new Promise((resolve) => {
    if (typeof requestAnimationFrame !== "undefined") requestFrame(findWindow(), () => resolve());
    else setTimeout(resolve, 0);
  });
}

export async function revealInPageFindMatch(match: InPageFindMatch): Promise<boolean> {
  const binding = captureBinding();
  const token = revealToken;
  const findScope = currentFindPaneId();
  const scopeId = match.scopeId ?? findScope;
  const paneId = scopeId.startsWith("sidebar:") ? currentFindPaneId() : scopeId;
  const tabId = paneRouter(paneId).activeId();
  const route = paneRouter(paneId).route();
  const current = () => state.open() && token === revealToken && stillBound(binding)
    && !!findScopeElement(scopeId) && paneRouter(paneId).activeId() === tabId
    && sameRoute(paneRouter(paneId).route(), route);
  const node = !match.surfaceId && docNode(match.blockId);
  if (!match.surfaceId && !node && !inPageFindBlockElement(match.blockId, scopeId)) return false;
  if (node) {
    renderedBlocks.add(match.blockId);
    expandAncestorsForFind(match.blockId);
  }
  for (let i = 0; i < 20; i++) {
    await animationFrame();
    if (!current()) return false;
    if (currentFindPaneId() !== findScope || !sameMatch(match, inPageFindMatches()[state.activeIndex()])) return false;
    if (!match.surfaceId) {
      revealOutlineBlock(match.blockId, findScopeElement(scopeId));
      revealFindSheetBlock(match.blockId, findScopeElement(scopeId)!);
    }
    const drawing = activeDrawing(match);
    const el = drawing?.element ?? (match.surfaceId ? findScopeElement(scopeId)?.querySelector<HTMLElement>(surfaceSelector(match.surfaceId))
      : inPageFindBlockElement(match.blockId, scopeId));
    if (el) {
      // A sheet may scroll on both axes, while precise occurrence centering
      // below only adjusts the vertical scroll position.
      if (el.matches(".sheet-cell")) el.scrollIntoView({ block: "center", inline: "center" });
      if (match.surfaceId || !drawing || !centerInPageFindOccurrence(el, drawing.range)) {
        el.scrollIntoView({ block: "center", behavior: "smooth" });
      }
      return true;
    }
  }
  return false;
}

/** Nearest ancestor that scrolls vertically (the pane content area), or null. */
function nearestVerticalScroller(el: HTMLElement): HTMLElement | null {
  for (let cur = el.parentElement; cur; cur = cur.parentElement) {
    const overflowY = window.getComputedStyle(cur).overflowY;
    // `overflow-y: auto` on an element that does not actually overflow scrolls
    // nowhere. Accepting one would make the adjustment below a no-op while
    // still reporting success, so the caller would skip its block-level
    // fallback and the occurrence would stay off-screen — worse than before.
    const scrolls = cur.scrollHeight > cur.clientHeight;
    if ((overflowY === "auto" || overflowY === "scroll") && scrolls) return cur;
  }
  return null;
}

/** GH #253: center the ACTIVE OCCURRENCE, not just its block. A block-level
 * scrollIntoView leaves occurrences off-screen when the block is taller than
 * the viewport. Measures the occurrence's Range rect (the same ordinal the
 * highlight layer uses) and adjusts the pane scroller. Returns false when no
 * precise rect can be resolved (e.g. the block is in edit mode; jsdom) so the
 * caller falls back to the coarse block scroll. */
function centerInPageFindOccurrence(blockEl: HTMLElement, range: Range): boolean {
  if (typeof range.getClientRects !== "function") return false;
  const rect = Array.from(range.getClientRects()).find((r) => r.width > 0 || r.height > 0);
  if (!rect) return false;
  const occurrenceCenter = rect.top + rect.height / 2;
  const scroller = nearestVerticalScroller(blockEl);
  if (scroller) {
    const scRect = scroller.getBoundingClientRect();
    scroller.scrollTop += occurrenceCenter - (scRect.top + scroller.clientHeight / 2);
  } else {
    const win = windowOf(blockEl);
    win.scrollBy({ top: occurrenceCenter - win.innerHeight / 2 });
  }
  return true;
}

interface TextPart {
  node: Text;
  start: number;
  end: number;
}

function textPartsForRoot(root: HTMLElement): { parts: TextPart[]; text: string } {
  const parts: TextPart[] = [];
  let text = "";
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode(node) {
      const value = node.textContent ?? "";
      if (!value) return NodeFilter.FILTER_REJECT;
      const parent = node.parentElement;
      const control = parent?.closest("button,input,textarea,select");
      if (!parent) return NodeFilter.FILTER_REJECT;
      // aria-hidden text is layout, not content: a code block's line gutter
      // repeats every line invisibly to mirror soft wraps (LineGutter).
      const hidden = parent.closest('[aria-hidden="true"]');
      if (hidden && root.contains(hidden)) return NodeFilter.FILTER_REJECT;
      // A control is chrome ("Show full block", a jump circle), so find skips its
      // label. A control that CARRIES content opts in with data-inpage-find-text:
      // an unlinked-reference mention is a button, and those are the very words
      // the reader typed into find (master 54c00e2d6).
      if (control && control !== root && !control.hasAttribute("data-inpage-find-text")) {
        return NodeFilter.FILTER_REJECT;
      }
      return NodeFilter.FILTER_ACCEPT;
    },
  });
  let node = walker.nextNode() as Text | null;
  while (node) {
    const value = node.textContent ?? "";
    parts.push({ node, start: text.length, end: text.length + value.length });
    text += value;
    node = walker.nextNode() as Text | null;
  }
  return { parts, text };
}

/** Keep badges in Find. For Replace, prove that removing them leaves every
 * hit on the same body characters. A DOM-only listing still requires a
 * single leading badge. A drawing can also have an author before it. */
function countedBody(root: HTMLElement, parts: TextPart[], text: string, hits: { start: number; end: number }[],
  query: string, accents: boolean, listing = true): string | null {
  const badges = root.getElementsByClassName("block-refs-count");
  if (!badges.length) return text;
  if (listing && (badges.length !== 1 || !badges[0].contains(parts[0].node))) return null;
  // An overlap with the first count already disproves exact alignment.
  if (hits[0]?.start < parts[0].end && badges[0].contains(parts[0].node)) return null;
  const inside = new Set<Node>();
  for (const badge of badges) {
    if (inside.has(badge)) continue;
    const badgeNodes = root.ownerDocument.createTreeWalker(badge);
    for (let n = badgeNodes.nextNode(); n; n = badgeNodes.nextNode()) inside.add(n);
  }
  const removed = parts.filter(p => inside.has(p.node));
  let body = "", end = 0;
  for (const p of removed) {
    body += text.slice(end, p.start);
    end = p.end;
  }
  body += text.slice(end);
  const spans = findTextOccurrences(body, query, accents);
  let shift = 0, j = 0;
  return spans.length === hits.length && spans.every((span, i) => {
    const hit = hits[i];
    while (j < removed.length && removed[j].end <= hit.start) {
      shift += removed[j].end - removed[j].start;
      j++;
    }
    return (j === removed.length || removed[j].start >= hit.end)
      && span.start + shift === hit.start && span.end + shift === hit.end;
  }) ? body : null;
}

function searchableTextForRoot(root: HTMLElement): string {
  return textPartsForRoot(root).text;
}

function textRanges(root: HTMLElement, query: string, checkOrdinal?: number) {
  const q = query.trim();
  const ranges: Range[] = [];
  if (!q) return { ranges, shifted: false };
  const { parts, text } = textPartsForRoot(root);
  const pointForStart = (offset: number): [Text, number] | null => {
    for (const p of parts) if (offset >= p.start && offset < p.end) return [p.node, offset - p.start];
    return null;
  };
  const pointForEnd = (offset: number): [Text, number] | null => {
    for (const p of parts) if (offset > p.start && offset <= p.end) return [p.node, offset - p.start];
    return null;
  };
  const accents = searchRemoveAccents();
  const spans = findTextOccurrences(text, q, accents);
  for (const m of spans) {
    const a = pointForStart(m.start);
    const b = pointForEnd(m.end);
    if (!a || !b) continue;
    const range = createRangeIn(root);
    range.setStart(a[0], a[1]);
    range.setEnd(b[0], b[1]);
    ranges.push(range);
  }
  const shifted = checkOrdinal !== undefined && !!ranges[checkOrdinal]
    && countedBody(root, parts, text, spans, q, accents, false) === null;
  return { ranges, shifted };
}

function clearOverlayHighlights() {
  overlayRoot?.remove();
  overlayRoot = null;
}

function applyOverlayHighlights(ranges: Range[], active: Range | null) {
  clearOverlayHighlights();
  overlayRoot = document.createElement("div");
  overlayRoot.className = "inpage-find-overlays";
  bodyOf(active?.startContainer ?? ranges[0]?.startContainer ?? findWindow()).appendChild(overlayRoot);
  const add = (range: Range, activeRange: boolean) => {
    for (const rect of Array.from(range.getClientRects())) {
      if (rect.width <= 0 || rect.height <= 0) continue;
      const el = document.createElement("div");
      el.className = activeRange ? "inpage-find-overlay active" : "inpage-find-overlay";
      el.style.left = `${rect.left}px`;
      el.style.top = `${rect.top}px`;
      el.style.width = `${rect.width}px`;
      el.style.height = `${rect.height}px`;
      overlayRoot!.appendChild(el);
    }
  };
  ranges.forEach((r) => add(r, false));
  if (active) add(active, true);
}

function applyCssHighlights(ranges: Range[], active: Range | null): boolean {
  if (typeof CSS === "undefined") return false;
  // CSS.highlights paints only its own realm's document: use the find window's.
  const win = windowOf(active?.startContainer ?? ranges[0]?.startContainer ?? findWindow());
  const registry = cssHighlightsOf(win);
  const HighlightCtor = (win as unknown as { Highlight?: new (...ranges: Range[]) => unknown }).Highlight;
  if (!registry || !HighlightCtor) return false;
  registry.delete(FIND_HIGHLIGHT);
  registry.delete(FIND_ACTIVE_HIGHLIGHT);
  if (ranges.length) registry.set(FIND_HIGHLIGHT, new HighlightCtor(...ranges));
  if (active) registry.set(FIND_ACTIVE_HIGHLIGHT, new HighlightCtor(active));
  clearOverlayHighlights();
  return true;
}

function publishFind(intent = revealToken, active = occurrenceNow(), drawn = false, shifted?: FindPub["shifted"]) {
  publication = { intent, active, drawn, shifted } as FindPub;
}

export function clearInPageFindHighlights() {
  publishFind();
  highlightToken++;
  resetCssHighlights();
  clearOverlayHighlights();
  if (typeof document === "undefined") return;
  queryAllWindowsAll(".inpage-find-active-block").forEach((el) => el.classList.remove("inpage-find-active-block"));
}

function findScopeElement(id: string): HTMLElement | null {
  return typeof document === "undefined" ? null : queryAllWindows<HTMLElement>(paneSelector(id));
}

function elementMatchKey(el: HTMLElement, id: string): string {
  const scope = el.closest<HTMLElement>("[data-sidebar-surface],[data-pane-id]");
  return `${scope?.dataset.sidebarSurface ?? scope?.dataset.paneId ?? currentFindPaneId()}\0${id}`;
}
function matchKey(match: InPageFindMatch): string {
  return `${match.scopeId ?? currentFindPaneId()}\0${match.surfaceId ?? match.blockId}`;
}

function isViewportVisible(el: HTMLElement, clipRect?: DOMRect): boolean {
  const rect = el.getBoundingClientRect();
  const viewport = viewportOf(el);
  const height = viewport.height || el.ownerDocument.documentElement.clientHeight;
  const width = viewport.width || el.ownerDocument.documentElement.clientWidth;
  if (rect.bottom < 0 || rect.right < 0 || rect.top > height || rect.left > width) return false;
  if (!clipRect) return true;
  return rect.bottom >= clipRect.top && rect.top <= clipRect.bottom && rect.right >= clipRect.left && rect.left <= clipRect.right;
}

function visibleFindElements(selector: string): HTMLElement[] {
  return [...new Set(findScopes().map((scope) => scope.id))].flatMap((id) => {
    const scope = findScopeElement(id);
    if (!scope) return [];
    const rect = scope.getBoundingClientRect();
    return Array.from(scope.querySelectorAll<HTMLElement>(selector)).filter((el) => isViewportVisible(el, rect));
  });
}
function visibleFindBlockElements(): HTMLElement[] {
  return visibleFindElements(FIND_BLOCK_SELECTOR).filter((el) => !!findBlockTextRoot(el));
}
function visibleFindSurfaceElements(): HTMLElement[] {
  return visibleFindElements("[data-inpage-find-surface]");
}

function cssHighlightsOf(win: Window): any {
  return ((win as unknown as { CSS?: { highlights?: Map<string, unknown> } }).CSS ?? (typeof CSS === "undefined" ? undefined : CSS) as { highlights?: Map<string, unknown> } | undefined)?.highlights as any;
}

/** The window that renders the pane being searched; the active window when that
 * pane is not mounted. */
function findWindow(): Window {
  const scope = findScopeElement(currentFindPaneId());
  return scope ? windowOf(scope) : activeWindow();
}

function resetCssHighlights() {
  if (typeof CSS === "undefined") return;
  for (const win of registeredWindows().length ? registeredWindows() : [undefined]) {
    const registry = win ? cssHighlightsOf(win) : (CSS as unknown as { highlights?: Map<string, unknown> }).highlights as any;
    registry?.delete?.(FIND_HIGHLIGHT);
    registry?.delete?.(FIND_ACTIVE_HIGHLIGHT);
  }
}

export async function refreshInPageFindHighlights() {
  const query = state.query().trim();
  if (!state.open() || typeof document === "undefined" || !query) return clearInPageFindHighlights();
  const token = ++highlightToken;
  const intent = revealToken, active = occurrenceNow();
  findCountsForTests.paints++;
  queryAllWindowsAll(".inpage-find-active-block").forEach((el) => el.classList.remove("inpage-find-active-block"));
  const activeIdx = state.activeIndex();
  const paneId = currentFindPaneId();
  const drawing = active && activeDrawing(inPageFindMatches()[activeIdx], paneId);
  const blocks = visibleFindBlockElements(), surfaces = visibleFindSurfaceElements();
  if (drawing) {
    const list = active?.surfaceId ? surfaces : blocks;
    if (!list.includes(drawing.element)) list.push(drawing.element);
  }
  const candidates = blocks.concat(surfaces);
  if (!candidates.length) return clearInPageFindHighlights();
  const indexed = state.matchesByKey();
  const request = state.request()?.id;
  const binding = captureBinding();
  const tabId = paneRouter(paneId).activeId();
  const route = paneRouter(paneId).route();
  const current = () => token === highlightToken && state.open() && stillBound(binding)
    && currentFindPaneId() === paneId && paneRouter(paneId).activeId() === tabId
    && sameRoute(paneRouter(paneId).route(), route);
  const ranges: Range[] = [];
  const shifted = new Set<string>();
  let activeRange: Range | null = null;
  for (let i = 0; i < candidates.length; i++) {
    if (i > 0 && i % HIGHLIGHT_BLOCK_CHUNK_SIZE === 0) await animationFrame();
    if (!current()) return;
    const element = candidates[i];
    const surface = i >= blocks.length;
    const id = surface ? element.dataset.inpageFindSurface : element.dataset.blockId;
    const group = id && indexed.get(elementMatchKey(element, id));
    if (!group) continue;
    const root = surface ? element : findBlockTextRoot(element);
    if (!root) continue;
    // Both commands replace by block id within the original pane. An
    // eligible drawing there can veto a write only if its range is installed.
    const block = surface ? undefined : group.find(({ match }) => !match.surfaceId && match.scopeId === paneId)?.match;
    const checkOrdinal = block && !shifted.has(block.blockId) ? block.ordinalInBlock : undefined;
    const hits = drawing?.element === element ? drawing.hits : textRanges(root, query, checkOrdinal);
    if (block && hits.shifted && findContentRoot(element, block.dom ? "display" : "outline")) shifted.add(block.blockId);
    for (const m of group) {
      const range = hits.ranges[m.match.ordinalInBlock];
      if (!range) continue;
      if (m.matchIndex === activeIdx && element === drawing?.element) activeRange = range;
      else ranges.push(range);
    }
  }
  if (!current()) return;
  if (activeRange) drawing!.element.classList.add("inpage-find-active-block");
  if (!applyCssHighlights(ranges, activeRange)) applyOverlayHighlights(ranges, activeRange);
  publishFind(intent, active, !!activeRange, shifted.size && request ? { ids: shifted, request, binding } : undefined);
}
