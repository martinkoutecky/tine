import { For, Show, createEffect, createResource, createSignal, onCleanup, type JSX } from "solid-js";
import type { PageKind } from "../types";
import { pageIcon } from "../pageIconBatch";
import { msg, t } from "../i18n";
import { HomeIcon, JournalsIcon } from "../components/JournalsIcon";
import { configuredHomePage, goHome, isHomeRouteName } from "../navigation/index";
import { ReferenceDisclosure } from "../components/ReferenceDisclosure";
import { fromFile as file, fromRow, highlightAssetOrName, replacementHome, resolveForPlacement, sameDestination, writtenDestination } from "../names";
import { current as currentRouter } from "../navigation/index";
import { linkAuxClick, linkMouseDown, open, whereOf } from "../navigation/index";
import { openJournalsFromClick, sameRoute } from "../navigation/index";
import type { PageTarget } from "../navigation/leaf";
import { openSwitcher, recentPages, openPageContextMenu, openActionContextMenu, favoritesSectionExpanded, recentSectionExpanded, toggleFavoritesSection, toggleRecentSection } from "../ui";
import { pendingConflictCount } from "../liveConflicts";
import { graphConfig, graphMeta } from "../graphSession";
import { pushToast } from "../toasts";
import { switchGraph, createNewGraph, loadGraphPath, authorizeGraphAccess, type LoadGraphPathOutcome } from "../graph";
import { reportGraphOpenFailure } from "../graphOpenFailure";
import { backend } from "../interface";
import { graphOwner, ownedWhen, readOwned, writeOwned } from "../owned";
import { allPageNames } from "../pageIndex";
import { SidebarTitle } from "../render/SidebarTitle";
import { NamespaceTree } from "../references/view/Namespace";
import { CloneGraphDialog } from "../components/CloneGraphDialog";
import { SidebarFavorites } from "./SidebarFavorites";
import { SidebarTabs } from "./SidebarTabs";
import { graphRowMenuActions, opensNewWindow } from "../components/graphRowMenu";
import { favoriteCount } from "../favorites";
import { registerTransientLayer, writeClipboardText } from "../actions";
import { canRevealInFileManager } from "../nativeChrome";
import { readOr } from "../interface";
import { ResourceFailure } from "../components/ResourceFailure";
import { queryAllWindows } from "../windowRealm";
import { openCurrentPageInNewWindow, workspaceWindowsSupported } from "../workspaceWindows";


export interface GraphNavigationActions {
  openKnown(path: string, newWindow: boolean): Promise<LoadGraphPathOutcome>;
  openPicked(): Promise<LoadGraphPathOutcome>;
  createNew(): Promise<LoadGraphPathOutcome>;
}

export const graphNavigationActions: GraphNavigationActions = {
  openKnown: openKnownGraph,
  openPicked: switchGraph,
  createNew: createNewGraph,
};

const favoriteTarget = (name: string, pageKind: PageTarget["pageKind"]) => fromRow({ name, pageKind });

export function Sidebar(props: {
  onActiveNavigationComplete?: () => void;
  onClose?: () => void;
  graphActions?: GraphNavigationActions;
} = {}): JSX.Element {
  const [showNs, setShowNs] = createSignal(false);

  // Whether the shown page is the one a row opens; zooming into it changes nothing. A day without a file is its name,
  // for a row that holds no path: its proposed path is no file a name could own.
  const isActive = (target: PageTarget) => {
    const r = currentRouter().route();
    if (r.kind !== "page") return false;
    const shown = r.proposed && !target.path ? { name: r.name, pageKind: r.pageKind } : { ...r, block: undefined, blockPos: undefined };
    return sameDestination({ ...shown, kind: "page" }, { kind: "page", ...target }, sameRoute);
  };
  // Sidebar page rows follow the shared modified-click contract (navigation/index.ts):
  // Shift → right sidebar (GH #63), Ctrl/Cmd or middle → background tab, Alt →
  // other pane. The mousedown half suppresses shift-range selection (GH #42).
  const shiftGuard = linkMouseDown;
  const openRowMenu = (e: MouseEvent, name: string, kind: PageKind) => {
    e.preventDefault();
    openPageContextMenu(e.clientX, e.clientY, name, kind);
  };

  return (
    <div class="left-sidebar-inner">
      <div class="sidebar-header">
        <div class="app-logo">{t("sidebar-tine")}</div>
        <div class="sidebar-graph-row">
          <GraphSwitcher
            onActiveNavigationComplete={props.onActiveNavigationComplete}
            actions={props.graphActions ?? graphNavigationActions}
          />
          <Show when={props.onClose}>
            <button class="icon-btn sidebar-close" type="button" aria-label={t("app-close-navigation-sidebar")} onClick={props.onClose}>
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="m6 6 12 12M6 18 18 6" /></svg>
            </button>
          </Show>
        </div>
      </div>

      <div class="nav-contents">
        <Show
          when={replacementHome(graphConfig().enable_journals, configuredHomePage())}
          fallback={
            <div
              class="nav-item nav-first-level"
              classList={{ active: currentRouter().route().kind === "journals" }}
              onClick={(event) => {
                if (openJournalsFromClick(event)) props.onActiveNavigationComplete?.();
              }}
              onMouseDown={linkMouseDown}
              onAuxClick={(e) => linkAuxClick(e, () => {
                if (openJournalsFromClick(e)) props.onActiveNavigationComplete?.();
              })}
            >
              <JournalsIcon />
              <span>{t("sidebar-journals")}</span>
            </div>
          }
        >
          {(home) => (
            <div
              class="nav-item nav-first-level home-nav"
              classList={{ active: (() => { const r = currentRouter().route(); return r.kind === "page" && isHomeRouteName(r.name, home()); })() }}
              onClick={() => { goHome(); props.onActiveNavigationComplete?.(); }}
              onMouseDown={linkMouseDown}
              onAuxClick={(e) => linkAuxClick(e, () => goHome({ background: true }))}
            >
              <HomeIcon />
              <span>{home()}</span>
            </div>
          )}
        </Show>

        <SidebarTabs onActiveNavigationComplete={props.onActiveNavigationComplete} />

        <Show when={favoriteCount() > 0}>
          <div class="nav-section">
            <button
              type="button"
              class="nav-section-header nav-first-level nav-section-toggle"
              data-sidebar-section="favorites"
              aria-expanded={favoritesSectionExpanded()}
              aria-controls="sidebar-favorites-list"
              onClick={toggleFavoritesSection}
            >
              <ReferenceDisclosure class="nav-toggle-caret" collapsed={!favoritesSectionExpanded()} />{t("sidebar-favorites")}<span class="nav-section-count">{favoriteCount()}</span>
            </button>
            <Show when={favoritesSectionExpanded()}>
              <SidebarFavorites
                onActiveNavigationComplete={props.onActiveNavigationComplete}
                isActive={(name) => { const to = writtenDestination(name); return isActive(favoriteTarget(to.name, to.kind)); }}
                open={(name, kind, where, point) => {
                  if (where === "context") {
                    const target = resolveForPlacement(favoriteTarget(name, kind));
                    openPageContextMenu(point?.x ?? 0, point?.y ?? 0, target.name, target.pageKind);
                    return;
                  }
                  void open({ favorite: name, pageKind: kind }, where)
                    .then(opened => { if (opened && where === "here") props.onActiveNavigationComplete?.(); })
                    .catch(error => pushToast(msg("page-open-failed", { error: String(error) }), "error"));
                }}
              />
            </Show>
          </div>
        </Show>

        <Show when={recentPages().length > 0}>
          <div class="nav-section">
            <button
              type="button"
              class="nav-section-header nav-first-level nav-section-toggle"
              data-sidebar-section="recent"
              aria-expanded={recentSectionExpanded()}
              aria-controls="sidebar-recent-list"
              onClick={toggleRecentSection}
            >
              <ReferenceDisclosure class="nav-toggle-caret" collapsed={!recentSectionExpanded()} />{t("sidebar-recent")}<span class="nav-section-count">{recentPages().length}</span>
            </button>
            <Show when={recentSectionExpanded()}>
              <div id="sidebar-recent-list">
                <For each={recentPages()}>
                  {(r) => {
                    const target = (): PageTarget => r.path ? file(r.path, r.name, r.kind) : fromRow({ name: r.name, pageKind: r.kind });
                    return (
                      <div
                        class="nav-page"
                        classList={{ active: isActive(target()) }}
                        onMouseDown={shiftGuard}
                        onClick={(e) => {
                          const where = whereOf(e);
                          open(target(), where);
                          if (where === "here") props.onActiveNavigationComplete?.();
                        }}
                        onAuxClick={(e) => linkAuxClick(e, () => open(target(), "background"))}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          openPageContextMenu(e.clientX, e.clientY, target());
                        }}
                      >
                        <SidebarTitle icon={pageIcon(r.name)} pageName={r.name} text={highlightAssetOrName(r.name)} fullTitle={highlightAssetOrName(r.name)} />
                      </div>
                    );
                  }}
                </For>
              </div>
            </Show>
          </div>
        </Show>

        <div class="nav-section">
          <button
            type="button"
            class="nav-section-header nav-first-level nav-all-pages-open"
            classList={{ active: currentRouter().route().kind === "all-pages" }}
            onClick={() => { open({ kind: "all-pages" }); props.onActiveNavigationComplete?.(); }}
          >
            {t("pages-all-title")}
          </button>
        </div>

        <Show when={allPageNames().some((name) => name.includes("/"))}><div class="nav-section">
          <div
            class="nav-section-header nav-first-level nav-section-toggle"
            onClick={() => setShowNs(!showNs())}
          >
            <ReferenceDisclosure class="nav-toggle-caret" collapsed={!showNs()} />{t("sidebar-namespaces")}</div>
          <Show when={showNs()}>
            <button
              type="button"
              class="nav-item nav-namespaces-open"
              classList={{ active: currentRouter().route().kind === "namespaces" }}
              onClick={() => { open({ kind: "namespaces" }); props.onActiveNavigationComplete?.(); }}
            >
              {t("pages-namespaces-open-full-view")}
            </button>
            <NamespaceTree onPageContextMenu={openRowMenu} onActiveNavigationComplete={props.onActiveNavigationComplete} />
          </Show>
        </div></Show>
      </div>

      <div class="sidebar-footer">
        <ConflictQueueBadge onActiveNavigationComplete={props.onActiveNavigationComplete} />
        <button class="new-page-btn" onClick={() => openSwitcher()}>{t("sidebar-new-page")}</button>
      </div>
    </div>
  );
}

// Display name for the active graph = basename of its root folder (OG shows the
// same). Falls back to "No graph" when none is loaded (e.g. mock/first run).
function graphDisplayName(): string {
  const root = graphMeta()?.display_root ?? graphMeta()?.root;
  if (!root) return t("navigation-prose-no-graph");
  const base = root.replace(/[/\\]+$/, "").split(/[/\\]/).pop();
  return base || root;
}

export interface KnownGraphOpenDeps {
  switchInPlace(path: string): Promise<LoadGraphPathOutcome>;
  openNewWindow(path: string): Promise<LoadGraphPathOutcome>;
}

export function openKnownGraph(
  path: string,
  newWindow: boolean,
  deps: KnownGraphOpenDeps = {
    switchInPlace: loadGraphPath,
    openNewWindow: async (target) => {
      const owner = graphOwner();
      const authorized = await readOwned(owner, authorizeGraphAccess(target));
      if (authorized.kind === "stale" || !authorized.value) return { kind: "aborted" };
      // A graph opened in a peer window is never an in-place navigation even
      // when the backend had to construct that window, so it must keep the
      // mobile drawer open.
      const opened = await readOwned(owner, backend().openGraphWindow(target));
      if (opened.kind === "stale") return { kind: "aborted" };
      return { kind: "focused_existing" };
    },
  }
): Promise<LoadGraphPathOutcome> {
  return newWindow ? deps.openNewWindow(path) : deps.switchInPlace(path);
}

// The current-graph control in the sidebar header. OG puts a graph-name dropdown
// top-left (database icon → switch/new/all-graphs/re-index). Tine lists its known
// graphs here alongside open/create actions; Shift-click opens a peer window.
export function GraphSwitcher(props: {
  onActiveNavigationComplete?: () => void;
  actions: GraphNavigationActions;
}): JSX.Element {
  const [menuOpen, setMenuOpen] = createSignal(false);
  const [cloning, setCloning] = createSignal(false);
  let alive = true;
  onCleanup(() => { alive = false; });
  const [knownGraphsResource, { refetch }] = createResource(() => backend().listKnownGraphs());
  // A failed list never throws into render and never reads as "no other graphs":
  // the menu says it could not load them and offers Retry (ResourceFailure).
  const knownGraphs = () => readOr(knownGraphsResource, undefined, "known graphs");
  const close = () => setMenuOpen(false);

  createEffect(() => {
    if (menuOpen()) void refetch();
  });

  createEffect(() => {
    if (!menuOpen()) return;
    const unregister = registerTransientLayer({
      id: "graph-switch-menu",
      root: () => queryAllWindows<HTMLElement>(".graph-switch-menu"),
      dismiss: () => { close(); return true; },
    });
    onCleanup(unregister);
  });

  return (
    <div class="graph-switch">
      {/* Neutral here and on "New window for this graph": that entry opens the
          page of the pane in use, and a press outside the panes selects main. */}
      <button
        class="graph-switch-btn"
        data-pane-focus-neutral
        title={graphMeta()?.display_root ?? graphMeta()?.root ?? undefined}
        onClick={() => setMenuOpen(!menuOpen())}
      >
        <svg viewBox="0 0 24 24" class="graph-switch-icon">
          <ellipse cx="12" cy="5" rx="7" ry="3" fill="none" stroke="currentColor" stroke-width="1.6" />
          <path d="M5 5v7c0 1.66 3.13 3 7 3s7-1.34 7-3V5" fill="none" stroke="currentColor" stroke-width="1.6" />
          <path d="M5 12v7c0 1.66 3.13 3 7 3s7-1.34 7-3v-7" fill="none" stroke="currentColor" stroke-width="1.6" />
        </svg>
        <span class="graph-switch-name">{graphDisplayName()}</span>
        <ReferenceDisclosure class="graph-switch-caret" collapsed={false} />
      </button>
      <Show when={menuOpen()}>
        <div
          class="graph-switch-backdrop"
          onClick={close}
          onContextMenu={(e) => {
            e.preventDefault();
            close();
          }}
        />
        <div class="ctx-menu graph-switch-menu">
          <ResourceFailure of={knownGraphsResource} what="your other graphs" onRetry={() => void refetch()} />
          <button class="ctx-item" onClick={() => { close(); open({ kind: "all-graphs" }); props.onActiveNavigationComplete?.(); }}>{t("command-go-all-graphs")}</button>
          <For each={knownGraphs() ?? []}>
            {(graph) => (
              <div
                class="ctx-item graph-switch-row"
                classList={{ active: graph.path === graphMeta()?.root }}
                title={graph.display_path}
                onContextMenu={(event) => {
                  event.preventDefault();
                  event.stopPropagation();
                  openActionContextMenu(event.clientX, event.clientY, graphRowMenuActions(graph, {
                    openKnown: props.actions.openKnown,
                    reveal: (path) => backend().revealKnownGraph(path),
                    copyPath: writeClipboardText,
                    forget: async (path) => {
                      const result = await writeOwned(ownedWhen(() => alive), backend().forgetKnownGraph(path));
                      if (result.kind === "current") await refetch();
                    },
                    desktop: canRevealInFileManager(),
                    isCurrent: graph.path === graphMeta()?.root,
                  }));
                }}
                onClick={(event) => {
                  const newWindow = opensNewWindow(event);
                  close();
                  const attempt = () => void props.actions.openKnown(graph.path, newWindow)
                    .then((outcome) => {
                      if (!newWindow && (outcome.kind === "loaded" || outcome.kind === "already_current")) {
                        props.onActiveNavigationComplete?.();
                      }
                    })
                    .catch((error) => reportGraphOpenFailure(error, attempt));
                  attempt();
                }}
              >
                <span class="graph-switch-row-name">{graph.name}</span>
              </div>
            )}
          </For>
          <Show when={(knownGraphs() ?? []).length > 0}>
            <div class="ctx-separator" />
          </Show>
          <div
            class="ctx-item"
            onClick={() => {
              close();
              void props.actions.openPicked()
                .then((outcome) => {
                  if (outcome.kind === "loaded" || outcome.kind === "already_current") props.onActiveNavigationComplete?.();
                })
                // Target-specific failures are reported by switchGraph after the
                // picker returns a path, so their Retry keeps that path. A
                // rejection here is a picker failure with no target to retry.
                .catch((error) => pushToast(msg("sidebar-couldn-t-open-the-graph-picker", { error: String(error) }), "error"));
            }}
          >{t("sidebar-open-graph")}</div>
          <div
            class="ctx-item"
            onClick={() => {
              close();
              void props.actions.createNew()
                .then((outcome) => {
                  if (outcome.kind === "loaded" || outcome.kind === "already_current") props.onActiveNavigationComplete?.();
                })
                .catch((error) => pushToast(msg("sidebar-couldn-t-create-the-graph", { error: String(error) }), "error"));
            }}
          >{t("sidebar-new-graph")}</div>
          <div class="ctx-item" onClick={() => { close(); setCloning(true); }}>{t("git-clone-label")}</div>
          <Show when={workspaceWindowsSupported()}>
            <div class="ctx-separator" />
            <button class="ctx-item" data-graph-menu-new-window data-pane-focus-neutral onClick={() => { close(); openCurrentPageInNewWindow(); }}>{t("sidebar-new-window")}</button>
            <button class="ctx-item" data-graph-menu-other-graph-window onClick={() => { close(); open({ kind: "all-graphs" }); props.onActiveNavigationComplete?.(); }}>{t("sidebar-other-graph-window")}</button>
          </Show>
        </div>
      </Show>
      <Show when={cloning()}><CloneGraphDialog onClose={() => setCloning(false)} onOpened={props.onActiveNavigationComplete} /></Show>
    </div>
  );
}

// Concord: the calm badge. A conflict is a persistent object, not an
// interruption: it waits here, never opens a modal, and survives restarts
// because the queue is derived from disk. It opens the Conflicts overview.
// A copy whose page is gone counts too, or nothing would point at it.
// On a phone the sidebar is a drawer over the page: like every other navigation
// row, opening the overview must close it, or the overview opens out of sight.
export function ConflictQueueBadge(props: { onActiveNavigationComplete?: () => void }): JSX.Element {
  const count = pendingConflictCount;
  return (
    <Show when={count()}>
      <button class="conflict-queue-badge" title={t("sidebar-review-the-pages-that-need-a-decision")} onClick={() => { open({ kind: "conflicts" }); props.onActiveNavigationComplete?.(); }}>
        <span class="conflict-queue-dot" aria-hidden="true" />
        {t("sidebar-conflict-count", { count: count() })}
      </button>
    </Show>
  );
}
