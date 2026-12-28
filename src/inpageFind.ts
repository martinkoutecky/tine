import { shownFolds, registerCommands, hasTextCaret, paneSurface } from "./actions";
import { revealOutlineBlock } from "./navigation/leaf";
import { revealFindSheetBlock } from "./sheet";
import { batch, createMemo, createRoot, createSignal, onCleanup, untrack, type Accessor } from "solid-js";
import { mainPages, loadedPage, feedNames, resolveBlockRef, openEditors, returnKeyboard, onBlockRawChanged, formatForBlock, node as docNode, blockIsOpaqueSheetView } from "./document";
import { buildBlockFindModel, findParts, locateHits, placeHits, type BlockFindModel, type FindTextOptions, type WritableSourceRange } from "./render/shown";
import { selectionText } from "./render";
import { graphConfig } from "./graphSession";
import { renderedBlocks } from "./modeHooks";
import { createPendingFindHosts } from "./inpageFindHosts";
import type { Format } from "./types";
import { focusedPaneId, layoutPaneIds, visibleLayoutNode, paneRouter, sameRoute } from "./navigation";
import { captureBinding, stillBound } from "./binding";
import { searchSubstringSpans } from "./query";
import { rightSidebar, rightSidebarOpen, sidebarSurface, searchRemoveAccents, inPageFindOpen, setInPageFindOpen, setPreserveEditorBlur } from "./ui";
import { activeElement, activeWindow, bodyOf, createRangeIn, isElementNode, isElementTag, selectionOf, queryAllWindows, queryAllWindowsAll, registeredWindows, requestFrame, viewportOf, windowOf } from "./windowRealm";

export interface InPageFindMatch {
  blockId: string;
  /** Owning pane or sidebar item; distinguishes repeated content across views. */
  scopeId?: string;
  /** Present for visible non-outline surfaces such as query rows and references. */
  surfaceId?: string;
  dom?: true;
  /** Its place draws every line of a PDF highlight, where the outline draws the first. */
  whole?: boolean;
  /** The hit's place in the text its block draws; what it was read from is asked when it is used. */
  ordinalInBlock: number;
  start: number;
  end: number;
}

type FindOccurrence = InPageFindMatch & { findScope: string; raw?: string };
type FindPub = { readonly brand: unique symbol; intent: number; active: FindOccurrence | null; drawn: boolean };

const findFolds = shownFolds();
const FIND_HIGHLIGHT = "tine-find";
const FIND_ACTIVE_HIGHLIGHT = "tine-find-active";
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

/** Whether a drawn row shows every line of a PDF highlight, where the outline shows the first. */
const drawsWhole = (row: HTMLElement) => row.matches(".ref-block,.sheet-title-cell");

const blockModelCache = new Map<string, { format: Format; options: FindTextOptions; whole: boolean; model: BlockFindModel }>();
const findTextOptions = createRoot(() => createMemo<FindTextOptions>(() => {
  const { block_hidden_properties, linkable_property_keys, show_brackets } = graphConfig();
  return { hiddenProperties: block_hidden_properties, linkableProperties: linkable_property_keys, stripLinks: !show_brackets };
}, undefined as never, { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) }));

/** The text a loaded block draws, with the source of each part; one build per block, raw and graph setting. */
function blockFindModel(blockId: string, whole = false): BlockFindModel | undefined {
  const raw = docNode(blockId)?.raw, format = formatForBlock(blockId), options = findTextOptions();
  if (raw === undefined) return undefined;
  const cached = blockModelCache.get(blockId);
  if (cached && cached.model.raw === raw && cached.format === format && cached.options === options && (cached.whole === whole || !cached.model.annotation)) return cached.model;
  const model = buildBlockFindModel(raw, format, options, whole);
  blockModelCache.set(blockId, { format, options, whole, model });
  return model;
}

export function clearInPageFindRenderedTextCacheForTests() {
  blockModelCache.clear();
}

const state = createRoot(() => {
  const [query, setQuery] = createSignal("");
  const [activeIndex, setActiveIndex] = createSignal(-1);
  const [focusRequest, setFocusRequest] = createSignal(0);
  const [paneId, setPaneId] = createSignal<string | null>(null);
  const [surfaceRevision, setSurfaceRevision] = createSignal(0);
  const [scopeRevision, setScopeRevision] = createSignal(0);
  const [panelRevision, setPanelRevision] = createSignal(0);
  const pendingHosts = createPendingFindHosts(() => {
    scopeRevision();
    return inPageFindOpen() ? findScopes().map(scope => ({ ...scope, element: findScopeElement(scope.id) })) : [];
  });
  const matches = createLiveMatches(() => inPageFindOpen() ? query() : "", surfaceRevision, scopeRevision);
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
    if (!inPageFindOpen() || !query().trim()) return [];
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
    query, setQuery,
    activeIndex, setActiveIndex,
    focusRequest, setFocusRequest,
    paneId, setPaneId,
    surfaceRevision, setSurfaceRevision,
    scopeRevision, setScopeRevision,
    panelRevision, setPanelRevision,
    matches, matchesByKey, referencePanels, pendingHosts,
  };
});

/** The blocks pane `scopeId` draws beside its outline, each at the place that draws most of it; of the outline's own (`listed`) those drawn whole. `folded`: only what its fold leaves is drawn. */
function drawnBlocks(scopeId: string, listed: (id: string) => boolean) {
  const out = new Map<string, { root: HTMLElement; whole: boolean; folded: boolean }>();
  for (const row of findScopeElement(scopeId)?.querySelectorAll<HTMLElement>(FIND_BLOCK_SELECTOR) ?? []) {
    const id = row.dataset.blockId, whole = drawsWhole(row), folded = !whole && row.hasAttribute("data-find-folded"), had = id ? out.get(id) : undefined;
    if (!id || (whole ? had?.whole : had && (folded || !had.folded) || listed(id))) continue;
    const root = findContentRoot(row, "display");
    if (root) out.set(id, { root, whole, folded });
  }
  return out;
}

/** Index the reachable outline on structural changes and search it on query changes. A longer word visits only the
 * blocks the shorter one matched. A raw notification searches only that block; unchanged spans do not invalidate the
 * answer. Materializing a changed answer visits matching blocks, never nonmatches. */
function createLiveMatches(query: Accessor<string>, surfaceRevision: Accessor<number>, scopeRevision: Accessor<number>): Accessor<InPageFindMatch[]> {
  type Entry = { id: string; scopeId: string; whole: boolean; scopeIndex: number; order: number; matches: InPageFindMatch[] };
  type Index = ReturnType<typeof outline> & { outline: object; q: string; matching: Set<Entry>; fresh: boolean };
  const [revision, setRevision] = createSignal(0);
  const readBlock = (id: string, scopeId: string, whole: boolean, q: string, accents: boolean, dom?: true): InPageFindMatch[] => {
    const model = blockFindModel(id, whole);
    return model ? findTextOccurrences(model.text, q, accents)
      .map((hit, ordinalInBlock) => ({ blockId: id, scopeId, ...(dom ? { dom } : {}), ...(whole ? { whole } : {}), ordinalInBlock, ...hit })) : [];
  };
  const searching = createMemo(() => !!query().trim());
  let live: Index;
  const outline = createMemo(() => {
    scopeRevision();
    findTextOptions();
    const byId = new Map<string, Entry[]>();
    const scopes = searching() ? findScopes() : [];
    let order = 0;
    for (const [scopeIndex, scope] of scopes.entries()) {
      const visit = (ids: readonly string[], whole = false) => {
        for (const id of ids) {
          const block = docNode(id);
          if (!block) continue;
          const entry: Entry = { id, scopeId: scope.id, whole, scopeIndex, order: order++, matches: [] };
          const entries = byId.get(id);
          if (entries) entries.push(entry); else byId.set(id, [entry]);
          if (block.children.length) visit(block.children, blockIsOpaqueSheetView(id, "table")); // asking may parse the block
        }
      };
      visit(scope.roots);
    }
    // The words change while the outline stays, so its blocks are listened to once.
    onCleanup(onBlockRawChanged(id => {
      const { q, accents, matching } = live;
      let changed = false;
      for (const entry of byId.get(id) ?? []) {
        const next = readBlock(entry.id, entry.scopeId, entry.whole, q, accents);
        if (next.length === entry.matches.length
          && next.every((m, i) => m.start === entry.matches[i].start && m.end === entry.matches[i].end)) continue;
        entry.matches = next;
        if (next.length) matching.add(entry); else matching.delete(entry);
        changed = true;
      }
      if (changed) setRevision(value => value + 1);
    }, byId.keys()));
    return { accents: searchRemoveAccents(), byId, scopes };
  });
  const search = createMemo<Index>(prev => {
    const tree = outline(), { accents, byId } = tree, q = query().trim(), matching = new Set<Entry>();
    // A text with the longer word has the shorter one, in the matcher's own folding.
    const narrower = prev?.outline === tree && findTextOccurrences(q, prev.q, accents).length > 0;
    for (const entries of narrower ? [prev.matching] : byId.values()) for (const entry of entries) {
      entry.matches = untrack(() => readBlock(entry.id, entry.scopeId, entry.whole, q, accents));
      if (entry.matches.length) matching.add(entry);
    }
    return live = { ...tree, outline: tree, q, matching, fresh: true };
  });
  return createMemo(() => {
    const index = search();
    revision(); surfaceRevision();
    // Another pane's outline says nothing about what this pane shows.
    const listed = (scopeId: string, id: string) => !!index.byId.get(id)?.some(entry => entry.scopeId === scopeId);
    const shownIn = new Map([...new Set(index.scopes.map(scope => scope.id))].map(scope => [scope, drawnBlocks(scope, id => listed(scope, id))]));
    const rows = new Map([...index.matching].map(entry => [entry, entry.matches]));
    // A highlight of the outline that another place of the pane draws whole has the hits of all its lines, once.
    for (const [scopeId, blocks] of shownIn) for (const id of blocks.keys()) for (const entry of index.byId.get(id) ?? [])
      if (entry.scopeId === scopeId && !entry.whole && blockFindModel(id, true)?.annotation) rows.set(entry, readBlock(id, scopeId, true, index.q, index.accents, true));
    const entries = [...rows].sort(([a], [b]) => a.order - b.order);
    const out: InPageFindMatch[] = [];
    const displayed = index.fresh ? new Set<string>() : null;
    for (const [scopeIndex, scope] of index.scopes.entries()) {
      // Entries are in outline order, including duplicate journal scopes.
      for (const [entry, hits] of entries) if (entry.scopeIndex === scopeIndex) out.push(...hits);
      const blocks = shownIn.get(scope.id);
      if (!blocks) continue;
      shownIn.delete(scope.id);
      const element = findScopeElement(scope.id);
      // GH #876: embeds and query tables display blocks outside the page's own
      // tree. Add each displayed block this pane's outline does not have, once.
      // Sheet cells share the block identity, not a second synthetic surface.
      for (const [id, { root, whole, folded }] of blocks) {
        if (listed(scope.id, id)) continue;
        if (docNode(id)) {
          displayed?.add(id);
          const hits = readBlock(id, scope.id, whole, index.q, index.accents, true);
          // A result's or an embed's fold stays, so what it hides is not counted (title folding, GH #1135).
          out.push(...folded ? hits.filter(hit => hit.start < blockFindModel(id)!.foldedLength) : hits);
          continue;
        }
        findTextOccurrences(findParts(root).text, index.q, index.accents).forEach((match, ordinalInBlock) => {
          out.push({ blockId: id, scopeId: scope.id, ordinalInBlock, dom: true, ...match });
        });
      }
      for (const surface of element?.querySelectorAll<HTMLElement>("[data-inpage-find-surface]") ?? []) {
        const surfaceId = surface.dataset.inpageFindSurface;
        if (!surfaceId || !findContentRoot(surface, "surface")) continue;
        findTextOccurrences(findParts(surface).text, index.q, index.accents).forEach((match, ordinalInBlock) => {
          out.push({ blockId: `surface:${surfaceId}`, scopeId: scope.id, surfaceId, ordinalInBlock, ...match });
        });
      }
    }
    if (displayed) for (const id of blockModelCache.keys()) if (!index.byId.has(id) && !displayed.has(id)) blockModelCache.delete(id);
    index.fresh = false;
    return out;
  });
}

let restoreFocusEl: HTMLElement | null = null;
let askedInField = false;
let revealToken = 0;
let highlightToken = 0;
let overlayRoot: HTMLDivElement | null = null;
let surfaceObserver: MutationObserver | null = null;
let surfaceObserverFrame: (() => void) | undefined;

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

function occurrenceNow(): FindOccurrence | null {
  const match = inPageFindMatches()[state.activeIndex()];
  if (!match) return null;
  return { ...match, findScope: currentFindPaneId(), raw: match.surfaceId ? undefined : docNode(match.blockId)?.raw };
}

function sameMatch(a: InPageFindMatch, b?: InPageFindMatch) {
  return !!b && a.scopeId === b.scopeId && a.surfaceId === b.surfaceId && a.blockId === b.blockId
    && a.ordinalInBlock === b.ordinalInBlock && a.start === b.start && a.end === b.end;
}

function sameOccurrence(a: FindOccurrence | null, b: FindOccurrence | null) {
  return a === b || !!a && !!b && sameMatch(a, b) && a.findScope === b.findScope && a.raw === b.raw
    && a.dom === b.dom;
}

function findMembershipSettled() { return !!surfaceObserver && !surfaceObserverFrame; }

// A row can stay mounted while editing or deferred. A macro host and rows
// outside Find's content cannot stand in for a removed DOM-only result.
// Nor can the outline's first line of a highlight for a place that drew them all.
function mountedCopy(row: HTMLElement, whole = false) {
  return (!whole || drawsWhole(row)) && findContentRoot(row, "display") !== false;
}

function mountedRow(match: InPageFindMatch) {
  findCountsForTests.mounted++;
  const scope = findScopeElement(match.scopeId ?? currentFindPaneId());
  return Array.from(scope?.querySelectorAll<HTMLElement>(blockSelector(match.blockId)) ?? []).some(row => mountedCopy(row, match.whole));
}

/** Replace All scans the pane once at the first DOM-only hit. Check the
 * copies of each requested id once and cache the result for this click. */
export function mountedRowsInScope(scopeId: string) {
  let copies: Map<string, HTMLElement[] | boolean> | undefined;
  return (id: string, whole?: boolean) => {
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
    const mounted = rows.some(row => mountedCopy(row, whole));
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

/** The pane find was opened in, or null if Find or that pane has closed. */
export function inPageFindOpenPaneId(): string | null {
  const id = state.paneId();
  return inPageFindOpen() && id && layoutPaneIds().includes(id) ? id : null;
}

/** Visible layout order, then mounted sidebar stack order;
 * outlines retain lazy/collapsed descendants so Find can reveal them. */
function findScopes(): { id: string; roots: readonly string[]; format: Format }[] {
  const scopes: ReturnType<typeof findScopes> = [];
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
    const id = sidebarSurface(item);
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
    : selectionText(selectionOf());
  const seed = /[\r\n\u2028\u2029]/.test(selection) ? "" : selection.trim();
  // Asked once, at the press: was it in a text field that is no block's editor? Then closing Find goes back there.
  if (!(active as HTMLElement | null)?.closest?.(".inpage-find-bar")) {
    restoreFocusEl = active as HTMLElement | null;
    askedInField = hasTextCaret(active) && !openEditors().some((editor) => editor.element().contains(active));
  }
  batch(() => {
    state.setPaneId(notesPaneId(focusedPaneId()));
    setPreserveEditorBlur(true);
    setInPageFindOpen(true);
    if (seed) state.setQuery(seed);
    state.setFocusRequest((n) => n + 1);
  });
  queueMicrotask(observeCurrentFindSurfaces);
  if (state.query().trim()) activateInPageFindIndex(seed ? 0 : Math.max(0, state.activeIndex()));
}

export function closeInPageFind(opts: { restoreFocus?: boolean } = {}) {
  revealToken++;
  const stopped = inPageFindMatches()[state.activeIndex()];
  if (stopped) findFolds.end(stopped.surfaceId ? null : stopped.blockId, activeDrawing(stopped)?.element ?? matchElements(stopped)[0]);
  else findFolds.end(null);
  const restoreFocus = opts.restoreFocus !== false;
  const target = restoreFocusEl;
  restoreFocusEl = null;
  batch(() => {
    setInPageFindOpen(false);
    state.setActiveIndex(-1);
    state.setPaneId(null);
  });
  clearInPageFindHighlights();
  disconnectFindSurfaceObserver();
  if (!restoreFocus) {
    setPreserveEditorBlur(false);
    return;
  }
  const field = askedInField;
  queueMicrotask(() => {
    if (field) target?.focus({ preventScroll: true }); // gone: nobody gets the keyboard
    else returnKeyboard(target);
    setPreserveEditorBlur(false);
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
    if (token === revealToken && inPageFindOpen() && stillBound(binding)
      && currentFindPaneId() === paneId && paneRouter(paneId).activeId() === tabId
      && sameRoute(paneRouter(paneId).route(), route))
      refreshInPageFindHighlights();
  });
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

function matchElements(match: InPageFindMatch) {
  const selector = match.surfaceId ? surfaceSelector(match.surfaceId) : blockSelector(match.blockId);
  return drawnParts(match.scopeId ?? currentFindPaneId()).flatMap(part => [...part.querySelectorAll<HTMLElement>(selector)]);
}

/** The range of the block's current text a hit may be replaced at, one per match of `blockId`; null where Replace may not write. */
export function inPageFindSources(blockId: string, matches: readonly InPageFindMatch[]): (WritableSourceRange | null)[] {
  const model = blockFindModel(blockId, matches[0]?.whole);
  return model ? placeHits(model, matches).map(place => place.source) : matches.map(() => null);
}

/** What single Replace changes for the active match: the source of the very text that is highlighted, or, while no copy
 *  draws that part of the block (an open editor, a sheet title's properties), of a hit whose text alone proves it. "all-only": Replace All alone may change it.
 *  In HTML the block is drawn again with `replacement`, once per click. */
export function inPageFindActiveSource(replacement: string): WritableSourceRange | "all-only" | null {
  const match = inPageFindMatches()[state.activeIndex()];
  const source = match && !match.surfaceId ? inPageFindSources(match.blockId, [match])[0] : null;
  if (!source || source.by === "all") return source && "all-only";
  const drawing = activeDrawing(match);
  return (drawing ? drawing.exact && (source.by !== "html" || blockFindModel(match.blockId, match.whole)!.redraws(source, drawing.range, replacement))
    : drawing === undefined && source.by === "any") ? source : null;
}

/** The first copy that draws this match, including offscreen copies. Null: drawn otherwise. Undefined: no copy draws its part of the block. */
function activeDrawing(match: InPageFindMatch) {
  const kind = match.surfaceId ? "surface" : match.dom ? "display" : "outline";
  let none: null | undefined;
  for (const element of matchElements(match)) {
    findCountsForTests.copies++;
    const root = findContentRoot(element, kind);
    if (!root) continue;
    const hits = drawnHits(root, matchKey(match)), hit = hits[match.ordinalInBlock];
    if (hit) return { element, ...hit, hits };
    if (hit === null) none = null;
  }
  return none;
}

/** Every hit of one block or surface, in one mounted copy. */
function drawnHits(root: HTMLElement, key: string) {
  const group = state.matchesByKey().get(key)?.map(({ match }) => match) ?? [], q = state.query().trim(), accents = searchRemoveAccents();
  if (!group.length) return [];
  const { blockId, surfaceId, whole } = group[0];
  return locateHits(root, blockId, surfaceId ? undefined : blockFindModel(blockId, whole), group, text => findTextOccurrences(text, q, accents), createRangeIn);
}

function disconnectFindSurfaceObserver() {
  surfaceObserver?.disconnect();
  surfaceObserver = null;
  surfaceObserverFrame?.();
  surfaceObserverFrame = undefined;
}

function observeCurrentFindSurfaces() {
  disconnectFindSurfaceObserver();
  if (!inPageFindOpen() || typeof MutationObserver === "undefined") return;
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
    attributeFilter: [FIND_REFERENCES_EMPTY_ATTR, "data-find-answered", "data-find-source-mounted", "data-find-folded"] });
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
  const current = () => inPageFindOpen() && token === revealToken && stillBound(binding)
    && !!findScopeElement(scopeId) && paneRouter(paneId).activeId() === tabId
    && sameRoute(paneRouter(paneId).route(), route);
  const node = !match.surfaceId && docNode(match.blockId);
  if (!match.surfaceId && !node && !inPageFindBlockElement(match.blockId, scopeId)) return false;
  if (node) {
    renderedBlocks.add(match.blockId);
    // GH #1135: a hit past the first line of a title-folded block needs that block's own fold open too.
    const hidden = match.start >= (blockFindModel(match.blockId)?.foldedLength ?? Infinity);
    const roots = findScopes().filter(s => s.id === scopeId).flatMap(s => s.roots);
    findFolds.openAbove(match.blockId, { surface: scopeId.startsWith("sidebar:") ? scopeId : paneSurface(scopeId), roots }, hidden);
  }
  for (let i = 0; i < 20; i++) {
    await animationFrame();
    if (!current()) return false;
    if (currentFindPaneId() !== findScope || !sameMatch(match, inPageFindMatches()[state.activeIndex()])) return false;
    if (!match.surfaceId) {
      revealOutlineBlock(match.blockId, findScopeElement(scopeId), true);
      revealFindSheetBlock(match.blockId, findScopeElement(scopeId)!);
    } else revealOutlineBlock("", findScopeElement(scopeId), true); // no block: a comment popup Find opened goes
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

function publishFind(intent = revealToken, active = occurrenceNow(), drawn = false) {
  publication = { intent, active, drawn } as FindPub;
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

/** What draws scope `id`: itself, and the comment popups, which stand outside it. */
function drawnParts(id: string): HTMLElement[] {
  const scope = findScopeElement(id);
  return scope ? [scope, ...scope.ownerDocument.querySelectorAll<HTMLElement>(".comment-thread-popup")] : [];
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
    return drawnParts(id).flatMap((part) => {
      const rect = part.getBoundingClientRect();
      return Array.from(part.querySelectorAll<HTMLElement>(selector)).filter((el) => isViewportVisible(el, rect));
    });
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

function startPaint() {
  const query = state.query().trim();
  if (!inPageFindOpen() || typeof document === "undefined" || !query) { clearInPageFindHighlights(); return null; }
  const token = ++highlightToken, intent = revealToken, active = occurrenceNow();
  findCountsForTests.paints++;
  queryAllWindowsAll(".inpage-find-active-block").forEach((el) => el.classList.remove("inpage-find-active-block"));
  const activeIdx = state.activeIndex(), paneId = currentFindPaneId(), indexed = state.matchesByKey();
  const activeMatch = inPageFindMatches()[activeIdx];
  const drawing = active && activeMatch ? activeDrawing(activeMatch) : null;
  const blocks = visibleFindBlockElements(), surfaces = visibleFindSurfaceElements();
  if (drawing) { const list = active?.surfaceId ? surfaces : blocks; if (!list.includes(drawing.element)) list.push(drawing.element); }
  const candidates = blocks.concat(surfaces);
  if (!candidates.length) { clearInPageFindHighlights(); return null; }
  const ranges: Range[] = [];
  let activeRange: Range | null = null;
  const visit = (i: number) => {
    const element = candidates[i], surface = i >= blocks.length;
    const id = surface ? element.dataset.inpageFindSurface : element.dataset.blockId;
    const group = id && indexed.get(elementMatchKey(element, id));
    const root = group && (surface ? element : findBlockTextRoot(element));
    if (!group || !root) return;
    const hits = drawing?.element === element ? drawing.hits : drawnHits(root, elementMatchKey(element, id));
    group.forEach((m, j) => {
      const range = hits[j]?.range;
      if (!range) return;
      if (m.matchIndex === activeIdx && element === drawing?.element) activeRange = range;
      else ranges.push(range);
    });
  };
  const finish = () => {
    if (activeRange) drawing!.element.classList.add("inpage-find-active-block");
    if (!applyCssHighlights(ranges, activeRange)) applyOverlayHighlights(ranges, activeRange);
    publishFind(intent, active, !!activeRange);
  };
  return { token, paneId, count: candidates.length, visit, finish };
}

/** Synchronous paint for Replace's changed-target repaint and publication. */
export function paintInPageFindNow(): FindPub {
  const job = startPaint();
  if (job) { for (let i = 0; i < job.count; i++) job.visit(i); job.finish(); }
  return publication;
}

export async function refreshInPageFindHighlights() {
  const job = startPaint();
  if (!job) return;
  const binding = captureBinding(), tabId = paneRouter(job.paneId).activeId(), route = paneRouter(job.paneId).route();
  const current = () => job.token === highlightToken && inPageFindOpen() && stillBound(binding)
    && currentFindPaneId() === job.paneId && paneRouter(job.paneId).activeId() === tabId && sameRoute(paneRouter(job.paneId).route(), route);
  for (let i = 0; i < job.count; i++) {
    if (i > 0 && i % HIGHLIGHT_BLOCK_CHUNK_SIZE === 0) await animationFrame();
    if (!current()) return;
    job.visit(i);
  }
  if (current()) job.finish();
}

registerCommands("find", { "go/find-in-page": openInPageFind });
