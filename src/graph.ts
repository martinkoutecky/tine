// Opening / switching the active graph from the UI (native folder picker),
// persisting the choice so it reopens next launch.

import { finishDesktopVoiceRecording } from "./mediaCapture";
import { createEffect, createRoot, untrack } from "solid-js";
import { closeAllWorkspaceWindows } from "./workspaceWindows";
import { renameRefusalMessage, showRenameNotice, showRewriteRefusal } from "./renameRefusal";
import { askAliasDialog } from "./renameAliasDialog";
import { applyHelperEdits, mergeContested, moveDayNotes, type AppliedEdits, type HelperEdit } from "./renameHelpers";
import { refreshRootRecovery } from "./rootRecoveryState";
import { deleteOldGraphCopy, noteGraphHomeTold, refreshGraphHome } from "./graphHome";
import { backend, isPublishedExport } from "./interface";
import type { CustomCssChange, GraphConfigChange } from "./interface/ipc.gen";
import { captureBinding, bindingCurrent, clearOnBindingInvalidated, graphScopedSignal } from "./binding";
import { bindingOwner, graphOwner, latestOwner, readOwned, writeOwned, type Owned, type Owner } from "./owned";
import { setGraphMeta, bumpGraphEpoch, bumpPageInventoryRev, graphConfig, graphMeta, graphEpoch, graphTransitioning, setGraphTransitioning, setGraphStopped } from "./graphSession";
import { applyTaskWorkflow, setRightSidebar, seedFavorites, pruneSidebarBlocks, refreshJournalConflicts, refreshSyncConflicts, clearRecent, followPagesInNavigation, resetLeftSidebarSections, closePageProps, setAudioPlayer } from "./ui";
import { dismissToast, pushToast } from "./toasts";
import { openUnsavedRecovery } from "./unsavedRecovery";
import { restartTine } from "./update";
import { bindHost, consumedAnswer, resetStore, flushAllUnsettled, createPage, CreatePageRefusal, flushPage, insertOutlineAfter, isConflicted, journalDraft, loadedPage, loadedPageByPath, mainPages, node as docNode, journalTemplatePage, installRenameRefreshHandler, startTitles, renamePageOnDisk, favoritesArrangementPage, favoritesArrangementBlocks, tryFreezeGraphRewrite, ensurePageLoaded, journalWorkingPage, selectedJournalDay, installDayTemplate, type PageFollower, type RenameTarget, endEdit } from "./document";
import { pageIdentityKey } from "./pageIdentity";
import { favoritesPublished, installFavoritesPageDoor } from "./favorites";
import { clearAssetBlobCache } from "./assetCache";
import {
  resetTabsToJournals, restoreSession, flushSession, resetPaneLayoutToSingle, followPagesInRetained, removePageTargetAcrossPanes,
  rewritePagesAcrossPanes, open, hasRestoredSession, openConfiguredHomePage,
} from "./navigation";
import { fromRow } from "./names";
import { journalClock, localDateFromDayKey, localDayKey, onDayRollover, setJournalFormats } from "./journal";
import { changed } from "./changeKeys";
import { errorFamily } from "./errorFamily";
import { recordFeedReason } from "./journalFeedDiagnostic";
import { setFileNameFormat } from "./text";
import { applyTemplateVars, prepareTemplateVars } from "./editor";
import { resetPageIndex } from "./pageIndex";
import { setChangeSummaryBaseline } from "./changeSummary";
import { injectCustomCss, flushCssEditor, loadGlobalCss, checkCssEditorDisk, retireGraphCssEditor } from "./prefs/cssEditor";
import { platformKind } from "./platform";
import type { BlockDto, GraphMeta } from "./types";
import type { DraftStatus, MoveRefusal, RenameOffer, TagUnion } from "./interface/ipc.gen";
import { maybeShowGuideAnnouncement } from "./guide";
import { journalHasContent } from "./journalContent";
import { activatePdfOwnership, drainPdfWork, retirePdfOwnership } from "./pdf/pdfOwnership";
import { clearWorkspaces, followPagesInWorkspaces } from "./workspaces";
import { reportGraphOpenFailure } from "./graphOpenFailure";
import { activeElement, isHTMLElementNode } from "./windowRealm";
import { askGraphName, type NewGraphPlace } from "./graphNamePrompt";
import type { RenameOutcome } from "./ui";
import { msg, t, type Msg } from "./i18n";
import { APP_IOS_DISPLAY_NAME } from "./appIdentity";
import { primeQuickShareGate } from "./quickShareGate";
import { setGraphConfigProblem } from "./graphConfig";
import { pref, setPref } from "./prefs";

const journalTitleFormatScope = {};
let journalTitleNotice: number | undefined;
let graphConfigPublication = 0;

/** Save the authored pattern and publish the effective setting returned by
 * the current graph. The save leaves journal filenames in place. */
export async function changeJournalTitleFormat(format: string): Promise<void> {
  const root = graphMeta()?.root;
  if (!root) return;
  const publication = graphConfigPublication;
  const owner = latestOwner(journalTitleFormatScope, "title", bindingOwner(), () =>
    graphMeta()?.root === root && graphConfigPublication === publication);
  try {
    const result = await writeOwned(owner, backend().setJournalTitleFormat(format, ["rename-page"]));
    if (result.kind === "stale") return;
    const previous = graphMeta()!;
    applyConfigDerivedState({ ...previous, ...result.value }, previous);
    void refreshJournalConflicts();
  } catch (error) {
    pushToast(msg("ui-ui-could-not-save-journal-title-format", { value1: String(error) }), "error");
  }
}

/** Apply the store's fresh config snapshot without reopening the graph. A
 * superseded binding or other root is ignored; matching visible favorites
 * keep their arrangement. A moved journal title format or new-page format
 * installs the title format before publishing meta or epoch, so journal
 * observers use the new format and in-flight results dated under the old one
 * are dropped (master: same ordering rule as graph bind). Cost: O(favorites),
 * plus one arrangement page read only when membership changes. No write or
 * data refresh: readers of settings read
 * `graphMeta` reactively, and the store's publication of the same change
 * carries the change summary (full when a build-relevant setting moved). */
export function applyGraphConfigChange(change: Pick<GraphConfigChange, "binding_generation">
  & Partial<Pick<GraphConfigChange, "config_problem">> & { meta: GraphMeta }): void {
  const previous = graphMeta();
  if (!previous || previous.root !== change.meta.root
      || captureBinding().backendGeneration !== change.binding_generation) return;
  graphConfigPublication++;
  applyConfigDerivedState(change.meta, previous);
  setGraphConfigProblem(change.config_problem ?? null);
}

/** `logseq/custom.css` changed on disk (an editor, Syncthing, another window):
 *  re-read and re-apply it, no graph reopen. An event from an older graph
 *  binding is ignored; the read itself is graph-owned. */
export function applyCustomCssChange(change: CustomCssChange): void {
  if (change.global) {
    void loadGlobalCss();
    void checkCssEditorDisk(true);
    return;
  }
  if (change.binding_generation !== undefined && captureBinding().backendGeneration !== change.binding_generation) return;
  void injectCustomCss(true);
  void checkCssEditorDisk(false);
}

/** Publish one config snapshot and its derived state (I-12). The journal
 *  title format lands before meta or epoch can wake journal observers; the
 *  epoch invalidates older reads before favorites start their arrangement
 *  read. Task workflow, title format, file-name format (Org file links,
 *  render/pageRefs.ts), meta publication and favorites have
 *  this one producer. Graph open passes `previous = null` (apply everything); a live
 *  config change passes the meta it replaces, so only what moved is applied,
 *  and favorites the user is already shown are not re-seeded (Tine's own
 *  settings writes reach here too). Everything else on GraphMeta (shortcuts,
 *  macros, hidden properties, start of week, …) updates from the signal. Cost: O(favorites), plus one arrangement page
 *  read when membership or the arrangement page moved. */
export function applyConfigDerivedState(meta: GraphMeta, previous: GraphMeta | null): void {
  if (!previous || previous.preferred_workflow !== meta.preferred_workflow)
    applyTaskWorkflow(meta);
  const journalFormatsMoved = !previous || previous.journal_page_title_format !== meta.journal_page_title_format
    || previous.journal_file_name_format !== meta.journal_file_name_format;
  if (journalFormatsMoved) setJournalFormats(meta.journal_page_title_format, meta.journal_file_name_format);
  const fileNameFormatMoved = !previous || previous.file_name_format !== meta.file_name_format;
  if (fileNameFormatMoved) setFileNameFormat(meta.file_name_format);
  setGraphMeta(meta);
  if (!previous || journalFormatsMoved || fileNameFormatMoved || previous.preferred_format !== meta.preferred_format) bumpGraphEpoch();
  const refusal = meta.journal_title_format_refusal;
  if (!previous || (previous.journal_title_format_refusal ?? null) !== (refusal ?? null)) {
    if (journalTitleNotice !== undefined) dismissToast(journalTitleNotice);
    journalTitleNotice = refusal
      ? pushToast(msg("journal-title-format-refused", { reason: refusal, format: meta.journal_page_title_format }), "warn")
      : undefined;
  }
  const { favorites, favorites_page } = graphConfig();
  if (!previous) seedFavorites(favorites, favorites_page);
  else if (previous.favorites !== meta.favorites || previous.favorites_page !== meta.favorites_page)
    favoritesPublished(favorites, favorites_page);
}

/** Load a graph by path ("" → backend uses env/CLI). Updates meta, persists a
 *  non-empty path, and reloads the views. */
export type LoadGraphPathOutcome =
  | { kind: "loaded"; root: string }
  | { kind: "already_current"; root: string }
  | { kind: "focused_existing" }
  | { kind: "aborted" };

/** Inspect a graph's external-assets target, and whether it is `previous`'s graph.
 * Return the inspection immediately when no external target exists or this
 * device has already approved it. Otherwise show the resolved target and request
 * consent, persisting approval on this device. Denial or stale graph ownership
 * returns null; inspection or approval errors reject. Cost follows path
 * inspection and one approval write. */
export async function authorizeGraphAccess(path: string, previous?: string): Promise<{ same_graph: boolean } | null> {
  const owner = bindingOwner();
  const inspected = await readOwned(owner, backend().inspectGraphAccess(path, previous));
  if (inspected.kind === "stale") return null;
  const access = inspected.value;
  if (access.wsl_rootfs) {
    pushToast(msg("toast-wsl-rootfs-warning"), "warn", { sticky: true });
  }
  const external = access.external_assets_path;
  const displayExternal = access.display_external_assets_path ?? external;
  if (!external || access.approved) return access;
  const confirmation = await readOwned(owner, backend().confirm(
    t("graph-this-graph-s-assets-folder-points-outside-the", { assetsDirectory: displayExternal ?? external }),
    { title: t("graph-allow-external-assets-directory"), okLabel: t("confirm-allow-and-open"), cancelLabel: t("confirm-dont-allow") },
  ));
  if (confirmation.kind === "stale") return null;
  if (!confirmation.value) {
    pushToast(
      msg("graph-graph-not-opened-its-external-assets-directory", { assetsDirectory: displayExternal ?? external }),
      "error",
      { sticky: true }
    );
    return null;
  }
  const approved = await writeOwned(owner, backend().approveExternalAssets(access.graph_root, external));
  return approved.kind === "current" ? access : null;
}

/** Open the graph at `requestedPath`. With `moveInto`, that is the open graph:
 * its folder is moved into `moveInto` and the graph reopened there, which is a
 * refresh of the same graph (tabs, sidebar and recent pages stay) with typing
 * held from the last flush until the new folder is open. A refused move leaves
 * a notice and the graph as it was, and returns aborted. */
export async function loadGraphPath(
  requestedPath: string,
  options: { forceRefresh?: boolean; transitionHeld?: boolean; moveInto?: { parent: string; to: string } } = {}
): Promise<LoadGraphPathOutcome> {
  const { moveInto } = options;
  const forceRefresh = options.forceRefresh === true || moveInto !== undefined;
  const refuseUnsaved = (reason: Awaited<ReturnType<typeof flushAllUnsettled>>) => moveInto === undefined
    ? switchRefused(reason)
    : moveRefused({ reason: "unsaved", pages: reason?.kind === "stuck" ? [...reason.files] : [] });
  // The path Rust opens and localStorage remembers. On iOS the native boundary
  // may rebase it below (app-container relocation after an update).
  let path = requestedPath;
  const startingBinding = captureBinding();
  const ownsTransition = !options.transitionHeld;
  if (graphTransitioning() && ownsTransition) return { kind: "aborted" };
  if (ownsTransition) {
    setGraphTransitioning(true);
  }
  let unfreeze: (() => void) | null = null;
  try {
  if (ownsTransition) {
    const active = activeElement();
    if (isHTMLElementNode(active)) active.blur();
    endEdit("graph-switch");
    // Let the textarea blur handler commit its final buffer before we inspect dirty.
    await Promise.resolve();
    if (!bindingCurrent(startingBinding)) return { kind: "aborted" };
  }
  // Persist the current graph's pending edits BEFORE opening another graph —
  // otherwise the debounced save would either fire against the new graph or be
  // dropped by resetStore. No-op on first load (nothing dirty). If something
  // couldn't be saved (conflict / disk error), abort so resetStore doesn't
  // discard that edit — gated on whether a graph is actually loaded now, NOT on
  // the persisted path (which is empty on a TINE_GRAPH/CLI launch).
  const hadGraph = !!graphMeta();
  // Leaving for another graph (tine#1041): a page no window has worked on, kept by its
  // exact draft, does not hold the switch. Which graph the target is is Rust's
  // answer, read below after the iOS rebase; until then any open may leave, and a
  // refresh of the same graph meets the full publication barrier at the late flush.
  const unflushed = await flushAllUnsettled(hadGraph);
  const cssFlushed = await flushCssEditor();
  if (!bindingCurrent(startingBinding)) return { kind: "aborted" };
  if (hadGraph && (unflushed || !cssFlushed)) {
    refuseUnsaved(unflushed);
    return { kind: "aborted" };
  }
  if (hadGraph) {
    // Session layout is best effort across a graph switch: flushSession keeps its
    // Retry toast, but a full or unwritable app-data dir must not trap the user here.
    try { await flushSession(); }
    catch { console.warn("Session not saved before graph switch"); }
  }
  if (!bindingCurrent(startingBinding)) return { kind: "aborted" };
  if (path && (await platformKind()) === "ios") {
    // iOS opens only folders inside the app's own Documents or iCloud
    // containers (master 027b5ae15, fa78c7b74). The native boundary downloads
    // an iCloud graph before Rust enumerates it and rebases a remembered
    // Documents-relative path onto the current container after an app update.
    let prepared;
    try {
      const result = await readOwned(bindingOwner(), backend().prepareGraphFolder(path));
      if (result.kind === "stale") return { kind: "aborted" };
      prepared = result.value;
    } catch (error) {
      pushToast(msg("graph-couldn-t-prepare-the-icloud-graph", { error: String(error) }), "error", { sticky: true });
      return { kind: "aborted" };
    }
    if (!bindingCurrent(startingBinding)) return { kind: "aborted" };
    if (prepared.status !== "ready") {
      pushToast(
        msg("graph-tineoutline-can-only-open-folders-inside-on", { app: APP_IOS_DISPLAY_NAME }),
        "error",
        { sticky: true }
      );
      return { kind: "aborted" };
    }
    path = prepared.path ?? path;
  }
  // Whether we're switching to a *different* graph than last time (Rust compares
  // the roots both paths resolve to). Only then do we drop the persisted
  // right-sidebar items; reopening the same graph at startup keeps them (and we
  // prune stale block refs below). Asked after the iOS rebase so a container
  // relocation is not mistaken for a switch.
  const prev = graphMeta()?.root || pref("graphPath");
  const access = moveInto === undefined ? await authorizeGraphAccess(path, prev || undefined) : { same_graph: true };
  if (!access) return { kind: "aborted" };
  const switching = !!prev && !!path && !access.same_graph;
  const rebindsPdfOwner = hadGraph && (switching || forceRefresh);
  if (!bindingCurrent(startingBinding)) return { kind: "aborted" };
  // This is the last await before the backend graph binding can change.  Flush
  // delayed view state plus complete highlight/area mutations under A; only a
  // successful drain permits us to invalidate that authority and unmount it.
  if (rebindsPdfOwner && !(await drainPdfWork())) {
    pushToast(msg("graph-pdf-changes-couldn-t-be-saved-the"), "error");
    return { kind: "aborted" };
  }
  if (!bindingCurrent(startingBinding)) return { kind: "aborted" };
  if (rebindsPdfOwner) {
    retirePdfOwnership();
  }
  // A desktop recording holds its audio in this page: save and link it while
  // the graph it was started in is still bound (a native recording is a file and
  // is imported into its graph afterwards).
  if (hadGraph && (switching || forceRefresh)) await finishDesktopVoiceRecording();
  if (!bindingCurrent(startingBinding)) return { kind: "aborted" };
  // The saved session lists this graph's workspace windows; on a switch they
  // close because their panes belong to the graph being left (a same-graph
  // refresh keeps them, like main's panes). Here, after the access prompt and
  // the PDF drain could still abort (review F11), and before the last flush, so
  // an edit a window's disposal commits is still written.
  if (hadGraph && switching) closeAllWorkspaceWindows("graph-switch");
  // STEP3 §6 step 1: freeze every window's input, workspace windows included,
  // until the old working set is reset (or the switch aborts), so nothing typed
  // after the last flush can be left without custody (storage.qnt MX). The
  // focused editor commits first, as the rename freeze does.
  if (hadGraph) {
    const focused = activeElement();
    if (isHTMLElementNode(focused)) focused.blur();
    unfreeze = tryFreezeGraphRewrite();
    if (!unfreeze) {
      if (rebindsPdfOwner && prev) activatePdfOwnership(prev);
      pushToast(msg("graph-a-rename-is-still-running-switch"), "error");
      return { kind: "aborted" };
    }
    endEdit("graph-switch");
  }
  // An edit can land during the awaits since the first flush (session save,
  // access prompt, PDF drain); resetStore would discard it with the old
  // working set. Flush once more as the last await before the binding moves.
  const lateUnflushed = hadGraph ? await flushAllUnsettled(switching) : null;
  if (lateUnflushed) {
    if (rebindsPdfOwner && prev) activatePdfOwnership(prev);
    refuseUnsaved(lateUnflushed);
    return { kind: "aborted" };
  }
  if (hadGraph && !(await flushCssEditor())) {
    if (rebindsPdfOwner && prev) activatePdfOwnership(prev);
    return { kind: "aborted" };
  }
  if (!bindingCurrent(startingBinding)) {
    if (rebindsPdfOwner && prev) activatePdfOwnership(prev);
    return { kind: "aborted" };
  }

  let result;
  // An overlapping graph still saving its pages (closing elsewhere) makes the
  // open wait for it (F6); say so while it does.
  let waitingToast: number | null = null;
  const stopWaiting = await backend().onGraphOpenWaiting((saving) => {
    waitingToast ??= pushToast(msg("graph-waiting-for-tine-to-finish-saving", { saving: saving }), "info", { sticky: true });
  }).catch(() => () => {});
  // `tine serve` owns the graph: the open waits for it to hand over (CLI
  // PROTOCOL §4.5), showing its progress as it changes.
  const stopOwnerWaiting = await backend().onGraphOpenOwnerWaiting((progress) => {
    if (waitingToast !== null) dismissToast(waitingToast);
    waitingToast = pushToast(msg("toast-graph-open-owner-waiting", { progress }), "info", { sticky: true });
  }).catch(() => () => {});
  try {
    if (moveInto === undefined) result = await backend().loadGraph(path);
    else {
      waitingToast = pushToast(msg("graph-move-running", { path: moveInto.to }), "info", { sticky: true });
      const moved = await backend().moveGraph(moveInto.parent, consumedAnswer());
      if (moved.kind === "refused" && moved.refusal.reason === "halted") {
        // No page host runs, so nothing typed could be kept: input stays frozen.
        unfreeze = null;
        setGraphStopped(msg("graph-move-stopped", { error: moved.refusal.error }));
        return { kind: "aborted" };
      }
      if (moved.kind === "refused") {
        moveRefused(moved.refusal);
        if (rebindsPdfOwner && prev) activatePdfOwnership(prev);
        // The old graph's page host was started again: bind to it while typing is still held.
        if (moved.reloaded) await bindHost();
        return { kind: "aborted" };
      }
      result = moved.graph;
      if (result.kind !== "focused_existing") path = result.meta.root;
    }
  } catch (error) {
    // load_graph failed before installing a replacement binding.  Publish a new
    // local generation for the still-bound old graph; the retired viewer stays
    // closed, so no callback can regain its former authority.
    if (rebindsPdfOwner && prev) activatePdfOwnership(prev);
    // Its page host may have been held for the open; binding to it again lets it go on.
    if (hadGraph) await bindHost();
    throw error;
  } finally {
    stopWaiting();
    stopOwnerWaiting();
    if (waitingToast !== null) dismissToast(waitingToast);
  }
  if (result.kind === "focused_existing") {
    if (rebindsPdfOwner && prev) activatePdfOwnership(prev);
    return { kind: "focused_existing" };
  }
  const meta = result.meta;
  if (result.kind === "already_current" && hadGraph && !forceRefresh) {
    return { kind: "already_current", root: meta.root };
  }
  if (!hadGraph || rebindsPdfOwner) activatePdfOwnership(meta.root);
  resetStore();
  retireGraphCssEditor();
  unfreeze?.();
  unfreeze = null;
  await bindHost({ held: result.draft_status?.unsaved });
  reportDraftStatus(result.draft_status ?? null);
  void reportLegacyDrafts();
  // restoreSession below reads the registry of the graph it opens; a refresh of
  // the same graph keeps the one it has.
  if (switching || !hadGraph) clearWorkspaces();
  closePageProps();
  setAudioPlayer(null);
  resetPageIndex();
  clearAssetBlobCache(); // old graph's image blob URLs must not leak into the new one
  if (switching) {
    // A graph switch is a full workspace reset (OG opens one graph at a time):
    // drop the old graph's right-sidebar items and its recent-pages list so they
    // don't linger in the sidebar / quick-switch. Tabs are reset further below.
    setRightSidebar([]);
    clearRecent();
  }
  if (switching || !hadGraph) resetLeftSidebarSections();
  // The shared config door publishes the title format before meta/epoch,
  // then starts derived reads in that epoch (including force refresh).
  applyConfigDerivedState(meta, null);
  // In the epoch just set, before any reader of this binding fetches.
  setChangeSummaryBaseline(result.published_rev);
  void refreshRootRecovery();
  void refreshGraphHome();
  const configProblem = ("config_problem" in result ? result.config_problem : null) ?? null;
  setGraphConfigProblem(configProblem);
  void startTitles(renameToTitle);
  void refreshJournalConflicts(); // duplicate days surface through the conflict queue, not a toast
  void refreshSyncConflicts(); // conflict copies + VCS markers feed the sidebar badge
  if (path) setPref("graphPath", path);
  // The default journal template is not materialized here: the visible
  // Journals surface owns that and awaits it before its feed read. Awaiting it
  // here made every open pay getPage + listTemplates, which wait for the
  // whole-graph parse (master 5bb8ce020, GH #266).
  void injectCustomCss();
  void loadGlobalCss();
  void primeQuickShareGate();
  if (!switching) void pruneSidebarBlocks();
  if (!isPublishedExport()) maybeShowGuideAnnouncement();
  // On a genuine graph SWITCH, close ALL the old graph's tabs (their histories
  // point at pages that don't exist in the new graph) and land on a single fresh
  // Journals tab. On the initial startup load of the same graph, `restoreSession()`
  // has already set up the tabs and focused one — leave that untouched, else a
  // restored pinned page tab would revert to Journals after every relaunch.
  if (switching) {
    resetTabsToJournals();
    resetPaneLayoutToSingle();
    await restoreSession();
  } else if (!hadGraph) {
    // Upgrade/first-bind fallback: main.tsx may have probed the old global
    // session before the backend knew which graph this webview would own.
    await restoreSession();
  }
  // Home supplies a fresh landing only. A readable saved session owns every
  // restored route, regardless of how its tabs were opened (internal card 3x4).
  // Published exports have no local session and retain their home landing.
  if (result.kind === "loaded" && (switching || !hadGraph) && !hasRestoredSession()) {
    if (isPublishedExport()) await openConfiguredHomePage();
    else void openConfiguredHomePage();
  }
  return { kind: result.kind, root: meta.root };
  } finally {
    unfreeze?.();
    if (ownsTransition) setGraphTransitioning(false);
  }
}

/** A switch refused by its barrier (tine#1041). Pages the host would not
 * publish are named by the files the host gave, as given: the first three and
 * then a count. The notice has no action. Every other reason (no answer, still
 * busy, unbound, the CSS editor) keeps the fixed text. */
function switchRefused(reason: Awaited<ReturnType<typeof flushAllUnsettled>>): void {
  if (reason?.kind !== "stuck") {
    pushToast(msg("graph-some-pages-couldn-t-be-saved-resolve"), "error");
    return;
  }
  pushToast(msg("graph-switch-refused-pages", firstOf(reason.files)), "error");
}

/** The first three of `names`, and how many more there are. */
function firstOf(names: readonly string[]): { pages: string; more: number } {
  return { pages: names.slice(0, 3).join(", "), more: Math.max(names.length - 3, 0) };
}

/** Crash-draft storage the new host could not use (STEP3 §4): saves keep
 * working; Retry re-probes it, and drafts it found but could not list are
 * recovered at the next launch (M1, Q-P1-2), so the desktop offers Restart.
 * The pages whose text is not on disk yet are named at every open (SPEC-s2
 * §4.11): what launch recovered (STEP3 §9), and what a host kept from a
 * closed window still holds, with why (B-QA). Text whose page has no file waits
 * for the user, and the old pages a cut-off rename left are named. */
function reportDraftStatus(status: DraftStatus | null): void {
  const unsaved = status?.unsaved ?? [];
  // A recovered page in conflict is saved only once the user chooses.
  const saving = (page: (typeof unsaved)[number]) => page.recovered && !page.conflict;
  const recovered = unsaved.filter(saving);
  if (recovered.length) {
    pushToast(msg("graph-recovered-unsaved-edits-on-page-s-tine", { count: recovered.length, ...firstOf(recovered.map((page) => page.path)) }),
      "info", { sticky: true });
  }
  const waiting = unsaved.filter((page) => page.conflict && page.page);
  if (waiting.length) {
    pushToast(msg("graph-text-without-page", { count: waiting.length, ...firstOf(waiting.map((page) => page.page!.name)) }), "error",
      { sticky: true, action: { label: msg("document-review-unsaved"), run: () => openUnsavedRecovery() } });
  }
  if (status?.left.length) pushToast(msg("graph-rename-left-pages", { count: status.left.length, ...firstOf(status.left) }), "info", { sticky: true });
  const held = unsaved.filter((page) => !saving(page) && !waiting.includes(page));
  if (held.length) {
    const why = (page: (typeof held)[number]) => page.conflict ? " (changed on disk; open it to choose)"
      : page.failing ? " (saving fails)" : "";
    pushToast(msg("graph-page-s-still-have-edits-that-are", { count: held.length, pages: held.map((page) => page.path + why(page)).join(", ") }),
      held.some((page) => page.conflict || page.failing) ? "error" : "info", { sticky: true });
  }
  if (status?.unreadable.length) {
    pushToast(msg("graph-tine-left-unreadable-crash-recovery-file-s-in-place", { count: status.unreadable.length, files: status.unreadable.join(", ") }), "error", { sticky: true });
  }
  if (!status?.unavailable) return;
  const id: number = pushToast(msg("graph-crash-recovery-is-off-for-this-graph", { unavailable: status.unavailable }), "error",
    { sticky: true, action: { label: msg("graph-retry"), run: () => { dismissToast(id); void retryDrafts(); } } });
}

async function retryDrafts(): Promise<void> {
  try {
    if ((await writeOwned(bindingOwner(), backend().pageDraftsRetry())).kind === "stale") return;
    pushToast(msg("graph-crash-recovery-is-on-again"), "success");
  } catch (error) {
    const restart = (await platformKind()) === "desktop";
    pushToast(msg("graph-crash-recovery-is-still-off", { error: String(error) }), "error", restart
      ? { sticky: true, action: { label: msg("graph-restart-tine"), run: () => void restartTine() } }
      : { sticky: true });
  }
}

/** The v1 crash-draft file stays untouched as a backup (D-1): name it once,
 * not again when the same graph reopens in this window. */
let legacyDraftsReported: string | null = null;
async function reportLegacyDrafts(): Promise<void> {
  let read;
  try { read = await readOwned(bindingOwner(), backend().legacyDraftsFile()); }
  catch {
    console.warn("Could not check for crash-recovery copies from an older Tine");
    return;
  }
  const file = read.kind === "current" ? read.value : null;
  if (!file || legacyDraftsReported === file) return;
  legacyDraftsReported = file;
  pushToast(msg("graph-crash-recovery-copies-from-an-older-tine-are", { file: file }), "info");
}

/** Refresh frontend state after a successful page rename. The backend rename
 *  rewrites `[[refs]]` across many files through the self-write guard. The
 *  document intent refreshes the loaded pages it touched (GH #535). Refresh the
 *  app's navigation and graph-derived views. `follow` is the rename's one map
 *  (`followRename`: the renamed page, file-backed descendants and rewritten
 *  reference-only members): every pane (main, split,
 *  sidebar) history, closed tabs included, saved workspace, Recent and sidebar entry showing a
 *  moved page follows it, once, whoever started the rename (OG
 *  `rename-page-aux` re-keys Recent for each moved child; its sidebar holds the
 *  page entity, which survives the move). `reopened`: the page the initiating
 *  dialog reopens under its new name itself, so its routes leave the panes. */
export function refreshAfterRename(follow: PageFollower, reopened?: ReturnType<PageFollower>): void {
  if (reopened) removePageTargetAcrossPanes(reopened);
  rewritePagesAcrossPanes(follow);
  followPagesInNavigation(follow);
  followPagesInRetained(follow);
  followPagesInWorkspaces(follow);
  // Refetch the page index (`pageIndex.ts`). Every other reader follows the
  // rename's precise publication summary (its old and new names, the moved
  // page's blocks, the rewritten referrers), so no display-epoch bump: that
  // would rerun every mounted query and reference panel (D-20261102-PERF row 3).
  resetPageIndex();
  bumpPageInventoryRev();
}

installRenameRefreshHandler(refreshAfterRename);
installFavoritesPageDoor({ createPage, favoritesArrangementPage, favoritesArrangementBlocks });

/** Rename a page, asking first what the backend's rename planner says the
 *  rename needs (`rename_offer`; the window never re-derives it, M-Q6):
 *  - `to` is one other page's (its file, or a journal day under any date
 *    spelling, M-Q7): confirm a merge into it as OG Logseq does (GH #327,
 *    `merge-pages!`): the backend appends the source's blocks, unites aliases,
 *    rewrites references and trashes the source in one transaction; a `from`
 *    with no file only has its references repointed. When both pages have a
 *    `tags::` line, the confirm names the united tags, and the merge's helper
 *    first writes them (D-20261116-TAGH, `renameHelpers.ts`).
 *  - `to` is only other pages' alias (r6 O3): the alias dialog shows the
 *    component and the requests the model allows, each with its effect
 *    (D-20261115-HELP); each merge choice (one per component page the model
 *    allows) is that merge's confirm, its "use the name for this page"
 *    removes the alias from the declaring pages first.
 *  - `from` is a day (O0/O2): the day-move dialog offers to move its notes to
 *    `to` instead (`moveDayNotes`, D-20261111-CMDF): `{ moved }` names the
 *    page that received them and its published file path; when that file changed while the
 *    dialog was open, this same rename is asked again.
 *  - several files claim a touched name: the contested dialog offers the file
 *    merge into the file the user keeps (`mergeContested`, D-20261019-M2(6)),
 *    then this same rename is asked again.
 *  - refused otherwise (O0 to O4): `{ refused }`, worded by
 *    `renameOutcomeMessage`; nothing is written.
 *  A helper's edits are ordinary page edits through the guarded save; when the
 *  request after them does not happen (refused, busy, an unsaved page, an
 *  error), each helper property that still holds the helper's value gets its
 *  old value back and is saved again (other typing stays), so no half-done
 *  helper is left (an `uncertain` rename keeps them: it may have committed; a
 *  graph switch leaves the old graph's files as the saves left them). `cancelled`: the user declined, the graph changed, or a typed
 *  refusal was already shown with its recovery action. The other outcomes are
 *  `renamePageOnDisk`'s. `onRefreshed` receives the graph owner captured after
 *  the rename's refresh. The answer is not re-asked after the dialog: the
 *  helper checks each page still reads what the backend read, and the rename
 *  re-plans and refuses if the graph changed. Other backend errors reject.
 *  `onRecovered` finishes the initiating surface after a later recovery click
 *  succeeds. Cost: one rename plan for the question (plus the dialog's plans),
 *  a dialog when merging, the helper's edits, plus the rename; a recovery
 *  click adds one ordinary exact-file save before repeating that same request
 *  (helper edits included). */
export async function renameOrMergePage(
  from: string, to: string, target?: RenameTarget, onRefreshed?: (owner: Owner) => void,
  onRecovered?: (outcome: "renamed" | "merged") => void,
): Promise<RenameOutcome> {
  const owner = bindingOwner();
  const expected = target?.path ?? target?.expectedPath;
  let asked: Owned<RenameOffer>;
  try {
    asked = await readOwned(owner, backend().renameOffer(from, to, expected));
  } catch (error) {
    if (!owner() || showRewriteRefusal(error)) return "cancelled";
    throw error;
  }
  if (asked.kind === "stale") return "cancelled";
  const offer = asked.value;
  let into: string | undefined;
  let name = to;
  let edits: HelperEdit[] = [];
  const tagEdits = (tags: TagUnion | null, survivor: string, journal: boolean): HelperEdit[] => tags ? [
    { page: survivor, journal, key: "tags", before: tags.survivor, after: tags.united },
    { page: from, journal: target?.pageKind === "journal", key: "tags", before: tags.source, after: null },
  ] : [];
  switch (offer.kind) {
    case "refused": return { refused: offer.reason };
    case "dayMove": {
      const moved = await moveDayNotes(from, offer);
      // The destination changed while the dialog was open: ask with the new facts.
      return moved === "again" ? renameOrMergePage(from, to, target, onRefreshed, onRecovered) : moved ?? "cancelled";
    }
    case "contested": {
      const merged = await mergeContested(from, to, offer);
      if (!merged || "refused" in merged || !owner()) return "cancelled";
      const kept = merged.kept;
      // The renamed file may be one merged into the kept one.
      const next = target && expected && expected !== kept && offer.files.includes(expected)
        ? { ...target, ...(target.path ? { path: kept } : { expectedPath: kept }) }
        : target;
      return renameOrMergePage(from, to, next, onRefreshed, onRecovered);
    }
    case "merge": {
      const question = t("graph-page-already-exists-merge-into", { to: offer.name, from: from });
      const text = offer.tags ? `${question}\n\n${t("graph-merge-unites-tags", { tags: offer.tags.united })}` : question;
      const confirmed = await readOwned(owner, backend().confirm(text, { okLabel: t("confirm-merge-pages"), cancelLabel: t("confirm-cancel") }));
      if (confirmed.kind === "stale" || !confirmed.value) return "cancelled";
      into = offer.into;
      edits = tagEdits(offer.tags, offer.name, offer.journal);
      break;
    }
    case "alias": {
      const answer = await askAliasDialog(from, to, offer);
      if (!owner() || !answer) return "cancelled";
      const merge = answer === "own" ? undefined : offer.merges.find((choice) => choice.into === answer.merge);
      if (merge) {
        into = merge.into;
        name = merge.name;
        edits = tagEdits(merge.tags, merge.name, merge.journal);
      } else if (answer === "own" && offer.own) {
        edits = offer.own.edits.map(({ page, journal, key, before, after }) => ({ page, journal, key, before, after }));
      }
      break;
    }
    case "untitled": return "cancelled"; // no name was given
    case "rename": break;
  }
  // One request with its helper edits; a recovery click repeats both.
  const perform = async (saveFirst?: string): Promise<Awaited<ReturnType<typeof renamePageOnDisk>> | "cancelled"> => {
    let applied: AppliedEdits | null = null;
    if (edits.length) {
      applied = await applyHelperEdits(edits);
      if (!applied) return "cancelled";
    }
    try {
      // The graph may have changed during the saves: no rename in another graph.
      if (!owner()) return "cancelled";
      const done = await renamePageOnDisk(from, name, target, into, onRefreshed, saveFirst);
      if (done !== "renamed" && done !== "merged" && done !== "uncertain") await applied?.putBack();
      return done;
    } catch (error) {
      await applied?.putBack();
      throw error;
    } finally {
      applied?.release(); // the helper's pages stay loaded through the request and its put-back
    }
  };
  const retry = async (file: string) => {
    if (!owner()) return;
    try {
      const done = await perform(file);
      if (done === "stale" || done === "cancelled") return;
      const message = renameOutcomeMessage(done, from, name);
      if (message) showRenameNotice(message, done === "unchanged" ? "info" : "error");
      else if (done === "renamed" || done === "merged") onRecovered?.(done);
    } catch (error) { if (owner()) throw error; }
  };
  try {
    const done = await perform();
    return done === "stale" ? "cancelled" : done;
  } catch (error) {
    if (owner() && showRewriteRefusal(error, retry)) return "cancelled";
    throw error;
  }
}

/** The rename a typed title asks for: the title bar's ({@link renameOrMergePage}). */
export async function renameToTitle({ name, path }: { name: string; path?: string }, title: string, still: () => boolean): Promise<{ name: string; merged: boolean } | null> {
  const owner = bindingOwner();
  try {
    const offer = title ? null : await readOwned(owner, backend().renameOffer(name, "", path));
    if (offer?.kind === "stale") return null;
    const to = offer?.value.kind === "untitled" ? offer.value.name : title;
    if (pageIdentityKey(to) === pageIdentityKey(name)) return { name, merged: false };
    const outcome = await renameOrMergePage(name, to, { name, pageKind: "page", expectedPath: path, still } as RenameTarget);
    if (outcome === "renamed" || outcome === "merged") return { name: to, merged: outcome === "merged" };
    const message = owner() && renameOutcomeMessage(outcome, name, to);
    if (message) showRenameNotice(message, "error");
  } catch (error) {
    if (owner()) showRenameNotice(msg("page-ui-rename-failed", { value1: String(error) }), "error");
  }
  return null;
}

/** The user-facing message for a rename that did not rename, or null (for
 *  `renamed`, `merged` and `cancelled`). `unchanged` is worded by its cause: a
 *  spelling already in use, or a name no file and no reference uses. */
export function renameOutcomeMessage(outcome: RenameOutcome, from: string, to: string): Msg | null {
  if (typeof outcome === "object" && "refused" in outcome) {
    return renameRefusalMessage(outcome.refused);
  }
  if (typeof outcome === "object" && "moved" in outcome) return null;
  if (typeof outcome === "object") {
    return renameRefusalMessage({ kind: "pageWriteUnsaved", page: outcome.unsaved, mention: outcome.mentions ? from : undefined });
  }
  switch (outcome) {
    case "unchanged": return from.trim() === to.trim()
      ? msg("rename-unchanged-spelling", { to })
      : msg("rename-unchanged-unused", { from });
    case "busy": return renameRefusalMessage({ kind: "pageWriteBusy", scope: "graph" });
    case "uncertain": return msg("rename-uncertain", { from, to });
    default: return null;
  }
}

type JournalTemplateEnsureResult = "ready" | "deferred" | "stale" | "reread" | { kind: "error"; error: unknown };

type JournalTemplateOwner = { root: string; epoch: number; day: number; template: string };
/** What today's page may still receive. `blank`: the loaded instance seen empty;
 * only the user's own typing on that instance makes it `typed` (the page's name).
 * `unmet`: the last lookup brought no template. `reread`: the one second look
 * is used. `done`: nothing is added any more. */
type TemplateDay = { day: number; blank?: number; typed?: string; unmet?: "missing" | "failed"; reread?: boolean; done?: boolean };
let today: TemplateDay | undefined;
let journalTemplateFlight: { owner: JournalTemplateOwner; promise: Promise<JournalTemplateEnsureResult> } | null = null;
const [pendingJournalTemplate, showPending] = graphScopedSignal<string>();
/** The page whose early text is waiting for the daily template, or null. O(1). */
export { pendingJournalTemplate };
clearOnBindingInvalidated(() => { today = undefined; journalTemplateFlight = null; });

/** The template today's journal gets, or none: the one answer to "does this graph
 * make a journal page by itself?". Without journals (`:feature/enable-journals?
 * false`) no day is made, as in Logseq (`create-today-journal!`). */
export function dailyTemplate(): string | null {
  const meta = graphMeta();
  return isPublishedExport() || meta?.enable_journals === false ? null : meta?.default_journal_template || null;
}

function templateDay(day: number): TemplateDay {
  if (today?.day !== day) { showPending(null); today = { day }; }
  return today;
}

function templateOwnerCurrent(owner: JournalTemplateOwner): boolean {
  const meta = graphMeta();
  return !!meta && meta.root === owner.root && dailyTemplate() === owner.template
    && graphEpoch() === owner.epoch && localDayKey() === owner.day;
}

function settle(day: TemplateDay): "ready" {
  day.done = true;
  if (today === day) showPending(null);
  return "ready";
}

/** No template came: a day the user typed in is settled, so nothing arrives
 * beneath their notes later; an untouched day waits for the template. */
function unmet(day: TemplateDay, why: "missing" | "failed"): void {
  if (day.typed) settle(day); else day.unmet = why;
}

/** Whether today's page may receive the template now (null), later ("deferred")
 * or never ("ready"). `day.typed` then says where: beneath the user's text, else
 * in place of the empty page. The page's text is read only while it is still
 * empty, or for `slot`, the page a landing is about to write. */
function templateStop(day: TemplateDay, slot?: string): "ready" | "deferred" | null {
  if (day.done) return "ready";
  const page = (slot ? loadedPage(slot) : undefined) ?? mainPages().find((p) => p.day === day.day) ?? loadedPage(journalClock.title());
  if (!page) return day.typed ? settle(day) : null;
  const draft = journalDraft(page.name);
  if (day.typed && (draft.held || day.typed !== page.name || day.blank !== draft.instance)) return settle(day);
  if (!day.typed || slot) {
    if (draft.editing) void docNode(draft.editing)?.raw; // wake on the first letter
    const written = untrack(() => journalHasContent(page.roots, (id) => docNode(id)?.raw ?? "", (id) => docNode(id)?.children ?? []));
    if (!written) day.typed = undefined;
    else if (!day.typed) {
      if (day.unmet || !draft.editing || day.blank !== draft.instance) return settle(day);
      day.typed = page.name;
      if (journalTemplateFlight?.owner.day === day.day) showPending(page.name);
    }
  }
  if (day.typed) return draft.settling ? "deferred" : null;
  if (!draft.dirty && draft.instance !== null) day.blank = draft.instance;
  return draft.held || draft.editing || draft.dirty || draft.settling ? "deferred" : null;
}

/** Single graph-scoped owner for applying `:default-templates :journals` to
 * today's journal. Waits for `listTemplates(name)` (`Publication::Ready`)
 * first so disk wins over a stale launch checkpoint, then reads `journalDay` at
 * Ready and expands template variables. An empty page is written through the
 * guarded `createPage` door with a post-open `refusedNow` check; text the user
 * typed meanwhile stays, and the template goes beneath it as its own undo step
 * (beyond Logseq). Concurrent callers for the same `(graphEpoch, day)` share
 * one flight; unmounting a Journals surface never cancels it. */
export async function ensureJournalTemplateForDay(
  date: Date = journalClock.now(),
): Promise<JournalTemplateEnsureResult> {
  const meta = graphMeta(), template = dailyTemplate();
  if (!meta || !template) return "ready";
  const owner: JournalTemplateOwner = { root: meta.root, epoch: graphEpoch(), day: localDayKey(date), template };
  if (!templateOwnerCurrent(owner)) return "stale";
  const day = templateDay(owner.day);
  if (journalTemplateFlight && journalTemplateFlight.owner.root === owner.root && journalTemplateFlight.owner.epoch === owner.epoch
      && journalTemplateFlight.owner.day === owner.day && journalTemplateFlight.owner.template === owner.template)
    return journalTemplateFlight.promise;
  const early = templateStop(day);
  if (early) return early;

  const binding = captureBinding();
  day.unmet = undefined;
  const failed = (error: unknown): JournalTemplateEnsureResult => {
    if (!templateOwnerCurrent(owner)) return "stale";
    unmet(day, "failed");
    recordFeedReason("template-error", error);
    pushToast(msg("page-ui-journal-template-not-applied", { error: String(error) }), "error");
    return { kind: "error", error };
  };
  const promise = (async (): Promise<JournalTemplateEnsureResult> => {
    try {
      const templatesRev = untrack(() => changed("templates"));
      const current = () => templateOwnerCurrent(owner) && untrack(() => changed("templates")) === templatesRev;
      const templates = await readOwned(graphOwner(), backend().listTemplates(owner.template));
      if (templates.kind === "stale" || !current()) return "stale";
      const tmpl = templates.value.find((t) => t.name === owner.template);
      if (!tmpl) { unmet(day, "missing"); return "ready"; }
      // The user's own save must not move the file between this read and the append.
      if (day.typed) await flushPage(day.typed);
      const page = await readOwned(graphOwner(), backend().journalDay(owner.day));
      if (page.kind === "stale" || !current()) return "stale";
      const selected = selectedJournalDay(page.value);
      if (!selected) return "deferred";
      const existing = selected.page;
      if (!day.typed && journalHasContent(existing.blocks)) return settle(day);
      await prepareTemplateVars();
      const input = journalWorkingPage(existing, selected.target);
      const resolve = (b: BlockDto): BlockDto => ({
        id: "", raw: applyTemplateVars(b.raw, existing.title), collapsed: b.collapsed, children: b.children.map(resolve),
      });
      const prepared = journalTemplatePage(existing.title, tmpl.blocks.map(resolve), existing);
      if (!current()) return "stale"; // midnight may pass during the expansion too
      const stop = templateStop(day, input.name);
      if (stop) return stop;
      if (day.typed) {
        // Synchronous from the check above to the insertion, so no input can fall between.
        const live = loadedPageByPath(selected.target.path);
        const sameFile = live?.name === day.typed && live.name === input.name
          && journalDraft(live.name).rev === (existing.rev ?? null) && (selected.target.proposed || !!existing.rev);
        if (sameFile && insertOutlineAfter(live.roots.at(-1)!, prepared.blocks)) return settle(day);
        if (!day.reread) { day.reread = true; return "reread"; }
        recordFeedReason("template-error", "append refused");
        return settle(day);
      }
      if (ensurePageLoaded(input, true)) return "deferred";
      const refusedNow = () => {
        if (!current()) return "stale-binding" as const;
        const now = templateStop(day, input.name);
        if (now === "ready" || day.typed) return "page-dirty" as const;
        return now ? "page-saving" as const : null;
      };
      let createErr: unknown;
      try {
        await createPage(input.name, { ...prepared, name: existing.name }, {
          baseRev: existing.rev ?? null, bindingGeneration: binding.backendGeneration, requireExpected: true, refusedNow,
        });
      } catch (error) { createErr = error; }
      if (createErr instanceof CreatePageRefusal) {
        if (createErr.reason === "stale-binding" || createErr.reason === "graph-changed") return "stale";
        if (createErr.reason === "page-dirty") return day.typed ? "stale" : "deferred";
        if (createErr.reason === "page-saving" || createErr.reason === "page-conflicted" || createErr.reason === "graph-rewrite") return "deferred";
        return failed(createErr);
      }
      // A conflict stays for the user to settle in the bar: picking the disk side here could drop text they sent.
      if (isConflicted(input.name) || (createErr !== undefined && errorFamily(createErr) === "conflict")) {
        const fresh = await readOwned(graphOwner(), backend().journalDay(owner.day));
        if (fresh.kind === "stale" || !templateOwnerCurrent(owner)) return "stale";
        const now = selectedJournalDay(fresh.value);
        if (now && journalHasContent(now.page.blocks)) return settle(day);
      }
      if (createErr !== undefined) return failed(createErr);
      settle(day);
      return templateOwnerCurrent(owner) ? "ready" : "stale";
    } catch (error) {
      return failed(error);
    }
  })();
  const flight = { owner, promise };
  journalTemplateFlight = flight;
  if (day.typed) showPending(day.typed);
  try { return await promise; }
  finally { if (journalTemplateFlight === flight) { journalTemplateFlight = null; showPending(null); } }
}

/** Trigger for today's configured daily journal template. Never rejects; a
 * failure is reported by the lookup (GH #811). Retries once on "stale" while
 * the same day stays eligible; "reread", which a day gives once, is always
 * followed. Resolves when nothing more is coming for `date`'s day now: the
 * template is on disk, or it cannot be added yet or at all. A capture waits for
 * that (GH #1095); a `date` other than today resolves at once. */
export async function requestDailyJournalTemplate(date?: Date, retried = false): Promise<void> {
  if (!dailyTemplate() || backend().graphBindingGeneration() === 0) return;
  const target = date ?? journalClock.now(), day = localDayKey(target), epoch = graphEpoch();
  const ensured = await ensureJournalTemplateForDay(target);
  if ((ensured === "reread" || (ensured === "stale" && !retried)) && graphEpoch() === epoch && localDayKey() === day
      && !!dailyTemplate() && !templateDay(day).done) {
    await requestDailyJournalTemplate(target, true);
  }
}
installDayTemplate((day) => requestDailyJournalTemplate(localDateFromDayKey(day)));

/** Install the window's single graph-scoped daily journal template owner.
 * Runs independently of whether any Journals surface is mounted. */
export function installDailyJournalTemplate(): () => void {
  return createRoot((dispose) => {
    createEffect(() => {
      graphEpoch(); changed("templates");
      if (dailyTemplate()) untrack(() => requestDailyJournalTemplate());
    });
    onDayRollover(() => requestDailyJournalTemplate());
    let waiting = false;
    createEffect(() => {
      graphEpoch();
      if (!dailyTemplate()) { waiting = false; showPending(null); return; }
      mainPages(); pendingJournalTemplate(); // a new day's page, or a lookup that ended, asks again
      const day = templateDay(localDayKey()), stop = templateStop(day);
      if (stop) waiting = stop === "deferred";
      else if (waiting && !journalTemplateFlight) {
        waiting = false;
        if (day.unmet !== "missing") untrack(() => requestDailyJournalTemplate());
      }
    });
    return dispose;
  });
}

function moveRefused(refusal: MoveRefusal): void {
  const [reason, detail] = refusal.reason === "unsaved"
      ? refusal.pages.length ? [refusal.reason, refusal.pages.join(", ")] : ["unsaved-unknown", ""]
    : refusal.reason === "disk-full" ? [refusal.reason, ""]
    : refusal.reason === "not-opened" ? [refusal.reason, `${refusal.path} (${refusal.error})`]
    : refusal.reason === "failed" || refusal.reason === "halted" ? ["failed", refusal.error]
    : [refusal.reason, refusal.path];
  pushToast(msg("graph-move-refused", { reason, detail }), "error");
}

/** Move the open graph into a folder the user picks (Android: out of the storage
 * that is erased with an app), after showing the whole new path. The old folder
 * stays until the user deletes it. Every refusal leaves a notice and the graph
 * open where it was. Cost: the graph's bytes copied and compared, then an open. */
export async function moveGraph(): Promise<void> {
  const owner = bindingOwner();
  const from = graphMeta()?.root;
  if (!from) return;
  try {
    const chosen = await chooseNewGraphParent("move");
    if (chosen.kind === "aborted" || !owner()) return;
    const to = await readOwned(owner, backend().moveDestination(chosen.dir));
    if (to.kind === "stale") return;
    const confirmed = await readOwned(owner, backend().confirm(t("graph-move-confirm", { path: to.value }),
      { okLabel: t("graph-home-move"), cancelLabel: t("confirm-cancel") }));
    if (confirmed.kind === "stale" || !confirmed.value) return;
    if ((await loadGraphPath(from, { moveInto: { parent: chosen.dir, to: to.value } })).kind === "aborted") return;
    pushToast(msg("graph-move-done", { path: graphMeta()?.display_root ?? to.value }), "success", {
      sticky: true, action: { label: msg("graph-home-delete-old"), run: () => void deleteOldGraphCopy(from) },
    });
  } catch (error) {
    moveRefused({ reason: "failed", error: String(error) });
  }
}

/** Android's file-access permission as its settings name it. */
const accessSetting = (ordinaryPermission: boolean | undefined) => ({ setting: ordinaryPermission ? "storage" : "all-files" });

/** Open a graph chosen with the desktop folder picker or the Android/iOS graph
 * picker. Android may request all-files access and return aborted until
 * granted; iOS refuses folders outside the app's On My iPhone / iCloud Drive
 * containers with an info toast and returns aborted. Cancellation,
 * permission refusal and stale ownership return aborted; a successful pick
 * delegates to loadGraphPath, which flushes the old graph before switching.
 * Desktop picker errors reject; graph-load cost follows graph files. */
export async function switchGraph(): Promise<LoadGraphPathOutcome> {
  const owner = bindingOwner();
  const platform = await platformKind();
  if (!owner()) return { kind: "aborted" };
  if (platform === "android" || platform === "ios") {
    let result;
    try {
      const picked = await readOwned(owner, backend().pickGraphFolder());
      if (picked.kind === "stale") return { kind: "aborted" };
      result = picked.value;
    } catch (e) {
      const platformName = platform === "android" ? "Android" : "iOS";
      pushToast(msg("graph-couldn-t-open-the-folder-picker", { platform: platformName, error: String(e) }), "error");
      return { kind: "aborted" };
    }
    // Diagnostic breadcrumbs (visible in `adb logcat`, chromium console channel):
    // an intermittent first-run stall on "Opening…" — these pin down whether the
    // native picker returned and whether the graph parse completed or hung.
    // I-5: console text stays fixed, so each platform spells its own line.
    if (platform === "android") console.info("[tine/android] pickGraphFolder completed");
    else console.info("[tine/ios] pickGraphFolder completed");
    if (result.status === "picked") {
      if (result.path) {
        if (platform === "android") console.info("[tine/android] loadGraphPath: start");
        else console.info("[tine/ios] loadGraphPath: start");
        const outcome = await openPickedGraphPath(result.path);
        if (platform === "android") console.info("[tine/android] loadGraphPath: done");
        else console.info("[tine/ios] loadGraphPath: done");
        return outcome;
      }
      return { kind: "aborted" };
    }
    if (platform === "android" && result.status === "local-folder-required") {
      pushToast(
        msg("graph-tine-needs-a-folder-on-the-device-s"),
        "error"
      );
    }
    if (
      platform === "android" &&
      (result.status === "permission-requested" || result.status === "permission-needed")
    ) {
      pushToast(msg("graph-grant-all-files-access-for-tine-then", accessSetting(result.ordinary_permission)), "info");
    }
    if (platform === "ios" && result.status === "refused") {
      pushToast(
        msg("graph-choose-a-folder-inside-on-my-iphone", { app: APP_IOS_DISPLAY_NAME }),
        "info"
      );
    }
    return { kind: "aborted" };
  }
  const picked = await readOwned(owner, backend().pickFolder());
  if (picked.kind === "stale") return { kind: "aborted" };
  return picked.value ? openPickedGraphPath(picked.value) : { kind: "aborted" };
}

/** Open a folder the picker returned; a failure becomes a sticky toast whose
 * Retry reopens this same path (never the picker) and the call resolves
 * aborted. Cost follows loadGraphPath. */
async function openPickedGraphPath(path: string): Promise<LoadGraphPathOutcome> {
  try {
    return await loadGraphPath(path);
  } catch (error) {
    reportGraphOpenFailure(error, () => void openPickedGraphPath(path));
    return { kind: "aborted" };
  }
}

/** Ask the user to pick the folder a new, cloned or moved graph goes into. Android
 * asks for file access first and refuses a folder it deletes together with an
 * app; iOS refuses folders outside the app's On My iPhone / iCloud Drive
 * containers. Cancellation, a refusal (which leaves a notice) and stale
 * ownership return aborted; picker errors reject. One native round trip, two on iOS. */
export async function chooseNewGraphParent(purpose: "create" | "move" = "create"): Promise<{ kind: "chosen"; dir: string } | { kind: "aborted" }> {
  const owner = bindingOwner();
  const platform = await platformKind();
  if (!owner()) return { kind: "aborted" };
  let dir: string | null;
  if (platform !== "desktop") {
    const picked = await readOwned(owner, backend().pickGraphFolder());
    if (picked.kind === "stale") return { kind: "aborted" };
    if (picked.value.status === "refused") {
      pushToast(
        msg("graph-choose-a-folder-inside-on-my-iphone", { app: APP_IOS_DISPLAY_NAME }),
        "info"
      );
      return { kind: "aborted" };
    }
    if (picked.value.status === "local-folder-required") {
      pushToast(msg("graph-tine-needs-a-folder-on-the-device-s"), "info");
      return { kind: "aborted" };
    }
    if (picked.value.status === "permission-requested" || picked.value.status === "permission-needed") {
      pushToast(msg("graph-grant-all-files-access-for-tine-then", accessSetting(picked.value.ordinary_permission)), "info");
      return { kind: "aborted" };
    }
    if (picked.value.status === "picked" && picked.value.removed_with_app) {
      pushToast(msg("graph-new-graph-folder-removed-with-app", { purpose }), "error");
      return { kind: "aborted" };
    }
    dir = picked.value.status === "picked" ? picked.value.path : null;
  } else {
    const picked = await readOwned(owner, backend().pickFolder("Choose where to create your new graph"));
    if (picked.kind === "stale") return { kind: "aborted" };
    dir = picked.value;
  }
  if (!dir) return { kind: "aborted" };
  if (platform === "ios") {
    let prepared;
    try {
      const result = await readOwned(owner, backend().prepareGraphFolder(dir));
      if (result.kind === "stale") return { kind: "aborted" };
      prepared = result.value;
    } catch (error) {
      pushToast(msg("graph-couldn-t-prepare-the-icloud-location", { error: String(error) }), "error", { sticky: true });
      return { kind: "aborted" };
    }
    if (prepared.status !== "ready") {
      pushToast(
        msg("graph-tineoutline-can-only-create-graphs-inside-on", { app: APP_IOS_DISPLAY_NAME }),
        "error",
        { sticky: true }
      );
      return { kind: "aborted" };
    }
    dir = prepared.path ?? dir;
  }
  return { kind: "chosen", dir };
}

/** Create a demo graph and open it. The user picks its folder first
 * (`chooseNewGraphParent`); on Android Tine asks for file access and proposes a
 * folder, which the name prompt shows and can change; a proposed folder that cannot
 * be used leads to the picker instead. Then navigate to Welcome to Tine. Cancellation
 * returns aborted. A created directory can remain if opening fails; today's
 * narrated journal seed is best effort and its failure does not change a
 * loaded outcome. Picker, creation and opening errors toast and return aborted.
 * Cost follows graph creation, templates and the graph load. */
export async function createNewGraph(): Promise<LoadGraphPathOutcome> {
  const owner = bindingOwner();
  let root: string;
  let displayRoot: string | undefined;
  let appStorage: string | undefined;
  let inAppStorage = false;
  try {
    const placeIn = async (dir: string, inApp: boolean, ordinaryPermission?: boolean): Promise<NewGraphPlace | null> => {
      if (inApp) appStorage = dir;
      const suggested = await readOwned(owner, backend().suggestGraphName(dir));
      return suggested.kind === "stale" ? null : { dir, inApp, ordinaryPermission, suggestion: suggested.value };
    };
    const pickFolder = async () => {
      const chosen = await chooseNewGraphParent();
      return chosen.kind === "aborted" || !owner() ? null : placeIn(chosen.dir, false);
    };
    const allowAccess = async () => {
      try {
        const parent = await readOwned(owner, backend().requestGraphParent());
        return parent.kind === "stale" ? null
          : await placeIn(parent.value.path, parent.value.in_app_storage, parent.value.ordinary_permission);
      } catch (error) {
        if (owner()) pushToast(msg("graph-new-graph-folder-unusable", { error: String(error) }), "error");
      }
      return owner() ? pickFolder() : null;
    };
    const android = await platformKind() === "android";
    const place = await (android ? allowAccess() : pickFolder());
    if (!place || !owner()) return { kind: "aborted" };
    const created = await askGraphName(place, async (dir, name) => {
      if (!owner()) return null;
      inAppStorage = dir === appStorage;
      const result = await writeOwned(owner, backend().createGraph(dir, name));
      if (result.kind === "stale") return null;
      if (typeof result.value === "string") return result.value;
      displayRoot = result.value.display_root;
      return result.value.root;
    }, android ? { allowAccess, pickFolder } : undefined);
    if (created === null || !owner()) return { kind: "aborted" };
    root = created;
  } catch (e) {
    pushToast(msg("graph-couldn-t-create-the-graph", { graphState: graphMeta() ? "open" : "none", error: String(e) }), "error");
    return { kind: "aborted" };
  }
  const openAction = { label: msg("graph-open-graph"), run: () => void openPickedGraphPath(root) };
  let loaded: LoadGraphPathOutcome;
  try {
    loaded = await loadGraphPath(root);
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    pushToast(msg("graph-created-the-graph-at-but-couldn-t", { root: displayRoot ?? root, detail: detail }), "error", {
      action: openAction,
    });
    return { kind: "aborted" };
  }
  if (loaded.kind === "aborted") {
    pushToast(msg("graph-created-the-graph-at-but-it", { root: displayRoot ?? root }), "info", {
      sticky: true, action: openAction,
    });
    return loaded;
  }
  if (loaded.kind === "focused_existing") {
    pushToast(msg("graph-created-the-graph-at-and-focused-its", { root: displayRoot ?? root }), "success");
    return loaded;
  }
  if (loaded.kind === "already_current") {
    pushToast(msg("graph-created-the-graph-at-it-is", { root: graphMeta()?.display_root ?? displayRoot ?? loaded.root }), "success");
    return loaded;
  }
  if (inAppStorage) noteGraphHomeTold(); // the name prompt just said it
  pushToast(msg("graph-created-and-opened-the-graph-at", { root: graphMeta()?.display_root ?? displayRoot ?? loaded.root }), "success");
  // Keep demo seeding scoped to the created root, as before; the message
  // describes the load outcome even when the backend returns a different path.
  if (loaded.root !== root) return loaded;
  const loadedOwner = bindingOwner();
  await seedTodayJournal();
  if (!loadedOwner()) return { kind: "aborted" };
  open(fromRow({ name: "Welcome to Tine", pageKind: "page" })); // land on the tour, not the empty journal feed
  return loaded;
}

/** Give a freshly-created demo graph a friendly today's-journal entry so the
 *  Journals view isn't empty on first open. The caller awaits this best-effort seed. */
async function seedTodayJournal(): Promise<void> {
  const binding = captureBinding();
  const owner = bindingOwner();
  try {
    const page = await readOwned(owner, backend().journalDay(localDayKey()));
    if (page.kind === "stale") return;
    const selected = selectedJournalDay(page.value);
    if (!selected || journalHasContent(selected.page.blocks)) return;
    const existing = selected.page;
    const input = journalWorkingPage(existing, selected.target);
    if (ensurePageLoaded(input, true)) return;
    const demo = "👋 This is **today's journal** — your daily notes land here. Try your quick-capture hotkey, or open [[Welcome to Tine]] for the tour.";
    const seed = journalTemplatePage(existing.title, [{ id: "", raw: demo, collapsed: false, children: [] }]);
    await createPage(input.name, { ...seed, name: existing.name }, {
      baseRev: existing.rev ?? null,
      bindingGeneration: binding.backendGeneration,
    });
  } catch {
    // Best-effort seed; the caller awaited this attempt.
  }
}
