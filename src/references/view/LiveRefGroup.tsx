import { liveResultRow, resultRow } from "../../query/queryResultIdentity";
import { For, Show, batch, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup, onMount, untrack, useContext, type JSX, type Signal } from "solid-js";
import { nearestAncestors } from "../../render/blockTrail";
import { ownSelectionSurface, takeTextPress, topSelected, bindLiveOutlineSelection, bindOutlineSelection, createOutlineOwner, OutlineBlankOwner, registerOutlineBlankZone, clearResultFolds, copiesIn, embedView, fileView, folded, resultView, type FoldView, registerQueryResultFold, type QueryResultList } from "../../actions";
import { createGraphResource } from "../../graphResource";
import { backend, readOr } from "../../interface";
import { graphOwner, latestOwner } from "../../owned";
import { admitRead, beginPageHeaderEdit, captureEditInstance, blockPageReadOnly, collapseEpochOf, ensurePageLoaded, formatForBlock, loadedPage, outlineKnown, pinPageNearViewport, sourceFormatForPage, node as docNode, pageOpening, promotePagePreamble, pageInstanceGeneration, noticeChangedResults, editingId, startEditing } from "../../document";
import { loadSourcePage } from "../../sourcePage";
import { Block, BulletOpenContext, CollapseSurfaceContext, EmbedNavExitContext, OutlineScopeContext, RefBlocks, SurfaceContext, detectMacro, AncestorCrumb, BlockList, instanceOwnerOf, renderedClickOffset } from "../../render";
import { inPageFindOpen, openPageProps } from "../../ui";
import { isBlockEmbedMacro } from "../../render/blockParts";
import { observeNear, trackNear, unobserveNear } from "../../lazyObserve";
import type { BlockDto, Format, PageKind, ReferenceBlockEvidence } from "../../types";
import { graphEpoch, graphMeta } from "../../graphSession";
import { OccurrenceControls, ReferenceExcerptBlocks, occurrenceSelection } from "./ReferenceEvidence";
import { LinkDepthContext } from "../../render/linkDepth";
import { foldsByDefaultInResults } from "../refOpenLevel";
import { open, whereOf, observeViewportWindow } from "../../navigation";
import "./LiveRefGroup.css";
import { ReservedGroupGeometryContext, reservedGroupHeight } from "../../reservedGroupHeight";
import { printingOutline, registerOutlineWindow } from "../../navigation/leaf";
import { documentOf, useOwnerWindow } from "../../windowRealm";
import { queueReferenceCommit, queueReferenceRead } from "../referenceAdmission";
import { trackRetirementPin } from "../../retirementPins";
import { CommentSurface } from "../../comments";
import { rendersAsPageHeader } from "../../text";
import { t } from "../../i18n";
import { retainResultDraft } from "../../query";

// The "near the viewport" lazy-mount observer is shared app-wide (block bodies
// use it too) — see src/lazyObserve.ts.

// Instrumentation seam (GH #185): counts how many times the collapse-state GC
// walk below actually runs. A regression test uses it to prove the walk fires on
// result-membership change but NOT on unrelated descendant edits. Cost is one
// integer increment per real prune.
// GH #1004: `foldSnapshots` counts entries written to the per-id fold snapshot;
// `resultFoldSnapshots` the result-root snapshots taken while the list held a
// press (each reads one child count).
export const __livRefGroupInternals = { pruneRuns: 0, foldSnapshots: 0, resultFoldSnapshots: 0 };

// GH #746: a refresh answers with new objects even for unchanged blocks, and
// rows keyed by object would remount and render their text again after every
// save. Keep the previous object while its content is the same. Query rows
// carry their answer's results ticket on the object, so they are left as is.
const contentOf = new WeakMap<object, string>();
const content = (value: object) => {
  let text = contentOf.get(value);
  if (text === undefined) contentOf.set(value, text = JSON.stringify(value));
  return text;
};
function keepUnchanged<T extends object>(previous: Map<string, T> | undefined, entries: [string, T][]): Map<string, T> {
  return new Map(entries.map(([id, next]) => {
    const old = previous?.get(id);
    return [id, old && content(old) === content(next) ? old : next];
  }));
}

// Renders result/backlink/embed blocks as LIVE editable <Block>s, but LAZILY:
// the group is a reserved-height placeholder until it scrolls within ~1.2 screens
// of the viewport (IntersectionObserver), at which point its source page is
// loaded and its blocks mount. This is the windowing trick that keeps a broad
// query (hundreds of hits across many pages) cheap — only what's near the
// viewport is ever mounted; the rest stays a cheap spacer and hydrates on scroll.
//
// Each block is the same component the main view uses, so editing a result edits
// the real block and saves to its page. Keyed by uuid so a reactive refresh
// reuses existing rows and never yanks the caret out of a block being edited.
interface LiveRefGroupProps {
  selectionOwner?: ReturnType<typeof createOutlineOwner>;
  /** Owner-provided identity for reference groups; never derived from a row. */
  heightKey?: string;
  page: string;
  kind: PageKind;
  path?: string;
  format?: Format;
  /** The outline the shown blocks were read from. */
  stamp?: string;
  blocks: BlockDto[];
  embedId?: string;
  /** A page transclusion renders the loaded page's current roots, rather than
   * retaining a reference result's membership list across editor sessions. */
  wholePage?: boolean;
  /** The block whose `{{embed}}` macro renders this group (embed surface), or whose query
   *  these are the results of (query surface: GH #792, so one-level fold commands reach them). */
  hostBlockId?: string;
  /** Embed only: watches the text that shows it (`ownSelectionSurface`). */
  embed?: (end: () => void) => void;
  showBreadcrumb?: boolean;
  /** "preview": a hover preview (D-20261023-VQ). Folds are the source's own
   *  (GH #748), so no local collapse surface; no breadcrumbs. */
  surface: "ref" | "query" | "embed" | "preview";
  /** The stable surface key: of one authored embed, or the one a popup watches for an active editor. */
  surfaceKey?: string;
  /** Preview only: a plain bullet click opens the source (the popup's choice). */
  onOpenBlock?: (id: string) => void;
  evidence?: ReferenceBlockEvidence[];
  /** Unlinked mentions retain their bounded excerpt UI until context is pulled in. */
  excerpt?: boolean;
  /** The caller already gated this group on viewport proximity (a query group that mounted its header): mount the
   *  rows with it. A second, independent IntersectionObserver gate would let the header render with no rows
   *  whenever the two observers disagree (the header gate fires, the row gate never does). */
  eager?: boolean;
  /** Query-owned bulk action; never supplied by reference or embed callers. */
  bulkFold?: { n: number; collapsed: boolean; epochs: ReadonlyMap<string, number> };
  /** Query only: the result list this group belongs to (GH #1004). */
  resultList?: QueryResultList;
}

// GH #810: the height an embed's rows had when it last unmounted, so its placeholder
// reserves it. A scrolled-out outline window keeps a spacer of its measured height,
// and the window comes back with its groups unmounted until each one is near
// again: a placeholder of one row's estimate made the window about one embed
// shorter than its spacer, and every block below it jumped (and jumped back when
// the rows mounted). Keyed by the embedding block, so it reads no row of an
// offscreen group (I-25). Reference owners supply heightKey; queries also retain
// their outer shell's height. The bounded, graph-scoped cache checks pane width.

interface RefOccurrence {
  surface: string;
  initialCollapsed: Map<string, boolean>;
  bulkFold: Signal<Record<string, true>>;
  resultView?: FoldView;
  setDefaultFold: (fn: (id: string, stored: boolean) => boolean) => void;
  contextRoots: Signal<Record<string, string>>;
  excerptFull: Signal<Record<string, boolean>>;
  pendingEdits: Signal<number>;
  geometry: Map<string, { width: number; height: number }>;
}

export function LiveRefGroup(props: LiveRefGroupProps): JSX.Element {
  const owner = props.surface === "preview" ? undefined : props.selectionOwner ?? createOutlineOwner();
  const [near, setNear] = createSignal(untrack(() => props.eager === true));
  const [sourceMounted, setSourceMounted] = createSignal(false);
  const [inWindow, setInWindow] = createSignal(untrack(() => props.eager === true));
  const [forced, setForced] = createSignal(false);
  const [interaction, setInteraction] = createSignal(false);
  const [visited, setVisited] = createSignal(untrack(() => props.eager === true));
  let el: HTMLDivElement | undefined;
  // Kept current while alive: a cleanup must not read props, whose getters may
  // already answer for an unmounted embed.
  const ownerSurface = useContext(SurfaceContext);
  // Only reference surfaces retire. Queries, embeds and previews keep their
  // existing owners; this state also stays stable across reference retirement.
  let defaultFoldFn: (id: string, stored: boolean) => boolean = (_id, stored) => stored;
  const resultFoldView = props.surface === "ref" || props.surface === "query"
    ? resultView({ defaultFold: (id, stored) => defaultFoldFn(id, stored) })
    : undefined;
  const occurrence: RefOccurrence = {
    surface: props.surfaceKey ?? `${props.surface === "embed" ? "embed" : "ref"}:` + createUniqueId(),
    initialCollapsed: new Map(), bulkFold: createSignal<Record<string, true>>({}), resultView: resultFoldView,
    setDefaultFold: (fn) => { defaultFoldFn = fn; },
    contextRoots: createSignal({}),
    excerptFull: createSignal({}), pendingEdits: createSignal(0), geometry: new Map(),
  };
  ownSelectionSurface(occurrence.surface, undefined, ownerSurface, { embed: props.embed });
  let alive = true;
  const [hasViewport, setHasViewport] = createSignal(false);
  onCleanup(() => { alive = false; if (resultFoldView) clearResultFolds(resultFoldView); });
  const windowed = () => props.surface === "ref" && !props.eager;
  const pinned = () => interaction() || occurrence.pendingEdits[0]() > 0 || (!!editingId() && docNode(editingId()!)?.page === props.page)
    || topSelected().some(id => docNode(id)?.page === props.page);
  const wanted = () => inWindow() || forced() || (near() && (pinned() || printingOutline()));
  const reserved = reservedGroupHeight(() => {
    const owner = props.heightKey ?? props.hostBlockId;
    return owner === undefined ? undefined : JSON.stringify([
      ownerSurface, props.surface, owner, props.kind, props.path ?? props.page,
      props.embedId, props.blocks.length, !!props.excerpt,
    ]);
  }, () => el, near, windowed());
  createEffect(() => { if (near()) setVisited(true); });
  createEffect(() => {
    if (!windowed() || !hasViewport()) return;
    if (!wanted()) { setNear(false); return; }
    if (near()) return;
    let current = true;
    void queueReferenceCommit(() => {
      if (el) setNear(true);
    }, () => current && alive && wanted(), { host: el, urgent: forced });
    onCleanup(() => { current = false; });
  });
  createEffect(() => {
    if (!near() || !el || !windowed()) return;
    const pin = trackRetirementPin(el);
    createEffect(() => setInteraction(pin.pinned()));
    onCleanup(() => { pin.stop(); setInteraction(false); });
  });
  onMount(() => {
    if (!el) return;
    const node = el;
    if (windowed() && typeof node.ownerDocument.defaultView?.IntersectionObserver === "function") {
      setHasViewport(true);
      onCleanup(observeViewportWindow(node, (entry, margin) => {
        if (!entry.isIntersecting && untrack(near) && entry.boundingClientRect) reserved.remember(entry.boundingClientRect.height, entry.boundingClientRect.width);
        setInWindow(entry.isIntersecting);
        if (entry.isIntersecting) setForced(false);
      }, "viewport"));
      return;
    }
    if (near()) return;
    observeNear(node, () => setNear(true));
    onCleanup(() => unobserveNear(node));
  });
  createEffect(() => {
    if (!el || !windowed() || !visited()) return;
    onCleanup(registerOutlineWindow(props.blocks.map(block => block.id), el, () => {
      if (!untrack(inWindow)) setForced(true);
      setNear(true);
    }));
  });
  const estimate = () => Math.max(1, props.blocks.reduce((lines, block) => lines + (block.page_property ? block.raw.split("\n").length : 1), 0)) * 1.9;

  return (
    <div ref={host => {
      el = host;
      if (!owner) return;
      if (props.selectionOwner) registerOutlineBlankZone(host, owner);
      else bindOutlineSelection(host, owner);
    }} class="live-ref-group" data-find-source-mounted={sourceMounted()}
      style={!near() ? { "min-height": reserved() ? `${reserved()}px` : `${estimate()}em` } : undefined}>
      <ReservedGroupGeometryContext.Provider value={occurrence.geometry}>
      <OutlineBlankOwner.Provider value={owner}>
      <Show when={near()}><MountedRefGroup {...props} occurrence={occurrence} geometryHost={() => el}
        onSourceMounted={setSourceMounted}
        readCurrent={() => alive && (!windowed() || !hasViewport() || wanted())} urgent={forced}
        sourcePinned={() => windowed() && (pinned() || forced())} /></Show>
      </OutlineBlankOwner.Provider>
      </ReservedGroupGeometryContext.Provider>
    </div>
  );
}

// The shell retains occurrence choices and geometry. Row maps, resources and
// rendering belong to each disposable child; unchanged rows stay keyed while
// that child is mounted.
function MountedRefGroup(props: LiveRefGroupProps & { occurrence: RefOccurrence; geometryHost: () => HTMLElement | undefined; onSourceMounted: (mounted: boolean) => void;
  readCurrent: () => boolean; urgent: () => boolean; sourcePinned: () => boolean }): JSX.Element {
  const linkDepth = useContext(LinkDepthContext);
  const ownerWindow = useOwnerWindow() as Window & typeof globalThis;
  const scheduled = props.surface !== "preview" && typeof ownerWindow?.IntersectionObserver === "function";
  // The host block's own outline and surface, read before this group provides its own.
  const hostScope = useContext(OutlineScopeContext);
  const readScope = {};
  let alive = true;
  onCleanup(() => { alive = false; });

  // GH #849: only the viewport moves a source page in or out of the working set.
  // A group near the view pins its page; once away it may be evicted (its rows
  // fall back to their DTO copies) and it loads again on coming back. So a page
  // answering a read can never evict what another read needs, and an idle page has
  // no loads left to do, however many source pages it references.
  const [nearView, setNearView] = createSignal(true);
  const [acquire, setAcquire] = createSignal(0);
  // The first read waits for the host to attach, so the scheduler watches it in its own window.
  const [attached, setAttached] = createSignal(false);
  onCleanup(pinPageNearViewport(() => nearView() || props.sourcePinned()
    || (inPageFindOpen() && (props.surface === "embed" || props.surface === "query")) ? props.page : null));
  onMount(() => {
    setAttached(true);
    const host = props.geometryHost();
    if (host) onCleanup(trackNear(host, setNearView));
  });
  // Load the source page only once the group is near the viewport. A string
  // source: the parent recomputing an equal group must not read again.
  const [readyResource] = createGraphResource(
    () => attached() && JSON.stringify([props.page, props.kind, props.path ?? null, acquire()]),
    async (source) => {
      const [p, k, savedPath] = JSON.parse(source) as [string, PageKind, string | null];
      const path = savedPath ?? undefined;
      const occupied = loadedPage(p);
      if (occupied) return occupied.kind === k && (!path || occupied.id === path);
      const epoch = graphEpoch();
      const root = graphMeta()?.root ?? "";
      const owner = latestOwner(readScope, "page", graphOwner(() => alive && props.readCurrent() &&
        graphEpoch() === epoch && (graphMeta()?.root ?? "") === root));
      const read = () => path ? backend().getPageByPath(path) : backend().getPage(p, k);
      // A different occurrence can install this source while the read waits.
      // The commit still checks the loaded identity and the captured generation.
      const demand = { host: props.geometryHost(), urgent: props.urgent };
      const queuedRead = () => queueReferenceRead(() => loadedPage(p) ? Promise.resolve(null) : read(), owner, demand);
      const result = await admitRead(owner, scheduled ? queuedRead : read, dto => [p, ...(dto ? [dto.name] : [])], dto => {
        // The component may have unmounted while this read was in flight. Never
        // let an old graph's DTO enter the new graph's shared working set.
        if (graphEpoch() !== epoch || (graphMeta()?.root ?? "") !== root) return false;
        // Page names are not unique across kinds, while the frontend working set
        // is name-keyed. Refuse a page/journal twin that occupied the slot during
        // the await, and reject a mismatched backend response defensively.
        const after = loadedPage(p);
        if (after) return after.kind === k && (!path || after.id === path);
        if (!dto || dto.name !== p || dto.kind !== k || (path && dto.id !== path)) return false;
        if (ensurePageLoaded(dto)) return false;
        const loaded = loadedPage(p);
        return loaded?.kind === k && (!path || loaded.id === path);
      }, scheduled ? commit => queueReferenceCommit(commit, owner, demand) : undefined);
      return result.kind === "current" && result.value;
    },
    { storage: initial => {
      const [read, write] = createSignal<boolean | undefined>(initial);
      return [read, write];
    } }
  );
  let reentered = false;
  createEffect(on(() => [nearView(), !!loadedPage(props.page), !!readyResource.loading] as const, ([isNear, present, loading], previous) => {
    // A spacer can leave and reenter the margin as preceding rows expand; a
    // re-entry during a read retries once that read settles without the page.
    if (previous && isNear && !present && (!previous[0] || previous[1])) reentered = true;
    if (reentered && !loading) { reentered = false; if (isNear && !present) setAcquire(n => n + 1); }
  }));
  // A source page that failed to load leaves the group on its DTO path below,
  // which is the same path it uses before the page is near the viewport.
  // Page lookup observes the working-set index. Stop another page loading from
  // invalidating this group's breadcrumbs and rows when its source is unchanged.
  const sourcePage = createMemo(() => loadedPage(props.page));
  const sourceFormat = createMemo(() => sourceFormatForPage(props.page, props.kind, props.path, props.format) ?? null);
  const liveNode = (id: string) => {
    const page = sourcePage();
    if (!page || page.kind !== props.kind || (props.path && page.id !== props.path)) return undefined;
    if (props.surface === "embed" && props.wholePage) {
      // These keys come from this exact loaded outline, not a result DTO whose
      // positional locator can now denote a different block after an edit.
      const source = docNode(id);
      return source?.page === props.page ? source : undefined;
    }
    const dto = dtoById(id);
    if (!dto) {
      // Ancestors, descendants and a materialized page header already carry
      // live keys, but still belong to this group's exact source page.
      const source = docNode(id);
      return source?.page === props.page ? source : undefined;
    }
    // A row that no longer names its block stays on its DTO: passing its old key
    // to Block or outline navigation would expose a different block (GH #748).
    // Hydration needs source identity, not write permission. Published pages
    // are read-only too: Block guards edits and uses presentation-only folds,
    // while the shallow membership DTO has no descendants to render.
    return liveResultRow({ ...resultRow(props, dto), embed: props.surface === "embed" }) ?? undefined;
  };
  const ready = () => readOr(readyResource, undefined, "reference group source page") && queryReady();
  createEffect(() => props.onSourceMounted(!!ready() && !!loadedPage(props.page)));
  onCleanup(() => props.onSourceMounted(false));

  // O(1) id → dto. The prior `props.blocks.find` inside the per-row <For> was
  // O(N) per row → O(N²) per group (250k iterations on a 500-block hub group).
  const byId = createMemo<Map<string, BlockDto>>((previous) =>
    keepUnchanged(props.surface === "query" ? undefined : previous, props.blocks.map((b) => [b.id, b])));
  const evidenceById = createMemo<Map<string, ReferenceBlockEvidence>>((previous) =>
    keepUnchanged(previous, (props.evidence ?? []).map((item) => [item.block_id, item])));
  const dtoById = (id: string) => byId().get(id);
  const [promotedPreamble, setPromotedPreamble] = createSignal<{ id: string; node: ReturnType<typeof docNode>; instance: number | null } | null>(null);
  const promotedPreambleId = () => {
    const promoted = promotedPreamble();
    return promoted && docNode(promoted.id) === promoted.node && promoted.instance === pageInstanceGeneration(props.page) ? promoted.id : null;
  };
  let releasePreambleDraft: (() => void) | undefined;
  const releasePreamble = () => { releasePreambleDraft?.(); releasePreambleDraft = undefined; };
  onCleanup(releasePreamble);
  createEffect(() => {
    const id = promotedPreambleId();
    if (!id || editingId() !== id) releasePreamble();
  });
  const holdsEditor = (root: string) => { let id = editingId(); while (id && id !== root) id = docNode(id)?.parent ?? null; return !!id; };
  const queryReady = createMemo(() => props.surface !== "query"
    // Promotion changes the answer epoch, including a matching peer header's
    // ticket. Its stale DTO must not hide the editor whose exact live source
    // this group still owns. Other rows still resolve through liveNode.
    || (!!promotedPreambleId() && props.blocks.some(block => block.page_preamble))
    // A synthetic row (a page's properties, or the prose before its first block)
    // has no live block of its own; the page's outline answers for it.
    || props.blocks.every(block => block.page_property || block.page_preamble
      ? (block.page_preamble && !!promotedPreambleId()) || outlineKnown(props.page, props.stamp)
      : !!liveNode(block.id))
    // The row that kept its editor through an outside text; the others stay on their DTO, as in a reference group.
    || props.blocks.some(block => liveNode(block.id) && holdsEditor(block.id)));
  // OG groups a page's matches by `:block/parent` and renders ONE breadcrumb per
  // parent group (block.cljs custom-query-results: `(group-by :block/parent ..)` +
  // `breadcrumb-with-container`), with the page's own top-level blocks first.
  // A hydrated page names the parent exactly; before hydration the DTO breadcrumb
  // is the best available key (equal labels, same parent in practice).
  const parentKey = (id: string): string => {
    if (ready() && liveNode(id)) return `p:${liveNode(id)!.parent ?? ""}`;
    return `c:${(dtoById(id)?.breadcrumb ?? []).join("\u0001")}`;
  };
  // GH #486: the page-property row (a synthetic backend id) becomes the source
  // page's own header block only while that header is being edited, so
  // the edit happens in place, live, exactly as on the source page.
  const headerBlockId = (): string | null => {
    if (!ready()) return null;
    const page = sourcePage();
    const first = page && page.kind === props.kind ? docNode(page.roots[0] ?? "") : undefined;
    return first?.originatedFromPageHeader && editingId() === first.id ? first.id : null;
  };
  const liveIdOf = (b: BlockDto): string => (b.page_property && headerBlockId()) || (b.page_preamble && promotedPreambleId()) || b.id;
  // GH #753: the materialized header survives editing. Return to the DTO
  // renderer on exit, using current header text until the backlink refresh
  // arrives (including an emptied header, whose transient node is removed).
  // GH #886: the row keeps its object identity while its text is unchanged.
  // RefBlocks keys rows by object, so a fresh copy per evaluation rebuilt every
  // property row whenever the source page was evicted and loaded again; across
  // hundreds of groups that churn more than doubled renderer memory.
  const readOnlyRows = new WeakMap<BlockDto, BlockDto>();
  const readOnlyRow = (b: BlockDto): BlockDto => {
    if (!b.page_property) return b;
    const kept = readOnlyRows.get(b) ?? b;
    if (!ready()) return kept;
    const page = sourcePage();
    if (!page || page.kind !== props.kind || (props.path && page.id !== props.path)) return kept;
    // Only the header (D-20261119-PG): a pre-block also holds the opening text.
    const raw = pageOpening(page).properties ?? "";
    if (raw.trimEnd() === b.raw.trimEnd()) {
      readOnlyRows.delete(b);
      return b;
    }
    if (kept !== b && kept.raw === raw) return kept;
    const row = { ...b, raw };
    readOnlyRows.set(b, row);
    return row;
  };
  // OG edits the referencing page's properties block in place (og-1.0.0
  // block.cljs block-content/properties-cp on a pre-block). Tine's edit path for
  // it is the source page's header editor (Page.tsx editPageHeader); an org page
  // or a non-header preamble has none there either and opens the properties panel.
  const editPageProperties = async (event: MouseEvent): Promise<void> => {
    const x = event.clientX;
    const y = event.clientY;
    const target = { page: props.page, pageKind: props.kind, path: props.path };
    const owner = graphOwner(() => alive);
    const setPending = props.occurrence.pendingEdits[1];
    setPending(n => n + 1);
    try {
      if (!(await loadSourcePage(target, "Its properties were not opened.")) || !owner()) return;
      const id = beginPageHeaderEdit(target.page);
      if (id) startEditing(id, docNode(id).raw.length, null, surface);
      else openPageProps(target.page, x, y);
    } finally { setPending(n => n - 1); }
  };
  const editPreamble = async (hit: BlockDto): Promise<void> => {
    // Pinned while the source page loads, as editPageProperties: a windowed
    // group must not unmount between the click and its editor (GH #886).
    const owner = graphOwner(() => alive);
    const setPending = props.occurrence.pendingEdits[1];
    setPending(n => n + 1);
    try {
      if (!(await loadSourcePage({ page: props.page, pageKind: props.kind, path: props.path }, t("query-calm-results-changed", { count: 1 }))) || !owner()) return;
      promoteLoadedPreamble(hit);
    } finally { setPending(n => n - 1); }
  };
  const promoteLoadedPreamble = (hit: BlockDto): void => {
    const page = loadedPage(props.page);
    if (!page || pageOpening(page).content !== hit.raw) {
      if (props.surface === "query") noticeChangedResults(1);
      return;
    }
    // The answer still names the synthetic row while its editor owns a newly
    // promoted block. Hold that row across publication/epoch changes, just as
    // a result's open property draft does, until this source editor finishes.
    batch(() => {
      releasePreamble();
      releasePreambleDraft = retainResultDraft(hit.id);
      try {
        const id = promotePagePreamble(props.page);
        if (!id) { releasePreamble(); return; }
        setPromotedPreamble({ id, node: docNode(id), instance: pageInstanceGeneration(props.page) });
        startEditing(id, docNode(id).raw.length, null, surface);
      } catch (error) { releasePreamble(); throw error; }
    });
  };
  // Until the source page has loaded, a row is a copy without an editor. A press
  // on it opens the live row that takes the copy's place, unless the user has
  // pressed, typed, scrolled or selected text since. The browser keeps the press:
  // it ends the editing the press leaves, whether or not the row opens.
  const [heldPress, setHeldPress] = createSignal<{ row: string; block: BlockDto; offset: number; current: () => boolean }>();
  const holdPress = (event: MouseEvent, row: string, block: BlockDto): void => {
    if (!readyResource.loading || !takeTextPress(event, "copy")) return;
    const content = (event.currentTarget as Element).querySelector<HTMLElement>(".block-content");
    const format = sourceFormat();
    const offset = content && format ? renderedClickOffset(content, block.raw, format, event) : null;
    const left = captureEditInstance(); // find in page keeps that edit through the blur
    setHeldPress({ row, block, offset: offset ?? block.raw.length, current: () => editingId() === null || left() });
  };
  createEffect(() => {
    const press = heldPress(), host = props.geometryHost();
    if (!press || !host) return;
    const doc = documentOf(host), drop = () => { setHeldPress(undefined); };
    const selected = () => { if (doc.getSelection()?.isCollapsed === false) drop(); };
    const newer = ["mousedown", "keydown", "wheel", "touchmove"];
    for (const type of newer) doc.addEventListener(type, drop, { capture: true, passive: true });
    doc.addEventListener("selectionchange", selected);
    onCleanup(() => {
      for (const type of newer) doc.removeEventListener(type, drop, true);
      doc.removeEventListener("selectionchange", selected);
    });
    if (readyResource.loading) return;
    untrack(() => {
      drop();
      const { row, block, offset, current } = press;
      if (!current() || !liveRow(row) || !liveResultRow(resultRow(props, block)) || blockPageReadOnly(block.id)) return;
      // A block can stand twice in one group (a match under another match): open the pressed row's copy.
      const outermost = (el: Element): Element => {
        const above = el.parentElement?.closest(".ls-block");
        return above && host.contains(above) ? outermost(above) : el;
      };
      const pressed = [...host.querySelectorAll<HTMLElement>(".ls-block")].find(el =>
        el.dataset.blockId === block.id && (outermost(el) as HTMLElement).dataset.blockId === row);
      const owner = pressed && instanceOwnerOf(pressed);
      if (owner) startEditing(block.id, offset, owner);
    });
  });
  const grouping = createMemo(() => {
    let ids: readonly string[] = props.blocks.map(liveIdOf);
    const page = props.surface === "embed" && props.wholePage ? sourcePage() : undefined;
    if (props.surface === "embed" && props.wholePage && ready() && page
      && page.kind === props.kind && (!props.path || page.id === props.path)) {
      // GH #868: membership is only the fallback copy. Retaining its roots
      // while Block renders live children duplicates reparented roots and
      // omits newly outdented ones. The whole transclusion shares one topology.
      const first = docNode(page.roots[0] ?? "");
      const header = page.format === "md" && first && first.children.length === 0
        && (first.originatedFromPageHeader || (editingId() !== first.id && rendersAsPageHeader(first.raw, false)));
      ids = header ? page.roots.slice(1) : page.roots;
    }
    if (!props.showBreadcrumb) return { ids, starts: new Set<string>(ids) };
    const groups = new Map<string, string[]>();
    for (const id of ids) {
      const key = parentKey(id);
      const list = groups.get(key);
      if (list) list.push(id);
      else groups.set(key, [id]);
    }
    // Hydrated top-level blocks have a null parent (`p:`); DTO ones an empty crumb.
    const isTop = (key: string, l: string[]) =>
      key === "p:" || (key.startsWith("c:") && (dtoById(l[0])?.breadcrumb ?? []).length === 0);
    const entries = [...groups.entries()];
    const ordered = [
      ...entries.filter(([k, l]) => isTop(k, l)),
      ...entries.filter(([k, l]) => !isTop(k, l)),
    ].map(([, l]) => l);
    return { ids: ordered.flat(), starts: new Set(ordered.map((l) => l[0])) };
  });
  // A breadcrumb changes only its parent group's root. This presentation state
  // belongs to this mounted occurrence, never to the source page or session.
  const [contextRoots, setContextRoots] = props.occurrence.contextRoots;
  const contextRootIds = createMemo(() => new Set(Object.values(contextRoots())));
  createEffect(() => {
    if (!ready()) return;
    const keys = new Set(grouping().ids.map(parentKey));
    untrack(() => setContextRoots((roots) => {
      const entries = Object.entries(roots).filter(([key]) => keys.has(key));
      return entries.length === Object.keys(roots).length ? roots : Object.fromEntries(entries);
    }));
  });
  const displayed = createMemo(() => {
    const ids: string[] = [];
    const starts = new Map<string, string>();
    for (const id of grouping().ids) {
      const key = parentKey(id);
      const root = contextRoots()[key];
      if (root && docNode(root)) {
        if (grouping().starts.has(id)) {
          ids.push(root);
          starts.set(root, key);
        }
      } else {
        ids.push(id);
        if (grouping().starts.has(id)) starts.set(id, key);
      }
    }
    return { ids, starts };
  });
  const groupedIds = () => displayed().ids;
  /** True when `id` starts a parent group, i.e. its breadcrumb is not a repeat. */
  const startsParentGroup = (id: string): boolean => displayed().starts.has(id);
  interface Crumb { label?: string; id?: string }
  // GH #643 (query trails): "…" is the elision marker, not block text.
  const crumbLabel = (c: Crumb): JSX.Element => c.label === undefined && !c.id
    ? <>…</>
    : <span class="ref-crumb-label">{c.id ? <AncestorCrumb id={c.id} /> : <AncestorCrumb text={c.label!} format={sourceFormat()} />}</span>;
  const liveBreadcrumb = (id: string): Crumb[] | null => {
    if (!ready() || !liveNode(id)) return null;
    // The loaded source page is authoritative after hydration; never invent
    // ancestor IDs from result-row labels (src/render/blockTrail.ts).
    const trail = nearestAncestors(id);
    if (!trail) return null;
    const tail = trail.ids.map((parent): Crumb => ({ id: parent }));
    return trail.more ? [{}, ...tail] : tail;
  };
  // A ref/query/embed group can render a block that ALSO lives in the main outline
  // of the same page (e.g. the journal agenda re-lists today's scheduled/deadline
  // bullets). Give this group its own edit "surface" so an UNSCOPED keyboard nav
  // (Up/Down) into such a block focuses the MAIN-outline instance, not this copy —
  // otherwise both instances (same "main" surface) call focus() and the off-screen
  // copy wins, stealing the caret and scrolling the viewport to it. Same mechanism
  // as the right sidebar (see startEditing / focusSurfaceFor). One key per group.
  // An embed's key names its host in the host's surface, so a caret kept on the
  // embed root survives the host moving (Tab, D-20261030-EMB) and remounting it.
  const surface = props.occurrence.surface;
  const hostSurface = useContext(SurfaceContext);
  const resultRootIds = createMemo(() => new Set(groupedIds()));
  const initialCollapsed = props.occurrence.initialCollapsed;
  // Only ref/query results own local disclosure here. Writable inner embed folds
  // belong to the source; a block embed's root keeps its host override (GH #360).
  const [bulkFold, setBulkFold] = props.occurrence.bulkFold;
  const isEmbed = () => props.surface === "embed";
  const relativeDepth = (id: string): number | null => {
    const roots = resultRootIds();
    if (roots.has(id)) return 0;
    let depth = 0;
    let current = liveNode(id);
    const seen = new Set<string>();
    while (current?.parent && !seen.has(current.id)) {
      seen.add(current.id);
      depth += 1;
      if (roots.has(current.parent)) return depth;
      current = docNode(current.parent);
    }
    return null;
  };
  // Pulled-in context respects descendant source folds. The selected root
  // itself is forced open by Block, just like a parked sidebar block.
  const inPulledContext = (id: string): boolean => {
    if (contextRootIds().size === 0) return false;
    let current = liveNode(id);
    const seen = new Set<string>();
    while (current && !seen.has(current.id)) {
      if (contextRootIds().has(current.id)) return true;
      if (resultRootIds().has(current.id)) break;
      seen.add(current.id);
      current = current.parent ? docNode(current.parent) : undefined;
    }
    return false;
  };
  /** GH #1004: while the list holds a one-level press, a result root takes
   *  its snapshot at the first read once it has a live row: the press when
   *  the root is writable and has children, else the default. Before that a
   *  reader (a stand-in's layout) gets the default and leaves no snapshot.
   *  Every occurrence of the id, as a hit or as another hit's descendant,
   *  and every reader (row, border, layout, traversal, commands) reads this
   *  one snapshot. The press is a plain field, so no reader subscribes to it. */
  const defaultCollapsed = (id: string, stored: boolean): boolean => {
    // Embeds are live and source-authoritative (GH #360): never snapshot.
    if (isEmbed() || inPulledContext(id)) return stored;
    const previous = initialCollapsed.get(id);
    if (previous !== undefined) return previous;
    const press = resultRootIds().has(id) ? props.resultList?.resultFold : undefined;
    if (press === undefined) return snapshot(id, initialFold(id, stored));
    if (!ready() || !liveNode(id)) return initialFold(id, stored);
    __livRefGroupInternals.resultFoldSnapshots += 1;
    const pressed = !blockPageReadOnly(id) && (liveNode(id)?.children.length ?? 0) > 0;
    return snapshot(id, pressed ? press : initialFold(id, stored));
  };
  const initialFold = (id: string, stored: boolean): boolean => {
    const depth = relativeDepth(id);
    const hasChildren = (liveNode(id)?.children.length ?? 0) > 0;
    // Released OG initializes reference/query disclosure from the source state
    // and `:ref/default-open-blocks-level` (default 2), then keeps that copy
    // local to the result view (GH #793). Tine's displayed hit is relative depth
    // 0 (OG level 1), so with level 2 the branches immediately below it default
    // folded; a larger level opens deeper, a level of 1 or less folds the hit.
    return stored || (props.surface !== "embed" && depth !== null && foldsByDefaultInResults(depth, hasChildren));
  };
  const snapshot = (id: string, value: boolean): boolean => {
    __livRefGroupInternals.foldSnapshots += 1;
    initialCollapsed.set(id, value);
    return value;
  };
  props.occurrence.setDefaultFold((id, stored) => bulkFold()[id] ? stored : defaultCollapsed(id, stored));
  const foldView: FoldView | null = props.surface === "preview" ? null
    : props.surface === "embed" ? (props.hostBlockId && props.embedId ? embedView(props.hostBlockId, props.embedId) : fileView)
    : props.occurrence.resultView!;
  const foldCopies = copiesIn(foldView);
  const liveRow = (id: string) => ready() && (!props.excerpt || contextRootIds().has(id)) && liveNode(id);
  const liveRoots = () => ready() ? groupedIds().filter(liveRow) : [];
  const scope = bindLiveOutlineSelection(useContext(OutlineBlankOwner), { surface, scope: {
    get roots() { return liveRoots(); },
    collapsed: (id) => contextRootIds().has(id) ? false : folded(foldCopies(id)),
    splitAsChild: props.surface === "query" || props.surface === "ref" ? id => resultRootIds().has(id) : undefined,
  } });
  // GH #792: the one-level fold commands treat a query block's result rows as its children.
  if (props.surface === "query") onCleanup(registerQueryResultFold({
    hostId: () => props.hostBlockId,
    roots: liveRoots,
    surface: foldView!,
  }));
  let lastBulkVersion: number | undefined;
  createEffect(() => {
    const request = props.bulkFold;
    if (props.surface !== "query" || !request || !ready() || lastBulkVersion === request.n) return;
    lastBulkVersion = request.n;
    untrack(() => {
      const ids = new Set<string>();
      const visit = (id: string) => { if (ids.has(id)) return; ids.add(id); for (const child of liveNode(id)?.children ?? []) visit(child); };
      for (const id of groupedIds()) if (request.epochs.has(id)) visit(id);
      const bulked = new Set<string>();
      for (const id of ids) if (request.epochs.get(id) === collapseEpochOf(id)) bulked.add(id);
      if (!bulked.size) return;
      if (props.occurrence.resultView) clearResultFolds(props.occurrence.resultView, (id) => !bulked.has(id));
      setBulkFold(state => {
        const next = { ...state };
        for (const id of bulked) next[id] = true;
        return next;
      });
    });
  });
  // Result DTOs are replaced during filter/query refresh. Retain local choices
  // for stable roots and their live descendants, but discard state once a root
  // leaves this group so an old choice cannot leak into a later membership.
  //
  // GH #185: prune only when result-root MEMBERSHIP changes — the sole moment a
  // stale collapse choice could leak into a new membership. DTO membership and
  // pulled-in context are the dependencies (plus `ready()`); the subtree walk below
  // is wrapped in `untrack` so its doc.byId[...].children reads no longer
  // subscribe this effect to every descendant. Previously they did, so any
  // structural edit anywhere in a large reference subtree re-ran the whole
  // O(subtree) GC walk. A key for a block deleted or moved out of the group
  // between refreshes is never read (only mounted blocks query collapse state)
  // and is reclaimed at the next membership change.
  createEffect(() => {
    if (!ready()) return;
    props.blocks;
    contextRootIds();
    // Page-qualified resolution also tracks identity structure. Its unchanged
    // root IDs must not turn an unrelated child edit into another GC walk.
    const roots = untrack(resultRootIds);
    untrack(() => {
      __livRefGroupInternals.pruneRuns += 1;
      const present = new Set<string>();
      const visit = (id: string) => {
        if (present.has(id)) return;
        present.add(id);
        for (const child of liveNode(id)?.children ?? []) visit(child);
      };
      for (const root of roots) visit(root);
      for (const id of initialCollapsed.keys()) {
        if (!present.has(id)) initialCollapsed.delete(id);
      }
      if (props.occurrence.resultView) clearResultFolds(props.occurrence.resultView, (id) => present.has(id));
      setBulkFold((state) => {
        let changed = false;
        const next: Record<string, true> = {};
        for (const id of Object.keys(state)) {
          if (present.has(id)) next[id] = true;
          else changed = true;
        }
        return changed ? next : state;
      });
    });
  });
  return (
        <BulletOpenContext.Provider value={props.surface === "preview" ? props.onOpenBlock ?? null : null}>
        <CollapseSurfaceContext.Provider value={foldView}>
        <SurfaceContext.Provider value={surface}>
        {/* GH #415: Up from the first row of an embed's ROOT row exits the embed
            into the host page; the other rows stay surface-local. */}
        <EmbedNavExitContext.Provider value={
          props.surface === "embed" && props.hostBlockId
            ? { hostBlockId: props.hostBlockId, hostSurface, firstRoot: () => groupedIds()[0], rowHost: (id) => {
              // D-20261030-EMB: a whole-block host's one bullet is its root row.
              const host = props.hostBlockId!;
              return id === props.embedId && isBlockEmbedMacro(detectMacro(docNode(host)?.raw ?? "", formatForBlock(host)))
                ? { id: host, scope: hostScope, surface: hostSurface } : null;
            } }
            : null
        }>
        {/* Master GH #341: arrow navigation out of an edited block in this group
            stays in THIS rendered surface and moves to the adjacent RENDERED block,
            not to the source page's sibling (which mounts an editor outside this
            view and hides the caret). `roots` tracks result membership reactively;
            navOnly keeps structural mutations (merges/indents/moves) on page order. */}
        <OutlineScopeContext.Provider value={scope}>
        <LinkDepthContext.Provider value={linkDepth + 1}>
        <CommentSurface page={loadedPage(props.page)} roots={groupedIds()}><BlockList ids={groupedIds()} results render={(id, authorNeighbors) => {
            const crumb = createMemo<Crumb[]>((previous) => {
              if (!props.showBreadcrumb) return [];
              const all = liveBreadcrumb(id) ?? (dtoById(id)?.breadcrumb ?? []).map((label) => ({ label } as Crumb));
              const tail = all.slice(-3);
              const next = all.length > 3 ? [{}, ...tail] : tail;
              // Identity resolution also observes other working-set loads.
              // Keep unchanged crumbs keyed so their inline bodies stay mounted.
              return previous && previous.length === next.length
                && previous.every((item, i) => item.id === next[i].id && item.label === next[i].label)
                ? previous : next;
            });
            return (
              <>
                <Show when={props.showBreadcrumb && crumb().length > 0 && startsParentGroup(id)}>
                  <div class="ref-breadcrumb">
                    <For each={crumb()}>
                      {(c, i) => (
                        <>
                          <Show when={i() > 0}>
                            <span class="ref-crumb-sep">›</span>
                          </Show>
                          <Show when={c.id && props.surface !== "embed"} fallback={<span class="ref-crumb">{crumbLabel(c)}</span>}>
                            <span role="button" tabIndex={0} class="ref-crumb" onKeyDown={(event) => {
                              if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
                              event.preventDefault();
                              event.currentTarget.click();
                            }} onClick={(event) => {
                              event.stopPropagation();
                              if (!c.id || !docNode(c.id)) return;
                              const where = whereOf(event);
                              if (where !== "here") open(c.id, where);
                              else {
                                const key = displayed().starts.get(id);
                                if (key !== undefined) setContextRoots((roots) => ({ ...roots, [key]: c.id! }));
                              }
                            }}>{crumbLabel(c)}</span>
                          </Show>
                        </>
                      )}
                    </For>
                  </div>
                </Show>
                <Show
                  when={liveRow(id)}
                  fallback={
                    <Show when={dtoById(id)}>
                      {(d) => props.excerpt
                        ? <ReferenceExcerptBlocks blocks={[d()]} evidence={evidenceById().has(id) ? [evidenceById().get(id)!] : []} page={props.page} kind={props.kind} path={props.path} fullState={props.occurrence.excerptFull} />
                        : props.surface === "preview"
                          // Until the source page is loaded the preview shows its
                          // capped copy; edits only ever reach the live block.
                          ? <RefBlocks blocks={[readOnlyRow(d())]} page={props.page} pageKind={props.kind} path={props.path}
                              sourceFormat={sourceFormat()} readOnly pageBody onOpenBlock={props.onOpenBlock}
                              onPress={(event, block) => holdPress(event, id, block)} />
                          : <RefBlocks blocks={[readOnlyRow(d())]} page={props.page} pageKind={props.kind} path={props.path}
                              sourceFormat={sourceFormat()} pageBody={props.surface === "embed"} localFolds={props.surface === "embed"}
                              readOnly={!d().page_property && !liveNode(id)}
                              stamp={props.stamp}
                              onPress={(event, block) => holdPress(event, id, block)}
                              onEditPreamble={d().page_preamble ? () => { void editPreamble(d()); } : undefined}
                              onEditPageProperties={(event) => { void editPageProperties(event); }} />}
                    </Show>
                  }
                >
                  <Show when={evidenceById().get(id)}>
                    {(item) => (
                      <div class="reference-live-evidence">
                        <OccurrenceControls
                          evidence={item()}
                          onOccurrence={(span) => startEditing(
                            id,
                            occurrenceSelection(liveNode(id)?.raw ?? "", span, props.page),
                            null,
                            surface,
                          )}
                        />
                      </div>
                    )}
                  </Show>
                  <Block id={id} authorNeighbors={authorNeighbors} forceExpanded={contextRootIds().has(id)} hideRefCount={!!props.embedId && id === props.embedId} />
                </Show>
              </>
            );
          }} /></CommentSurface>
        </LinkDepthContext.Provider>
        </OutlineScopeContext.Provider>
        </EmbedNavExitContext.Provider>
        </SurfaceContext.Provider>
        </CollapseSurfaceContext.Provider>
        </BulletOpenContext.Provider>
  );
}
