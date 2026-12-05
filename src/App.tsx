import { Rich } from "./i18n/Rich";
import type { ShortcutBinding } from "./shortcutBindings";
import { installTineLinks } from "./deepLinkNavigation";
import { installShareIngest } from "./shareIngest";
import { DeepLinkGraphChoice } from "./components/DeepLinkGraphChoice";
import { resizeSidebar, commitSidebarWidth } from "./sidebarSizing";
import { For, Match, Show, Suspense, Switch, createEffect, createMemo, createSignal, lazy, on, onCleanup, onMount, type JSX } from "solid-js";
import { Sidebar } from "./components/Sidebar";
import { JournalsIcon } from "./components/JournalsIcon";
import { ShareIcon } from "./components/ShareIcon";
import { PageView, reloadJournalsFeedFromStart, type JournalsFeedOwner } from "./components/Page";
import { QueryWorkspace } from "./components/QueryWorkspace";
import { ConflictOverview } from "./components/ConflictOverview";
import { AllPages } from "./components/AllPages";
import { Namespaces } from "./components/Namespaces";
import { AllGraphs } from "./components/AllGraphs";
// pdf.js (~hundreds of KB) is heavy and most sessions never open a PDF — load
// the viewer only when one is opened.
const KeyedPdfViewer = lazy(() =>
  import("./components/PdfViewer").then((m) => ({ default: m.KeyedPdfViewer }))
);
import { TabBar, tabDropHighlightsPane, tabSplitPreviewSideForPane } from "./components/TabBar";
import { WorkspaceSwitcher } from "./components/WorkspaceSwitcher";
import { TopbarOverflowMenu } from "./components/TopbarOverflowMenu";
import { toolbarActions, toolbarChoice, initToolbarChoice, type ToolbarActionId } from "./toolbarChoice";
import { createToolbarLayout } from "./toolbarLayout";
import { ToolbarActionIcon } from "./components/ToolbarActionIcon";
import { openWorkspaceMenu } from "./workspaceCreation";
import { WindowOverlays } from "./components/WindowOverlays";
import { closeAllWorkspaceWindows } from "./workspaceWindows";
import { CalendarJump } from "./components/CalendarJump";
import { ConflictBar } from "./components/ConflictBar";
import { installReloadOnFocus, refreshingFromDisk, subscribeWatcherFreshness, trackGraphChangeApplication } from "./reloadOnFocus";
import { subscribeAssetChanges } from "./assetRefresh";
import { initConflictPolicy } from "./conflictPolicy";
import { RightSidebar } from "./components/RightSidebar";
import { MobileKeyboardToolbar } from "./components/MobileKeyboardToolbar";
import { RenderedSelectionToolbar } from "./components/RenderedSelectionToolbar";
import {
  DrawerBackground,
  MobileDrawerController,
  MobileDrawerPanel,
  dismissDrawerAndRestore,
} from "./components/MobileDrawerShell";
import { InPageFind } from "./components/InPageFind";
import { installKeybindings } from "./keybindings";
import { installFileDrop } from "./filedrop";
import { installBlockSelectionDrag } from "./blockDrag";
import { applyCustomCssChange, applyGraphConfigChange, loadGraphPath } from "./graph";
import { pref } from "./prefs";
import { installPageIndex } from "./pageIndex";
import { installNameIndex } from "./nameIndex";
import { t, msg } from "./i18n";
import { scheduleAutomaticUpdateCheck, setUpdateExitGuard } from "./update";
import { flushCssEditor } from "./cssEditor";
import { WelcomeLayer } from "./components/Welcome";
import { FailureBoundary } from "./components/FailureBoundary";
import {
  flushSession, sameRoute, type PaneRouter, current as currentRouter, linkAuxClick, middleClickMouseDown, open,
  closePane, currentLayoutWindowId, firstPaneId, focusedPaneId, layoutHasMultiplePanes, layoutRoot,
  visibleLayoutNode, paneRouter, openPdf, openPdfNotes, layoutPaneIds, allPaneIds, setSplitRatio,
  type LayoutNode,
} from "./navigation";
import { writtenPage, type PdfRoute, type QueryRoute } from "./routeTypes";
import { PaneContext } from "./paneContext";
import { openJournalsFromClick } from "./journalsNavigation";
import { theme, toggleTheme, sidebarOpen, toggleSidebar, rightSidebarOpen, toggleRightSidebar, openSwitcher, sidebarWidth, openSettings, settingsOpen, welcomeOpen, closeWelcome, shortcutOverrides, wideMode, documentMode, focusMode, dimInactiveBlocks, exitFocusMode, installPaneTracker, refreshSyncConflicts, graphTransitioning, setGraphTransitioning, activeDrawer, completeActiveLeftNavigation, dismissMobileDrawer, setLeftSidebarOpen } from "./ui";
import { openShareDialog } from "./shareState";
import { graphMeta, firstLoadDone, setFirstLoadDone, graphEpoch, setStartupOpenFailure } from "./graphSession";
import { applyGraphChange, installAliasDraftRouteHandler, installExternalChangeUiHandler } from "./document";

installAliasDraftRouteHandler(name => open(writtenPage(name)));
import { pushToast } from "./toasts";
import { RootRecoveryNotice } from "./components/RootRecoveryNotice";
import { OwnerProtectionNotice } from "./components/OwnerProtectionNotice";
import { GitSyncNotice } from "./components/GitSyncNotice";
import { mobileDrawerMode, restoreDrawerFocus } from "./mobileDrawers";
import { dragOpeningMobileDrawer, settleMobileDrawer } from "./mobileDrawerMotion";
import { dismissTopTransient, topTransientLayer } from "./transientLayers";
import { applyZoom, installInterfaceZoomKeys, installInterfaceZoomWheel } from "./zoom";
import { flushAll, subscribeOwnerFlush, unsavedDrafts, unsavedPageCount, pageByName } from "./document";
import { paneSurface } from "./actions";
import { subscribeCurrentPage } from "./currentPage";
import { installQuickCaptureReceiver } from "./quickCaptureReceiver";
export { installQuickCaptureReceiver } from "./quickCaptureReceiver";
import { backend, isTauri } from "./backend";
import { isPublishedExport } from "./publishedBackend";
import { openPublishedPermalink, publishedPermalinkForWorkspace, replacePublishedPermalink } from "./publishedPermalink";
import { maybeShowDefenderHint } from "./defenderHint";
import { maybeShowGitIgnoreNotice } from "./gitIgnoreNotice";
import { bindingOwner, graphOwner, latestOwner, ownedWhen, readOwned, readOwnedResource, writeOwned, type Owned, type Owner } from "./owned";
import { focusedSurfaceOwner } from "./focusedSurface";
import { anchorDecision } from "./linkSchemePolicy";
import { parserFailed } from "./render/parse";
import { warnIfSoftwareRendering } from "./gpu";
import { initSmoothScroll } from "./smoothScroll";
import { initCopySettings } from "./copySettings";
import { initRefCompletionSettings } from "./refCompletionSettings";
import { initPasteSettings } from "./pasteSettings";
import { initHoverPreviewSettings } from "./hoverPreviewSettings";
import { initNavSettings, mobileNavigationAtBottom, showWorkspaces } from "./navSettings";
import { initCommentIdentity } from "./commentIdentity";
import { initCommentNamePrompt, probeGraphGit } from "./commentNamePrompt";
import { initLocalFileSettings } from "./localFileSettings";
import { loadLinkSchemeSettings } from "./linkSchemeSettings";
import { initAssetSettings } from "./assetSettings";
import { initMediaEditorSettings } from "./mediaEditorSettings";
import { initSpellcheckSettings } from "./spellcheckSettings";
import { initLinkDefault } from "./editor/linkDefault";
import { initCm6EditorSetting, preloadChosenEditor } from "./editor";
import { initNoteLayoutSetting } from "./noteLayoutSetting";
import { rootIsRtl } from "./render/textDirection";
import { initDebug, dbg, recordDiagnostic, recordSessionActive } from "./debug";
import { WindowControls, ResizeGrips, installWindowChrome, maximized } from "./components/WindowChrome";
import { initNativeChrome, isMac, isMobilePlatform, osDrawsWindowControls, touchGesturePlatform } from "./nativeChrome";
import { touchPrimary } from "./inputCapability";
import { pdfTakesOverPane, tabStripFits } from "./viewportClass";
import { paneSel, samePaneTarget } from "./paneSelect";
import { SurfaceContext } from "./components/Block";
import { endEdit } from "./editorController";
import { createAndroidRootCloseCoordinator, exitAndroidActivity, installAndroidBackHandler } from "./androidBack";
import { appBackAvailable, dispatchAppBack } from "./appBack";
import { installEdgeSwipe } from "./edgeSwipe";
import { createSafeCloseCoordinator } from "./safeClose";
import { leaveAllSeenPages } from "./seen/seenState";
import { openUnsavedRecovery } from "./unsavedRecovery";
import { UnsavedRecovery } from "./components/UnsavedRecovery";
import { currentPdfOwnership, drainPdfWork } from "./pdfOwnership";
import { hlsPageName } from "./pdf";
import type { InvalidRoute } from "./routeTypes";
import { installBackgroundFlush } from "./backgroundFlush";
import { installSessionActivity } from "./sessionActivity";
import { gitLifecycleEdge } from "./gitLifecycle";
import { initSettingsLayout } from "./settingsLayout";
import { initCodeDisplay } from "./codeDisplay";
import { initStickyParents } from "./stickyParents";
import { initContentWidths } from "./contentWidth";
import { MAIN_WINDOW_ID, isElementNode, isHTMLElementNode, isNodeValue, mainWindow, newResizeObserver, registeredWindows, requestFrame, useWindowId, windowOf } from "./windowRealm";


/** The single persistence transaction used by both desktop close and Android
 * root Back.  Callers choose only the final platform action. */
export const safeClose = createSafeCloseCoordinator({
  blurActive() {
    // Every Tine window: an editor focused in a workspace popup commits too.
    for (const win of registeredWindows()) {
      const active = win.document.activeElement;
      if (isHTMLElementNode(active)) active.blur();
    }
  },
  endEdit() {
    endEdit("graph-switch");
  },
  flushPdfWork: drainPdfWork,
  flushAll: async () => {
    const cssSaved = await flushCssEditor();
    const pagesSaved = await flushAll();
    return cssSaved && pagesSaved;
  },
  // GH #540: name the pages at risk; "Go back" opens the recovery panel (D-20261018-UI2c).
  confirmDiscard: (reason) => {
    const inventory = unsavedDrafts().map((p) => `• ${p.name} — ${p.state}`).join("\n");
    return backend().confirm(
      t("app-quit-without-saving-body", { reason, inventory: inventory || "empty" }),
      { title: t("app-quit-without-saving-title", { count: unsavedDrafts().length }), okLabel: t("confirm-discard-and-quit"), cancelLabel: t("confirm-go-back") },
    );
  },
  onDiscardDeclined: openUnsavedRecovery,
  recordDiscard: (reason) => recordDiagnostic("close_discarded_unsaved", { closeReason: reason, pages: unsavedPageCount() }),
  // `flushAll` already waited for publication (above); a page it could not
  // save keeps its host draft. The close only persists the session layout.
  markPagesSeen: leaveAllSeenPages,
  flushSession,
  setTransition: setGraphTransitioning,
  notifyPdfFailure: () => {
    pushToast(msg("app-couldn-t-save-pending-pdf-changes-the-graph"), "error");
  },
  notifyStillSaving: () => {
    pushToast(msg("app-still-saving-your-changes-closing-in"), "info");
  },
  notifyConfirmationFailure: () => {
    pushToast(msg("app-couldn-t-confirm-closing-the-window-your-unsaved"), "error");
  },
});

setUpdateExitGuard(safeClose);

// Master parity (AndroidRootClosePhase): once the frontend close is accepted the
// graph is durable, a failed activity exit keeps the transition shield, and the
// next Back retries only the exit, never the flush.
const androidRootClose = createAndroidRootCloseCoordinator(safeClose, {
  finishActivity: exitAndroidActivity,
  finishActivityFailed: () => pushToast(
    msg("app-tine-couldn-t-close-the-android-activity-tap"),
    "error",
  ),
});

async function closeAndroidRootSafely(): Promise<void> {
  await androidRootClose.request();
}

/** Capture the actual live Journals surfaces that justified a watcher restart.
 * The shared feed may be displayed in either half of a split; a main-router
 * check alone would let an old graph/navigation response land in that feed. */
function journalsFeedOwner(
  routes: Array<{ paneId: string; route: ReturnType<PaneRouter["route"]> }>
): JournalsFeedOwner | null {
  const epoch = graphEpoch();
  const owners = routes.filter((p) => p.route.kind === "journals");
  if (!owners.length) return null;
  return {
    graphEpoch: epoch,
    isLive: () =>
      graphEpoch() === epoch && owners.some((p) =>
        allPaneIds().includes(p.paneId) && sameRoute(paneRouter(p.paneId).route(), p.route)
      ),
  };
}

function requestJournalFeedWatcherRestart(
  routes: Array<{ paneId: string; route: ReturnType<PaneRouter["route"]> }>
) {
  const owner = journalsFeedOwner(routes);
  if (owner) void reloadJournalsFeedFromStart(owner);
}

installExternalChangeUiHandler(() => {
  const routes = allPaneIds().map((paneId) => ({ paneId, router: paneRouter(paneId), route: paneRouter(paneId).route() }));
  return {
    pageOpen: (name: string) => routes.some((p) => p.route.kind === "page" && p.route.name === name),
    journalsOpen: routes.some((p) => p.route.kind === "journals"),
    leaveRemovedPage: (name: string) => {
      // The removal may resolve after a read: leave only panes still on the exact route (name, kind, path) they
      // showed when the change was observed, never one the reader has since moved, even to a same-named file.
      for (const p of routes) {
        if (p.route.kind === "page" && p.route.name === name && allPaneIds().includes(p.paneId)
          && sameRoute(p.router.route(), p.route)) {
          if (p.router.canGoBack()) p.router.goBack();
          else if (!closePane(p.paneId)) open({ kind: "journals" }, "here", { router: p.router, inPlace: true });
        }
      }
    },
    restartJournalFeed: () => requestJournalFeedWatcherRestart(routes),
  };
});

export function PaneTree(props: { node: LayoutNode; path: number[] }): JSX.Element {
  const n = () => props.node;
  // Keyed leaf: PaneLeaf freezes its router (and its context providers) at
  // mount, so a leaf whose paneId changes IN PLACE (layout restore, sibling
  // collapse) must REMOUNT, not update — otherwise it keeps rendering the old
  // pane's router/tabs.
  const leafId = () => (n().kind === "pane" ? (n() as Extract<LayoutNode, { kind: "pane" }>).paneId : null);
  return (
    <Show
      when={n().kind === "split" ? (n() as Extract<LayoutNode, { kind: "split" }>) : null}
      fallback={
        <Show when={leafId()} keyed>
          {(id) => <PaneLeaf paneId={id} />}
        </Show>
      }
    >
      {(split) => {
        return (
          <div class={`pane-split pane-split-${split().dir}`}>
            <div class="pane-branch" style={{ flex: `0 0 ${split().ratio * 100}%` }}>
              <PaneTree node={split().children[0]} path={[...props.path, 0]} />
            </div>
            <PaneResizer dir={split().dir} path={props.path} />
            <div class="pane-branch" style={{ flex: `0 0 ${(1 - split().ratio) * 100}%` }}>
              <PaneTree node={split().children[1]} path={[...props.path, 1]} />
            </div>
          </div>
        );
      }}
    </Show>
  );
}

function PaneResizer(props: { dir: "row" | "col"; path: number[] }): JSX.Element {
  const windowId = useWindowId(); // the seam's path is relative to its own window's tree
  return (
    <div
      class={`pane-resizer pane-resizer-${props.dir}`}
      classList={{ "pane-seam-selected": samePaneTarget(paneSel(), { kind: "seam", path: props.path }) }}
      data-pane-seam-path={props.path.join(".")}
      data-pane-seam-dir={props.dir}
      onPointerDown={(e) => {
        e.preventDefault();
        const box = (e.currentTarget.parentElement as HTMLElement).getBoundingClientRect();
        const win = windowOf(e); // the drag continues in the seam's own window
        const onMove = (ev: PointerEvent) => {
          const raw =
            props.dir === "row"
              ? (ev.clientX - box.left) / Math.max(1, box.width)
              : (ev.clientY - box.top) / Math.max(1, box.height);
          setSplitRatio(props.path, raw, windowId);
        };
        const onUp = () => {
          win.removeEventListener("pointermove", onMove);
          win.removeEventListener("pointerup", onUp);
        };
        win.addEventListener("pointermove", onMove);
        win.addEventListener("pointerup", onUp);
      }}
    />
  );
}

// Highlight for a selected pane-edge SEGMENT: lives inside the owning pane so
// it spans exactly that pane's side (splitting it splits only this pane).
function PaneEdgeSegHighlight(props: { paneId: string }): JSX.Element {
  const side = () => {
    const t = paneSel();
    return t?.kind === "pane-edge" && t.paneId === props.paneId ? t.side : null;
  };
  return <Show when={side()}>{(s) => <div class={`pane-edge-seg pane-edge-seg-${s()}`} />}</Show>;
}

function PaneTabSplitPreview(props: { paneId: string }): JSX.Element {
  const side = () => tabSplitPreviewSideForPane(props.paneId);
  return (
    <Show when={side()}>
      {(s) => <div class={`pane-tab-split-preview pane-tab-split-preview-${s()}`} />}
    </Show>
  );
}

function PaneContent(props: { router: PaneRouter }): JSX.Element {
  return (
    <Switch fallback={<PageView />}>
      <Match when={props.router.route().kind === "query"}>
        <QueryWorkspace route={props.router.route() as QueryRoute} router={props.router} focusSource={focusedPaneId() === props.router.paneId} />
      </Match>
      <Match when={props.router.route().kind === "conflicts"}>
        <ConflictOverview router={props.router} />
      </Match>
      <Match when={props.router.route().kind === "all-pages"}>
        <AllPages router={props.router} />
      </Match>
      <Match when={props.router.route().kind === "namespaces"}>
        <Namespaces router={props.router} />
      </Match>
      <Match when={props.router.route().kind === "all-graphs"}>
        <AllGraphs />
      </Match>
    </Switch>
  );
}

/** A pane's `.main-content` scroller and its page column.
 *  Contract: `natural-content-overflow` is set exactly while the column's
 *  natural height exceeds the scroller's, re-measured on either one resizing.
 *  The end-of-page slack keys off that (app.css), so long pages keep 40% tail
 *  room through read/edit transitions and fitting panes never scroll (GH #369,
 *  #390). `identifyPane: false` omits `data-pane-id` (the multi-pane leaf
 *  carries it on its wrapper). */
function PaneScroller(props: {
  paneId: string;
  router: PaneRouter;
  class?: string;
  identifyPane?: boolean;
  children: JSX.Element;
}): JSX.Element {
  let scroller!: HTMLElement;
  let inner!: HTMLDivElement;
  const [naturalOverflow, setNaturalOverflow] = createSignal(false);
  const measure = () => {
    if (!scroller?.isConnected || !inner?.isConnected) return;
    setNaturalOverflow(inner.scrollHeight > scroller.clientHeight + 1);
  };
  onMount(() => {
    measure();
    const cancelFrame = requestFrame(scroller, measure);
    const observer = newResizeObserver(scroller, measure);
    if (!observer) {
      onCleanup(cancelFrame);
      return;
    }
    observer.observe(scroller);
    observer.observe(inner);
    onCleanup(() => {
      cancelFrame();
      observer.disconnect();
    });
  });
  return (
    <main
      class={`main-content${props.class ? ` ${props.class}` : ""}`}
      classList={{ "natural-content-overflow": naturalOverflow() }}
      tabindex="-1"
      data-pane-id={props.identifyPane === false ? undefined : props.paneId}
      ref={(el) => {
        scroller = el;
        props.router.setScrollerElement(el);
      }}
    >
      <div class="main-content-inner" ref={inner}>{props.children}</div>
    </main>
  );
}

function PaneRouteBody(props: { paneId: string; router: PaneRouter; scrollerClass?: string }): JSX.Element {
  const route = () => props.router.route();
  createEffect(() => {
    if (route().kind === "pdf" || route().kind === "invalid") props.router.setScrollerElement(null);
  });
  return (
    <Show when={route().kind === "pdf" ? route() as PdfRoute : null} fallback={
      <Show when={route().kind === "invalid" ? route() as InvalidRoute : null} fallback={
        <PaneScroller paneId={props.paneId} router={props.router} class={props.scrollerClass}
          identifyPane={!props.scrollerClass}>
          <FailureBoundary region="This page" resetKey={route()}>
            <PaneContent router={props.router} />
          </FailureBoundary>
        </PaneScroller>
      }>
        {(invalid) => <div class="pane-route-error" role="alert">
          <h2>{invalid().title}</h2>
          <p>{invalid().message}</p><button class="settings-btn" type="button" onClick={() => { void props.router.closeTab(props.router.activeId()); }}>{t("app-close-tab")}</button>
        </div>}
      </Show>
    }>
      {(pdf) => <div class="pdf-pane pdf-route-pane" classList={{ "pdf-pane-mobile": pdfTakesOverPane(), "pdf-pane-touch": touchPrimary() }}
        data-pane-id={props.scrollerClass ? undefined : props.paneId} data-pdf-view-id={pdf().viewId}>
        <FailureBoundary region="This PDF"><Suspense fallback={<div class="pdf-loading" />}>
          <KeyedPdfViewer route={() => props.router.route() as PdfRoute} owner={currentPdfOwnership}
            focused={() => focusedPaneId() === props.paneId}
            onClose={() => { void props.router.closePdf(); }}
            onOpenNotes={(block) => {
              const current = props.router.route();
              if (current.kind === "pdf") openPdfNotes(props.paneId, hlsPageName(current.filename), block);
            }}
            onViewState={(state) => props.router.updateActivePdfViewState(state)}
            onAnotherView={(state) => {
              const current = props.router.route();
              if (current.kind === "pdf") openPdf(current.filename, current.label, state.page, undefined,
                { anotherView: true, sourcePaneId: props.paneId, scale: state.scale });
            }} />
        </Suspense></FailureBoundary>
      </div>}
    </Show>
  );
}

function PaneLeaf(props: { paneId: string }): JSX.Element {
  const router = paneRouter(props.paneId);
  const windowId = useWindowId();
  const multi = () => layoutHasMultiplePanes(layoutRoot(windowId));
  // STATIC per pane: context provider values freeze at mount, so the surface
  // must not depend on the pane's current route. Page.tsx's endEditForSurface
  // key uses the same mapping.
  const surface = () => paneSurface(props.paneId);
  return (
    <PaneContext.Provider value={{ paneId: props.paneId, router }}>
      <SurfaceContext.Provider value={surface()}>
        <Show
          when={multi()}
          fallback={
            // Non-scrolling relative shell holds the pane-select overlays; the
            // scroller is the inner <main>. Mirrors the multi-pane .pane-leaf —
            // without it, the pane-edge highlight lived INSIDE the scroller and
            // scrolled off-screen on a tall page, so arrows in pane-select mode
            // looked like they did nothing on a solo pane (Martin's report).
            <div
              class="main-content-shell"
              classList={{
                "pane-selected":
                  samePaneTarget(paneSel(), { kind: "pane", paneId: props.paneId }) ||
                  tabDropHighlightsPane(props.paneId),
              }}
            >
              <PaneTabSplitPreview paneId={props.paneId} />
              <PaneEdgeSegHighlight paneId={props.paneId} />
              <PaneRouteBody paneId={props.paneId} router={router} />
            </div>
          }
        >
          <div
            class="pane-leaf"
            classList={{
              "pane-focused": focusedPaneId() === props.paneId,
              "pane-selected":
                samePaneTarget(paneSel(), { kind: "pane", paneId: props.paneId }) ||
                tabDropHighlightsPane(props.paneId),
            }}
            data-pane-id={props.paneId}
          >
            <PaneTabSplitPreview paneId={props.paneId} />
            <PaneEdgeSegHighlight paneId={props.paneId} />
            <FailureBoundary region="The tabs"><TabBar
              router={router}
              dragRegion={false}
              paneStrip
              focused={focusedPaneId() === props.paneId}
            /></FailureBoundary>
            <PaneRouteBody paneId={props.paneId} router={router} scrollerClass="pane-main-content" />
          </div>
        </Show>
      </SurfaceContext.Provider>
    </PaneContext.Provider>
  );
}

// Pane-select is a MODE entered/exited by the same key (Esc at the top of the
// ladder), so without a persistent indicator "press Esc a few times" leaves the
// user unsure whether arrows will do anything (Martin hit exactly this). The
// pill is that indicator, and doubles as in-situ docs for the seam/edge tricks.
export function PaneSelectHint(): JSX.Element {
  const kind = () => paneSel()?.kind ?? null;
  const here = paneSelectIsHere();
  return (
    <Show when={here() && paneSel()}>
      <div class="pane-select-hint"><span class="pane-select-hint-title">{t("app-pane-select")}</span>
        <Show
          when={kind() !== "pane"}
          fallback={
            <span class="pane-select-hint-body">
              <span><Rich message={msg("app-move-onto-seams-edges")} slots={{ "kbd": (children) => <kbd>{children}</kbd> }} /></span>
              <span><Rich message={msg("app-ctrl-k-open-a-page-in-this-pane")} slots={{ "kbd": (children) => <kbd>{children}</kbd> }} /></span>
            </span>
          }
        >
          <span class="pane-select-hint-body">
            <span><Rich message={msg("app-pane-split-instruction", { kind: kind() ?? "seam" })} slots={{ "kbd": (children) => <kbd>{children}</kbd>, "span": (children) => <span>{children}</span>, "em-hint": (children) => <span class="pane-select-hint-em">{children}</span> }} /></span>
            <span><Rich message={msg("app-pane-split-navigation", { kind: kind() ?? "seam" })} slots={{ "span": (children) => <span>{children}</span>, "kbd": (children) => <kbd>{children}</kbd> }} /></span>
          </span>
        </Show>
      </div>
    </Show>
  );
}

/** Pane select acts on the window the user is in (currentLayoutWindowId); its
 * hint and edge tint render only in that window, never in another one too. */
function paneSelectIsHere(): () => boolean {
  const windowId = useWindowId();
  return () => currentLayoutWindowId() === windowId;
}

export function PaneEdgeHighlights(): JSX.Element {
  const here = paneSelectIsHere();
  const edge = () => {
    if (!here()) return null;
    const target = paneSel();
    return target?.kind === "edge" ? target.side : null;
  };
  return (
    <Show when={edge()}>
      {(side) => (
        <>
          {/* A global edge can sit exactly where a pane-edge segment was (a
              full-height column's side): tint EVERYTHING so "this splits the
              whole window" is visually distinct from "this splits one pane". */}
          <div class="pane-edge-global-tint" />
          <div class={`pane-edge-highlight pane-edge-highlight-${side()}`} />
        </>
      )}
    </Show>
  );
}

/** Read the platform and install click delegation on iOS/Android while owner
 * is current; desktop or retired ownership returns inert cleanup. Clicks on
 * http, https and mailto anchors are intercepted and sent to the native
 * external opener; any other explicit scheme only loses its default navigation. The opener is fire-and-forget; its failure does not reject
 * installation. Platform-read failure rejects. Click work follows DOM
 * ancestor depth; cleanup removes the listener. */
export async function installMobileExternalLinkHandler(owner: Owner = ownedWhen()): Promise<() => void> {
  const platform = await readOwned(owner, backend().appPlatform());
  if (platform.kind === "stale" || platform.value === "desktop") return () => {};

  const onClick = (e: MouseEvent) => {
    const target = e.target;
    const el = isElementNode(target) ? target : isNodeValue(target) ? target.parentElement : null;
    const a = el?.closest?.("a[href]") as HTMLAnchorElement | null;
    if (!a) return;
    const decision = anchorDecision(a.getAttribute("href") ?? "");
    if (decision === "relative") return; // graph-internal relative/hash navigation
    // I-22 (master b61bb9d25303): an anchor in shared or imported content with
    // any other explicit scheme (intent:, javascript:, tel:, …) must not
    // navigate the WebView; its own handler (e.g. a file: asset link) still runs.
    e.preventDefault();
    if (decision !== "web" && decision !== "mail") return;
    e.stopPropagation();
    void backend().openExternal(a.href);
  };

  // Mobile only, where main is the sole window.
  mainWindow.document.addEventListener("click", onClick, true);
  return () => mainWindow.document.removeEventListener("click", onClick, true);
}

export function App(): JSX.Element {
  // Every graph window mounts App and owns its own page-host client. Split panes
  // share it; the capture mini-window owns only an unsaved scratch page.
  const flushEverything = async () => {
    const [pagesSaved, cssSaved] = await Promise.all([flushAll(), flushCssEditor()]);
    return pagesSaved && cssSaved;
  };
  onMount(() => onCleanup(installBackgroundFlush({
    endEdit: () => endEdit("graph-switch"),
    flushAll: flushEverything,
    closeInFlight: safeClose.inFlight,
  })));
  // GH #426: on mobile an OS reap of a hidden app is not an unclean exit.
  // ADR 0078 slice 3: the same edges commit and sync git graphs.
  onMount(() => onCleanup(installSessionActivity({
    isMobile: isMobilePlatform,
    setActive: (active) => {
      void recordSessionActive(active);
      void gitLifecycleEdge(active, flushEverything);
    },
  })));
  let openCalendarJump = () => {};
  const navigationAtBottom = () => touchPrimary() && mobileNavigationAtBottom();
  const toolbarHasTabs = createMemo(() => tabStripFits() && !layoutHasMultiplePanes(layoutRoot(MAIN_WINDOW_ID)));
  const toolbarHasWindowControls = createMemo(() => isTauri() && !osDrawsWindowControls());
  const toolbar = createToolbarLayout(() => ({
    available: toolbarActions.map(action => action.id).filter(id =>
      !(isPublishedExport() && (id === "settings" || id === "share" || id === "workspaces")) && (id !== "workspaces" || showWorkspaces())),
    workspace: !sidebarOpen(),
    tabs: toolbarHasTabs(), windowControls: toolbarHasWindowControls(),
    navigationAtBottom: navigationAtBottom(),
  }));
  // The page the focused pane shows, when it is one the user can share (not the bundled Guide).
  const sharePage = (): string | null => {
    const current = currentRouter().route();
    return current.kind === "page" && !pageByName(current.name)?.guide ? current.name : null;
  };
  const topbarActions = {
    calendar: () => openCalendarJump(),
    journals: openJournalsFromClick,
    share: () => { const page = sharePage(); if (page) openShareDialog({ page }); },
    theme: () => toggleTheme(),
    rightSidebar: (trigger?: HTMLElement | null) => toggleRightSidebar(trigger),
    back: () => currentRouter().goBack(),
    forward: () => currentRouter().goForward(),
  };
  // Startup debug trace (TINE_DEBUG=1 / --debug): forward UI milestones + errors
  // into the backend log so a remote "bad startup" is diagnosable in one file.
  onMount(() => void initDebug());

  // ONE Back ladder (src/appBack.ts) serves both Back gestures: Android's
  // native SafeBack listener (below) and the iOS left-edge swipe (installed
  // after it).  A drawer/transient is never represented by synthetic history;
  // route history remains the fallback.
  const backDeps = {
    dismissTransient: () => dismissTopTransient("back"),
    dismissDrawer: () => dismissMobileDrawer("back"),
    restoreDrawerFocus: () => restoreDrawerFocus("back"),
    historyBack: () => {
      if (!currentRouter().canGoBack()) return false;
      currentRouter().goBack();
      return true;
    },
    closeRoot: () => { void closeAndroidRootSafely(); },
  };
  onMount(() => {
    if (!isTauri()) return;
    const uninstall = installAndroidBackHandler({
      platform: () => backend().appPlatform(),
      // The permanent native owner (MainActivity's OnBackPressedCallback +
      // SafeBackPlugin) forwards Back here.  AppPlugin's own listener is NOT
      // used: with none registered Tauri falls back to WebView.goBack()/finish,
      // which bypasses the ladder (master 61a663291 and successors).
      subscribe: async (handler) => {
        const { addPluginListener } = await import("@tauri-apps/api/core");
        return addPluginListener("safe-back", "android-safe-back", handler);
      },
      ...backDeps,
      // No JS listener: the native owner stays registered and blocks Back
      // (with a throttled notice) rather than letting the WebView navigate.
      setupFailed: () => console.warn("Android SafeBack listener unavailable; native owner remains blocking"),
    });
    onCleanup(uninstall);
  });

  // iOS Back and the left-drawer pull share ONE left-edge recognizer
  // (src/edgeSwipe.ts); the ladder it runs on commit is the same `backDeps`.
  onMount(() => {
    if (!isTauri()) return;
    let disposed = false;
    let uninstall: () => void = () => {};
    void (async () => {
      let native: Owned<"android" | "ios" | "desktop">;
      try {
        native = await readOwned(ownedWhen(() => !disposed), backend().appPlatform());
      } catch {
        console.warn("edge swipe: platform unavailable, left-edge gestures stay off");
        return;
      }
      if (native.kind === "stale") return;
      // touchGesturePlatform() is the real mobile platform, or - only under the
      // TINE_E2E_TOUCH_GESTURES harness hook - the platform the journey asks for.
      const platform = touchGesturePlatform() ?? native.value;
      if (disposed || platform === "desktop") return;
      uninstall = installEdgeSwipe({
        platform,
        backAvailable: () => appBackAvailable({
          hasTransient: () => topTransientLayer() !== undefined,
          hasDrawer: () => activeDrawer() !== null,
          canGoBack: () => currentRouter().canGoBack(),
        }),
        drawerOpenable: () => !settingsOpen() && mobileDrawerMode() && activeDrawer() === null,
        // The edge swipe never closes the app: iOS has no root rung.
        back: () => { dispatchAppBack({ ...backDeps, closeRoot() {} }); },
        openDrawer: () => setLeftSidebarOpen(true),
        drawerProgress: dragOpeningMobileDrawer,
        drawerSettle: () => settleMobileDrawer("left"),
        surface: () => mainWindow.document.querySelector<HTMLElement>(".settings-phone .settings-modal") ?? mainWindow.document.querySelector<HTMLElement>(".app-container > .main-container"),
      });
    })();
    onCleanup(() => { disposed = true; uninstall(); });
  });

  onMount(async () => {
    let alive = true;
    let disposeLinks = () => {};
    let disposeShares = () => {};
    onCleanup(() => { alive = false; disposeLinks(); disposeShares(); });
    const owner = graphOwner(() => alive);
    const injected = (window as any).__GRAPH_PATH__ ?? "";
    let startup = "";
    try {
      const result = await readOwned(owner, backend().startupGraphPath());
      if (result.kind === "stale") return;
      startup = result.value ?? "";
    } catch {
      startup = "";
    }
    const graphPath = injected || startup || pref("graphPath");
    dbg(`loading graph: ${graphPath || "(default/configured)"}`);
    try {
      await loadGraphPath(graphPath);
      dbg("graph load call returned");
    } catch (e) {
      // No graph configured (fresh install), or it failed to open. Fall through to
      // the onboarding Welcome screen instead of leaving a blank app; don't toast
      // on first run (the empty/`""` path legitimately has no graph yet).
      dbg(`graph load failed: ${String(e)}`);
      if (graphPath) setStartupOpenFailure({ path: graphPath, message: String(e) });
    } finally {
      // Address writeback stays off until startup has resolved a stable fragment.
      while (alive && isPublishedExport()) {
        const hash = window.location.hash;
        if (!hash) break;
        try {
          const current = focusedSurfaceOwner(() => alive && hash === window.location.hash);
          await openPublishedPermalink(hash, currentRouter(), backend(), open, current);
        } catch { console.error("published permalink unavailable"); }
        if (hash === window.location.hash) break;
      }
      // The load above retires `owner` (opening a graph moves the binding), so the
      // VIEW, not the graph binding, owns this completion.
      if (alive) setFirstLoadDone(true);
      if (!isPublishedExport() && alive) {
        disposeLinks = await installTineLinks(() => alive);
        if (!alive) disposeLinks();
        // Shared items (ADR 0073) land after the graph is bound.
        disposeShares = await installShareIngest(() => alive);
        if (!alive) disposeShares();
      }
    }
  });

  createEffect(() => {
    if (!isPublishedExport() || !firstLoadDone() || !graphMeta()) return;
    const panes = layoutPaneIds(layoutRoot(MAIN_WINDOW_ID));
    const router = paneRouter(panes[0] ?? focusedPaneId(MAIN_WINDOW_ID));
    const hash = window.location.hash;
    let active = true;
    onCleanup(() => { active = false; });
    void publishedPermalinkForWorkspace(panes.length, router.tabs().length, router.route()).then(target => {
      if (active && hash === window.location.hash && target !== undefined) replacePublishedPermalink(target);
    }).catch(() => console.error("published permalink unavailable"));
  });
  onMount(() => {
    if (!isPublishedExport()) return;
    let request = 0;
    const onHash = () => {
      if (!firstLoadDone()) return;
      const id = ++request;
      const hash = window.location.hash;
      const current = focusedSurfaceOwner(() => id === request && hash === window.location.hash);
      void openPublishedPermalink(hash, currentRouter(), backend(), open, current)
        .catch(() => console.error("published permalink unavailable"));
    };
    window.addEventListener("hashchange", onHash);
    onCleanup(() => { request++; window.removeEventListener("hashchange", onHash); });
  });

  // Warn (loudly) if the webview is painting on the CPU — Tine's whole pitch is
  // speed, so a silent software-rendering fallback shouldn't read as "Tine is
  // slow". Fire-and-forget; the probe is Tauri-gated and never throws.
  onMount(() => void warnIfSoftwareRendering());

  // Native startup owns the one-shot migration flag; this view owns its toast.
  onMount(async () => {
    let alive = true;
    onCleanup(() => { alive = false; });
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      if (!alive) return;
      const result = await readOwned(ownedWhen(() => alive), invoke<boolean>("take_identifier_migration_notice"));
      if (result.kind === "stale" || !result.value) return;
      pushToast(
        msg("app-tine-was-renamed-under-the-hood-so"),
        "info",
        { sticky: true },
      );
    } catch {
      dbg("identifier migration notice unavailable");
    }
  });

  // An unwritable app-data folder was relocated for this launch (data_home.rs):
  // say where settings and backups went, stickily — a silent relocation would
  // be its own defect (I-9).
  onMount(async () => {
    let alive = true;
    onCleanup(() => { alive = false; });
    try {
      const result = await readOwned(ownedWhen(() => alive), backend().takeDataHomeFallbackNotice());
      if (result.kind === "stale" || !result.value) return;
      if (result.value.relocated_to) {
        pushToast(
          msg("app-tine-could-not-write-its-usual-application-data", { fallbackDirectory: result.value.relocated_to }),
          "warn",
          { sticky: true },
        );
      }
      if (result.value.volatile) {
        pushToast(msg("app-drafts-on-volatile-storage"), "warn", { sticky: true });
      }
    } catch {
      dbg("data-home notice unavailable");
    }
  });

  // GH #623: once per opened graph, ask whether Windows Defender is the likely
  // reason the cold load was slow. The backend answers false everywhere else.
  createEffect(on(() => graphMeta()?.root, (root) => {
    if (root) void maybeShowDefenderHint();
  }));

  // D-20261026-GI: once, tell the user that git autocommit added `.syncthing.*`
  // to the graph's .gitignore (Settings → Git shows the same line).
  createEffect(on(() => graphMeta()?.root, (root) => {
    if (root) void maybeShowGitIgnoreNotice(root);
  }));

  // The updater owns preference loading, automatic scheduling and cancellation.
  onMount(() => onCleanup(scheduleAutomaticUpdateCheck()));

  // Re-install experimental smooth scrolling (Lenis) if it was left on. The feed
  // (`.main-content`) is mounted by now (onMount runs after first render).
  onMount(() => void initSmoothScroll());
  onMount(() => void initCopySettings());
  onMount(() => void initRefCompletionSettings());
  onMount(() => void initPasteSettings());
  onMount(initHoverPreviewSettings);
  onMount(() => void initNavSettings());
  onMount(() => void initToolbarChoice());
  onMount(() => { initCommentIdentity(); initCommentNamePrompt(); });
  // tine#841: learn once per opened graph whether it sits in git, so the first
  // margin comment can ask for "Your name" without waiting for the answer.
  createEffect(on(() => graphMeta()?.root, (root) => {
    if (root) probeGraphGit();
  }));
  onMount(() => void initSettingsLayout());
  onMount(() => { void initContentWidths(); void initCodeDisplay(); void initStickyParents(); });
  // Load the local-file images opt-in (Settings → Editing). Default off.
  onMount(() => void initLocalFileSettings());
  onMount(() => void loadLinkSchemeSettings());
  // A conflict copy appearing/vanishing on disk (watcher) refreshes the list.
  onMount(() => {
    let unsub = () => {};
    let alive = true;
    const owner = ownedWhen(() => alive);
    void readOwnedResource(owner, backend().onConflictsChanged(() => void refreshSyncConflicts("new")), (u) => u())
      .then((result) => { if (result.kind === "current") unsub = result.value; });
    onCleanup(() => { alive = false; unsub(); });
  });
  onMount(() => {
    let unsub = () => {};
    let alive = true;
    const owner = ownedWhen(() => alive);
    void readOwnedResource(owner, backend().onGraphConfigChanged(applyGraphConfigChange), (u) => u())
      .then((result) => { if (result.kind === "current") unsub = result.value; });
    onCleanup(() => { alive = false; unsub(); });
  });
  // `logseq/custom.css` edited outside Tine: re-apply it without reopening.
  onMount(() => {
    let unsub = () => {};
    let alive = true;
    const owner = ownedWhen(() => alive);
    void readOwnedResource(owner, backend().onCustomCssChanged(applyCustomCssChange), (u) => u())
      .then((result) => { if (result.kind === "current") unsub = result.value; });
    onCleanup(() => { alive = false; unsub(); });
  });
  // One graph-file watcher for every pane. PageView instances render pane
  // content; they do not each own a backend subscription.
  onMount(() => {
    let unsub = () => {};
    let alive = true;
    const owner = ownedWhen(() => alive);
    void readOwnedResource(owner, backend().onGraphChanged((c) => trackGraphChangeApplication(applyGraphChange(c))), (u) => u())
      .then((result) => { if (result.kind === "current") unsub = result.value; });
    onCleanup(() => { alive = false; unsub(); });
  });
  // Family 10: checkout-sized batches, a refused OS watch, reload on focus,
  // and the "always ask" preference.
  onMount(() => {
    onCleanup(subscribeWatcherFreshness());
    onCleanup(subscribeAssetChanges());
    onCleanup(subscribeOwnerFlush());
    onCleanup(subscribeCurrentPage());
    installReloadOnFocus();
    void initConflictPolicy();
  });
  // Load the asset-filename format template (Settings → Backups → Asset names).
  onMount(() => void initAssetSettings());
  // Load external media-editor command templates (Settings → Files; GH #38).
  onMount(() => void initMediaEditorSettings());
  // Load spellcheck prefs (toggle + languages) and apply them to the webview.
  onMount(() => void initSpellcheckSettings());
  // Load the `[[`/`#` autocomplete default-action preference (link-first vs create).
  onMount(() => void initLinkDefault());
  onMount(() => void initCm6EditorSetting());
  preloadChosenEditor();
  onMount(initNoteLayoutSetting);

  // Android/iOS WebViews otherwise navigate raw target=_blank links in-app.
  onMount(() => {
    let uninstall = () => {};
    let disposed = false;
    void installMobileExternalLinkHandler(ownedWhen(() => !disposed)).then((u) => {
      if (disposed) u();
      else uninstall = u;
    });
    onCleanup(() => {
      disposed = true;
      uninstall();
    });
  });

  // Persist pending edits before the window closes — the 400ms save debounce
  // would otherwise drop the last keystrokes typed right before quitting.
  // Hardened so it can NEVER wedge the window open: a re-entry guard, a timeout
  // cap on the flush, and a destroy()→close() fallback.
  onMount(() => {
    if (!isTauri()) return;
    let unlisten = () => {};
    let closeInProgress = false;
    let allowClose = false;
    void (async () => {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const w = getCurrentWindow();
      unlisten = await w.onCloseRequested(async (e) => {
        if (allowClose) return; // second pass (from close() below) — let it through
        e.preventDefault();
        if (closeInProgress) return;
        closeInProgress = true;
        if ((await safeClose.prepare()) !== "accepted") { closeInProgress = false; return; }
        allowClose = true;
        // The session (saved by prepare) lists the open workspace windows; close them now.
        closeAllWorkspaceWindows("quit");
        // Close only this graph window. The backend exits the process (including
        // Linux WebKit cleanup) only when this is the final graph window.
        try {
          await writeOwned(bindingOwner(), backend().closeGraphWindow());
          return;
        } catch {
          // fall through to the direct close below
        }
        try {
          await w.destroy();
        } catch {
          try { await w.close(); } // re-fires onCloseRequested; the guard lets it close
          catch {
            // The native close attempt failed. Re-arm the persistence guard as
            // well as the shared transaction before a later close request;
            // leaving allowClose=true would let that retry bypass saving.
            allowClose = false;
            safeClose.reset();
            closeInProgress = false;
          }
        }
      });
    })();
    onCleanup(() => unlisten());
  });

  // Global quick-capture: a `tine --capture` launch (bound to a DE hotkey)
  // signals the running app to pop the capture mini-window; on submit it emits a
  // `quick-capture` event that the selected graph window turns into an append to today's
  // journal. Going through the live store (not a separate file writer) keeps a
  // capture from racing a main-view edit of today's journal into a conflict.
  onMount(() => {
    if (!isTauri()) return;
    let alive = true, unlisten = () => {};
    onCleanup(() => { alive = false; unlisten(); });
    void installQuickCaptureReceiver(ownedWhen(() => alive)).then((dispose) => { if (alive) unlisten = dispose; else dispose(); })
      .catch(() => { if (alive) pushToast(msg("app-quick-capture-could-not-connect-to-this"), "error"); });
  });

  // Tell the quick-capture mini-window our theme. It can't read the main
  // window's localStorage (WebKitGTK doesn't share it across webviews), so it
  // requests the theme when shown and we reply; we also broadcast on every
  // change so an open capture window updates live.
  onMount(() => {
    if (!isTauri()) return;
    let unlisten = () => {};
    void (async () => {
      const { emitTo, listen } = await import("@tauri-apps/api/event");
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const windowLabel = getCurrentWindow().label;
      unlisten = await listen<{ target: string }>("capture-request-theme", (e) => {
        if (e.payload?.target !== windowLabel) return;
        void emitTo("capture", "capture-apply-theme", { theme: theme() });
      });
    })();
    onCleanup(() => unlisten());
  });

  // OS file drag-and-drop → insert dropped files as assets at the drop target.
  onMount(() => {
    if (!isTauri()) return;
    let uninstall = () => {};
    void installFileDrop().then((u) => (uninstall = u));
    onCleanup(() => uninstall());
  });
  createEffect(() => {
    const t = theme();
    if (!isTauri()) return;
    const owner = graphOwner();
    void (async () => {
      try {
        const { emitTo } = await import("@tauri-apps/api/event");
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const target = await readOwned(owner, backend().captureTarget());
        if (target.kind === "current" && target.value === getCurrentWindow().label) {
          await emitTo("capture", "capture-apply-theme", { theme: t });
        }
      } catch {
        // No graph is bound yet (Welcome) or capture is unavailable.
      }
    })();
  });

  // The page index refetches `page_inventory` on graph bind, after edits settle
  // (dataRev: an alias:: edit must not leave navigation on the old page), and on
  // create/delete/rename (pageInventoryRev); one IPC per trigger tick.
  installPageIndex();
  installNameIndex();

  // (Re)install keybindings whenever config or the user's local overrides change
  // (precedence: defaults < config.edn :shortcuts < Settings overrides). We also
  // mirror the merged map to the quick-capture window so a remapped
  // editor/quick-capture-file (or any editor shortcut) is honored there too — it
  // can't read this window's localStorage overrides on its own.
  let latestShortcuts: Record<string, ShortcutBinding> = {};
  const captureBroadcastScope = {};
  const broadcastShortcuts = () => {
    if (!isTauri()) return;
    const owner = latestOwner(captureBroadcastScope, "shortcuts", graphOwner());
    void (async () => {
      try {
        const { emitTo } = await import("@tauri-apps/api/event");
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const target = await readOwned(owner, backend().captureTarget());
        if (target.kind === "current" && target.value === getCurrentWindow().label) {
          await emitTo("capture", "capture-apply-shortcuts", latestShortcuts);
        }
      } catch {
        // No graph is bound yet (Welcome) or capture is unavailable.
      }
    })();
  };
  createEffect(() => {
    const cfg = graphMeta()?.shortcuts ?? {};
    const merged = { ...cfg, ...shortcutOverrides() };
    latestShortcuts = merged;
    const dispose = installKeybindings(merged);
    broadcastShortcuts();
    onCleanup(dispose);
  });
  onMount(() => {
    if (!isTauri()) return;
    let unlisten = () => {};
    void (async () => {
      const { emitTo, listen } = await import("@tauri-apps/api/event");
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const windowLabel = getCurrentWindow().label;
      unlisten = await listen<{ target: string }>("capture-request-shortcuts", (e) => {
        if (e.payload?.target !== windowLabel) return;
        void emitTo("capture", "capture-apply-shortcuts", latestShortcuts);
      });
    })();
    onCleanup(() => unlisten());
  });

  // Mouse-drag block selection: a drag that crosses a block boundary switches
  // from in-textarea text selection to whole-block selection (OG behavior).
  onMount(() => onCleanup(installBlockSelectionDrag()));

  // Interface zoom (Ctrl +/-/0): restore the saved level, track which pane is
  // focused, and own the zoom keys when the notes pane is active (the PDF pane
  // keeps them for its own zoom).
  onMount(() => {
    applyZoom();
    onCleanup(installPaneTracker());
    onCleanup(installInterfaceZoomKeys());
    onCleanup(installInterfaceZoomWheel());
  });

  // One shared group: the title bar by default (desktop, phone, tablet; GH #716),
  // or, on a mobile app that turned on "Navigation buttons at the bottom", a row
  // below the document (GH #598). Exactly one of the two is mounted.
  const NavigationActions = () => (
    <div class="navigation-actions topbar-left">
      <button
        class="icon-btn"
        title={t("navigation-sidebar-title")}
        onClick={(event) => toggleSidebar(event.currentTarget)}
      >
        <svg viewBox="0 0 24 24" class="nav-icon">
          <rect x="3" y="4" width="18" height="16" rx="2" fill="none" stroke="currentColor" stroke-width="1.7" />
          <line x1="9" y1="4" x2="9" y2="20" stroke="currentColor" stroke-width="1.7" />
        </svg>
      </button>
      <button
        class="icon-btn"
        title={t("navigation-search-title")}
        aria-label={t("navigation-search")}
        data-search-trigger
        data-pane-focus-neutral
        onClick={() => openSwitcher()}
      >
        <svg viewBox="0 0 24 24" class="nav-icon">
          <circle cx="11" cy="11" r="7" fill="none" stroke="currentColor" stroke-width="1.7" />
          <line x1="16.5" y1="16.5" x2="21" y2="21" stroke="currentColor" stroke-width="1.7" />
        </svg>
      </button>
      <button
        class="icon-btn topbar-navigation-action"
        title={t("command-go-backward")}
        data-pane-focus-neutral
        disabled={!currentRouter().canGoBack()}
        onClick={topbarActions.back}
      >
        <svg viewBox="0 0 24 24" class="nav-icon">
          <path d="M15 5l-7 7 7 7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
      <button
        class="icon-btn topbar-navigation-action"
        title={t("command-go-forward")}
        data-pane-focus-neutral
        disabled={!currentRouter().canGoForward()}
        onClick={topbarActions.forward}
      >
        <svg viewBox="0 0 24 24" class="nav-icon">
          <path d="M9 5l7 7-7 7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
    </div>
  );

  // Frameless window: the toolbar doubles as the title bar (decorations are off),
  // so track maximized state to drive our custom max/restore glyph + resize grips.
  // Also apply the persisted native-frame preference (Linux/Windows; macOS uses its
  // build-time Overlay title bar — see nativeChrome.ts).
  onMount(() => {
    if (!isTauri()) return;
    void initNativeChrome();
    onCleanup(installWindowChrome());
  });

  const toolbarOrder = createMemo(() => {
    const choice = toolbarChoice();
    return choice ? [...choice.bar, ...choice.menu] : toolbarActions.map(action => action.id).filter(id => id !== "settings");
  });
  const toolbarButtons: Record<ToolbarActionId, () => JSX.Element> = {
    "calendar": () => (
      <FailureBoundary region="The calendar"><CalendarJump triggerClass="topbar-optional-action" triggerStyle={toolbar.style("calendar")} onOpenReady={(open) => { openCalendarJump = open; }} /></FailureBoundary>
    ),
    "journals": () => (
      <button class="icon-btn topbar-optional-action" data-toolbar-action="journals" style={toolbar.style("journals")} title={t("app-journals")} data-pane-focus-neutral onClick={topbarActions.journals}
        onMouseDown={middleClickMouseDown} onAuxClick={(e) => linkAuxClick(e, () => topbarActions.journals(e))}>
        <JournalsIcon />
      </button>
    ),
    "share": () => (
      <Show when={!isPublishedExport()}>
        <button class="icon-btn topbar-optional-action topbar-share" data-toolbar-action="share" style={toolbar.style("share")} title={sharePage() ? t("share-topbar-title") : t("share-dialog-no-page")}
          aria-label={t("share-topbar-title")} data-pane-focus-neutral disabled={!sharePage()} onClick={topbarActions.share}>
          <ShareIcon />
        </button>
      </Show>
    ),
    "theme": () => (
      <button class="icon-btn topbar-optional-action" data-toolbar-action="theme" style={toolbar.style("theme")} title={t("app-toggle-theme-t-t")} onClick={topbarActions.theme}>
        <ToolbarActionIcon id="theme" light={theme() === "light"} />
      </button>
    ),
    "right-sidebar": () => (
      <button
        class="icon-btn topbar-sidebar-action"
        data-toolbar-action="right-sidebar" style={toolbar.style("right-sidebar")}
        classList={{ active: rightSidebarOpen() }}
        title={t("app-toggle-right-sidebar-t-r")}
        onClick={(event) => topbarActions.rightSidebar(event.currentTarget)}
      >
        <ToolbarActionIcon id="right-sidebar" />
      </button>
    ),
    "workspaces": () => (
      <Show when={toolbarChoice() && showWorkspaces() && !isPublishedExport()}>
        <FailureBoundary region="The workspace switcher"><WorkspaceSwitcher compact toolbarStyle={toolbar.style("workspaces")} /></FailureBoundary>
      </Show>
    ),
    settings: () => <Show when={!isPublishedExport()}>
      <button class="icon-btn" data-toolbar-action="settings" style={toolbar.style("settings")} title={t("app-settings-t-s")} onClick={() => openSettings()}>
        <ToolbarActionIcon id="settings" />
      </button>
    </Show>,
  };

  return (
    <div
      class="app-container"
      data-mobile-drawer-mode={mobileDrawerMode() ? "true" : "false"}
      data-active-drawer={activeDrawer() ?? ""}
      classList={{
        "sidebar-collapsed": !sidebarOpen(),
        "wide-mode": wideMode(),
        "document-mode": documentMode(),
        "focus-mode": focusMode(),
        // macOS draws a transparent Overlay title bar over our content (rounded
        // corners + traffic lights); reserve the top-left so the lights don't sit
        // on the sidebar header / sidebar-toggle button. See nativeChrome.ts + app.css.
        "mac-overlay": isMac && isTauri(),
        // When on, the whole reading surface fades to a calm wash; the block
        // you're editing pops back to full opacity (the typewriter "spotlight the
        // line"). Applied whenever dim is on — not only while editing — so that
        // toggling dim (t b) or entering focus (t f) is visible immediately.
        "dim-mode": dimInactiveBlocks(),
      }}
    >
      <Show when={parserFailed()}>
        <DrawerBackground class="parser-error-banner" blockedBy="any" role="alert">{t("app-the-block-renderer-failed-to-load")}</DrawerBackground>
      </Show>
      <Show when={graphTransitioning()}>
        <DrawerBackground class="graph-transition-shield" blockedBy="any" role="status" ariaLive="polite">{t("app-finishing-graph-operation")}</DrawerBackground>
      </Show>
        <MobileDrawerPanel
          open={sidebarOpen()}
          side="left"
          label={t("app-prose-navigation-sidebar")}
          class="left-sidebar"
          style={{
            flex: `0 0 ${sidebarWidth()}px`,
            width: `${sidebarWidth()}px`,
            "--mobile-drawer-width": `${sidebarWidth()}px`,
          }}
        >
          <div class="left-sidebar-scroll">
            <Show when={showWorkspaces() && !isPublishedExport()}>
              <div class="sidebar-header workspace-sidebar-header" data-workspace-switcher-sidebar data-tauri-drag-region={!osDrawsWindowControls() && !mobileDrawerMode() ? "" : undefined}>
                <FailureBoundary region="The workspace switcher"><WorkspaceSwitcher /></FailureBoundary>
              </div>
            </Show>
            <FailureBoundary region="The sidebar">
              <Sidebar onActiveNavigationComplete={completeActiveLeftNavigation} onClose={() => { if (!dismissDrawerAndRestore("explicit")) setLeftSidebarOpen(false); }} />
            </FailureBoundary>
          </div>
          {/* A fixed last row of the drawer, outside its scroll, so Settings is
              two taps away whatever the toolbar shows (GH #926). */}
          <Show when={mobileDrawerMode() && !isPublishedExport()}>
            <button type="button" class="mobile-drawer-settings" onClick={() => { dismissDrawerAndRestore("navigation"); openSettings(); }}>{t("settings-ui-settings")}</button>
          </Show>
          <div
            class="sidebar-resizer"
            onMouseDown={(e) => {
              e.preventDefault();
              const onMove = (ev: MouseEvent) =>
                resizeSidebar("left", rootIsRtl() ? windowOf(ev.target as Element).innerWidth - ev.clientX : ev.clientX);
              const onUp = () => {
                mainWindow.removeEventListener("mousemove", onMove);
                mainWindow.removeEventListener("mouseup", onUp);
                commitSidebarWidth("left");
              };
              // The left sidebar exists only in the main window.
              mainWindow.addEventListener("mousemove", onMove);
              mainWindow.addEventListener("mouseup", onUp);
            }}
          />
        </MobileDrawerPanel>
      <DrawerBackground class="main-container" blockedBy="left">
        <FailureBoundary region="Graph recovery"><RootRecoveryNotice /></FailureBoundary>
        {/* In focus mode the topbar is hidden; this thin strip at the very top
            reveals it on hover (CSS adjacency), so controls are reachable. */}
        <DrawerBackground blockedBy="right">
          <Show when={focusMode()}>
            <div class="topbar-hover-zone" />
          </Show>
        {/* The toolbar doubles as the title bar: data-tauri-drag-region lets the
            user drag the window by its empty areas (buttons/tabs, being children
            without the attribute, still click normally; double-click maximizes). */}
        <header class="topbar" ref={toolbar.ref} data-toolbar-customized={toolbarChoice() ? "true" : undefined} data-tauri-drag-region>
          <Show when={!navigationAtBottom()}><FailureBoundary region="Navigation"><NavigationActions /></FailureBoundary></Show>
          {/* A collapsed sidebar has no mounted sidebar header. Keep a compact
              one-tap workspace path in the toolbar without putting its full
              non-shrinking label back in this no-wrap row. */}
          <Show when={!toolbarChoice() && showWorkspaces() && !sidebarOpen() && !isPublishedExport()}>
            <FailureBoundary region="The workspace switcher"><WorkspaceSwitcher compact toolbarStyle={toolbar.style("workspaces")} /></FailureBoundary>
          </Show>
          {/* The tab strip shows whenever the top bar has room for it, on any
              platform (D-20261018-W1); in a drawer-width window (< 640 px) it
              would only crowd the single-row toolbar, so the sidebar's Tabs
              section is the way to switch there. A flex spacer keeps the
              right-side icons pinned to the edge. */}
          <Show when={toolbarHasTabs()} fallback={<div class="topbar-spacer" data-tauri-drag-region />}>
            {/* Keyed on the SOLE pane's id: after closing panes the survivor
                need not be "main", and TabBar freezes its router at mount. */}
            <Show when={firstPaneId(layoutRoot(MAIN_WINDOW_ID)) ?? "main"} keyed>
              {(soloId) => <FailureBoundary region="The tabs"><TabBar router={paneRouter(soloId)} /></FailureBoundary>}
            </Show>
          </Show>
          <div class="topbar-right">
            <For each={toolbarOrder()}>{id => toolbarButtons[id]()}</For>
            <FailureBoundary region="The toolbar menu"><TopbarOverflowMenu
              actions={toolbar.placement().menu}
              visible={toolbar.placement().overflow}
              onWorkspaces={openWorkspaceMenu}
              onCustomize={isPublishedExport() ? undefined : () => openSettings("toolbar")}
              onCalendar={topbarActions.calendar}
              onJournals={topbarActions.journals}
              onShare={isPublishedExport() ? undefined : topbarActions.share}
              canShare={() => !!sharePage()}
              onToggleTheme={topbarActions.theme}
              onToggleRightSidebar={topbarActions.rightSidebar}
              onBack={topbarActions.back}
              onForward={topbarActions.forward}
              canGoBack={() => currentRouter().canGoBack()}
              canGoForward={() => currentRouter().canGoForward()}
              onSettings={isPublishedExport() ? undefined : () => openSettings()}
            /></FailureBoundary>
            {/* The default keeps Settings at the trailing edge beside a divider. */}
            <Show when={!isPublishedExport() && !toolbarChoice()}><span class="topbar-sep" />{toolbarButtons.settings()}</Show>
            {/* Frameless-window controls live at the very right, where the native
                title bar's buttons used to be. Hidden when the OS draws its own
                (macOS Overlay always; Linux/Windows when the native-frame toggle
                is on). */}
            <Show when={toolbarHasWindowControls()}>
              <span class="topbar-sep" />
              <FailureBoundary region="Window controls"><WindowControls /></FailureBoundary>
            </Show>
          </div>
        </header>
        <FailureBoundary region="Single-writer protection"><OwnerProtectionNotice /></FailureBoundary>
        <FailureBoundary region="The git sync notice"><GitSyncNotice /></FailureBoundary>
        <FailureBoundary region="The conflict notice"><ConflictBar /></FailureBoundary>
        <Show when={refreshingFromDisk()}><div class="focus-refresh-status" role="status" aria-live="polite">{t("app-refreshing-changes-from-disk")}</div>
        </Show>
        <FailureBoundary region="Find in page"><InPageFind /></FailureBoundary>
        </DrawerBackground>
        {/* Everything below the topbar lives in this row, so the topbar (and its
            window controls at the far right) spans the full window width and the
            right sidebar / PDF pane sit UNDER it — not beside the close button. */}
        <div class="content-row">
          <DrawerBackground class="drawer-workspace" blockedBy="right">
          <PaneEdgeHighlights />
          <PaneSelectHint />
          <PaneTree node={visibleLayoutNode(MAIN_WINDOW_ID)} path={[]} />
          </DrawerBackground>
          <FailureBoundary region="The reference sidebar"><RightSidebar /></FailureBoundary>
        </div>
        <Show when={navigationAtBottom()}>
          <DrawerBackground class="mobile-navigation-toolbar" blockedBy="any">
            <FailureBoundary region="Navigation"><NavigationActions /></FailureBoundary>
          </DrawerBackground>
        </Show>
      </DrawerBackground>
      <MobileDrawerController />
      <DrawerBackground class="drawer-floating-background" blockedBy="any">
        <Show when={focusMode()}>
          <button class="focus-exit" title={t("app-exit-focus-esc")} onClick={() => void exitFocusMode()}>
            <svg viewBox="0 0 24 24" class="nav-icon">
              <path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
            </svg>
          </button>
        </Show>
        <Show when={isTauri() && !osDrawsWindowControls() && !maximized()}>
          <ResizeGrips />
        </Show>
      </DrawerBackground>
      <WindowOverlays
        windowId={MAIN_WINDOW_ID}
        deepLink={<FailureBoundary region="The graph chooser"><DeepLinkGraphChoice /></FailureBoundary>}
        keyboardToolbar={<>
          {/* GH #751: the editing dock stays usable above an open drawer, so it is not
              drawer-background; the rendered-selection toolbar still is. "Navigation
              buttons at the bottom" on: the keyboard hides that row, so the editing
              toolbar carries the same group at its leading end (GH #598). */}
          <FailureBoundary region="The keyboard toolbar"><MobileKeyboardToolbar navigation={navigationAtBottom() ? NavigationActions : undefined} /></FailureBoundary>
          <DrawerBackground class="drawer-floating-background" blockedBy="any">
            <FailureBoundary region="The selection toolbar"><RenderedSelectionToolbar /></FailureBoundary>
          </DrawerBackground>
        </>}
        recovery={<FailureBoundary region="Unsaved recovery"><UnsavedRecovery /></FailureBoundary>}
        // First-run onboarding covers the (empty) app when no graph is configured;
        // it renders before Toasts so a "couldn't create graph" toast shows on top.
        welcome={<FailureBoundary region="Welcome"><WelcomeLayer
          mandatory={firstLoadDone() && !graphMeta()}
          optionalOpen={welcomeOpen()}
          onClose={closeWelcome}
        /></FailureBoundary>}
      />
    </div>
  );
}
