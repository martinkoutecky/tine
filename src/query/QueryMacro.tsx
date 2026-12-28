import displayKeys from "../../docs/contracts/query-display-keys.json";
import { dslBlockHits } from "./blockHits";
import { createQueryResultList, focusOnMount, ownSelectionSurface, querySurfaceKey } from "../actions";
import { FailureBoundary } from "../components/FailureBoundary";
import { msg, t, rawText, render as renderMessage, type UiText } from "../i18n";
import { Rich } from "../i18n/Rich";
import { TableWrap } from "../render/TableWrap";
import { For, Show, Switch, Match, createComputed, createEffect, createMemo, createSignal, createUniqueId, onCleanup, useContext, type JSX } from "solid-js";
import { clearOnBindingInvalidated } from "../binding";
import { reservedGroupHeight } from "../reservedGroupHeight";
import { SurfaceContext, createQueryFold } from "../render";
import { backend, isPublishedExport, isQuickShareViewer, PublishedQueryLimitError, QueryPrintRefusedError, readLatestOr, readOr } from "../interface";
import { filePref, readFileBool } from "../prefs";
import { openQueryExport, switcherOpen } from "../ui";
import { openShareDialog } from "../shareState";
import { graphEpoch, graphMeta } from "../graphSession";
import { createQuerySubscription } from "./querySubscription";
import { ReferenceDisclosure } from "../components/ReferenceDisclosure";
import { createMembershipResource, groupsContainEdit } from "./resultMembership";
import { bindingOwner, advanceRevision, graphOwner, latestOwner, readOwned, revisionOwner, writeOwned, type Owned } from "../owned";
import { answerRead, blockProperty, blockWritable, formatForBlock, graphRewriteFrozen, pinPageWhileDrafting, setBlockProperty, setRaw, sourceFormatForPage, undo, undoTopTag, withUndoUnit, node as docNode, ResultsTicket, startEditing } from "../document";
import { QueryGroups } from "./QueryGroup";
import { QueryDisplay } from "./QueryDisplay";
import { queryBlockColumns } from "./queryResultColumns";
import { QueryBuilder, carryForward, createQueryRegistryAccess, type BuilderSession, type SaveTyped } from "./QueryBuilderView";
import { CrossingNotice } from "./CrossingNotice";
import { SearchResultRow } from "../references";
import { macroTextDialect, sourceOptions, sourceOriginal, sourcePrintDialect, type ExecutionContext, type ExplainEmptyResult, type ParsedQuery, type Query, type QueryPrintDialect, type Source, type ViewSettings, savedDslToFriendlySearch, displayPropertyPatch, isLegacyBareColumnList, isQuerySheetFace, mergeQueryAggregateValue, queryBlockFace } from "./index";
import { editEdnTitle, readEdnOptions } from "../render/edn";
import { queryListOptions } from "../render/queryListOptions";
import { columnKey, compareCells, defaultHostColumns, hostColumns, hostSort, type TableSort } from "./legacyQueryTable";
import { formatMacroLiteral, formatQueryMacro, queryMacroExtent, queryMacroExtents, type MacroExtent, QUERY_MACRO_NAMES, facetsOf, propertiesByIdentity } from "../text";
import { propertyKeyNorm } from "../propertyKey";
import { authoredBlockExcerpt } from "../render/block";
import { sheetConfig, SheetTable, SheetBoard, SheetContainer, formulasOf } from "../sheet";
import { QueryResultSections } from "./QueryResultSections";
import { QueryOgHint, QueryPageRows, QueryResultsRegion, QueryStatisticsSummary, queryPageTarget, type QueryView } from "./QueryResultParts";
import type { Format, QueryPublicationRequest, RefGroup, Served } from "../types";
import { sharedQueryResult } from "./queryResultCache";
import { resultRow } from "./queryResultIdentity";
import { bothFamilies } from "./queryTwin";
import { QueryLocationContext, queryBlockLocation } from "../render/queryLocation";
import { LinkDepthContext, LinkDepthWarning, MAX_DEPTH_OF_LINKS } from "../render/linkDepth";
import { authored, fromRow } from "../names";
import { createAnswerDay, journalClock } from "../journal";
import { configuredHomePage, linkAuxClick, linkMouseDown, open, routedPage, whereOf } from "../navigation";
import { pushToast, pushToastUnique } from "../toasts";
import {
  boundedFeature, cellText, followQueryMacro, withoutHostBlock, PAGES_AND_BLOCKS, RESULT_KINDS_PROPERTY,
  type BothFamilies, type PlacedMacro, type QueryOperation, type Row,
} from "./queryMacroSupport";
export { boundedFeature, withoutHostBlock, PAGES_AND_BLOCKS, RESULT_KINDS_PROPERTY };
import { QueryLegacyTable } from "./QueryLegacyTable";
import { QueryMacroActions } from "./QueryMacroActions";
import { QueryResultTask, openQueryResult } from "./QueryResultTask";
import { createGraphResource } from "../graphResource";
import { pref, updatePref } from "../prefs";

// Collapsed state for query results, keyed by graph + rendered query identity.
// A raw query-string key made unrelated dashboards across pages/graphs collide.
// A block's query fold that cannot go to the block (its page is not loaded): kept until the app closes.
const unwritten = new Map<string, boolean>();
clearOnBindingInvalidated(() => unwritten.clear());
function loadCollapsed(key: string): boolean | null {
  const v = (pref("queryCollapsed", graphMeta()) as Record<string, unknown>)[key];
  return typeof v === "boolean" ? v : null;
}
function saveCollapsed(key: string, v: boolean) {
  // Keep explicit false: it overrides a source `:collapsed? true` default on
  // remount. Deleting false made an expanded query re-collapse immediately.
  updatePref("queryCollapsed", (m) => ({ ...m, [key]: v }), graphMeta());
}

const errorText = (error: unknown): string => (error instanceof Error ? error.message : String(error));
const sameJson = <T,>(a: T, b: T) => JSON.stringify(a) === JSON.stringify(b);
const blockProperties = (id: string): [string, string][] => {
  const node = docNode(id);
  return node ? facetsOf(node.raw, formatForBlock(id)).properties : [];
};
/** Those of a block's properties that the reading of its query depends on. */
const queryProperties = (all: [string, string][]) => all.filter(([key]) => {
  const name = propertyKeyNorm(key);
  if (name === "tine.breadcrumbs") return false; // Presentation-only: toggling needs no engine read.
  return name.startsWith("tine.") || name === "query-table";
});
/** The dialect that prints a query for the macro it stands in. */
const macroPrintDialect = (name: string) => macroTextDialect(name) === "macro_tql" ? "tql_macro" : "og";
const BLOCK_CHANGED = msg("macro-block-changed");
const TITLE_NEEDS_TEXT = msg("macro-query-title-edit-text");

// Device-local dismissal keyed by graph (D-11): one read per graph binding,
// shared by every crossing in this window (I-12/I-13).
const CROSSING_NOTICE = filePref("queryCrossingNoticeDismissed");
const [crossingNoticeDismissed, setCrossingNoticeDismissed] = createSignal<boolean | undefined>(undefined);
const crossingNoticePreference = {};
let crossingNoticePrimed: number | undefined;
function primeCrossingNoticePreference(): void {
  if (crossingNoticePrimed === graphEpoch()) return;
  crossingNoticePrimed = graphEpoch();
  setCrossingNoticeDismissed(undefined);
  const revision = advanceRevision(crossingNoticePreference);
  void readOwned(
    revisionOwner(crossingNoticePreference, revision, graphOwner()),
    readFileBool(backend(), CROSSING_NOTICE),
  ).then(
    (read) => { if (read.kind === "current") setCrossingNoticeDismissed(read.value); },
    // Recovery over refusal: an unreadable preference costs one extra notice.
    () => setCrossingNoticeDismissed(false),
  );
}
function dismissCrossingNoticeForever(): void {
  const revision = advanceRevision(crossingNoticePreference);
  setCrossingNoticeDismissed(true);
  void writeOwned(
    revisionOwner(crossingNoticePreference, revision, bindingOwner()),
    backend().setAppBool(CROSSING_NOTICE.key, true),
  ).catch((error: unknown) => pushToast(msg("macro-macro-couldn-t-save-the-notice-preference", { value1: errorText(error) }), "error"));
}
export function resetCrossingNoticeForTests(): void {
  crossingNoticePrimed = undefined;
  advanceRevision(crossingNoticePreference);
  setCrossingNoticeDismissed(undefined);
}

/** One parse request: the authored (or `<% current page %>`-substituted)
 *  argument, the macro name it was written under, and the host block's
 *  `tine.*` properties the engine merges into the view (§4.1). */
interface ReadingRequest {
  argument: string;
  name: string;
  properties: [string, string][];
  location?: string;
}
interface Reading {
  request: ReadingRequest;
  reading: ParsedQuery;
}
/** The engine's reading of a macro (`query_parse`, I-12), owned by the newest
 *  request (I-20). */
function createQueryReading(request: () => ReadingRequest | undefined) {
  const owners = {};
  const [resource] = createGraphResource(request, async (req): Promise<Reading | undefined> => {
    const landed = await readOwned(
      latestOwner(owners, "parse", graphOwner()),
      req.location === undefined
        ? backend().parseQuery(req.argument, macroTextDialect(req.name), req.properties)
        : backend().parseQuery(req.argument, macroTextDialect(req.name), req.properties, req.location),
    );
    return landed.kind === "current" ? { request: req, reading: landed.value } : undefined;
  });
  return resource;
}

/** Present a query macro through the Rust parse/run/print seam. Every mounted,
 *  expanded block re-runs a graph-wide evaluation on each graph save; identical
 *  requests share one in-flight run. Collapsed blocks retain their count without
 *  re-running for unrelated saves. A `(search ...)` source uses bounded graph
 *  search instead. Saves write the printed macro and any view facts the printer
 *  cannot carry as `tine.*` properties in one undo unit. A refused print or
 *  changed source extent leaves the block untouched and shows an error. */
/** Unexpected render/resource failures stay within this query; Retry remounts it. */
export function QueryMacro(props: {
  body: string;
  blockId?: string;
  /** The parsed node's exact raw extent. Every write must still target these bytes. */
  sourceExtent?: MacroExtent;
  sourceRaw?: string;
  /** The node's UTF-8 position in its source when this query is rendered without a raw macro extent. */
  sourceOffset?: number;
  title?: string;
  /** Owner page context for read-only surfaces such as BEGIN_QUERY. */
  currentPage?: string;
  /** The outline block Find counts this query under when `blockId` is withheld
   *  (BEGIN_QUERY offers no host editing controls); defaults to `blockId`. */
  findHost?: string;
  /** For advanced sources, hide rows if the report has ignored clauses. (The
   *  engine now refuses a query with any unlowerable clause, so `ignored` is
   *  empty whenever `supported`; kept as a belt-and-braces display guard.) Pair
   *  with `unsupportedLabel` to avoid showing the source. */
  strictAdvanced?: boolean;
  unsupportedLabel?: string;
  // Render nothing until there are results: the app-inserted journal agenda
  // and config.edn's default journal queries (OG query.cljs: a built-in query
  // with an empty result renders nothing).
  hideWhenEmpty?: boolean;
  builtIn?: boolean;
  /** App-inserted query from config.edn, with user-facing refusal copy. */
  configQuery?: boolean;
  /** GH #855: the text of the block this query lives in, when it is shown away
   *  from that block (a journal section on the journal feed, no `blockId`).
   *  Its complete properties feed the same query and sheet readers as the live
   *  block; without a blockId no host editing controls are offered. */
  hostRaw?: { raw: string; format: Format };
  /** The block whose fold this query shows, where `blockId` does not name it: a BEGIN_QUERY's own block. */
  foldBlock?: string;
  /** The journal section this query is drawn for: its block on the sections page holds the fold (GH #957). */
  section?: Parameters<typeof createQueryFold>[4];
}): JSX.Element {
  return <FailureBoundary region="Query results"><QueryMacroContent {...props} /></FailureBoundary>;
}

function QueryMacroContent(props: Parameters<typeof QueryMacro>[0]): JSX.Element {
  const linkDepth = useContext(LinkDepthContext);
  if (linkDepth > MAX_DEPTH_OF_LINKS) return <LinkDepthWarning />;
  const sourceLocation = useContext(QueryLocationContext);
  const sourceStart = () => props.sourceExtent?.start ?? props.sourceOffset ?? "begin";
  const location = () => {
    if (!isQuickShareViewer()) return undefined;
    const host = props.blockId ?? props.findHost;
    const offset = sourceStart();
    if (sourceLocation !== undefined) return `${sourceLocation}/${offset}`;
    return host ? `${queryBlockLocation(host)}/${offset}`
      : JSON.stringify(["detached", props.currentPage, props.title, props.body]);
  };

  // The macro name this query was AUTHORED under (§7.9): `query` or `tine-query`.
  const macroBody = createMemo(() => queryMacroExtent(`{{${props.body.trim()}}}`));
  const sourceError = () => macroBody() === null ? "Query source could not be parsed. Edit the block text to repair the macro." : undefined;
  const macroName = (): string => macroBody()?.name ?? QUERY_MACRO_NAMES[0];
  const arg = () => macroBody()?.argument.trim() ?? "";
  // Ask the engine: removing the last builder row can print `(and)` or leave
  // only view directives. Those are the same no-condition query as blank text.
  const emptyDraft = () => arg() === "" || reading()?.og_hint?.no_conditions === true;
  /** Every property of the host block: the live block, or the read-only
   *  `hostRaw` of a query shown away from it (GH #855). */
  const hostAllProperties = createMemo<[string, string][]>(() => {
    const id = props.blockId;
    if (id) {
      return blockProperties(id);
    }
    return props.hostRaw ? facetsOf(props.hostRaw.raw, props.hostRaw.format).properties : [];
  }, [], { equals: sameJson });
  /** One host property, as `blockProperty` reads it. */
  const hostProperty = (key: string) => propertiesByIdentity(hostAllProperties()).get(key)?.[1].trim() ?? null;
  const hostProperties = createMemo<[string, string][]>(() => queryProperties(hostAllProperties()), [], { equals: sameJson });
  const parseRequest = createMemo<ReadingRequest | undefined>(
    () => sourceError() ? undefined : ({ argument: arg(), name: macroName(), properties: hostProperties(), location: location() }),
    undefined,
    { equals: sameJson },
  );
  const parsed = createQueryReading(parseRequest);
  /** The authoring reading. Every display and editing derivation uses it. */
  const reading = (): ParsedQuery | undefined => (!sourceError() && parsed.error === undefined ? parsed.latest?.reading : undefined);
  const source = (): Source | undefined => reading()?.query.source;
  const form = () => { const s = source(); return (s ? sourceOriginal(s) : null) ?? ""; };
  const opts = () => { const s = source(); return s ? sourceOptions(s) : ""; };
  // Title and collapse are read from the source options map.
  const optionValues = createMemo(() => readEdnOptions(opts()));
  const titleOption = (): string | undefined => optionValues()?.title ?? undefined;
  const isAdvanced = () => source()?.kind === "advanced";
  // Advanced queries keep OG's independent page headings; the approved simple
  // query switch hides both kinds of context (GH #881).
  const listOptions = createMemo(() => isAdvanced()
    ? { ...queryListOptions(form()), ...queryListOptions(opts()) }
    : { breadcrumb: hostProperty("tine.breadcrumbs") !== "false" });
  const setBreadcrumbs = (shown: boolean) => {
    const blockId = props.blockId;
    const node = blockId ? docNode(blockId) : undefined;
    if (!blockId || !node || !blockWritable(blockId) || isPublishedExport()) return;
    withUndoUnit("query:breadcrumbs", [node.page], () => setBlockProperty(blockId, "tine.breadcrumbs", shown ? null : "false"));
  };
  const bothKinds = (): boolean =>
    hostProperties().some(([key, value]) => propertyKeyNorm(key) === RESULT_KINDS_PROPERTY && value.trim().toLowerCase() === PAGES_AND_BLOCKS);
  const setBothKinds = (on: boolean) => {
    const blockId = props.blockId;
    const node = blockId ? docNode(blockId) : undefined;
    if (!blockId || !node || bothKinds() === on) return;
    withUndoUnit(on ? "query:result-kinds:both" : "query:result-kinds:one", [node.page], () => {
      setBlockProperty(blockId, RESULT_KINDS_PROPERTY, on ? PAGES_AND_BLOCKS : null);
    });
  };

  // GH #301: `<% current page %>` binds the FOCUSED pane's route page and re-runs
  // on navigation. Substitution is execution-only: the builder keeps the dyvar.
  const currentPageTokens = () => {
    const current = reading();
    return current && parsed.latest?.request.argument === arg() ? current.current_page_tokens : undefined;
  };
  const focusedPageName = () => routedPage()?.name;
  const executionArg = createMemo<string | null>(() => {
    const tokens = currentPageTokens();
    if (!tokens?.length) return null;
    const pageName = focusedPageName();
    if (!pageName) return null; // no focused page: leave verbatim, like templates
    const authored = arg();
    let previous = 0;
    const pieces = tokens.map(([start, end]) => {
      const piece = authored.slice(previous, start) + `[[${pageName}]]`;
      previous = end;
      return piece;
    });
    return pieces.join("") + authored.slice(previous);
  });
  const executionRequest = createMemo<ReadingRequest | undefined>(() => {
    const argument = executionArg();
    const request = parseRequest();
    return argument === null || !request ? undefined : { ...request, argument };
  }, undefined, { equals: sameJson });
  const executionParsed = createQueryReading(executionRequest);
  /** The reading the EXECUTION runs — for a substituted argument, only the
   *  reading of THAT argument, never the previous page's (I-20). */
  const runnable = (): ParsedQuery | undefined => {
    if (executionArg() === null) return reading();
    if (executionParsed.error !== undefined) return undefined;
    const landed = executionParsed.latest;
    return landed && landed.request.argument === executionArg() ? landed.reading : undefined;
  };
  // OG's resolve-input binds typed `:current-page` to the routed page, Home or the reactive today (#301).
  // Other queries bind to the page the query block is on.
  const executionContext = (query = reading()): ExecutionContext | undefined => {
    let page = props.currentPage ?? (props.blockId ? docNode(props.blockId)?.page : undefined);
    if (query?.current_page_input) {
      const focused = focusedPageName();
      page = focused?.trim() ? focused : (configuredHomePage() ?? journalClock.title(journalClock.shown()));
    }
    return page ? { current_page: page } : undefined;
  };
  // What exporting or sharing this block starts from: its query text, host properties and page.
  const exportRequest = (): QueryPublicationRequest => {
    // These renderer-only properties must also travel to the generated home.
    // They do not belong to parseQuery's key (query-table itself does).
    const legacyDisplay = hostAllProperties()
      .filter(([key]) => [...displayKeys, "tine.breadcrumbs"].includes(propertyKeyNorm(key)));
    return { argument: arg(), dialect: macroTextDialect(macroName()),
      properties: [...hostProperties(), ...legacyDisplay],
      currentPage: executionContext()?.current_page,
      textualCurrentPage: currentPageTokens()?.length ? focusedPageName() : undefined,
      hostBlockId: props.blockId, name: titleText() };
  };
  const friendlySearch = createMemo(() => {
    const s = runnable()?.query.source;
    return s?.kind === "og" ? savedDslToFriendlySearch(s.original) : null;
  });

  const sheet = createMemo(() => sheetConfig(hostAllProperties()));
  const detachedOwnerId = createUniqueId();
  const sheetOwnerId = () => props.blockId ?? detachedOwnerId;
  const currentView = (): QueryView => reading()?.view.view ?? "list";
  const blockFace = (): QueryView => queryBlockFace(runnable()?.block_presentation, currentView());
  const sheetFace = () => isQuerySheetFace(blockFace());
  const legacyTable = () => blockFace() === "list"
    && hostProperty("tine.view") === null
    && (reading()?.legacy_table ?? false);
  const setQueryView = (next: QueryView) => {
    const blockId = props.blockId;
    const node = blockId ? docNode(blockId) : undefined;
    if (!blockId || !node) return;
    const storedView = blockProperty(blockId, "tine.view");
    if ((next === "list" && storedView === null && !legacyTable()) || (next !== "list" && storedView === next)) return;
    withUndoUnit(`query:view:${next}`, [node.page], () => {
      if (next === "list") {
        setBlockProperty(blockId, "tine.view", reading()?.legacy_table ? "list" : null);
        return;
      }
      setBlockProperty(blockId, "tine.view", next);
      if (next === "board" && blockProperty(blockId, "tine.group-by") === null
        && blockProperty(blockId, "tine.group-field") === null) {
        setBlockProperty(blockId, "tine.group-by", "state");
      }
    });
  };

  const currentPage = () => props.currentPage ?? (props.blockId ? docNode(props.blockId)?.page : undefined);
  // A query drawn for a block folds with that block: its own, a BEGIN_QUERY's, or a journal section's (GH #957).
  // One without a block (a config.edn default query, the agenda) keeps its fold on this device, not per day.
  const collapseKey = () => JSON.stringify([graphMeta()?.key ?? "", (props.configQuery || props.builtIn ? "" : currentPage()) || "global", arg()]);
  const foldBlock = () => props.blockId ?? props.foldBlock;
  const foldOwner = () => foldBlock() ?? props.section?.id;
  const ownerKey = () => JSON.stringify([graphMeta()?.key ?? "", foldOwner(), arg()]);
  const { collapsed, toggle: toggleCollapsed } = createQueryFold(foldOwner() ? unwritten.get(ownerKey()) ?? null : loadCollapsed(collapseKey()),
    () => optionValues()?.collapsed ?? false, foldBlock,
    (v) => { if (foldOwner()) unwritten.set(ownerKey(), v); else saveCollapsed(collapseKey(), v); }, props.section);

  // Host-classified dependencies share S3's publication gates. Graph-wide
  // reruns wait for input quiet; identical requests still share one IPC.
  // A collapsed query keeps its existing initial-count/skip-reruns policy.
  const answerDay = createAnswerDay();
  const runQuestion = createMemo(() => {
    const query = runnable();
    if (!query || emptyDraft()) return undefined;
    const context = executionContext(query);
    const search = friendlySearch();
    const both = search === null && bothKinds();
    // Authored options (title, collapsed, table) do not change the question.
    // Keep the last adopted answer on screen through their save/publication;
    // its original ticket still governs actions. Advanced execution reads the
    // original source, so retain it in the identity (parse.rs::resolve_for_execution).
    // Dialects resolve stored IR differently (OG drops an empty task clause,
    // TQL evaluates it), so a dialect change always retires the shown answer.
    const source = query.query.source;
    const answerQuery = { ...query.query, source: source.kind === "advanced"
      ? { kind: source.kind, original: source.original } : { kind: source.kind } };
    const { view: _presentation, columns: _columns, group_by: _group, aggregates: _aggregates, ...answerView } = query.view;
    const displayKey = JSON.stringify([graphEpoch(), answerQuery, answerView, context ?? null, search, both]);
    // A collapsed count is never acted on: neither saves nor epochs rerun it.
    // The answer day reruns a day-relative query, collapsed or not, once the
    // date has moved past the shown answer's (card hB3Lv8); like a save, it
    // keeps that answer on screen until the new one lands.
    // The query's publication key (`subscription.revision`) owns reruns; the
    // results epoch gates adoption only, so a page
    // create, delete or rename elsewhere does not rerun an unrelated query
    // (D-20261102-PERF row 3), as for the Query workspace (GH #907).
    const key = `${search === null ? "ir" : "friendly-search"}\0${JSON.stringify([displayKey, query.query, query.view, query.page_match_scope])}`;
    const properties = both ? hostProperties() : undefined;
    const twinKey = both ? `${key}\0${JSON.stringify([...properties!].sort(([a], [b]) => a.localeCompare(b)))}` : undefined;
    return { query, context, search, displayKey, key, twinKey, properties };
  }, undefined, { equals: (a, b) => a?.key === b?.key && a?.twinKey === b?.twinKey });
  const runRequest = createMemo(() => {
    const question = runQuestion();
    if (!question) return undefined;
    const day = answerDay.day();
    const key = `${question.key}\0${day}`;
    return { ...question, key, context: { ...question.context, day },
      twinKey: question.twinKey && `${question.twinKey}\0${day}` };
  }, undefined, { equals: (a, b) => a?.key === b?.key && a?.twinKey === b?.twinKey });
  const subscription = createQuerySubscription(() => {
    const request = runRequest();
    if (!request) return undefined;
    return request.search !== null || request.twinKey ? { kind: "full" }
      : { kind: "query", query: request.query.query, context: request.context };
  }, () => runRequest()?.context.day ?? answerDay.day(), () => {
    const request = runRequest();
    return !request ? [] : request.twinKey ? [request.key, `ir-twin\0${request.twinKey}`] : [request.key];
  });
  const runOwners = {};
  const [operation] = createMembershipResource(runRequest, () => runRequest()?.displayKey ?? "", async (request): Promise<Served<QueryOperation> | undefined> => {
    if (!await subscription.ready()) return undefined;
    const floor = subscription.floor();
    const owner = latestOwner(runOwners, "run", graphOwner());
    const scope = `${graphMeta()?.root ?? ""}\0${graphEpoch()}`;
    if (request.search !== null) {
      const searchSource = request.search;
      const lane = `inline-query:${props.blockId ?? currentPage() ?? "global"}`;
      const landed = await readOwned(owner, sharedQueryResult(
        scope,
        request.key, floor,
        () => answerRead(() => request.query.page_match_scope
          ? backend().runGraphSearch(searchSource, 500, 5_000, lane, false, undefined, request.query.page_match_scope)
          : backend().runGraphSearch(searchSource, 500, 5_000, lane, false)),
      ));
      if (landed.kind === "stale") return undefined;
      // The Search presentation renders these hits directly, so the host block
      // comes out here too — the exclusion `withoutHostBlock` makes (GH #469).
      const { rev, answer } = landed.value;
      const hits = answer.hits.filter((hit) => !(hit.entity === "block" && hit.block.id === props.blockId));
      const grouped = new Map<string, RefGroup>();
      for (const hit of hits) {
        if (hit.entity !== "block") continue;
        const key = `${hit.kind}\0${hit.page}\0${hit.path ?? ""}`;
        const group = grouped.get(key) ?? { page: hit.page, kind: hit.kind, path: hit.path, blocks: [], readAt: hit.readAt };
        group.blocks.push(hit.block);
        grouped.set(key, group);
      }
      return { rev, answer: {
        requestKey: request.displayKey,
        groups: [...grouped.values()], pages: null, diagnostics: [],
        report: null, search: hits.length === answer.hits.length ? answer : { ...answer, hits }, matchedTotal: null,
        asOfDay: null, both: null,
      } };
    }
    const landed = await readOwned(owner, sharedQueryResult(
      scope,
      request.key, floor,
      () => answerRead(() => backend().queryRun(request.query.query, request.query.view, request.context)),
    ));
    if (landed.kind === "stale") return undefined;
    const result = landed.value.answer;
    let rev = landed.value.rev;
    let both: BothFamilies | null = null;
    let twinGroups: RefGroup[] = [];
    if (request.twinKey) {
      const twin = await bothFamilies(owner, {
        scope, key: request.twinKey, floor, query: request.query.query, view: request.query.view,
        context: request.context, own: landed.value, hostBlockId: props.blockId, hostProperties: request.properties,
      });
      if (!twin) return undefined;
      both = twin.both;
      rev = twin.rev;
      twinGroups = twin.blockGroups;
    }
    return { rev, answer: {
      requestKey: request.displayKey,
      groups: both ? twinGroups : result.anchor === "block" ? withoutHostBlock(result.groups, props.blockId) : [],
      pages: both ? null : result.anchor === "page" ? result.pages : null,
      diagnostics: result.diagnostics ?? [],
      report: result.report,
      statistics: result.statistics,
      search: null,
      matchedTotal: result.matched_total ?? null,
      asOfDay: result.as_of_day ?? null,
      both,
    } };
  }, (value, id) => !!value && groupsContainEdit(value.groups, id), () => !collapsed(), true, subscription.revision, subscription);
  /** The last coherent answer; an errored run shows its error, not old rows. */
  const displayed = (): QueryOperation | undefined => {
    const current = runRequest();
    const landed = readLatestOr(operation, undefined, "query run");
    return current && landed?.requestKey === current.displayKey ? landed : undefined;
  };
  answerDay.follow(() => displayed()?.asOfDay);
  const groups = () => displayed()?.groups ?? [];
  /** The shown answer is awaiting a settled rerun. Own saves can keep actions
   * valid, but publication still delays adoption (queryResultsEpoch). */
  const resultsBusy = () => {
    const shown = displayed();
    return !!shown && !collapsed() && (operation.loading || !ResultsTicket.current(shown));
  };
  const pageRows = () => displayed()?.pages ?? null;
  // The run's OWN diagnostics (I-9): an invalid query returns zero rows plus
  // these, so they must render — "No results" alone would report a broken query
  // as an empty graph.
  const blockingDiagnostics = () => (displayed()?.diagnostics ?? []).filter((d) => !d.disabled);
  const advInfo = () => (isAdvanced() ? displayed()?.report ?? null : null);
  const readError = () => sourceError() ?? parsed.error ?? executionParsed.error;
  const loadError = () => operation.error ?? readError();
  // Presentation never changes membership: ordinary DSL results adapt into
  // evidence-free search rows for the Search presentation.
  const searchRows = createMemo(() => {
    if (currentView() !== "search" && friendlySearch() === null) return [];
    const search = displayed()?.search;
    if (search) return search.hits;
    return dslBlockHits(groups(), "macro");
  });
  const total = () => {
    const both = displayed()?.both;
    if (both) return both.pageTotal + groups().reduce((a, g) => a + g.blocks.length, 0);
    const pages = pageRows();
    if (pages) return displayed()?.matchedTotal ?? pages.length;
    if (friendlySearch() !== null || currentView() === "search") return searchRows().length;
    return groups().reduce((a, g) => a + g.blocks.length, 0);
  };
  const ranEmpty = () =>
    !!displayed() && !operation.loading && total() === 0 && blockingDiagnostics().length === 0
    && displayed()?.report?.supported !== false;
  const emptyMessage = () => (ranEmpty() ? t("macro-prose-no-results") : t("macro-prose-loading-query-results"));

  // Why empty? (Q14, N19): which top-level conjunct emptied the query, asked
  // only once the run actually came back empty.
  const [explainOpen, setExplainOpen] = createSignal(false);
  const explainRequest = createMemo(() => {
    const request = runRequest();
    if (!explainOpen() || !request || request.search !== null || !ranEmpty()) return;
    return { request, revision: subscription.revision() };
  }, undefined, { equals: (a, b) => a?.request === b?.request && a?.revision === b?.revision });
  const explainOwners = {};
  const [explained] = createGraphResource(explainRequest, async ({ request }): Promise<ExplainEmptyResult | undefined> => {
    const landed = await readOwned(
      latestOwner(explainOwners, "explain", graphOwner()),
      backend().queryExplainEmpty(request.query.query, request.query.view, request.context),
    );
    return landed.kind === "current" ? landed.value : undefined;
  });
  const explanation = () => readOr(explained, undefined, "query explain");
  const explainNotice = (): string | null => {
    if (explained.error !== undefined) return errorText(explained.error);
    const answer = explanation();
    if (!answer) return null;
    const blocking = (answer.diagnostics ?? []).filter((d) => !d.disabled);
    if (blocking.length) return blocking.map((d) => d.message).join(" · ");
    if (!answer.report.supported) return "This query has no clauses Tine can run, so nothing was evaluated.";
    if (!answer.rows.length) return "Nothing in this graph matches this query.";
    return null;
  };

  // -- editing: every edit is printed by the engine and written back as bytes --
  const [printError, setPrintError] = createSignal<UiText | null>(null);
  const refuseChanged = () => {
    setPrintError(BLOCK_CHANGED);
    pushToastUnique(msg("macro-block-changed"), "error");
    return false;
  };
  // Rewrite just THIS macro inside the owning block, targeted by the extent's
  // own recovered name+argument (a block can hold more than one query).
  const targetMacro = (raw: string): MacroExtent | null => {
    const source = props.sourceExtent;
    if (!source) return null;
    const current = queryMacroExtents(raw).find((extent) => extent.start === source.start && extent.end === source.end);
    if (!current || raw.slice(current.start, current.end) !== props.sourceRaw
      || current.name !== source.name || current.argument !== source.argument) return null;
    return current;
  };
  const rewriteMacro = (blockId: string, newMacro: string, target: MacroExtent) => {
    const raw = docNode(blockId)?.raw ?? "";
    setRaw(blockId, raw.slice(0, target.start) + newMacro + raw.slice(target.end));
  };
  /** OG text re-emits only `(sort-by …)` and `(sample …)`; TQL text keeps no
   *  view at all. A save must not drop the view facts its reprint loses, so
   *  they are written to the block's `tine.*` properties in the same undo unit
   *  (§4.3 Y2). Only facts the block does not already spell are written. */
  const materializeView = (blockId: string, view: ViewSettings, dialect: QueryPrintDialect, properties: [string, string][]) => {
    const spelled = new Set(properties.map(([key]) => propertyKeyNorm(key).replace(/^tine\.group-by$/, "tine.group-field")));
    const textKeeps = dialect === "og";
    const writes: [string, string | undefined][] = [
      ["tine.sort", !textKeeps && view.sort?.length ? view.sort.map(([f, d]) => `${f} ${d}`).join("; ") : undefined],
      ["tine.sample", !textKeeps && view.sample != null ? String(view.sample) : undefined],
      ["tine.group-field", view.group_by || undefined],
      ["tine.col-aggregates", view.aggregates?.length
        ? view.aggregates.map(([f, fn]) => (f ? `${f}=${fn}` : fn)).join(";")
        : undefined],
    ];
    for (const [key, value] of writes) if (value !== undefined && !spelled.has(key)) setBlockProperty(blockId, key, value);
  };
  /** Writes a printed query and the facts that go beside it. */
  const store = (blockId: string, argument: string, dialect: "og" | "tql_macro", target: MacroExtent, view: ViewSettings,
    startedInSheet: boolean, also?: () => void): boolean => {
    setPrintError(null);
    const crossing = dialect !== macroPrintDialect(target.name);
    // ONE undo unit for the whole save; the tag is what the notice's Undo
    // recognises, so only a CROSSING save carries the crossing tag.
    const saved = withUndoUnit(crossing ? `query:cross:${blockId}` : `query:save:${blockId}`, [docNode(blockId)!.page], () => {
      const spelled = queryProperties(blockProperties(blockId));
      rewriteMacro(blockId, formatQueryMacro(argument, dialect === "tql_macro" ? "tql" : "edn"), target);
      materializeView(blockId, view, dialect, spelled);
      also?.();
      return true;
    });
    if (saved !== true) {
      setPrintError(msg("macro-query-rewrite"));
      return false;
    }
    if (crossing) setCrossed(blockId, boundedFeature(argument), startedInSheet);
    return true;
  };
  // **The save path (§4.3).** `query_og_expressible` first; an edit OG cannot
  // express crosses to `{{tine-query}}` (and says so, §7.5). The bytes written
  // are the engine's; a refused print writes nothing and says why (I-4).
  const applyEdit = async (next: BuilderSession, displayEdit = false): Promise<boolean> => {
    const startedInSheet = sheetOpen();
    const blockId = props.blockId;
    if (!blockId || !docNode(blockId)) return false;
    // GH #911: an edit built on the reading of older block text (an external
    // change still reparsing) would write that older query back.
    if (!sameJson(parsed.latest?.request, parseRequest())) return refuseChanged();
    const rawAtStart = docNode(blockId).raw;
    const previousDisplay = displayEdit ? new Map(displayPropertyPatch(displayView())) : null;
    const previousGroup = displayEdit ? reading()?.view.group_by : undefined;
    const owner = bindingOwner(() => docNode(blockId)?.raw === rawAtStart);
    const current = macroPrintDialect(macroName());
    let dialect: "og" | "tql_macro" = current;
    let printed: Owned<string> | undefined;
    // **A display edit is not a filter conversion (§4.3.1)**: unless sort or sample
    // (the view fields OG prints inside the query) change, re-emit the authored text.
    const before = displayEdit ? reading()?.view : undefined;
    if (before && sameJson(before.sort ?? [], next.view.sort ?? []) && before.sample === next.view.sample) try {
      printed = await readOwned(owner, backend().printQuery(next.query, next.view, dialect, true));
    } catch (error) {
      if (!(error instanceof QueryPrintRefusedError && error.isNotApplicable)) { setPrintError(rawText(errorText(error))); return false; }
    }
    if (!printed) try {
      const expressible = await readOwned(owner, backend().queryOgExpressible(next.query, next.view));
      if (expressible.kind === "stale") {
        return refuseChanged();
      }
      dialect = expressible.value ? current : "tql_macro";
      try {
        printed = await readOwned(owner, backend().printQuery(next.query, next.view, dialect));
      } catch (error) {
        // `og_expressible` said yes and the printer said no: the entitled answer
        // is the other dialect, not a refusal shown to the user.
        if (!(error instanceof QueryPrintRefusedError && error.isNotApplicable && dialect === "og")) throw error;
        dialect = "tql_macro";
        printed = await readOwned(owner, backend().printQuery(next.query, next.view, dialect));
      }
    } catch (error) {
      setPrintError(rawText(errorText(error)));
      return false;
    }
    const node = docNode(blockId);
    if (!printed || printed.kind === "stale" || !node) {
      return refuseChanged();
    }
    // A page that turned read-only while the print was in flight refuses the
    // write; report "not saved" so the sheet arms no focus (master 93ff682a3).
    if (!blockWritable(blockId)) {
      setPrintError(msg("macro-query-read-only"));
      return false;
    }
    const target = targetMacro(node.raw);
    if (!target) {
      return refuseChanged();
    }
    return store(blockId, printed.value, dialect, target, next.view, startedInSheet, () => {
      if (previousDisplay) for (const [key, value] of displayPropertyPatch(next.view)) {
        if (previousDisplay.get(key) !== value || key === "tine.group-field"
          && previousGroup === undefined && next.view.group_by === "") {
          if (key === "tine.col-aggregates") {
            const merged = mergeQueryAggregateValue(blockProperty(blockId, key), next.view.aggregates ?? []);
            if (merged !== undefined) setBlockProperty(blockId, key, merged);
          } else setBlockProperty(blockId, key, value);
          if (key === "tine.group-field" && blockProperty(blockId, "tine.group-by")?.trim())
            setBlockProperty(blockId, "tine.group-by", null);
          if (key === "tine.columns" && isLegacyBareColumnList(blockProperty(blockId, "tine.fields")))
            setBlockProperty(blockId, "tine.fields", null);
        }
      }
    });
  };
  /** The macro whose text is typed in the builder, followed through each change of its block. Undefined: it is gone. */
  let typedIn: PlacedMacro | undefined;
  const followTyped = (blockId: string) => {
    const raw = docNode(blockId)?.raw;
    typedIn = typedIn && raw !== undefined ? followQueryMacro(typedIn, raw) : undefined;
  };
  createComputed(() => { if (props.blockId) followTyped(props.blockId); });
  const macroNow = (blockId: string) => {
    followTyped(blockId);
    return typedIn && { ...typedIn.all[typedIn.at], properties: queryProperties(blockProperties(blockId)) };
  };
  /** What saves a text that is typed in this query. It stands over what else was made of the query meanwhile; title,
   *  options and view are the block's own at the write. It is written also with a mistake, or in coded form. */
  const typeText = (): SaveTyped => {
    const blockId = props.blockId, raw = blockId ? docNode(blockId)?.raw : undefined;
    // Not `targetMacro`: `sourceRaw` read in a handler leaves a computation that nothing disposes.
    const all = queryMacroExtents(raw ?? ""), at = all.findIndex((extent) => sameJson(extent, props.sourceExtent));
    typedIn = raw === undefined || at < 0 ? undefined : { raw, all, at };
    return async (text) => {
      const startedInSheet = sheetOpen(), owner = bindingOwner(), page = blockId && docNode(blockId)?.page;
      const unpin = page ? pinPageWhileDrafting(() => page) : undefined;
      try {
        const typed = await text;
        for (;;) {
          const macro = blockId && macroNow(blockId);
          if (!macro || !owner()) return refuseChanged();
          const { name, argument, properties } = macro, current = macroPrintDialect(name);
          const landed = await readOwned(owner, backend().parseQuery(argument.trim(), macroTextDialect(name), properties));
          if (landed.kind === "stale") return refuseChanged();
          const query = carryForward(typed, landed.value.query), { view } = landed.value;
          let dialect: "og" | "tql_macro" = "tql_macro", printed: Owned<string> | undefined;
          if (current === "og" && !query.diagnostics?.some((d) => !d.disabled)) {
            const expressible = await readOwned(owner, backend().queryOgExpressible(query, view));
            if (expressible.kind === "current" && expressible.value) try {
              printed = await readOwned(owner, backend().printQuery(query, view, dialect = "og"));
            } catch (error) {
              if (!(error instanceof QueryPrintRefusedError && error.isNotApplicable)) throw error;
              dialect = "tql_macro";
            }
          }
          printed ??= await readOwned(owner, backend().printQuery(query, view, "tql_typed"));
          if (printed.kind === "stale") return refuseChanged();
          const target = macroNow(blockId);
          if (!target) return refuseChanged();
          // The query or its properties changed meanwhile: what was read of them is old.
          if (!sameJson([target.name, target.argument, target.properties], [name, argument, properties])) continue;
          if (!blockWritable(blockId)) {
            setPrintError(graphRewriteFrozen() ? msg("typed-text-page-busy") : msg("macro-query-read-only"));
            return false;
          }
          return store(blockId, printed.value, dialect, target, view, startedInSheet);
        }
      } catch (error) {
        setPrintError(rawText(errorText(error)));
        throw error;
      } finally { unpin?.(); }
    };
  };
  /** Display edits share the guarded property/undo paths; filter changes also print. */
  const applyDisplay = (view: ViewSettings): Promise<boolean> => {
    // OG table columns belong to the host's query-properties, not tine.columns.
    // Keep the authored macro and its legacy table presentation intact.
    if (legacyTable()) {
      const { columns: before, ...rest } = displayView();
      const { columns: after, ...nextRest } = view;
      if (JSON.stringify(rest) === JSON.stringify(nextRest)) {
        if (JSON.stringify(before) === JSON.stringify(after)) return Promise.resolve(true);
        const id = props.blockId;
        if (!id || isPublishedExport() || !blockWritable(id)) return Promise.resolve(false);
        const columns = [...new Set(after ?? [])];
        withUndoUnit(`query:columns:${id}`, [docNode(id)!.page], () => {
          setBlockProperty(id, "query-properties", columns.length ? `[${columns.map(c => `:${c}`).join(" ")}]` : null);
        });
        return Promise.resolve(true);
      }
    }
    // Display rows can disappear or be replaced after their guarded save.
    // Keep focus on the panel's stable completion control before that happens.
    const panel = queryEl?.querySelector<HTMLElement>(".qc-panel");
    if (panel?.contains(panel.ownerDocument.activeElement)) panel.querySelector<HTMLElement>(".qc-done")?.focus();
    const current = reading();
    const displayedView = displayView();
    if (current && view.view !== displayedView.view
      && JSON.stringify({ ...view, view: undefined }) === JSON.stringify({ ...displayedView, view: undefined })) {
      setQueryView(view.view ?? "list");
      return Promise.resolve(true);
    }
    return current ? applyEdit({ query: current.query, view }, true) : Promise.resolve(false);
  };

  // **A title edit is not a filter conversion (§4.3.1).** The new options map
  // goes back through the printer with `preserveForm`, which re-emits the
  // authored source verbatim, so renaming a partly understood query cannot
  // rewrite its filter.
  const [editingTitle, setEditingTitle] = createSignal(false);
  const titleText = () => props.title ?? titleOption() ?? t("macro-prose-query");
  const titleEditable = () => !!props.blockId && props.title === undefined && !!reading();
  const setTitle = async (t: string) => {
    const blockId = props.blockId;
    const current = reading();
    if (!blockId || !current) return;
    const rawAtStart = docNode(blockId)?.raw;
    const title = t.trim().replace(/[\r\n{}]/g, "");
    let nextOptions: string;
    try {
      nextOptions = editEdnTitle(opts(), title);
    } catch (error) {
      setPrintError(error instanceof QueryPrintRefusedError
        ? TITLE_NEEDS_TEXT
        : rawText(errorText(error)));
      return;
    }
    try {
      if (nextOptions === opts()) return;
      const nextQuery: Query = { ...current.query, source: { ...current.query.source, og_options: nextOptions } as Source };
      const printed = await readOwned(
        bindingOwner(() => docNode(blockId)?.raw === rawAtStart),
        backend().printQuery(nextQuery, current.view, sourcePrintDialect(current.query.source), true),
      );
      if (printed.kind === "stale") {
        refuseChanged();
        return;
      }
      const node = docNode(blockId);
      const target = node && targetMacro(node.raw);
      if (!node || !target || !blockWritable(blockId)) {
        refuseChanged();
        return;
      }
      const saved = withUndoUnit(`query:title:${blockId}`, [node.page], () => {
        rewriteMacro(blockId, formatMacroLiteral(macroName(), printed.value), target);
        return true;
      });
      setPrintError(saved === true ? null : msg("macro-query-rewrite"));
    } catch (error) {
      // I-4: a refused print is never swallowed; nothing is written.
      setPrintError(rawText(errorText(error)));
    }
  };

  // -- the §7.5 crossing notice ----------------------------------------------
  const [crossedTag, setCrossedTag] = createSignal<string | null>(null);
  const [crossedText, setCrossedText] = createSignal<string | null>(null);
  const [crossedFromSheet, setCrossedFromSheet] = createSignal(false);
  // The notice moves between two hosts; its UI state lives here so a
  // re-parented notice keeps its checkbox and does not grab focus again (N3).
  const [noticeDontShow, setNoticeDontShow] = createSignal(false);
  const [noticeFocused, setNoticeFocused] = createSignal(false);
  const [sheetOpen, setSheetOpen] = createSignal(false);
  const [editRequest, setEditRequest] = createSignal<{ n: number; tab: "filter" | "display" | "text"; close?: boolean } | null>(null);
  // What the results' folds are kept under while this query is not shown.
  const foldKey = createMemo(() => JSON.stringify([props.blockId ?? currentPage() ?? "global", sourceStart(), props.body]));
  const resultList = createQueryResultList(foldKey, () => groups().flatMap(group =>
    group.blocks.filter(block => !block.page_property && !block.page_preamble).map(block => block.id)));
  const advancedRegistry = createQueryRegistryAccess(() => isAdvanced() && editRequest()?.tab === "display");
  let queryEl: HTMLDivElement | undefined;
  // The query itself remounts before parsing/execution can produce group shells.
  // Keep its complete measured box through that asynchronous gap as well (#810).
  const hostSurface = useContext(SurfaceContext);
  const sheetSurface = querySurfaceKey(hostSurface, `${sourceStart()}/${props.body}`);
  ownSelectionSurface(sheetSurface, undefined, hostSurface);
  const QuerySheet = (sheet: { children: JSX.Element }) => (
    <SurfaceContext.Provider value={sheetSurface}><SheetContainer>{sheet.children}</SheetContainer></SurfaceContext.Provider>
  );
  let hasAnswer = false;
  createComputed(() => { hasAnswer = !!displayed(); });
  const reservedQuery = reservedGroupHeight(() => props.blockId === undefined ? undefined
    : JSON.stringify(["query-macro", hostSurface, props.blockId, props.body]), () => queryEl, () => hasAnswer);
  const [answerShell, setAnswerShell] = createSignal(false);
  let queryAlive = true;
  onCleanup(() => { queryAlive = false; });
  createEffect(() => {
    if (!displayed()) setAnswerShell(false);
    // The keyed group shells restore their own spacers in onMount. Keep the
    // enclosing reserve until that commit finishes; a transient short box can
    // otherwise clamp scrollTop at the bottom even if restored in the same frame.
    else queueMicrotask(() => {
      if (!queryAlive) return;
      setAnswerShell(true);
    });
  });
  /** GH #850: the gear closes the builder's inline editor when it is already open. */
  const closeEdit = () => setEditRequest({ n: (editRequest()?.n ?? 0) + 1, tab: editRequest()?.tab ?? "filter", close: true });
  const closeDisplay = () => {
    setEditRequest(null);
    queryEl?.querySelector<HTMLElement>(".qc-actions > summary")?.focus();
  };
  const requestEdit = (tab: "filter" | "display" | "text") => {
    if (isAdvanced() && tab !== "display" && props.blockId) { startEditing(props.blockId); return; }
    setEditRequest({ n: (editRequest()?.n ?? 0) + 1, tab });
    if (isAdvanced()) queueMicrotask(() => queryEl?.querySelector<HTMLElement>(".qc-panel .qc-done")?.focus());
  };
  const setCrossed = (blockId: string, changed: string | null, fromSheet = false) => {
    primeCrossingNoticePreference();
    setCrossedText(changed);
    setCrossedFromSheet(fromSheet);
    setNoticeDontShow(false);
    setNoticeFocused(false);
    setCrossedTag(`query:cross:${blockId}`);
  };
  const dismissCrossing = () => {
    if (noticeDontShow()) dismissCrossingNoticeForever();
    setCrossedTag(null);
  };
  // Shown only once this device's answer is KNOWN to be "not dismissed".
  const showCrossingNotice = () => !!crossedTag() && crossingNoticePrimed === graphEpoch() && crossingNoticeDismissed() === false;
  // Undo is offered only while the entry `undo()` would take back IS the crossing save.
  const crossingIsStillUndoable = () => {
    const tag = crossedTag();
    return !!tag && undoTopTag() === tag;
  };
  const crossingNotice = () => (
    <CrossingNotice
      canUndo={crossingIsStillUndoable()}
      changed={crossedText() ?? undefined}
      dontShow={noticeDontShow()}
      onDontShowChange={setNoticeDontShow}
      // A pending print can land after the user closes the panel or moves to
      // another editor. Only continue focus while this query still owns it.
      autoFocus={!noticeFocused() && (!crossedFromSheet() || sheetOpen())
        && !!queryEl?.contains(queryEl.ownerDocument.activeElement)}
      onFocused={() => setNoticeFocused(true)}
      onUndo={() => {
        if (undo()) {
          dismissCrossing();
          return true;
        }
        pushToastUnique(msg("macro-macro-undo-is-unavailable-while-the-graph-is-being-rewritten"), "error");
        return false;
      }}
      onKeep={dismissCrossing}
      onDontShowAgain={dismissCrossingNoticeForever}
    />
  );
  /** What the builder edits: the AUTHORING reading, never the substituted one. */
  const builderSession = (): BuilderSession | undefined => {
    const current = reading();
    return current ? { query: current.query, view: current.view } : undefined;
  };
  const showBuilder = () => !!props.blockId && !isAdvanced() && !!builderSession();
  const [paneStale, setPaneStale] = createSignal(false);
  const legacyDefaultColumns = createMemo(() => !legacyTable() ? [] : defaultHostColumns(groups().flatMap(group =>
    group.blocks.flatMap(block => (block.properties ?? []).map(([key]) => key)))));
  const effectiveDefaultColumns = () => legacyTable() ? legacyDefaultColumns() : reading()?.query.anchor === "page"
    ? [...new Set((pageRows() ?? []).flatMap(row => row.properties.map(([key]) => key)))]
    : queryBlockColumns(groups());
  const displayView = (): ViewSettings => {
    const view = reading()?.view ?? {};
    if (legacyTable()) return { ...view, columns: hostColumns(hostProperty("query-properties")) ?? legacyDefaultColumns() };
    return { ...view, columns: view.columns?.length || hostProperty("tine.columns") !== null
      ? view.columns : undefined };
  };

  const globalSort = createMemo(() => (runnable()?.view.sort ?? []).length > 0);
  const queryGroupKey = (group: RefGroup, flat: boolean) =>
    flat
      ? `${group.kind}\0${group.page}\0${group.path ?? ""}\0${group.blocks.map((block) => block.id).join("\0")}`
      : `${group.kind}\0${group.page}\0${group.path ?? ""}`;
  const groupedQueryByKey = createMemo(() => new Map(groups().map((group) => [queryGroupKey(group, false), group] as const)));
  const flatQueryByKey = createMemo(() => new Map(groups().map((group) => [queryGroupKey(group, true), group] as const)));
  // Both the ordinary answer and the Blocks section of a two-family answer
  // use the same presentation options (GH #881).
  const listResults = () => (
    <Show when={globalSort() || listOptions().groupByPage === false} fallback={
      <QueryGroups groups={groupedQueryByKey} showBreadcrumb={listOptions().breadcrumb} showPage={isAdvanced() || listOptions().breadcrumb !== false} paused={switcherOpen()} hostBlockId={props.blockId} resultList={resultList} />
    }>
      {/* OG ungrouped lists have no page heading. Tine keeps its existing
          sorted page crumbs when breadcrumbs are enabled (GH #881). */}
      <QueryGroups groups={flatQueryByKey} flat showBreadcrumb={listOptions().breadcrumb} showPage={listOptions().groupByPage === false || listOptions().breadcrumb === false ? false : undefined} paused={switcherOpen()} hostBlockId={props.blockId} resultList={resultList} />
    </Show>
  );
  // The legacy table's columns and initial sort come from the HOST block's own
  // properties, like OG's query_table.cljs (audit #9); a header click then
  // overrides them for this view, as OG's click does (it also persists the
  // choice on the block; Tine keeps the click local and never rewrites the file).
  const hostSortState = createMemo(() => hostSort(hostProperty("query-sort-by"), hostProperty("query-sort-desc")));
  const [sortOverride, setSortOverride] = createSignal<TableSort | null>(null);
  const sortState = (): TableSort | null => sortOverride() ?? hostSortState();
  const rows = createMemo<Row[]>(() =>
    !legacyTable() || collapsed() ? [] : groups().flatMap((g) => {
      const format = sourceFormatForPage(g.page, g.kind, g.path, g.format) ?? null;
      return g.blocks.map((b) => {
        const props: Record<string, string> = {};
        const byKey: Record<string, string> = {};
        for (const [k, val] of b.properties ?? []) {
          props[k] = val;
          byKey[columnKey(k)] = val;
        }
        return { page: g.page, kind: g.kind, path: g.path, format, text: authoredBlockExcerpt(b.raw, format), props, byKey };
      });
    })
  );
  const hostCols = createMemo(() => hostColumns(hostProperty("query-properties")));
  /** Column ids in display order: `block`, `page`, then property keys. */
  const cols = createMemo(() => {
    const named = hostCols();
    if (named) return named;
    return legacyDefaultColumns();
  });
  const cell = cellText;
  const sorted = createMemo(() => {
    const s = sortState();
    if (!s) return rows();
    const key = (r: Row) => cell(r, s.column);
    return [...rows()].sort((a, b) => (s.desc ? compareCells(key(b), key(a)) : compareCells(key(a), key(b))));
  });
  const sortBy = (c: string) => {
    const cur = sortState();
    setSortOverride({ column: columnKey(c), desc: !(cur?.desc ?? true) });
  };
  // Clicks on query controls must not bubble to the block's onClick.
  const stop = (e: MouseEvent) => e.stopPropagation();
  const arrow = (c: string) => (sortState()?.column === columnKey(c) ? (sortState()!.desc ? " ▼" : " ▲") : "");

  // OG's journal sections have no pending shell (discussion #617). Keep an
  // adopted answer during same-query reruns, but never reveal a new section
  // before its first answer. Errors and unsupported queries remain visible.
  const hidden = () =>
    props.hideWhenEmpty && !loadError() && (!displayed() || (
      total() === 0 && blockingDiagnostics().length === 0
      && (!isAdvanced() || advInfo()?.supported === true)
    ));
  const unsupportedAdvanced = () => {
    const info = advInfo();
    return isAdvanced() && info && (!info.supported || (props.strictAdvanced === true && (info.ignored ?? []).length > 0));
  };
  const simpleView = (): QueryView => (legacyTable() ? "table" : currentView());

  const whyEmpty = () => (
    <Show when={ranEmpty() && friendlySearch() === null}>
      <button
        type="button"
        class="query-why-empty"
        onClick={(e) => { e.stopPropagation(); setExplainOpen(!explainOpen()); }}
      >
        {explainOpen() ? t("macro-macro-hide") : t("macro-macro-why-empty")}
      </button>
      <Show when={explainOpen()}>
        <div class="query-why-empty-panel" onClick={stop}>
          <Show when={explained.loading}>
            <span class="query-why-empty-pending">{t("macro-macro-checking")}</span>
          </Show>
          <Show when={explainNotice()}>
            {(notice) => <div class="query-why-empty-notice">{notice()}</div>}
          </Show>
          <Show when={(explanation()?.rows.length ?? 0) > 0}>
            <TableWrap><table class="md-table query-why-empty-table">
              <thead>
                <tr><th>{t("macro-macro-condition")}</th><th>{t("macro-macro-alone")}</th><th>{t("macro-macro-without-it")}</th></tr>
              </thead>
              <tbody>
                <For each={explanation()!.rows}>
                  {(row) => (
                    <tr classList={{ "query-why-empty-culprit": row.alone === 0 }}>
                      <td><code>{row.conjunct}</code></td>
                      <td>{row.alone}</td>
                      <td>{row.without ?? "—"}</td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table></TableWrap>
          </Show>
        </div>
      </Show>
    </Show>
  );
  const empty = () => (
    <Show when={!loadError() && blockingDiagnostics().length === 0 && (!displayed() || ranEmpty())}>
      <div class="query-empty">
        {emptyMessage()} {whyEmpty()}
      </div>
    </Show>
  );

  const view = (
    <Show when={!hidden()}>
      <div ref={queryEl} class="query-block" classList={{ "query-sheet-block": sheetFace(), "query-stale": paneStale() }}
        data-foreign-source="query"
        data-find-host={props.findHost ?? props.blockId} data-find-answered={!!displayed()
          && (!collapsed() || (groups().length === 0 && !pageRows()?.length && !displayed()?.both?.pages.length))}
        style={!answerShell() && reservedQuery() ? { "min-height": `${reservedQuery()}px` } : undefined}
        aria-busy={resultsBusy() ? "true" : undefined}>
        <Switch>
          <Match when={unsupportedAdvanced()}>
            <div class="query-unsupported" role={props.unsupportedLabel ? "alert" : undefined}>
              <Show when={props.configQuery} fallback={<>
              <Show
                when={props.unsupportedLabel}
                fallback={
                  <>
                    <Rich message={msg("macro-advanced-unsupported", { clauses: (advInfo()?.ignored ?? []).join(", "), hasClauses: (advInfo()?.ignored ?? []).length ? 1 : 0 })} />
                    <code>{props.body}</code>
                  </>
                }
              >
                {(label) => <>{t("macro-labeled-unsupported", { label: label() })}</>}
              </Show>
              <Show when={blockingDiagnostics().length > 0}>
                <span class="query-diagnostics">{" "}{blockingDiagnostics().map((d) => d.message).join(" · ")}</span>
              </Show>
              </>}>
                <strong>{props.title ?? renderMessage(msg("config-query-title"))}</strong>
                <p>{renderMessage(msg("config-query-unsupported"))}</p>
                <details>
                  <summary>{renderMessage(msg("config-query-details"))}</summary>
                  <p>{(advInfo()?.ignored ?? []).join(", ")}</p>
                  <code>{`{{${props.body}}}`}</code>
                  <p>{blockingDiagnostics().map((d) => d.message).join(" · ")}</p>
                </details>
              </Show>
            </div>
          </Match>
          <Match when={true}>
            <div class="query-header">
              <ReferenceDisclosure
                class="query-collapse"
                collapsed={collapsed()}
                title={collapsed() ? t("macro-macro-expand-results") : t("macro-macro-collapse-results")}
                onClick={(e) => {
                  e.stopPropagation();
                  toggleCollapsed();
                }}
              />
              <Show
                when={editingTitle()}
                fallback={
                  <span
                    class="query-title"
                    classList={{ "query-title-editable": titleEditable() }}
                    title={titleEditable() ? t("macro-macro-click-to-rename-this-query") : undefined}
                    onClick={(e) => {
                      if (titleEditable()) {
                        e.stopPropagation();
                        setEditingTitle(true);
                      }
                    }}
                  >
                    {titleText()}
                  </span>
                }
              >
                {(() => {
                  let canceled = false;
                  return (
                    <input data-typed="leave"
                      ref={(input) => focusOnMount(input, true)}
                      class="query-title-input"
                      value={titleOption() ?? ""}
                      placeholder={t("macro-macro-query-title")}
                      onClick={(e) => e.stopPropagation()}
                      onKeyDown={(e) => {
                        e.stopPropagation();
                        if (e.key === "Enter") {
                          canceled = true;
                          void setTitle(e.currentTarget.value);
                          setEditingTitle(false);
                        } else if (e.key === "Escape") {
                          canceled = true;
                          setEditingTitle(false);
                        }
                      }}
                      onBlur={(e) => {
                        if (!canceled) void setTitle(e.currentTarget.value);
                        setEditingTitle(false);
                      }}
                    />
                  );
                })()}
              </Show>{" "}
              <Show when={!reading()?.og_hint?.date_windows}><span class="query-count">{total()}</span></Show>
              <Show when={!props.builtIn && !isPublishedExport() && runnable()}>
                <QueryMacroActions current={runnable} hostBlockId={props.blockId} groups={groups} pages={() => pageRows() ?? []}
                  editable={!!props.blockId && blockWritable(props.blockId)} results={!!displayed() && total() > 0}
                  edit={requestEdit} editOpen={() => sheetOpen() && showBuilder()} closeEdit={closeEdit} both={bothKinds}
                  fold={blockFace() === "list" ? { offered: () => resultList.offered(), run: collapsed => resultList.foldAll(collapsed) } : undefined}
                  export={() => openQueryExport(exportRequest())}
                  exportRequest={exportRequest}
                  share={() => openShareDialog({ query: exportRequest(), macro: formatMacroLiteral(macroName(), arg()) })} />
              </Show>
            </div>
            <Show when={isAdvanced() && editRequest()?.tab === "display"}>
              <div class="qc-panel" onKeyDown={event => {
                event.stopPropagation();
                if (event.key === "Escape") { event.preventDefault(); closeDisplay(); }
              }}>
                {/* Which clauses Tine ran is editing context, not resting content (GH #502). */}
                <Show when={advInfo()?.supported}>
                  <div class="query-adv-note">
                    {t("macro-advanced-ran", { clauses: (advInfo()!.ran ?? []).join(", ") || "—" })}
                  </div>
                </Show>
                <QueryDisplay inline registry={advancedRegistry} view={displayView} apply={applyDisplay} defaultColumns={effectiveDefaultColumns} rowKind={() => reading()?.query.anchor ?? "block"} />
                <div class="qc-panel-actions">
                  <button type="button" class="qc-done" onClick={closeDisplay}>{t("query-calm-done")}</button>
                </div>
              </div>
            </Show>
            {/* The builder edits a FILTER; an authored advanced query keeps its
                own editing path (raw text) — converting one is out of scope. */}
            <Show when={showBuilder()}>
              <QueryBuilder
                inline
                openRequest={editRequest}
                session={builderSession}
                onChange={(next) => applyEdit(next)}
                onType={typeText}
                display={{ view: displayView, apply: applyDisplay,
                  // A legacy table (query-table, trailing `table`) renders as a table, so the switch would do nothing.
                  get breadcrumbs() { return legacyTable() ? undefined : { shown: () => listOptions().breadcrumb !== false, set: setBreadcrumbs }; },
                  defaultColumns: effectiveDefaultColumns,
                  formulas: () => [...formulasOf(hostProperties()).keys()] }}
                paneDialect="tql"
                blockId={props.blockId}
                previewContext={executionContext}
                both={props.blockId ? { on: bothKinds, set: setBothKinds } : undefined}
                onStale={setPaneStale}
                onOpenChange={setSheetOpen}
                notice={showCrossingNotice() && sheetOpen() ? crossingNotice : undefined}
              />
            </Show>
            {/* §7.5, N3: one notice, inline while the sheet is shut and inside
                the text pane while it is open — never both. */}
            <Show when={showCrossingNotice() && !sheetOpen()}>{crossingNotice()}</Show>
            {/* D-18: a Logseq form that adds no condition is said out loud on
                the query, with explicit rewrites saved like any builder edit. */}
            <Show when={!isAdvanced() && reading()?.og_hint}>
              {(hint) => (
                <QueryOgHint
                  hint={hint()}
                  onRewrite={props.blockId && !isPublishedExport() && blockWritable(props.blockId)
                    ? (query) => {
                      const current = reading();
                      if (current) void applyEdit({ query, view: current.view });
                    }
                    : undefined}
                />
              )}
            </Show>
            <Show when={printError()}>
              {(message) => (
                <div class="query-unsupported query-print-refused" role="alert">
                  {t("macro-query-unchanged", { detail: renderMessage(message()) })}
                  <Show when={message() === TITLE_NEEDS_TEXT}>
                    <button type="button" onClick={() => { setPrintError(null); requestEdit("text"); }}>
                      {t("query-query-sheet-edit-as-text")}
                    </button>
                  </Show>
                </div>
              )}
            </Show>
            <Show when={loadError()}>
              {(error) => (
                <div class="query-unsupported" role="alert">
                  {error() instanceof PublishedQueryLimitError ? t("macro-query-published-limit")
                    : t("macro-query-load-failed", { detail: errorText(error()) })}
                </div>
              )}
            </Show>
            <Show when={blockingDiagnostics().length > 0 && (!reading()?.og_hint?.date_windows || !reading()?.og_hint?.rewrites.length)}>
              <div class="query-unsupported query-diagnostics" role="alert">
                <Rich message={msg("macro-query-diagnostics", { detail: blockingDiagnostics().map((d) => d.message).join(" · ") })}
                  slots={{ lead: (children) => <span class="query-diagnostics-lead">{children}</span> }} />
              </div>
            </Show>
            <Show when={emptyDraft()}><div class="query-empty">{t("query-calm-condition")}</div></Show>
            <Show when={!collapsed() && !emptyDraft()}>
              <QueryResultsRegion>
              <Show when={displayed()?.statistics}>
                {(statistics) => <QueryStatisticsSummary statistics={statistics()} />}
              </Show>
              <Switch>
                <Match when={displayed()?.both}>
                  {(both) => (
                    <QueryResultSections
                      pending={false}
                      failure={null}
                      families={[
                        {
                          kind: "page",
                          hits: both().pages.length,
                          hasMore: both().pageMore,
                          note: both().pageNote ?? undefined,
                          body: (
                            <QueryPageRows
                              rows={both().pages}
                              view={simpleView()}
                              groupBy={runnable()?.view.group_by ?? hostProperty("tine.group-by") ?? undefined}
                              columns={displayView().columns}
                            />
                          ),
                        },
                        {
                          kind: "block",
                          hits: groups().reduce((a, g) => a + g.blocks.length, 0),
                          hasMore: both().blockMore,
                          note: both().blockNote ?? undefined,
                          // The block presentation (list / table / board) is the one the blocks
                          // family has on its own; the sheet footer's statistics belong to the
                          // macro's OWN anchor, so a page-anchored macro's blocks get none.
                          body: (
                            <Switch fallback={listResults()}>
                              <Match when={blockFace() === "table"}>
                                <QuerySheet>
                                  <SheetTable ownerId={sheetOwnerId()} hostProperties={hostAllProperties()} rowSource="query" groups={groups()}
                                    queryDisplay={{ view: displayView(),
                                      ...(both().ownAnchor === "block" ? { statistics: displayed()?.statistics, statisticsView: runnable()?.view } : {}),
                                      apply: props.blockId ? (next) => void applyDisplay(next) : undefined }} />
                                </QuerySheet>
                              </Match>
                              <Match when={blockFace() === "board"}>
                                <QuerySheet>
                                  <SheetBoard ownerId={sheetOwnerId()} hostProperties={hostAllProperties()} rowSource="query" groupBy={runnable()?.view.group_by ?? sheet().groupBy} groups={groups()} />
                                </QuerySheet>
                              </Match>
                            </Switch>
                          ),
                        },
                      ]}
                    />
                  )}
                </Match>
                <Match when={pageRows()}>
                  {(pages) => (
                    <Show when={pages().length > 0} fallback={empty()}>
                      <QueryPageRows
                        rows={pages()}
                        view={simpleView()}
                        groupBy={runnable()?.view.group_by ?? hostProperty("tine.group-by") ?? undefined}
                        columns={displayView().columns}
                      />
                    </Show>
                  )}
                </Match>
                <Match when={sheetFace()}>
                  <Show when={groups().length > 0} fallback={empty()}>
                      <QuerySheet>
                        <Switch>
                          <Match when={blockFace() === "table"}>
                            <SheetTable ownerId={sheetOwnerId()} hostProperties={hostAllProperties()} rowSource="query" groups={groups()}
                              queryDisplay={{ view: displayView(), statistics: displayed()?.statistics, statisticsView: runnable()?.view,
                                apply: props.blockId ? (next) => void applyDisplay(next) : undefined }} />
                          </Match>
                          <Match when={blockFace() === "board"}>
                            <SheetBoard ownerId={sheetOwnerId()} hostProperties={hostAllProperties()} rowSource="query" groupBy={runnable()?.view.group_by ?? sheet().groupBy} groups={groups()} />
                          </Match>
                        </Switch>
                      </QuerySheet>
                  </Show>
                </Match>
                <Match when={currentView() === "search"}>
                  <div class="query-search-results" role="list" aria-label={t("macro-macro-search-results")} onClick={stop}>
                    <Show when={searchRows().length > 0} fallback={empty()}>
                      <For each={searchRows()}>
                        {(hit) => (
                          <Show
                            when={hit.entity === "block" ? hit : null}
                            fallback={hit.entity === "page" ? (
                              <button
                                type="button"
                                class="query-search-page"
                                onMouseDown={linkMouseDown}
                                onClick={(e) => open(queryPageTarget(hit.page, ""), whereOf(e))}
                                onAuxClick={(e) => linkAuxClick(e, () =>
                                  open(queryPageTarget(hit.page, ""), "background"))}
                              >
                                <span class="switcher-kind">{hit.page.kind}</span>
                                <span>{hit.display_text}</span>
                                <Show when={hit.is_comment}><span class="switcher-kind">{t("search-result-row-comment")}</span></Show>
                              </button>
                            ) : null}
                          >
                            {(blockHit) => (
                              <button
                                type="button"
                                class="query-search-hit switcher-row block-result"
                                onMouseDown={linkMouseDown}
                                onClick={(e) => {
                                  const bh = blockHit();
                                  openQueryResult(resultRow(bh, bh.block), e);
                                }}
                                onAuxClick={(e) => linkAuxClick(e, () => {
                                  const bh = blockHit();
                                  open(fromRow({ name: bh.page, pageKind: bh.kind, path: bh.path, block: bh.block.page_preamble ? undefined : authored(bh.block).external }), "background");
                                })}
                              >
                                <QueryResultTask row={resultRow(blockHit(), blockHit().block)} />
                                <SearchResultRow
                                  page={blockHit().page}
                                  breadcrumb={blockHit().block.breadcrumb ?? []}
                                  text={blockHit().display_text}
                                  isComment={blockHit().is_comment}
                                  spans={blockHit().evidence.flatMap((evidence) => evidence.spans)}
                                />
                              </button>
                            )}
                          </Show>
                        )}
                      </For>
                    </Show>
                  </div>
                </Match>
                <Match when={true}>
                  <Show when={groups().length > 0} fallback={empty()}>
                    <Show
                      when={legacyTable()}
                      fallback={listResults()}
                    >
                      <QueryLegacyTable cols={cols()} rows={sorted()} sortBy={sortBy} arrow={arrow} />
                    </Show>
                  </Show>
                </Match>
              </Switch>
              </QueryResultsRegion>
            </Show>
          </Match>
        </Switch>
      </div>
    </Show>
  );
  // GH #944: a section hidden while empty keeps a stable slot, so a rerun that hides or reveals it can hold the reader.
  return props.hideWhenEmpty ? <div class="query-slot">{view}</div> : view;
}

// A {{embed ((uuid))}} or {{embed [[Page]]}} block.
