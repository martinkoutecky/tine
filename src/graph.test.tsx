import { fromRow } from "./names";
import { afterEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { renderEnglish, type UiText } from "./i18n";
import type { GraphFolderPickResult, MoveGraphReply, PreparedGraphFolder } from "./interface/ipc.gen";
import type { Backend, LoadGraphResult } from "./interface/backend";
import type { GraphMeta } from "./interface/ipc.gen";
import type { JournalDayAnswer, PageDto, PageRead } from "./types";
import { GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";
import type { Unsettled } from "./document/host/settle";
import { selectedJournalDay } from "./document/dayDestination";
import { APP_IOS_DISPLAY_NAME } from "./appIdentity";
import { expectOrderedIn } from "./testOrder.test.support";

const toastLabel = (text: string | UiText) => typeof text === "string" ? text : renderEnglish(text);

const META: GraphMeta = {
  ...GRAPH_CONFIG_DEFAULTS, journal_title_format_refusal: undefined, display_root: "/tmp/template-graph",
  root: "/tmp/template-graph",
  key: "/tmp/template-graph" as never, session_id: "template-graph-test",
  preferred_workflow: "now",
  shortcuts: {},
  start_of_week: 6,
  block_hidden_properties: [], linked_references_collapsed_threshold: 100, ref_default_open_blocks_level: 2,
  default_journal_template: "Daily",
  favorites: [],
  journal_page_title_format: "MMM do, yyyy",
  journal_file_name_format: "yyyy_MM_dd",
  preferred_format: "md",
  macros: {},
  enable_tooltip: true, file_name_format: "legacy", doc_mode_enter_for_new_block: false, logical_outdenting: false, enable_search_remove_accents: true, quick_capture_template_text: null, quick_capture_template_media: null, quick_capture_default_page: null, quick_capture_insert_today: false, quick_capture_redirect_page: false,
  enable_timetracking: true,
  show_brackets: true,
  logbook_with_second_support: true,
  logbook_enabled_in_timestamped_blocks: false,
  logbook_enabled_in_all_blocks: false,
  guide_announced: true, mobile_gestures_disabled_in_block_with_tags: [],
};

const templateDay = 20260710;
const templatePath = "journals/2026_07_10.md";
function templateJournal(page: PageRead | null, title = "Jul 10th, 2026"): JournalDayAnswer {
  return {
    source: null, page: { ...(page ?? { id: templatePath, name: title, kind: "journal", title, pre_block: null, blocks: [] }), day: templateDay },
    journal: { day: templateDay, proposed: page === null, unreadable: null },
  };
}

async function loadHarness(
  existing: PageRead | null,
  access = { graph_root: META.root, external_assets_path: null as string | null, approved: true },
  confirm = true,
  warm = false,
  onEpoch?: () => void,
  journal?: { journalTitle: () => string; setJournalTitleFormat: (format: string | null | undefined) => void },
  mobile: { platform?: "android" | "ios" | "desktop"; pickerResult?: GraphFolderPickResult; namePrompt?: boolean } = {},
) {
  const platform = mobile.platform ?? "desktop";
  vi.resetModules();
  const events: string[] = [];
  let meta: GraphMeta | null = null;
  const api = {
    graphBindingGeneration: () => 1,
    keptTexts: vi.fn(async () => ({ texts: [], unreadable: [] })),
    inspectGraphAccess: vi.fn(async (path: string, previous?: string) => ({ ...access, same_graph: previous === path })),
    approveExternalAssets: vi.fn(async () => {}),
    confirm: vi.fn(async () => confirm),
    loadGraph: vi.fn(async (): Promise<LoadGraphResult> => ({ kind: "loaded", meta: META, binding_generation: 1 })),
    pickFolder: vi.fn(async () => "/tmp"),
    pickGraphFolder: vi.fn(async (): Promise<GraphFolderPickResult> => mobile.pickerResult ?? { status: "cancelled", path: null }),
    prepareGraphFolder: vi.fn(async (_path: string): Promise<PreparedGraphFolder> => ({ status: "ready", location: "local" })),
    requestGraphParent: vi.fn(async () => ({ path: "/tmp", in_app_storage: false })),
    graphHome: vi.fn(async (): ReturnType<Backend["graphHome"]> => ({ in_app_storage: false, removed_with_app: false, old_copy: null })),
    moveGraph: vi.fn<Backend["moveGraph"]>(async () => { throw new Error("not moved in this test"); }),
    moveDestination: vi.fn(async (_parent: string) => "/storage/emulated/0/Documents/notes"),
    deleteOldGraphCopy: vi.fn<Backend["deleteOldGraphCopy"]>(async () => true),
    suggestGraphName: vi.fn(async (_dir: string) => "notes"),
    createGraph: vi.fn<Backend["createGraph"]>(async () => META.root),
    getPage: vi.fn(async (_name: string) => existing),
    journalDay: vi.fn(async (_day: number) => templateJournal(existing, journal?.journalTitle())),
    resolvePage: vi.fn(async () => ({ kind: "absent" as const, id: "journals/2026_07_10.md" })),
    listTemplates: vi.fn(async (): Promise<import("./types").TemplateDto[]> => [
      {
        name: "Daily",
        page: "Templates",
        kind: "page" as const,
        blocks: [{ id: "template", raw: "Template body", collapsed: false, children: [] }],
      },
    ]),
    readCustomCss: vi.fn(async () => ""),
    onGraphOpenWaiting: vi.fn(async (_waiting: (saving: string) => void) => () => {}),
    onGraphOpenOwnerWaiting: vi.fn(async (_waiting: (progress: string) => void) => () => {}),
  };
  // The document door's page write (`./document` is mocked below): each call is
  // one page written through the page host, resolving the published revision.
  const createPage = vi.fn(async (_name: string, _dto: PageDto, _options?: { baseRev?: string | null; bindingGeneration?: number }) => {
    events.push("save-template");
    return "new-rev";
  });
  // Records how many events preceded each reset (order without adding events).
  const resetPageIndex = vi.fn(() => { resetAt.push(events.length); });
  const resetAt: number[] = [];
  const applyTemplateVars = vi.fn((raw: string, _currentPage?: string) => raw);
  const prepareTemplateVars = vi.fn(async () => {});
  const localDayKey = vi.fn((_date?: Date) => templateDay);
  const openPageTarget = vi.fn();
  const drainPdfWork = vi.fn(async () => {
    events.push("drain-pdf");
    return true;
  });
  const retirePdfOwnership = vi.fn(() => { events.push("retire-pdf"); });
  const activatePdfOwnership = vi.fn((root: string) => { events.push(`activate-pdf:${root}`); });
  const resetTabsToJournals = vi.fn(() => { events.push("reset-tabs"); });
  // The store's input freeze (graphRewriteState): `frozen` is what every edit
  // gate reads; a rename holds it the same way.
  let frozen = false;
  const isFrozen = () => frozen;
  const tryFreezeGraphRewrite = vi.fn(() => {
    if (frozen) return null;
    frozen = true;
    return () => { frozen = false; };
  });
  // `flushAll`'s answer for the switch: true, false (develop's unnamed failure)
  // or the barrier's reason (`flushAllUnsettled`).
  const flushAll = vi.fn(async (_departure: boolean): Promise<boolean | Unsettled> => true);
  const flushAllUnsettled = vi.fn(async (departure: boolean): Promise<Unsettled | null> => {
    const flushed = await flushAll(departure);
    return flushed === true ? null : flushed === false ? { kind: "no-answer" } : flushed;
  });
  const resetFrozen: boolean[] = [];
  const bindHost = vi.fn(async () => {});
  const resetStore = vi.fn(() => { resetFrozen.push(frozen); });

  vi.doMock("./interface/backend", () => ({ backend: () => api }));
  if (mobile.namePrompt) vi.doUnmock("./graphNamePrompt");
  else vi.doMock("./graphNamePrompt", () => ({ askGraphName: async (place: { dir: string }, create: (dir: string, name: string) => Promise<string | null>) => {
    try { return await create(place.dir, "notes"); } catch { return null; }
  } }));
  vi.doMock("./ui", () => ({
    setGraphMeta: (next: GraphMeta | null) => { meta = next; },
    graphMeta: () => meta,
    graphEpoch: () => 0,
    bumpGraphEpoch: () => { events.push("bump-epoch"); onEpoch?.(); },
    applyTaskWorkflow: vi.fn(),
    setRightSidebar: vi.fn(),
    seedFavorites: vi.fn(),
    favorites: () => [],
    followPagesInNavigation: vi.fn(),
    pruneSidebarBlocks: vi.fn(),
    pushToast: vi.fn(),
    refreshJournalConflicts: vi.fn(async () => {}),
    refreshSyncConflicts: vi.fn(async () => {}),
    clearRecent: vi.fn(),
    resetLeftSidebarSections: vi.fn(),
    closePageProps: vi.fn(),
    setAudioPlayer: vi.fn(),
  }));
  vi.doMock("./graphSession", () => ({
    graphTransitioning: () => false,
    setGraphTransitioning: vi.fn(),
    setGraphStopped,
    setGraphMeta: (next: GraphMeta | null) => { meta = next; },
    graphMeta: () => meta,
    graphConfig: () => meta ?? GRAPH_CONFIG_DEFAULTS,
    graphEpoch: () => 0,
    bumpGraphEpoch: () => { events.push("bump-epoch"); onEpoch?.(); },
    bumpPageInventoryRev: () => { events.push("bump-inventory"); },
  }));
  vi.doMock("./pdf/pdfOwnership", () => ({
    drainPdfWork,
    retirePdfOwnership,
    activatePdfOwnership,
  }));
  const setGraphStopped = vi.fn<(why: UiText) => void>();
  let typing = 0;
  const noteTyping = () => { typing++; };
  vi.doMock("./document", () => ({
    captureTyping: () => {
      const revision = typing;
      return () => revision === typing;
    },
    resetStore, flushAllUnsettled, flushAll: async () => await flushAllUnsettled(false) === null, tryFreezeGraphRewrite, bindHost, consumedAnswer: () => 7,
    editingId: () => null, endEdit: vi.fn(), installDayTemplate: vi.fn(),
    installRenameRefreshHandler: vi.fn(),
    installShareReveal: vi.fn(),
    selectedJournalDay,
    favoritesArrangementPage: vi.fn(), favoritesArrangementBlocks: vi.fn(),
    createPage,
    CreatePageRefusal: class CreatePageRefusal extends Error { constructor(readonly reason: string) { super(reason); } },
    isDirty: () => false, isSaving: () => false, isConflicted: () => false, isBlockMoving: () => false,
    loadedPage: () => undefined, mainPages: () => [], node: () => undefined, resolveConflict: vi.fn(async () => true),
    pageFromJournalDay: (answer: JournalDayAnswer) => answer.page,
    journalWorkingPage: (page: PageRead) => page,
    ensurePageLoaded: vi.fn(),
    journalTemplatePage: (title: string, blocks: unknown[], page?: PageRead | null) => ({
      name: title, kind: "journal", title, pre_block: page?.pre_block ?? null, blocks, format: page?.format, id: page?.id,
    }),
  }));
  vi.doMock("./assetCache", () => ({ clearAssetBlobCache: vi.fn() }));
  vi.doMock("./navigation/router", () => ({
    resetTabsToJournals,
    openPageTarget,
    openJournals: vi.fn(),
    route: () => ({ kind: "journals" }),
    sameRoute: (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b),
    restoreSession: vi.fn(async () => {}),
    flushSession: vi.fn(async () => {}),
  }));
  const focused = { activeId: () => "tab", routeIntentRevision: () => 0, route: () => ({ kind: "journals" }), openPageTarget };
  vi.doMock("./navigation/panes", () => ({ resetPaneLayoutToSingle: vi.fn(), removePageTargetAcrossPanes: vi.fn(), rewritePagesAcrossPanes: vi.fn(), focusedRouter: () => focused }));
  vi.doMock("./journal", () => ({
    journalTitle: journal?.journalTitle ?? (() => "Jul 10th, 2026"),
    journalClock: { now: () => new Date(), title: journal?.journalTitle ?? (() => "Jul 10th, 2026") },
    localDayKey,
    onDayRollover: vi.fn(),
    setJournalFormats: journal ? (title: string | null | undefined) => journal.setJournalTitleFormat(title) : vi.fn(),
  }));
  vi.doMock("./editor", () => ({ applyTemplateVars, prepareTemplateVars }));
  vi.doMock("./pageIndex", () => ({ resetPageIndex, linkTarget: (name: string) => ({ name, kind: "page" }) }));
  vi.doMock("./prefs/lsShim", () => ({ CUSTOM_CSS_STYLE_ID: "test-css", ensureLsShimStyle: vi.fn() }));
  vi.doMock("./prefs/themeGallery", () => ({ ensureThemeStyle: vi.fn() }));
  vi.doMock("./platform", () => ({ platformKind: vi.fn(async () => platform) }));
  vi.doMock("./guide", () => ({ maybeShowGuideAnnouncement: vi.fn() }));
  vi.doMock("./workspaces", () => ({ clearWorkspaces: vi.fn(), followPagesInWorkspaces: vi.fn() }));
  vi.doMock("./navigation/session", () => ({ hasRestoredSession: vi.fn(() => false), followPagesInRetained: vi.fn() }));
  vi.doMock("./actions/followLink", () => ({ followLinkUnderCaret: vi.fn(), openLinkUnderCaretInSidebar: vi.fn() }));
  const closeAllWorkspaceWindows = vi.fn((_reason: string) => { events.push("close-windows"); });
  vi.doMock("./workspaceWindows", () => ({ closeAllWorkspaceWindows }));

  const { loadGraphPath, moveGraph, switchGraph, createNewGraph, chooseNewGraphParent, refreshAfterRename, ensureJournalTemplateForDay, applyGraphConfigChange } = await import("./graph");
  return {
    loadGraphPath, moveGraph, bindHost, switchGraph, createNewGraph, chooseNewGraphParent, refreshAfterRename, ensureJournalTemplateForDay, applyGraphConfigChange, api, createPage, events, resetPageIndex, resetAt,
    drainPdfWork, retirePdfOwnership, activatePdfOwnership, resetTabsToJournals, flushAll, resetStore, resetFrozen, isFrozen, tryFreezeGraphRewrite, setGraphStopped,
    applyTemplateVars, prepareTemplateVars, localDayKey, openPageTarget, noteTyping, closeAllWorkspaceWindows,
  };
}

afterEach(() => {
  document.body.innerHTML = "";
  document.head.querySelector("#test-css")?.remove();
  localStorage.clear();
  vi.restoreAllMocks();
  vi.resetModules();
});

it("opens an existing Windows WSL rootfs graph and warns on every open", async () => {
  const harness = await loadHarness(null);
  const access = { graph_root: META.root, external_assets_path: null, approved: true, wsl_rootfs: true };
  harness.api.inspectGraphAccess.mockImplementation(async (path, previous) => ({ ...access, same_graph: previous === path }));
  await harness.loadGraphPath(META.root);
  await harness.loadGraphPath(META.root);
  expect(harness.api.loadGraph).toHaveBeenCalledTimes(2);
  const { toasts } = await import("./toasts");
  const warnings = toasts().filter(toast => toast.message.includes("corrupt Linux files"));
  expect(warnings).toHaveLength(2);
  expect(warnings[0].message).toContain("\\\\wsl.localhost\\<distro>\\");
});

it("keeps canonical graph identity and an open workspace when reopening the current graph", async () => {
  const harness = await loadHarness(null);
  const root = "\\\\?\\C:\\notes";
  const display_root = "C:\\notes";
  harness.api.inspectGraphAccess.mockImplementation(async (path, previous) => ({ graph_root: root, external_assets_path: null, approved: true, same_graph: previous === path }));
  harness.api.loadGraph.mockResolvedValue({ kind: "loaded", meta: { ...META, root, display_root }, binding_generation: 1 });
  await harness.loadGraphPath(root);
  const { graphMeta } = await import("./graphSession");
  expect(graphMeta()?.root).toBe(root);
  expect(graphMeta()?.display_root).toBe(display_root);
  expect(localStorage.getItem("tine.graphPath")).toBe(root);
  let workspaceVisible = true;
  harness.closeAllWorkspaceWindows.mockImplementation(() => { workspaceVisible = false; });
  harness.api.loadGraph.mockResolvedValue({ kind: "already_current", meta: { ...META, root, display_root }, binding_generation: 1,
    config_problem: null, draft_status: null, published_rev: null });
  await expect(harness.loadGraphPath(root)).resolves.toEqual({ kind: "already_current", root });
  expect(workspaceVisible).toBe(true);
});

// UI-FEED-FIRST-CHANGE-RESTART: the open answer's published revision is the
// window's change-summary baseline, so the session's first change summary is
// read as a delta (a full one restarts a scrolled Journals feed).
it("graph open takes the change-summary baseline from the open answer", async () => {
  const harness = await loadHarness(null);
  harness.api.loadGraph.mockResolvedValue({ kind: "loaded", meta: META, binding_generation: 1, published_rev: "41" });
  await harness.loadGraphPath(META.root);
  const { applyChangeSummary, changeSummary } = await import("./changeSummary");
  const first = { rev: "42", full: false, pages: ["a"], blocks: [], linksTo: [], props: {}, inventoryChanged: false };
  applyChangeSummary(first);
  expect(changeSummary()).toEqual(first);
  applyChangeSummary({ ...first, rev: "44" });
  expect(changeSummary()?.full).toBe(true);
});

it("graph open without a published revision keeps the first summary full", async () => {
  const harness = await loadHarness(null);
  await harness.loadGraphPath(META.root);
  const { applyChangeSummary, changeSummary } = await import("./changeSummary");
  applyChangeSummary({ rev: "42", full: false, pages: ["a"], blocks: [], linksTo: [], props: {}, inventoryChanged: false });
  expect(changeSummary()?.full).toBe(true);
});

// Ported from master graph.test.tsx "mobile graph folder picker" (027b5ae15,
// fa78c7b74): iOS opens and creates graphs only inside the app's own
// On My iPhone / iCloud Drive containers, prepared natively first.
describe("mobile graph folder picker", () => {
  it("clones into an Android-picked local shared-storage parent instead of private app data", async () => {
    const h = await loadHarness(null, undefined, true, true, undefined, undefined,
      { platform: "android", pickerResult: { status: "picked", path: META.root } });
    await expect(h.chooseNewGraphParent()).resolves.toEqual({ kind: "chosen", dir: META.root });
    expect(h.api.pickGraphFolder).toHaveBeenCalledOnce();
  });

  it("prepares the app-container parent before an iOS clone", async () => {
    const h = await loadHarness(null, undefined, true, true, undefined, undefined,
      { platform: "ios", pickerResult: { status: "picked", path: META.root } });
    await expect(h.chooseNewGraphParent()).resolves.toEqual({ kind: "chosen", dir: META.root });
    expect(h.api.prepareGraphFolder).toHaveBeenCalledWith(META.root);
    expect(h.api.createGraph).not.toHaveBeenCalled();
  });
  const OUTSIDE = `Choose a folder inside On My iPhone → ${APP_IOS_DISPLAY_NAME} or iCloud Drive → ${APP_IOS_DISPLAY_NAME}. Other apps' folders and Files providers aren't supported yet.`;

  it("opens a picked graph from Tine's iOS Documents container", async () => {
    const harness = await loadHarness(null, undefined, true, true, undefined, undefined,
      { platform: "ios", pickerResult: { status: "picked", path: META.root } });

    await expect(harness.switchGraph()).resolves.toEqual({ kind: "loaded", root: META.root });
    expect(harness.api.pickGraphFolder).toHaveBeenCalledOnce();
    expect(harness.api.prepareGraphFolder).toHaveBeenCalledWith(META.root);
    expect(harness.api.loadGraph).toHaveBeenCalledWith(META.root);
  });

  it("opens and remembers the rebased iOS container path after an app update", async () => {
    const stale = "/var/mobile/Containers/Data/Application/OLD/Documents/template-graph";
    const harness = await loadHarness(null, undefined, true, true, undefined, undefined, { platform: "ios" });
    harness.api.prepareGraphFolder.mockResolvedValue({ status: "ready", location: "local", path: META.root });

    await expect(harness.loadGraphPath(stale)).resolves.toEqual({ kind: "loaded", root: META.root });
    expect(harness.api.prepareGraphFolder).toHaveBeenCalledWith(stale);
    expect(harness.api.inspectGraphAccess).toHaveBeenCalledWith(META.root, undefined);
    expect(harness.api.loadGraph).toHaveBeenCalledWith(META.root);
    expect(localStorage.getItem("tine.graphPath")).toBe(META.root);
  });

  it("shows a clear refusal when iOS returns an outside-container folder", async () => {
    const harness = await loadHarness(null, undefined, true, false, undefined, undefined,
      { platform: "ios", pickerResult: { status: "refused", path: null } });

    await expect(harness.switchGraph()).resolves.toEqual({ kind: "aborted" });
    expect(harness.api.loadGraph).not.toHaveBeenCalled();
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "info", message: OUTSIDE });
  });

  it("prepares the chosen iCloud location before creating an iOS graph", async () => {
    const harness = await loadHarness(null, undefined, true, true, undefined, undefined,
      { platform: "ios", pickerResult: { status: "picked", path: META.root } });

    await expect(harness.createNewGraph()).resolves.toEqual({ kind: "loaded", root: META.root });
    expect(harness.api.pickGraphFolder).toHaveBeenCalledOnce();
    expect(harness.api.prepareGraphFolder).toHaveBeenNthCalledWith(1, META.root);
    expect(harness.api.createGraph).toHaveBeenCalledWith(META.root, "notes");
  });

  it("refuses an iOS graph before native graph inspection when its container is outside scope", async () => {
    const harness = await loadHarness(null, undefined, true, false, undefined, undefined,
      { platform: "ios", pickerResult: { status: "picked", path: META.root } });
    harness.api.prepareGraphFolder.mockResolvedValue({ status: "refused" });

    await expect(harness.switchGraph()).resolves.toEqual({ kind: "aborted" });
    expect(harness.api.inspectGraphAccess).not.toHaveBeenCalled();
    expect(harness.api.loadGraph).not.toHaveBeenCalled();
  });

  it("never asks the iOS boundary to prepare a graph on Android", async () => {
    const harness = await loadHarness(null, undefined, true, true, undefined, undefined,
      { platform: "android", pickerResult: { status: "picked", path: META.root } });

    await expect(harness.switchGraph()).resolves.toEqual({ kind: "loaded", root: META.root });
    expect(harness.api.prepareGraphFolder).not.toHaveBeenCalled();
  });
});

describe("GH #621 graph creation messages", () => {
  it("opens the canonical create reply while displaying its separate spelling", async () => {
    const h = await loadHarness(null);
    const root = "\\\\?\\C:\\notes";
    const display_root = "C:\\notes";
    h.api.createGraph.mockResolvedValue({ root, display_root });
    h.api.loadGraph.mockResolvedValue({ kind: "loaded", meta: { ...META, root, display_root }, binding_generation: 1 });
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "loaded", root });
    expect(h.api.loadGraph).toHaveBeenCalledWith(root);
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)?.message).toBe(`Created and opened the graph at ${display_root}.`);
    expect(localStorage.getItem("tine.graphPath")).toBe(root);
  });

  it("reports a newly loaded graph and opens its tour", async () => {
    const h = await loadHarness(null);
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "loaded", root: META.root });
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "success", message: `Created and opened the graph at ${META.root}.` });
    expect(h.openPageTarget).toHaveBeenCalledWith({ name: "Welcome to Tine", pageKind: "page" });
  });

  it("reports the actual loaded folder when the backend canonicalizes the created path", async () => {
    const h = await loadHarness(null);
    h.api.createGraph.mockResolvedValue("/tmp/link-to-graph");
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "loaded", root: META.root });
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "success", message: `Created and opened the graph at ${META.root}.` });
    expect(h.createPage).not.toHaveBeenCalled();
    expect(h.openPageTarget).not.toHaveBeenCalled();
  });

  it("recognizes an already-current graph as open", async () => {
    const h = await loadHarness(null);
    await h.loadGraphPath(META.root);
    h.api.loadGraph.mockResolvedValue({ kind: "already_current", meta: META, binding_generation: 1,
      config_problem: null, draft_status: null, published_rev: null });
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "already_current", root: META.root });
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "success", message: `Created the graph at ${META.root}. It is already open.` });
  });

  it("reports a graph focused in another window", async () => {
    const h = await loadHarness(null);
    h.api.loadGraph.mockResolvedValue({ kind: "focused_existing", window_label: "graph-window" });
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "focused_existing" });
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)?.message).toContain("focused its existing window");
  });

  it("names a created folder after load failure and retries that folder without creating again", async () => {
    const h = await loadHarness(null);
    h.api.loadGraph.mockRejectedValueOnce(new Error("Disk read failed"));
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "aborted" });
    const { toasts } = await import("./toasts");
    const toast = toasts().at(-1)!;
    expect(toast).toMatchObject({ kind: "error", sticky: true });
    expect(toast.message).toContain(`Created the graph at ${META.root}`);
    expect(toast.message).toContain("couldn't open it");
    expect(toast.message).toContain("Disk read failed");
    expect(toastLabel(toast.action!.label)).toBe("Open graph");
    toast.action!.run();
    await vi.waitFor(() => expect(h.api.loadGraph).toHaveBeenCalledTimes(2));
    expect(h.api.loadGraph).toHaveBeenLastCalledWith(META.root);
    expect(h.api.createGraph).toHaveBeenCalledOnce();
    expect(h.api.pickFolder).toHaveBeenCalledOnce();
  });

  it("keeps an Open action when opening was aborted after creation", async () => {
    const h = await loadHarness(null, { graph_root: META.root, external_assets_path: "/tmp/assets", approved: false }, false);
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "aborted" });
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "info", sticky: true });
    expect(toastLabel(toasts().at(-1)!.action!.label)).toBe("Open graph");
    expect(toasts().at(-1)?.message).toContain(`Created the graph at ${META.root}, but it wasn't opened`);
    expect(h.api.loadGraph).not.toHaveBeenCalled();
  });

  it("distinguishes creation failure and keeps the current graph", async () => {
    const h = await loadHarness(null);
    await h.loadGraphPath(META.root);
    h.api.loadGraph.mockClear();
    h.api.createGraph.mockRejectedValue(new Error("Disk full"));
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "aborted" });
    const { toasts } = await import("./toasts");
    // The prompt owns creation refusals; cancelling it leaves the graph alone.
    expect(toasts().at(-1)?.message ?? "").not.toContain("Created the graph");
    expect(h.api.loadGraph).not.toHaveBeenCalled();
    const { graphMeta } = await import("./graphSession");
    expect(graphMeta()?.root).toBe(META.root);
  });
});

describe("GH #621 graph name prompt flow", () => {
  it("uses Rust's mobile suggestion and cancels without creating or opening", async () => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined, { platform: "android", namePrompt: true });
    h.api.suggestGraphName.mockResolvedValue("notes-3");
    const { render } = await import("solid-js/web");
    const { GraphNamePrompt } = await import("./components/GraphNamePrompt");
    const host = document.createElement("div"); document.body.append(host);
    const dispose = render(() => <GraphNamePrompt />, host);
    try {
      const creating = h.createNewGraph();
      for (let i = 0; i < 25; i++) await Promise.resolve();
      expect(h.api.suggestGraphName).toHaveBeenCalledWith("/tmp");
      expect(document.querySelector("input")?.value).toBe("notes-3");
      [...document.querySelectorAll("button")].find(b => b.textContent === "Cancel")!.click();
      await expect(creating).resolves.toEqual({ kind: "aborted" });
      expect(h.api.createGraph).not.toHaveBeenCalled();
      expect(h.api.loadGraph).not.toHaveBeenCalled();
    } finally { dispose(); host.remove(); }
  });

  it("keeps a desktop Rust refusal open and opens only the retried graph", async () => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined, { namePrompt: true });
    h.api.createGraph.mockRejectedValueOnce(new Error("Folder is not empty; choose another name."));
    const { render } = await import("solid-js/web");
    const { GraphNamePrompt } = await import("./components/GraphNamePrompt");
    const host = document.createElement("div"); document.body.append(host);
    const dispose = render(() => <GraphNamePrompt />, host);
    try {
      const creating = h.createNewGraph();
      for (let i = 0; i < 25; i++) await Promise.resolve();
      expect(document.querySelector("input")?.value).toBe("notes");
      document.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
      for (let i = 0; i < 25; i++) await Promise.resolve();
      expect(document.querySelector('[role="alert"]')?.textContent).toBe("Folder is not empty; choose another name.");
      expect(h.api.loadGraph).not.toHaveBeenCalled();
      const input = document.querySelector("input")!; input.value = "Research";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      document.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
      await expect(creating).resolves.toEqual({ kind: "loaded", root: META.root });
      expect(h.api.createGraph).toHaveBeenLastCalledWith("/tmp", "Research");
    } finally { dispose(); host.remove(); }
  });
});

describe("a new graph on Android", () => {
  const DOCUMENTS = "/storage/emulated/0/Documents";
  const APP_STORAGE = "/data/user/0/page.tine.app";
  const settle = async () => { for (let i = 0; i < 40; i++) await Promise.resolve(); };
  /** Press "Create a new graph" and drive the real name prompt. */
  async function creating(parent: { path: string; in_app_storage: boolean }) {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined, { platform: "android", namePrompt: true });
    h.api.requestGraphParent.mockResolvedValue(parent);
    const { render } = await import("solid-js/web");
    const { GraphNamePrompt } = await import("./components/GraphNamePrompt");
    const { toasts } = await import("./toasts");
    const host = document.createElement("div"); document.body.append(host);
    const dispose = render(() => <GraphNamePrompt />, host);
    onTestFinished(() => { dispose(); host.remove(); });
    const result = h.createNewGraph();
    await settle();
    const press = async (label: string) => {
      const button = [...document.querySelectorAll("button")].find(b => b.textContent === label);
      if (!button) throw new Error(`no button ${label} in: ${document.body.textContent}`);
      if (button.type === "submit") document.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
      else button.click();
      await settle();
    };
    return { ...h, host, result, press, toasts, text: () => document.body.textContent ?? "" };
  }
  const allowed = { path: DOCUMENTS, in_app_storage: false };
  const refused = { path: APP_STORAGE, in_app_storage: true };

  it("shows the normal folder it goes into before anything is created", async () => {
    const h = await creating(allowed);
    expect(h.text()).toContain(`${DOCUMENTS}/notes`);
    expect(h.api.createGraph).not.toHaveBeenCalled();
    expect(h.api.pickGraphFolder).not.toHaveBeenCalled();
    await h.press("Create graph");
    await expect(h.result).resolves.toEqual({ kind: "loaded", root: META.root });
    expect(h.api.createGraph).toHaveBeenCalledExactlyOnceWith(DOCUMENTS, "notes");
  });

  it("goes into another folder the user picks, under the first free name there", async () => {
    const h = await creating(allowed);
    h.api.suggestGraphName.mockResolvedValue("notes-2");
    h.api.pickGraphFolder.mockResolvedValue({ status: "picked", path: "/storage/emulated/0/Sync/" });
    await h.press("Choose another location");
    expect(h.text()).toContain("/storage/emulated/0/Sync/notes-2");
    await h.press("Create graph");
    expect(h.api.createGraph).toHaveBeenCalledExactlyOnceWith("/storage/emulated/0/Sync/", "notes-2");
  });

  it("keeps a typed name and the folder when the picker is cancelled", async () => {
    const h = await creating(allowed);
    const input = document.querySelector("input")!;
    input.value = "Work"; input.dispatchEvent(new Event("input", { bubbles: true }));
    await h.press("Choose another location");
    expect(h.text()).toContain(`${DOCUMENTS}/Work`);
    h.api.pickGraphFolder.mockResolvedValue({ status: "picked", path: "/storage/emulated/0/Sync" });
    await h.press("Choose another location");
    expect(h.text()).toContain("/storage/emulated/0/Sync/Work");
  });

  it("refuses a folder Android deletes together with an app", async () => {
    const h = await creating(allowed);
    h.api.pickGraphFolder.mockResolvedValue({ status: "picked", path: "/storage/emulated/0/Android/media/page.tine.app", removed_with_app: true });
    await h.press("Choose another location");
    expect(h.toasts().at(-1)?.message).toContain("Android deletes that folder");
    expect(h.text()).toContain(`${DOCUMENTS}/notes`);
  });

  it("without file access names both downsides, and app storage takes a second press", async () => {
    const h = await creating(refused);
    expect(h.text()).toContain("Another app, such as Syncthing, cannot sync it.");
    expect(h.text()).toContain("It is erased when Tine is uninstalled.");
    expect(h.host.querySelector("input")).toBeNull();
    expect(h.api.createGraph).not.toHaveBeenCalled();
    await h.press("Use app storage");
    expect(h.api.createGraph).not.toHaveBeenCalled();
    expect(h.text()).toContain("erased when Tine is uninstalled");
    await h.press("Create graph");
    await expect(h.result).resolves.toEqual({ kind: "loaded", root: META.root });
    expect(h.api.createGraph).toHaveBeenCalledExactlyOnceWith(APP_STORAGE, "notes");
  });

  it.each([false, true])("lets the user go back and allow file access (app storage already accepted: %s)", async (accepted) => {
    const h = await creating(refused);
    if (accepted) await h.press("Use app storage");
    // The first return from Android's settings is another refusal.
    await h.press("Allow file access");
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("File access is still off");
    h.api.requestGraphParent.mockResolvedValue(allowed);
    await h.press("Allow file access");
    expect(h.text()).toContain(`${DOCUMENTS}/notes`);
    expect(h.host.querySelector('[role="alert"]')).toBeNull();
    await h.press("Create graph");
    expect(h.api.createGraph).toHaveBeenCalledExactlyOnceWith(DOCUMENTS, "notes");
  });

  it("creates nothing when the warning is cancelled", async () => {
    const h = await creating(refused);
    await h.press("Cancel");
    await expect(h.result).resolves.toEqual({ kind: "aborted" });
    expect(h.api.createGraph).not.toHaveBeenCalled();
  });

  it("on Android 10 and older names the permission that exists there", async () => {
    const h = await creating({ ...refused, ordinary_permission: true } as typeof refused);
    await h.press("Allow file access");
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("Apps → Tine → Permissions → Storage");
  });

  it("an unusable Documents folder leads to the folder picker", async () => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined,
      { platform: "android", pickerResult: { status: "picked", path: "/storage/emulated/0/Sync" } });
    h.api.requestGraphParent.mockRejectedValue(new Error("couldn't create /storage/emulated/0/Documents"));
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "loaded", root: META.root });
    expect(h.api.createGraph).toHaveBeenCalledExactlyOnceWith("/storage/emulated/0/Sync", "notes");
    const { toasts } = await import("./toasts");
    expect(toasts()[0]).toMatchObject({ kind: "error" });
    expect(toasts()[0].message).toContain("Choose another folder");
  });

  it("a Documents folder that is unusable after access was allowed keeps the prompt and opens the picker", async () => {
    const h = await creating(refused);
    h.api.requestGraphParent.mockRejectedValue(new Error("Read-only file system"));
    await h.press("Allow file access");
    expect(h.text()).toContain("erased when Tine is uninstalled");
    h.api.pickGraphFolder.mockResolvedValue({ status: "picked", path: "/storage/1A2B-3C4D" });
    await h.press("Allow file access");
    expect(h.text()).toContain("/storage/1A2B-3C4D/notes");
  });

  it("does not repeat the app-storage notice for a graph just put there on purpose", async () => {
    const h = await creating(refused);
    h.api.graphHome.mockResolvedValue({ in_app_storage: true, removed_with_app: false, old_copy: null });
    await h.press("Use app storage");
    await h.press("Create graph");
    await h.result;
    await settle();
    const { graphHomeState } = await import("./graphHome");
    expect(graphHomeState()).toMatchObject({ erasedWith: "app", told: true });
  });

  it("reports a folder that cannot be prepared", async () => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined, { platform: "android" });
    h.api.requestGraphParent.mockRejectedValue(new Error("couldn't create /storage/emulated/0/Documents"));
    await expect(h.createNewGraph()).resolves.toEqual({ kind: "aborted" });
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "error" });
    expect(toasts().at(-1)?.message).toContain("couldn't create /storage/emulated/0/Documents");
  });
});

describe("a graph inside the app on Android", () => {
  const OLD = "/data/user/0/page.tine.app/notes";
  const DOCUMENTS = "/storage/emulated/0/Documents";
  const NEW = `${DOCUMENTS}/notes`;
  const at = (root: string): LoadGraphResult => ({ kind: "loaded", meta: { ...META, root, display_root: root }, binding_generation: 1 });
  const settle = async () => { for (let i = 0; i < 40; i++) await Promise.resolve(); };
  async function opened(home: { in_app_storage?: boolean; removed_with_app?: boolean } = { in_app_storage: true }) {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined,
      { platform: "android", pickerResult: { status: "picked", path: `${DOCUMENTS}/` } });
    Object.assign(h.api, { readCssFile: async () => ({ text: "", revision: "" }) });
    h.api.loadGraph.mockResolvedValue(at(OLD));
    h.api.graphHome.mockResolvedValue({ in_app_storage: false, removed_with_app: false, old_copy: null, ...home });
    await h.loadGraphPath(OLD);
    const { render } = await import("solid-js/web");
    const { GraphHomeNotice, GraphHomeSetting } = await import("./components/GraphHome");
    const { toasts } = await import("./toasts");
    const { graphMeta } = await import("./graphSession");
    const { pref } = await import("./prefs");
    const [notice, setting] = [document.createElement("div"), document.createElement("div")];
    document.body.append(notice, setting);
    const disposers = [render(() => <GraphHomeNotice />, notice), render(() => <GraphHomeSetting />, setting)];
    onTestFinished(() => disposers.forEach(dispose => dispose()));
    await settle();
    const press = async (host: Element, label: string) => {
      const button = [...host.querySelectorAll("button")].find(b => b.textContent === label);
      if (!button) throw new Error(`no button ${label} in: ${document.body.textContent}`);
      button.click();
      await settle();
    };
    h.resetTabsToJournals.mockClear(); h.bindHost.mockClear(); h.activatePdfOwnership.mockClear();
    return { ...h, notice, setting, press, toasts, graphMeta, pref };
  }

  it("is told to the user once, with a move, and stays findable in Settings", async () => {
    const h = await opened();
    expect(h.notice.textContent).toContain("Android erases it when Tine is uninstalled");
    expect(h.notice.textContent).toContain("another app, such as Syncthing, cannot sync it");
    expect([...h.notice.querySelectorAll("button")].map(b => b.textContent)).toEqual(["Move graph…", "Not now"]);
    await h.press(h.notice, "Not now");
    expect(h.notice.textContent).toBe("");
    await h.loadGraphPath(OLD, { forceRefresh: true });
    await settle();
    expect(h.notice.textContent).toBe("");
    expect(h.setting.textContent).toContain("Android erases it when Tine is uninstalled");
    expect(h.setting.querySelector("button")?.textContent).toBe("Move graph…");
  });

  it("names a shared folder that belongs to an app as such, and says nothing about a normal one", async () => {
    const shared = await opened({ removed_with_app: true });
    expect(shared.notice.textContent).toContain("Android erases it when that app is uninstalled");
    expect(shared.notice.textContent).not.toContain("Syncthing");
    const normal = await opened({});
    expect(normal.notice.textContent).toBe("");
    expect(normal.setting.textContent).toBe("");
  });

  it("moves to the picked folder after showing the path, with typing held, and keeps the tabs", async () => {
    const h = await opened();
    let frozen = false;
    h.api.moveGraph.mockImplementation(async () => { frozen = h.isFrozen(); return { kind: "moved", graph: at(NEW) } as MoveGraphReply; });
    h.api.graphHome.mockResolvedValue({ in_app_storage: false, removed_with_app: false, old_copy: OLD });
    await h.press(h.notice, "Move graph…");
    expect(h.api.confirm).toHaveBeenCalledExactlyOnceWith(expect.stringContaining(`Move this graph to ${NEW}?`), expect.anything());
    expect(h.api.moveGraph).toHaveBeenCalledExactlyOnceWith(`${DOCUMENTS}/`, 7);
    expect(frozen).toBe(true);
    expect(h.isFrozen()).toBe(false);
    expect(h.graphMeta()?.root).toBe(NEW);
    expect(h.pref("graphPath")).toBe(NEW);
    expect(h.bindHost).toHaveBeenCalledOnce();
    expect(h.resetTabsToJournals).not.toHaveBeenCalled();
    expect(h.notice.textContent).toBe("");
    expect(h.toasts().map(toast => toast.message)).toEqual([expect.stringContaining(`The graph is now in ${NEW}`)]);
    // The old copy goes only after a second question.
    expect(h.setting.textContent).toContain(OLD);
    h.api.confirm.mockResolvedValue(false);
    await h.press(h.setting, "Delete old copy");
    expect(h.api.deleteOldGraphCopy).not.toHaveBeenCalled();
    h.api.confirm.mockResolvedValue(true);
    h.api.graphHome.mockResolvedValue({ in_app_storage: false, removed_with_app: false, old_copy: null });
    await h.press(h.setting, "Delete old copy");
    expect(h.api.confirm).toHaveBeenLastCalledWith(expect.stringContaining(OLD), expect.anything());
    expect(h.api.deleteOldGraphCopy).toHaveBeenCalledExactlyOnceWith(OLD);
    expect(h.setting.textContent).toBe("");
  });

  it("names the folder the core says the graph goes to, before and after the move", async () => {
    const h = await opened();
    h.api.loadGraph.mockResolvedValue(at("C:\\Graphs\\notes"));
    await h.loadGraphPath("C:\\Graphs\\notes");
    h.api.pickGraphFolder.mockResolvedValue({ status: "picked", path: "D:\\Backup" });
    const shown = "D:\\Backup\\notes", verbatim = `\\\\?\\${shown}`;
    h.api.moveDestination.mockResolvedValue(shown);
    h.api.moveGraph.mockResolvedValue({ kind: "moved", graph: { ...at(verbatim), meta: { ...META, root: verbatim, display_root: shown } } } as MoveGraphReply);
    await h.moveGraph();
    expect(h.api.moveDestination).toHaveBeenCalledExactlyOnceWith("D:\\Backup");
    expect(h.api.confirm).toHaveBeenCalledExactlyOnceWith(expect.stringContaining(`Move this graph to ${shown}?`), expect.anything());
    expect(h.toasts().map(toast => toast.message)).toEqual([expect.stringContaining(`The graph is now in ${shown}.`)]);
  });

  it("the notice of a move deletes nothing once another graph is open", async () => {
    const h = await opened();
    h.api.moveGraph.mockResolvedValue({ kind: "moved", graph: at(NEW) } as MoveGraphReply);
    h.api.graphHome.mockResolvedValue({ in_app_storage: false, removed_with_app: false, old_copy: OLD });
    await h.moveGraph();
    const deleteOld = h.toasts().at(-1)!.action!;
    // The graph open now was moved here too, out of another folder.
    h.api.loadGraph.mockResolvedValue(at("/storage/emulated/0/Documents/work"));
    h.api.graphHome.mockResolvedValue({ in_app_storage: false, removed_with_app: false, old_copy: "/data/user/0/page.tine.app/work" });
    await h.loadGraphPath("/storage/emulated/0/Documents/work");
    await settle();
    h.api.confirm.mockClear();
    deleteOld.run();
    await settle();
    expect(h.api.confirm).not.toHaveBeenCalled();
    expect(h.api.deleteOldGraphCopy).not.toHaveBeenCalled();
    expect(h.toasts().at(-1)?.message).toContain("Delete old copy was not saved");
  });

  it("an old copy with something newer in it stays, and the user is told", async () => {
    const h = await opened({});
    h.api.graphHome.mockResolvedValue({ in_app_storage: false, removed_with_app: false, old_copy: OLD });
    await h.loadGraphPath(OLD, { forceRefresh: true });
    await settle();
    h.api.deleteOldGraphCopy.mockResolvedValue(false);
    await h.press(h.setting, "Delete old copy");
    expect(h.toasts().at(-1)?.message).toContain(`something in ${OLD} was added or changed after the move`);
    expect(h.setting.textContent).toContain(OLD);
  });

  it("keeps the workspaces through a move and reads them again only for another graph", async () => {
    const h = await opened();
    const { clearWorkspaces } = await import("./workspaces");
    vi.mocked(clearWorkspaces).mockClear();
    h.api.moveGraph.mockResolvedValue({ kind: "moved", graph: at(NEW) } as MoveGraphReply);
    await h.moveGraph();
    expect(h.graphMeta()?.root).toBe(NEW);
    expect(clearWorkspaces).not.toHaveBeenCalled();
    h.api.loadGraph.mockResolvedValue(at("/storage/emulated/0/Documents/work"));
    await h.loadGraphPath("/storage/emulated/0/Documents/work");
    expect(clearWorkspaces).toHaveBeenCalledOnce();
  });

  it("does nothing when the path is not confirmed, or Android would erase that folder too", async () => {
    const h = await opened();
    h.api.confirm.mockResolvedValue(false);
    await h.moveGraph();
    h.api.pickGraphFolder.mockResolvedValue({ status: "picked", path: "/storage/emulated/0/Android/media/x", removed_with_app: true });
    await h.moveGraph();
    expect(h.toasts().at(-1)?.message).toMatch(/^Nothing was moved. Android deletes that folder/);
    expect(h.api.moveGraph).not.toHaveBeenCalled();
    expect(h.graphMeta()?.root).toBe(OLD);
  });

  it("names the pages whose text is not saved and moves nothing", async () => {
    const h = await opened();
    h.flushAll.mockResolvedValue({ kind: "stuck", files: ["pages/a.md", "pages/b.md"] });
    await h.moveGraph();
    expect(h.toasts().at(-1)?.message).toBe("The graph was not moved: changes to these pages aren't saved: pages/a.md, pages/b.md.");
    expect(h.api.moveGraph).not.toHaveBeenCalled();
    expect(h.isFrozen()).toBe(false);
  });

  it.each([
    [{ reason: "unsaved", pages: ["pages/c.md"] }, "aren't saved: pages/c.md"],
    [{ reason: "unsaved", pages: [] }, "some changes aren't saved yet"],
    [{ reason: "occupied", path: NEW }, `${NEW} already exists`],
    [{ reason: "not-a-file", path: "assets/link" }, "assets/link is a link"],
    [{ reason: "same-name", path: "pages/A.md" }, "can't hold pages/A.md"],
    [{ reason: "disk-full" }, "isn't enough free space"],
    [{ reason: "not-opened", path: NEW, error: "why" }, `stays at ${NEW} (why)`],
    [{ reason: "failed", error: "why" }, "The graph was not moved. (why)"],
  ] as const)("a refused move leaves the graph open and says why: %j", async (refusal, text) => {
    const h = await opened();
    h.api.moveGraph.mockResolvedValue({ kind: "refused", refusal: structuredClone(refusal) as never, reloaded: true });
    await h.moveGraph();
    expect(h.toasts().map(toast => toast.message)).toEqual([expect.stringContaining(text)]);
    expect(h.graphMeta()?.root).toBe(OLD);
    expect(h.bindHost, "the restarted page host is bound again").toHaveBeenCalledOnce();
    expect(h.activatePdfOwnership).toHaveBeenLastCalledWith(OLD);
    expect(h.isFrozen()).toBe(false);
  });

  it("holds all input and says what to do when neither folder can be opened", async () => {
    const h = await opened();
    h.api.moveGraph.mockResolvedValue({ kind: "refused", refusal: { reason: "halted", error: "disk full" }, reloaded: false });
    await h.moveGraph();
    expect(h.isFrozen(), "nothing typed now could be saved").toBe(true);
    expect(h.bindHost).not.toHaveBeenCalled();
    const why = toastLabel(h.setGraphStopped.mock.calls.at(-1)![0]);
    expect(why).toContain("you can't type until Tine starts again");
    expect(why).toContain("close Tine and open it again. (disk full)");
  });

  it("names what is left of an interrupted deletion as incomplete, and deletes it only on another press", async () => {
    const h = await opened({});
    const LEFT = "/data/user/0/page.tine.app/.tine-moving-1";
    h.api.graphHome.mockResolvedValue({ in_app_storage: false, removed_with_app: false, old_copy: null, left: LEFT });
    await h.loadGraphPath(OLD, { forceRefresh: true });
    await settle();
    expect(h.setting.textContent).toContain(`What is left of it is at ${LEFT}. Files are missing there`);
    expect(h.api.deleteOldGraphCopy).not.toHaveBeenCalled();
    h.api.deleteOldGraphCopy.mockResolvedValue(false);
    await h.press(h.setting, "Delete old copy");
    expect(h.api.deleteOldGraphCopy).toHaveBeenCalledExactlyOnceWith(LEFT);
    expect(h.toasts().at(-1)?.message).toContain(`What is left at ${LEFT} was not deleted`);
    expect(h.setting.textContent).toContain(LEFT);
  });

  it("a move that fails outright leaves the graph open and says so", async () => {
    const h = await opened();
    h.api.moveGraph.mockRejectedValue(new Error("ipc"));
    await h.moveGraph();
    expect(h.toasts().at(-1)?.message).toContain("ipc");
    expect(h.graphMeta()?.root).toBe(OLD);
    expect(h.activatePdfOwnership).toHaveBeenLastCalledWith(OLD);
    expect(h.isFrozen()).toBe(false);
  });
});

describe("GH #630 Android picker outcomes", () => {
  it("names the Storage permission where All files access does not exist", async () => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined,
      { platform: "android", pickerResult: { status: "permission-needed", path: null, ordinary_permission: true } });
    await h.switchGraph();
    await h.chooseNewGraphParent();
    const { toasts } = await import("./toasts");
    expect(toasts()).toHaveLength(2);
    for (const toast of toasts()) {
      expect(toast.message).toContain("Storage permission");
      expect(toast.message).not.toContain("All files access");
    }
  });

  it("explains the local-folder requirement for an unresolved provider", async () => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined, { platform: "android" });
    // Native transport passes status through the existing Rust DTO unchanged.
    h.api.pickGraphFolder.mockResolvedValue({ status: "local-folder-required", path: null });
    await expect(h.switchGraph()).resolves.toEqual({ kind: "aborted" });
    const { toasts } = await import("./toasts");
    const toast = toasts().at(-1)!;
    expect(toast).toMatchObject({ kind: "error", sticky: true });
    expect(toast.message).toContain("device's own storage");
    expect(toast.message).toContain("sync-to-local-folder");
    expect(toast.message).toContain("pick that local folder");
    expect(toast.message).not.toContain("content://");
    expect(h.api.loadGraph).not.toHaveBeenCalled();
  });

  it("keeps cancellation silent", async () => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined, { platform: "android" });
    await h.switchGraph();
    const { toasts } = await import("./toasts");
    expect(toasts()).toEqual([]);
  });

  it.each(["permission-needed", "permission-requested"] as const)("keeps %s guidance distinct", async (status) => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined,
      { platform: "android", pickerResult: { status, path: null } });
    await h.switchGraph();
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "info", message: 'Grant "All files access" for Tine, then tap Open again.' });
  });

  it.each(["Permission denied", "Local I/O error"])("keeps ordinary errors distinct: %s", async (reason) => {
    const h = await loadHarness(null, undefined, true, false, undefined, undefined, { platform: "android" });
    h.api.pickGraphFolder.mockRejectedValue(new Error(reason));
    await h.switchGraph();
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)?.message).toBe(`Couldn't open the Android folder picker. (Error: ${reason})`);
  });
});

describe("default journal template graph bind", () => {
  it("retains collapsed flags and raw properties through the journal template save door", async () => {
    const { loadGraphPath, ensureJournalTemplateForDay, api, createPage } = await loadHarness(null);
    await loadGraphPath(META.root);
    api.listTemplates.mockResolvedValue([{ name: "Daily", page: "Templates", kind: "page", blocks: [{
      id: "template", raw: "Folded\ncollapsed:: true", collapsed: true,
      children: [{ id: "nested", raw: "Nested\ncollapsed:: true", collapsed: true, children: [] }],
    }] }]);
    expect(await ensureJournalTemplateForDay(new Date())).toBe("ready");
    const saved = createPage.mock.calls.at(-1)![1].blocks[0];
    expect(saved.collapsed).toBe(true);
    expect(saved.children[0].collapsed).toBe(true);
    expect(saved.raw).toBe("Folded\ncollapsed:: true");
    expect(saved.id).toBe("");
  });
  // BqbeQ: an empty today asks for the one configured template by name (which
  // the backend answers from the graph's files before the graph-wide parse)
  // instead of the whole template inventory.
  it("asks for the configured template by name for an empty today", async () => {
    const { loadGraphPath, ensureJournalTemplateForDay, api, createPage } = await loadHarness(null);
    await loadGraphPath(META.root);
    api.listTemplates.mockClear();
    api.resolvePage.mockClear();
    createPage.mockClear();
    expect(await ensureJournalTemplateForDay(new Date())).toBe("ready");
    expect(api.listTemplates.mock.calls).toEqual([["Daily"]]);
    expect(api.journalDay).toHaveBeenCalledWith(templateDay);
    expect(api.resolvePage).not.toHaveBeenCalled();
    expect(createPage).toHaveBeenCalledTimes(1);
    expect(createPage.mock.calls[0][2]).toMatchObject({ baseRev: null });
  });
  // Master 5bb8ce020 (GH #266): graph open does not await the optional
  // default-journal template (a day read + listTemplates that can wait for the
  // whole-graph parse). The visible Journals surface owns materialization and
  // awaits it before its first feed read (Page.tsx), preserving #73.
  it("opens the graph without awaiting the default-journal template's page read", async () => {
    const { loadGraphPath, api, createPage } = await loadHarness(null);
    api.journalDay.mockImplementation(() => new Promise(() => {}));
    const outcome = await Promise.race([
      loadGraphPath(META.root),
      new Promise<"blocked">((resolve) => setTimeout(() => resolve("blocked"), 200)),
    ]);
    expect(outcome).toMatchObject({ kind: "loaded" });
    expect(api.journalDay).not.toHaveBeenCalled();
    expect(createPage).not.toHaveBeenCalled();
  });

  it("shares one template write across simultaneous feed refreshes", async () => {
    const { loadGraphPath, ensureJournalTemplateForDay, api, createPage } = await loadHarness(null);
    await loadGraphPath(META.root);
    createPage.mockClear();
    let finishRead!: (value: JournalDayAnswer) => void;
    api.journalDay.mockImplementation(() => new Promise((resolve) => { finishRead = resolve; }));
    const first = ensureJournalTemplateForDay(new Date());
    const second = ensureJournalTemplateForDay(new Date());
    await vi.waitFor(() => expect(api.journalDay).toHaveBeenCalledTimes(1));
    finishRead(templateJournal(null));
    expect(await Promise.all([first, second])).toEqual(["ready", "ready"]);
    expect(api.journalDay).toHaveBeenCalledTimes(1); // graph bind reads none; one shared refresh
    expect(createPage).toHaveBeenCalledTimes(1);
  });
  describe.each(["existing journal", "creation proposal"] as const)("%s", (destination) => {
    it.each([
      ["before the template read", 0, 0, 0],
      ["during the template read", 0, 1, 0],
      ["during the day read", 1, 1, 0],
      ["during variable preparation", 1, 1, 1],
      ["during variable expansion", 1, 1, 1],
    ] as const)("template_across_midnight %s", async (phase, dayReads, templateReads, preparations) => {
      const existing = destination === "existing journal"
        ? { ...templateJournal(null).page!, rev: "rev-1" }
        : null;
      const harness = await loadHarness(existing);
      const { api, loadGraphPath, ensureJournalTemplateForDay, createPage, prepareTemplateVars, applyTemplateVars } = harness;
      await loadGraphPath(META.root);
      const calendar = await vi.importActual<typeof import("./journal")>("./journal");
      harness.localDayKey.mockImplementation(calendar.localDayKey);

      const beforeMidnight = new Date(2026, 6, 10, 23, 59, 59);
      const midnight = new Date(2026, 6, 11);
      const rollOver = () => vi.setSystemTime(midnight);
      vi.useFakeTimers({ toFake: ["Date"] });
      try {
        vi.setSystemTime(beforeMidnight);
        const [template] = await api.listTemplates();
        api.listTemplates.mockClear();
        if (phase === "before the template read") rollOver();
        if (phase === "during the template read") api.listTemplates.mockImplementationOnce(async () => {
          rollOver();
          return [template];
        });
        if (phase === "during the day read") api.journalDay.mockImplementationOnce(async () => {
          rollOver();
          return templateJournal(existing);
        });
        if (phase === "during variable preparation") prepareTemplateVars.mockImplementationOnce(async () => {
          rollOver();
        });
        if (phase === "during variable expansion") applyTemplateVars.mockImplementationOnce(raw => {
          rollOver();
          return raw;
        });

        const result = await ensureJournalTemplateForDay(beforeMidnight);
        expect(createPage).not.toHaveBeenCalled();
        expect(result).toBe("stale");
        expect(api.journalDay.mock.calls).toEqual(dayReads ? [[templateDay]] : []);
        expect(api.listTemplates).toHaveBeenCalledTimes(templateReads);
        expect(prepareTemplateVars).toHaveBeenCalledTimes(preparations);
      } finally {
        vi.useRealTimers();
      }
    });
  });
  // OG-C5 L12-S1: opening Journals must never replace text the user wrote with the
  // template. `memo:: keep` is ordinary prose in an Org heading, and a root `id::`
  // is a block identity other pages may reference; neither is an empty journal.
  for (const [name, format, raw] of [
    ["Org heading prose that looks like a Markdown property", "org", "memo:: keep this sentence"],
    ["a Markdown root carrying only a block id", "md", "id:: 6679f1c2-0000-4000-8000-000000000001"],
    ["a property-shaped line nested under an empty root", "md", ""],
  ] as const) {
    it(`keeps today's journal when it holds ${name}`, async () => {
      const children = raw === "" ? [{ id: "c", raw: "note:: keep me", collapsed: false, children: [] }] : [];
      const existing = {
        id: `journals/2026_07_10.${format === "org" ? "org" : "md"}`, rev: "rev-1", name: "Jul 10th, 2026", kind: "journal",
        title: "Jul 10th, 2026", pre_block: null, format,
        blocks: [{ id: "b", raw, collapsed: false, children }],
      } as unknown as PageRead;
      const { loadGraphPath, ensureJournalTemplateForDay, createPage } = await loadHarness(existing);
      await loadGraphPath(META.root);
      createPage.mockClear();
      expect(await ensureJournalTemplateForDay(new Date())).toBe("ready");
      expect(createPage).not.toHaveBeenCalled();
    });
  }
  it("still fills an existing journal whose blocks hold only whitespace", async () => {
    const existing = {
      id: "journals/2026_07_10.md", rev: "rev-1", name: "Jul 10th, 2026", kind: "journal",
      title: "Jul 10th, 2026", pre_block: "title:: Jul 10th, 2026", format: "md",
      blocks: [{ id: "b", raw: "  \n", collapsed: false, children: [{ id: "c", raw: "", collapsed: false, children: [] }] }],
    } as unknown as PageRead;
    const { loadGraphPath, ensureJournalTemplateForDay, createPage } = await loadHarness(existing);
    await loadGraphPath(META.root);
    createPage.mockClear();
    expect(await ensureJournalTemplateForDay(new Date())).toBe("ready");
    expect(createPage).toHaveBeenCalledTimes(1);
    const [, page, options] = createPage.mock.calls[0];
    expect(page).toMatchObject({ pre_block: "title:: Jul 10th, 2026" });
    expect(options).toMatchObject({ baseRev: "rev-1" });
  });
  it("returns a typed template read failure for the feed to surface and retry", async () => {
    const { loadGraphPath, ensureJournalTemplateForDay, api } = await loadHarness(null);
    await loadGraphPath(META.root);
    api.journalDay.mockRejectedValueOnce(new Error("template read denied"));
    const result = await ensureJournalTemplateForDay(new Date());
    expect(result).toMatchObject({ kind: "error", error: expect.any(Error) });
    if (typeof result !== "string") expect(String(result.error)).toContain("template read denied");
  });
  it("MX: freezes all input from before the last flush until the old working set is reset (STEP3 §6 step 1)", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.flushAll.mockClear();
    const frozenAt: string[] = [];
    harness.flushAll.mockImplementation(async () => { frozenAt.push(`flush:${harness.isFrozen()}`); return true; });
    harness.api.loadGraph.mockImplementationOnce(async () => {
      // An edit attempted while load_graph runs meets the frozen store gate.
      frozenAt.push(`load:${harness.isFrozen()}`);
      return { kind: "loaded" as const, meta: { ...META, root: "/tmp/next-graph" }, binding_generation: 2 };
    });
    await expect(harness.loadGraphPath("/tmp/next-graph")).resolves.toMatchObject({ kind: "loaded", root: "/tmp/next-graph" });
    expect(frozenAt).toEqual(["flush:false", "flush:true", "load:true"]);
    expect(harness.resetFrozen).toEqual([false, true]); // the first open had no old graph
    expect(harness.isFrozen()).toBe(false); // the new graph takes input
  });
  it("MX: an aborted switch lifts the freeze and keeps the old graph's input", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.flushAll.mockResolvedValueOnce(true).mockResolvedValueOnce(false);
    await expect(harness.loadGraphPath("/tmp/next-graph")).resolves.toEqual({ kind: "aborted" });
    expect(harness.tryFreezeGraphRewrite).toHaveBeenCalledTimes(1);
    expect(harness.isFrozen()).toBe(false);
    expect(harness.resetStore).toHaveBeenCalledTimes(1); // only the first open's
  });
  it("binds again to the graph it still has when another one does not open", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.bindHost.mockClear();
    const frozenAt: boolean[] = [];
    harness.bindHost.mockImplementationOnce(async () => { frozenAt.push(harness.isFrozen()); });
    harness.api.loadGraph.mockRejectedValueOnce(new Error("unsafe graph layout"));
    await expect(harness.loadGraphPath("/tmp/graph/inside")).rejects.toThrow("unsafe graph layout");
    expect(frozenAt).toEqual([true]); // its page host was held: bound before typing goes on
    expect(harness.isFrozen()).toBe(false);
    const { graphMeta } = await import("./graphSession");
    expect(graphMeta()?.root).toBe(META.root);
  });
  it("MX: does not switch while a rename holds the input freeze", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    const rename = harness.tryFreezeGraphRewrite()!;
    await expect(harness.loadGraphPath("/tmp/next-graph")).resolves.toEqual({ kind: "aborted" });
    expect(harness.api.loadGraph).toHaveBeenCalledOnce();
    expect(harness.isFrozen()).toBe(true); // still the rename's
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "error", message: expect.stringContaining("rename") });
    rename();
  });
  it("still switches graph when the current session cannot be saved", async () => {
    const { loadGraphPath, api } = await loadHarness(null);
    await loadGraphPath(META.root);
    const { flushSession } = await import("./navigation/router");
    vi.mocked(flushSession).mockRejectedValueOnce(new Error("session disk full"));
    expect(await loadGraphPath("/tmp/another-graph")).not.toEqual({ kind: "aborted" });
    expect(api.loadGraph).toHaveBeenCalledTimes(2);
  });
  it("releases a graph transition invalidated during blur", async () => {
    const { loadGraphPath, api } = await loadHarness(null);
    const { invalidateBinding } = await import("./binding");
    const { setGraphTransitioning } = await import("./graphSession");
    const pending = loadGraphPath(META.root);
    invalidateBinding();
    expect(await pending).toEqual({ kind: "aborted" });
    expect(setGraphTransitioning).toHaveBeenLastCalledWith(false);
    expect(api.loadGraph).not.toHaveBeenCalled();
  });
  it("does not open an old folder-picker choice after a newer graph binding", async () => {
    const { switchGraph, api } = await loadHarness(null);
    let finish!: (path: string) => void;
    api.pickFolder.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const pending = switchGraph();
    await vi.waitFor(() => expect(api.pickFolder).toHaveBeenCalled());
    const { invalidateBinding } = await import("./binding");
    invalidateBinding();
    finish("/tmp/old-choice");
    await pending;
    expect(api.loadGraph).not.toHaveBeenCalled();
  });

  it("clears the previous graph's expanded audio player on rebind", async () => {
    const { loadGraphPath } = await loadHarness(null);
    const { setAudioPlayer } = await import("./ui");
    await loadGraphPath(META.root);
    expect(setAudioPlayer).toHaveBeenCalledWith(null);
  });

  it("does not inject CSS from a graph whose read completes after rebinding", async () => {
    const { loadGraphPath, api } = await loadHarness(null);
    let finish!: (css: string) => void;
    api.readCustomCss.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    await loadGraphPath(META.root);
    await vi.waitFor(() => expect(api.readCustomCss).toHaveBeenCalledOnce());
    const { invalidateBinding } = await import("./binding");
    invalidateBinding();
    finish("body { color: red; }");
    await Promise.resolve();
    await Promise.resolve();
    expect(document.head.querySelector("#test-css")?.textContent ?? "").not.toContain("red");
  });

  it("drops template insertion when its page read lands after a graph switch (I-20)", async () => {
    const { loadGraphPath, ensureJournalTemplateForDay, api, createPage } = await loadHarness(null);
    let finish!: (answer: JournalDayAnswer) => void;
    api.journalDay.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    await loadGraphPath(META.root);
    const materializing = ensureJournalTemplateForDay(new Date());
    await vi.waitFor(() => expect(api.journalDay).toHaveBeenCalled());
    const { invalidateBinding } = await import("./binding");
    invalidateBinding();
    finish(templateJournal(null));
    await materializing;
    expect(createPage).not.toHaveBeenCalled();
  });

  it("drops demo seed and Welcome navigation when its page read lands after a graph switch (I-20)", async () => {
    const { createNewGraph, api, openPageTarget, createPage } = await loadHarness(null);
    let finish!: (answer: JournalDayAnswer) => void;
    // Graph open no longer reads today's journal (master 5bb8ce020), so the
    // demo seed's page read is the first one.
    api.journalDay.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const creating = createNewGraph();
    await vi.waitFor(() => expect(api.journalDay).toHaveBeenCalledTimes(1));
    const before = createPage.mock.calls.length;
    const { invalidateBinding } = await import("./binding");
    invalidateBinding();
    finish(templateJournal(null));
    await creating;
    expect(createPage).toHaveBeenCalledTimes(before);
    expect(openPageTarget).not.toHaveBeenCalled();
  });

  // Ported from "loads real page identities once and lets them win colliding
  // aliases" (with "refreshes real-page precedence after a same-session page
  // creation", "folds NFD alias keys…" and "discards an older same-epoch
  // page-inventory response"): the name answering and its refresh moved to
  // pageIndex.ts and are pinned in pageIndex.test.ts. graph.ts keeps only the
  // reset on bind, before the epoch bump that refetches, and waits for no warm
  // cache (page_inventory waits for the load itself).
  it("resets the page index on bind before the epoch bump, with no warm-cache gate", async () => {
    const { loadGraphPath, events, resetPageIndex, resetAt } = await loadHarness(null, undefined, true, true);

    await loadGraphPath(META.root);
    expect(resetPageIndex).toHaveBeenCalledTimes(1);
    expect(resetAt[0]).toBe(events.indexOf("bump-epoch"));
  });

  it("resets the page index after a rename, before the inventory bump", async () => {
    const { refreshAfterRename, events, resetPageIndex, resetAt } = await loadHarness(null);

    refreshAfterRename((page) => page.name === "Old" ? fromRow({ name: "New", pageKind: page.pageKind }) : null);
    expect(resetPageIndex).toHaveBeenCalledTimes(1);
    expect(resetAt).toEqual([0]);
    // D-20261102-PERF row 3: no display-epoch bump, which reran every mounted
    // reader; the rename's precise publication summary refreshes the rest.
    expect(events).toEqual(["bump-inventory"]);
  });

  it("invalidates stale loads on bind; the visible-journal request materializes the template", async () => {
    const { loadGraphPath, ensureJournalTemplateForDay, events } = await loadHarness(null);

    await loadGraphPath(META.root);
    expect(events).toEqual([`activate-pdf:${META.root}`, "bump-epoch"]);
    await ensureJournalTemplateForDay(new Date());

    expect(events).toEqual([
      `activate-pdf:${META.root}`,
      "bump-epoch",
      "save-template",
    ]);
  });

  it("routes default-journal template blocks through the shared variable expander", async () => {
    const { loadGraphPath, ensureJournalTemplateForDay, api, applyTemplateVars, prepareTemplateVars, createPage } = await loadHarness(null);

    await loadGraphPath(META.root);
    await ensureJournalTemplateForDay(new Date());

    expect(prepareTemplateVars).toHaveBeenCalledOnce();
    expect(applyTemplateVars).toHaveBeenCalledWith("Template body", "Jul 10th, 2026");
    // The day owner proposes a path and the host creates it over a vacant revision.
    expect(api.journalDay).toHaveBeenCalledWith(templateDay);
    expect(createPage).toHaveBeenCalledWith(
      "Jul 10th, 2026",
      expect.objectContaining({ id: templatePath, blocks: [expect.objectContaining({ raw: "Template body" })] }),
      expect.objectContaining({ baseRev: null }),
    );
  });

  it("uses an empty journal's revision as the conflict baseline", async () => {
    const existing: PageRead = {
      name: "Jul 10th, 2026",
      kind: "journal",
      title: "Jul 10th, 2026",
      pre_block: null,
      blocks: [{ id: "empty", raw: "", collapsed: false, children: [] }],
      rev: "empty-journal-rev",
      id: "journals/Jul 10th, 2026.org",
    };
    const { loadGraphPath, ensureJournalTemplateForDay, api, createPage } = await loadHarness(existing);

    await loadGraphPath(META.root);
    await ensureJournalTemplateForDay(new Date());

    // A replacement over the empty journal's revision (its file is the one the
    // name already reached); no name lookup.
    expect(createPage).toHaveBeenCalledWith("Jul 10th, 2026", expect.any(Object), expect.objectContaining({ baseRev: "empty-journal-rev" }));
    expect(api.resolvePage).not.toHaveBeenCalled();
  });

  it("keeps a journal whose only real content is in a descendant block", async () => {
    const existing: PageRead = {
      name: "Jul 10th, 2026", kind: "journal", title: "Jul 10th, 2026", pre_block: null,
      blocks: [{ id: "parent", raw: "", collapsed: false,
        children: [{ id: "child", raw: "A real note", collapsed: false, children: [] }] }],
      rev: "existing-rev", id: "journals/2026_07_10.md",
    };
    const { loadGraphPath, ensureJournalTemplateForDay, createPage } = await loadHarness(existing);
    await loadGraphPath(META.root);
    await ensureJournalTemplateForDay(new Date());
    expect(createPage).not.toHaveBeenCalled();
  });

  it("writes at the admitted day path while leaving an alias owner alone (B15b)", async () => {
    const { loadGraphPath, ensureJournalTemplateForDay, api, createPage } = await loadHarness(null);
    api.resolvePage.mockResolvedValue({ kind: "alias", owners: ["pages/Owner.md"] } as never);

    await loadGraphPath(META.root);
    await ensureJournalTemplateForDay(new Date());

    expect(api.resolvePage).not.toHaveBeenCalled();
    expect(createPage).toHaveBeenCalledWith("Jul 10th, 2026", expect.objectContaining({ id: templatePath }), expect.objectContaining({ baseRev: null }));
  });
});

describe("external assets trust", () => {
  const external = {
    graph_root: META.root,
    external_assets_path: "/mnt/media/tine-assets",
    approved: false,
  };

  it("approves the exact resolved target before loading the graph", async () => {
    const { loadGraphPath, api } = await loadHarness(null, external, true);

    await loadGraphPath(META.root);

    expect(api.confirm).toHaveBeenCalledWith(
      expect.stringContaining("/mnt/media/tine-assets"),
      { title: "Allow external assets directory?", okLabel: "Allow and open", cancelLabel: "Don't allow" }
    );
    expect(api.approveExternalAssets).toHaveBeenCalledWith(
      META.root,
      "/mnt/media/tine-assets"
    );
    expect(api.approveExternalAssets.mock.invocationCallOrder[0]).toBeLessThan(
      api.loadGraph.mock.invocationCallOrder[0]
    );
  });

  it("does not bind a graph when external assets access is declined", async () => {
    const { loadGraphPath, api } = await loadHarness(null, external, false);

    await expect(loadGraphPath(META.root)).resolves.toEqual({ kind: "aborted" });

    expect(api.approveExternalAssets).not.toHaveBeenCalled();
    expect(api.loadGraph).not.toHaveBeenCalled();
  });
});

describe("PDF graph ownership", () => {
  it("drains and retires the old PDF owner before binding another graph", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.events.length = 0;
    const nextMeta = { ...META, root: "/tmp/other-graph" };
    harness.api.loadGraph.mockImplementationOnce(async () => {
      harness.events.push("load-next");
      return { kind: "loaded" as const, meta: nextMeta, binding_generation: 2 };
    });

    await harness.loadGraphPath(nextMeta.root);

    expect(harness.events).toEqual(expect.arrayContaining([
      "drain-pdf", "retire-pdf", "load-next", "reset-tabs",
    ]));
    expectOrderedIn(harness.events, "drain-pdf", "retire-pdf", "load-next", "reset-tabs");
    expect(harness.activatePdfOwnership).toHaveBeenLastCalledWith(nextMeta.root);
  });

  it("keeps the old graph bound and viewer live when PDF drain fails", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.events.length = 0;
    harness.drainPdfWork.mockResolvedValueOnce(false);

    await expect(harness.loadGraphPath("/tmp/other-graph")).resolves.toEqual({ kind: "aborted" });

    expect(harness.drainPdfWork).toHaveBeenCalledOnce();
    expect(harness.events).toEqual([]);
    expect(harness.retirePdfOwnership).not.toHaveBeenCalled();
    expect(harness.resetTabsToJournals).not.toHaveBeenCalled();
    expect(harness.api.loadGraph).toHaveBeenCalledOnce();
  });

  it("keeps the workspace windows when the switch aborts at the PDF drain or the access prompt (review F11)", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.drainPdfWork.mockResolvedValueOnce(false);
    await expect(harness.loadGraphPath("/tmp/other-graph")).resolves.toEqual({ kind: "aborted" });
    harness.api.inspectGraphAccess.mockResolvedValueOnce({ graph_root: "/tmp/other-graph", external_assets_path: "/mnt/x", approved: false, same_graph: false });
    harness.api.confirm.mockResolvedValueOnce(false);
    await expect(harness.loadGraphPath("/tmp/other-graph")).resolves.toEqual({ kind: "aborted" });
    expect(harness.closeAllWorkspaceWindows).not.toHaveBeenCalled();
    // A switch that goes through closes them, after the drain and before binding.
    harness.events.length = 0;
    harness.api.loadGraph.mockImplementationOnce(async () => {
      harness.events.push("load-next");
      return { kind: "loaded" as const, meta: { ...META, root: "/tmp/other-graph" }, binding_generation: 2 };
    });
    await harness.loadGraphPath("/tmp/other-graph");
    expect(harness.closeAllWorkspaceWindows).toHaveBeenCalledWith("graph-switch");
    expectOrderedIn(harness.events, "drain-pdf", "close-windows", "load-next");
  });

  it("publishes a fresh PDF generation for a same-root force refresh", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.events.length = 0;
    (harness.api.loadGraph as any).mockImplementationOnce(async () => {
      harness.events.push("load-refresh");
      return { kind: "already_current" as const, meta: META, binding_generation: 1,
        config_problem: null, draft_status: null, published_rev: null };
    });

    await harness.loadGraphPath(META.root, { forceRefresh: true });

    expect(harness.events.slice(0, 4)).toEqual([
      "drain-pdf",
      "retire-pdf",
      "load-refresh",
      `activate-pdf:${META.root}`,
    ]);
    expect(harness.resetTabsToJournals).not.toHaveBeenCalled();
    expect(harness.activatePdfOwnership).toHaveBeenCalledTimes(2);
  });
});

describe("an edit typed while a graph switch is in flight (og A, 20B open item 5)", () => {
  // The first flush runs before the session save, the access prompt and the
  // PDF drain; an edit that lands during those awaits used to reach resetStore
  // unsaved and was discarded with the old graph's working set.
  it("flushes again as the last step before binding another graph", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.flushAll.mockClear();
    harness.drainPdfWork.mockClear();
    harness.api.loadGraph.mockClear();
    const next = { ...META, root: "/tmp/other-graph" };
    harness.api.loadGraph.mockResolvedValueOnce({ kind: "loaded" as const, meta: next, binding_generation: 2 });
    await harness.loadGraphPath(next.root);
    const flushes = harness.flushAll.mock.invocationCallOrder;
    expect(flushes.length).toBe(2);
    expect(flushes[1]).toBeGreaterThan(harness.drainPdfWork.mock.invocationCallOrder[0]);
    expect(flushes[1]).toBeLessThan(harness.api.loadGraph.mock.invocationCallOrder[0]);
  });

  it("keeps the old graph (and its PDF owner) when that late edit cannot be saved", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.events.length = 0;
    harness.flushAll.mockResolvedValueOnce(true).mockResolvedValueOnce(false);
    await expect(harness.loadGraphPath("/tmp/other-graph")).resolves.toEqual({ kind: "aborted" });
    expect(harness.api.loadGraph).toHaveBeenCalledOnce();
    expect(harness.resetTabsToJournals).not.toHaveBeenCalled();
    expect(harness.activatePdfOwnership).toHaveBeenLastCalledWith(META.root);
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "error", message: expect.stringContaining("couldn't be saved") });
  });
});

// tine#1041: a refused switch says what it refused for. Pages the host would
// not publish are named by the files the host gave (three, then a count), with
// no action on the notice; every other reason keeps the fixed text.
describe("a refused graph switch names its pages (tine#1041)", () => {
  const stuck = (...files: string[]): Unsettled => ({ kind: "stuck", files });
  async function refusedSwitch(check: "first" | "late", reason: Unsettled) {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    if (check === "first") harness.flushAll.mockResolvedValueOnce(reason);
    else harness.flushAll.mockResolvedValueOnce(true).mockResolvedValueOnce(reason);
    await expect(harness.loadGraphPath("/tmp/other-graph")).resolves.toEqual({ kind: "aborted" });
    expect(harness.api.loadGraph).toHaveBeenCalledOnce();
    const { toasts } = await import("./toasts");
    return { toast: toasts().at(-1)! };
  }

  it.each(["first", "late"] as const)("the %s switch check names a stuck page, with no action", async (check) => {
    const { toast } = await refusedSwitch(check, stuck("pages/Repro 964.md"));
    expect(toast).toMatchObject({ kind: "error", message: expect.stringContaining("pages/Repro 964.md") });
    expect(toast.message).not.toContain("resolve conflicts");
    expect(toast.action).toBeUndefined();
  });

  it("names only the refused files, three of them and a count", async () => {
    const { toast } = await refusedSwitch("first", stuck("pages/Z.md", "pages/Y.md", "journals/2026_11_25.md", "pages/W.md"));
    expect(toast.message).toContain("pages/Z.md, pages/Y.md, journals/2026_11_25.md, and 1 more");
    expect(toast.message).not.toContain("pages/W.md");
    expect(toast.action).toBeUndefined();
  });

  // Which file a page key stands for is the host's answer: the notice shows
  // what it was given and reads nothing out of it.
  it("shows the host's file names as given", async () => {
    const { toast } = await refusedSwitch("first", stuck("pages/b.md", "pages/a b\u00001.md"));
    expect(toast.message).toContain("pages/b.md, pages/a b\u00001.md");
    expect(toast.action).toBeUndefined();
  });

  it("the same refusal again is the same notice with a count, as before", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    harness.flushAll.mockResolvedValue(stuck("pages/a.md"));
    await harness.loadGraphPath("/tmp/other-graph");
    await harness.loadGraphPath("/tmp/other-graph");
    const { toasts } = await import("./toasts");
    const named = toasts().filter((toast) => toast.message.includes("pages/a.md"));
    expect(named).toHaveLength(1);
    expect(named[0].count).toBe(2);
  });

  // Step 2: a switch to another graph asks both barriers for a departure, so a
  // page no window has worked on, kept by its exact draft, does not hold it. Opening
  // the first graph and refreshing the same graph ask for full publication.
  // The first barrier runs before Rust has said which graph the target is: any
  // open may leave. The last one asks for full publication on the same graph.
  it("asks for a departure at the last barrier only when the target is another graph", async () => {
    const harness = await loadHarness(null);
    await harness.loadGraphPath(META.root);
    expect(harness.flushAll.mock.calls).toEqual([[false]]);
    harness.flushAll.mockClear();
    await harness.loadGraphPath(META.root, { forceRefresh: true });
    expect(harness.flushAll.mock.calls).toEqual([[true], [false]]);
    harness.flushAll.mockClear();
    await harness.loadGraphPath("/tmp/other-graph");
    expect(harness.flushAll.mock.calls).toEqual([[true], [true]]);
  });

  // An old iOS container spelling of the open graph is a different string, so
  // the first barrier takes it for a departure; after the rebase it is the
  // same graph, and the last barrier asks for full publication.
  it("an iOS path rebased onto the open graph ends with the full barrier", async () => {
    const stale = "/var/mobile/Containers/Data/Application/OLD/Documents/template-graph";
    const harness = await loadHarness(null, undefined, true, true, undefined, undefined, { platform: "ios" });
    await harness.loadGraphPath(META.root);
    harness.api.prepareGraphFolder.mockResolvedValue({ status: "ready", location: "local", path: META.root });
    harness.flushAll.mockClear();
    harness.flushAll.mockResolvedValueOnce(true).mockResolvedValueOnce(stuck("pages/a.md"));
    await expect(harness.loadGraphPath(stale)).resolves.toEqual({ kind: "aborted" });
    expect(harness.flushAll.mock.calls).toEqual([[true], [false]]);
    const { toasts } = await import("./toasts");
    expect(toasts().at(-1)).toMatchObject({ kind: "error", message: expect.stringContaining("pages/a.md") });
  });

  it.each([
    ["no answer", { kind: "no-answer" }],
    ["still busy", { kind: "busy" }],
    ["unbound", { kind: "unbound" }],
  ] as const)("%s: develop's text, no action", async (_label, reason) => {
    for (const check of ["first", "late"] as const) {
      const { toast } = await refusedSwitch(check, reason);
      expect(toast).toMatchObject({ kind: "error", message: expect.stringContaining("resolve conflicts before switching graphs") });
      expect(toast.action).toBeUndefined();
      vi.resetModules();
    }
  });
});

describe("graph home page on open (config.edn :default-home)", () => {
  const DIRECTORY: PageRead = { id: "pages/Directory.md", name: "Directory", kind: "page", title: "Directory", pre_block: null, blocks: [], read_only: false, guide: false };
  const withHome = (home: string | null, root = META.root): GraphMeta => ({ ...META, root, default_home: home });
  const settle = async () => { for (let i = 0; i < 8; i++) await Promise.resolve(); };

  async function harnessWithHome(home: string | null, page: PageRead | null) {
    const harness = await loadHarness(null);
    harness.api.loadGraph.mockImplementation(async (path?: string) =>
      ({ kind: "loaded" as const, meta: withHome(home, path ?? META.root), binding_generation: 1 }) as never);
    harness.api.getPage.mockImplementation(async (name) => (name === home ? page : null));
    return harness;
  }

  it("opens the configured home page in place on an ordinary first load", async () => {
    const harness = await harnessWithHome("Directory", DIRECTORY);
    await harness.loadGraphPath(META.root);
    await settle();
    expect(harness.api.getPage).toHaveBeenCalledWith("Directory");
    expect(harness.openPageTarget).toHaveBeenCalledWith({ name: "Directory", pageKind: "page", path: DIRECTORY.id }, { inPlace: true });
  });

  it("leaves the landing alone after typing during the initial Home read", async () => {
    const harness = await harnessWithHome("Directory", DIRECTORY);
    let finish!: (page: PageRead) => void;
    harness.api.getPage.mockImplementationOnce(() => new Promise<PageRead>(resolve => { finish = resolve; }));
    await harness.loadGraphPath(META.root);
    expect(harness.api.getPage).toHaveBeenCalledWith("Directory");
    harness.noteTyping();
    finish(DIRECTORY);
    await settle();
    expect(harness.openPageTarget).not.toHaveBeenCalled();
  });

  it("opens it on a graph switch too", async () => {
    const harness = await harnessWithHome("Directory", DIRECTORY);
    await harness.loadGraphPath(META.root);
    await settle();
    harness.openPageTarget.mockClear();
    await harness.loadGraphPath("/tmp/other-graph");
    await settle();
    expect(harness.openPageTarget).toHaveBeenCalledWith({ name: "Directory", pageKind: "page", path: DIRECTORY.id }, { inPlace: true });
  });

  it.each([false, true])("keeps restored tab routes on graph open (switch: %s)", async (switching) => {
    const harness = await harnessWithHome("Directory", DIRECTORY);
    if (switching) await harness.loadGraphPath(META.root);
    await settle();
    harness.openPageTarget.mockClear();
    const { hasRestoredSession } = await import("./navigation/session");
    vi.mocked(hasRestoredSession).mockReturnValue(true);
    await harness.loadGraphPath(switching ? "/tmp/other-graph" : META.root);
    await settle();
    expect(harness.openPageTarget).not.toHaveBeenCalled();
  });

  it("keeps the ordinary landing when none is configured or the page no longer resolves", async () => {
    const none = await harnessWithHome(null, DIRECTORY);
    await none.loadGraphPath(META.root);
    await settle();
    expect(none.openPageTarget).not.toHaveBeenCalled();

    const ghost = await harnessWithHome("Ghost", null);
    await ghost.loadGraphPath(META.root);
    await settle();
    expect(ghost.api.getPage).toHaveBeenCalledWith("Ghost");
    expect(ghost.openPageTarget).not.toHaveBeenCalled();
    expect(ghost.createPage.mock.calls.map(([name]) => name))
      .not.toContain("Ghost"); // nothing is created for a missing home page
  });

  it("does not home-navigate on a same-graph force refresh", async () => {
    const harness = await harnessWithHome("Directory", DIRECTORY);
    await harness.loadGraphPath(META.root);
    await settle();
    harness.openPageTarget.mockClear();
    await harness.loadGraphPath(META.root, { forceRefresh: true });
    await settle();
    expect(harness.openPageTarget).not.toHaveBeenCalled();
  });
});


it("reports unreadable custom CSS once at graph open while applying no CSS", async () => {
  const { loadGraphPath, api } = await loadHarness(null);
  const failure = await import("./uiFailure");
  const report = vi.spyOn(failure, "reportUiFailure");
  api.readCustomCss.mockRejectedValue(new Error("CSS read denied"));
  expect(await loadGraphPath(META.root)).toMatchObject({ kind: "loaded" });
  await vi.waitFor(() => expect(report).toHaveBeenCalledWith("custom-css", expect.any(Error)));
  expect(report.mock.calls.filter(([family]) => family === "custom-css")).toHaveLength(1);
  expect(document.head.querySelector("#test-css")?.textContent).toBe("");
});

it("opens with the config-read problem available to Settings and clears it on a repaired reopen", async () => {
  const { loadGraphPath, api, createPage } = await loadHarness(null);
  const problem = { kind: "config-read" as const, message: "config read denied" };
  api.loadGraph.mockResolvedValueOnce({ kind: "loaded", meta: META, binding_generation: 1, config_problem: problem } as Awaited<ReturnType<typeof api.loadGraph>>);
  const failure = await import("./uiFailure");
  const report = vi.spyOn(failure, "reportUiFailure");
  expect(await loadGraphPath(META.root)).toMatchObject({ kind: "loaded" });
  const { graphConfigUnreadable } = await import("./graphConfig");
  expect(graphConfigUnreadable()).toBe(true);
  expect(report).toHaveBeenCalledWith("config-read", problem);
  expect(createPage).not.toHaveBeenCalled();
  expect(await loadGraphPath(META.root, { forceRefresh: true })).toMatchObject({ kind: "loaded" });
  expect(graphConfigUnreadable()).toBe(false);
});


describe("OG-R3B custom journal format publication (I-4)", () => {
  for (const publication of ["open", "live"] as const) {
    it(`publishes the custom title before ${publication} wakes journal materialization`, async () => {
      let format = "MMM do, yyyy";
      let observe = false;
      let materialization: Promise<unknown> | undefined;
      let requested: { day: number; format: string } | undefined;
      const customTitle = "2026-07-10";
      const journal = {
        journalTitle: () => format === "yyyy-MM-dd" ? customTitle : "Jul 10th, 2026",
        setJournalTitleFormat: (next: string | null | undefined) => { format = next ?? "MMM do, yyyy"; },
      };
      const harness = await loadHarness(null, undefined, true, false,
        () => { if (observe) materialization = harness.ensureJournalTemplateForDay(new Date()); }, journal);
      const customMeta = { ...META, journal_page_title_format: "yyyy-MM-dd" };
      const delivered: PageRead = { id: "journals/2026_07_10.md", name: customTitle,
        kind: "journal", title: customTitle, pre_block: null, rev: "synced-rev",
        blocks: [{ id: "synced", raw: "Synced custom-format journal", collapsed: false, children: [] }] };
      harness.api.journalDay.mockImplementation(async day => {
        requested = { day, format };
        return templateJournal(delivered);
      });
      if (publication === "live") await harness.loadGraphPath(META.root);
      observe = true;
      if (publication === "open") {
        harness.api.loadGraph.mockResolvedValueOnce({ kind: "loaded", meta: customMeta, binding_generation: 1 });
        await harness.loadGraphPath(META.root);
      } else {
        const { captureBinding } = await import("./binding");
        harness.applyGraphConfigChange({ meta: customMeta, binding_generation: captureBinding().backendGeneration! });
      }
      await materialization;
      expect(requested, "I-4: journal template must read the delivered custom-format journal; exemplar src/graph.ts").toEqual({ day: templateDay, format: "yyyy-MM-dd" });
      expect(harness.createPage).not.toHaveBeenCalled();
    });
  }
});

describe("graph open failure recovery (master 9a9122b1544d)", () => {
  it("keeps a picked graph's open failure sticky and retries the same path", async () => {
    const harness = await loadHarness(null);
    harness.api.pickFolder.mockResolvedValue(META.root);
    harness.api.loadGraph.mockRejectedValue(new Error("disk went away"));
    const toastModule = await import("./toasts");
    toastModule.setToasts([]);

    await expect(harness.switchGraph()).resolves.toEqual({ kind: "aborted" });
    const failures = toastModule.toasts().filter((toast) => toast.kind === "error");
    expect(failures).toHaveLength(1);
    expect(failures[0]!.message).toContain("disk went away");
    expect(failures[0]!.sticky).toBe(true);
    const { renderEnglish } = await import("./i18n");
    expect(renderEnglish(toastModule.toUiText(failures[0]!.action!.label))).toBe("Retry");

    failures[0]!.action!.run();
    await vi.waitFor(() => expect(harness.api.loadGraph).toHaveBeenCalledTimes(2));
    expect(harness.api.loadGraph).toHaveBeenLastCalledWith(META.root);
    // Retry reopens the same target; it never re-asks the picker.
    expect(harness.api.pickFolder).toHaveBeenCalledTimes(1);
  });
});
