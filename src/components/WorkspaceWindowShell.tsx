import { t } from "../i18n";
import { Show, createEffect, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { PaneEdgeHighlights, PaneSelectHint, PaneTree } from "../App";
import { TabBar } from "../shell/navigationViews";
import { FailureBoundary } from "./FailureBoundary";
import { UnsavedRecovery } from "./UnsavedRecovery";
import { UnsavedSign } from "./UnsavedSign";
import { WindowOverlays } from "./WindowOverlays";
import {
  firstPaneId, layoutHasMultiplePanes, layoutRoot, paneRouter, routeTitle, current,
} from "../navigation";
import { dimInactiveBlocks, documentMode, openSwitcher, wideMode } from "../ui";
import { WindowContext, windowById } from "../windowRealm";

/**
 * A workspace window's whole UI (OG-MULTIWINDOW): its own pane tree with tabs,
 * back/forward on its focused pane, and the app overlays while the user is in
 * it. There is no left sidebar and no right sidebar in a workspace window.
 */
export function WorkspaceWindowShell(props: { windowId: string }): JSX.Element {
  const id = props.windowId;
  const router = () => current(id);
  createEffect(() => {
    const title = routeTitle(router().route());
    const win = windowById(id);
    if (win) win.document.title = `${title} — Tine`;
  });
  return (
    <WindowContext.Provider value={id}>
      <div
        class="app-container workspace-window"
        data-workspace-window={id}
        classList={{
          "sidebar-collapsed": true,
          "wide-mode": wideMode(),
          "document-mode": documentMode(),
          "dim-mode": dimInactiveBlocks(),
        }}
      >
        <div class="main-container">
          <header class="topbar workspace-window-topbar">
            <div class="topbar-left">
              <button class="icon-btn" title={t("workspace-window-shell-search-ctrl-k")} aria-label={t("workspace-window-shell-search")} data-search-trigger data-pane-focus-neutral onClick={() => openSwitcher()}>
                <svg viewBox="0 0 24 24" class="nav-icon">
                  <circle cx="11" cy="11" r="7" fill="none" stroke="currentColor" stroke-width="1.7" />
                  <line x1="16.5" y1="16.5" x2="21" y2="21" stroke="currentColor" stroke-width="1.7" />
                </svg>
              </button>
              <button class="icon-btn topbar-navigation-action" title={t("workspace-window-shell-go-back")} data-pane-focus-neutral disabled={!router().canGoBack()} onClick={() => router().goBack()}>
                <svg viewBox="0 0 24 24" class="nav-icon">
                  <path d="M15 5l-7 7 7 7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
              <button class="icon-btn topbar-navigation-action" title={t("workspace-window-shell-go-forward")} data-pane-focus-neutral disabled={!router().canGoForward()} onClick={() => router().goForward()}>
                <svg viewBox="0 0 24 24" class="nav-icon">
                  <path d="M9 5l7 7-7 7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
            </div>
            <Show when={!layoutHasMultiplePanes(layoutRoot(id))} fallback={<div class="topbar-spacer" />}>
              {/* Keyed on the sole pane's id: TabBar freezes its router at mount. */}
              <Show when={firstPaneId(layoutRoot(id))} keyed>
                {(soloId) => <FailureBoundary region="The tabs"><TabBar router={paneRouter(soloId)} /></FailureBoundary>}
              </Show>
            </Show>
          </header>
          <div class="content-row">
            <div class="drawer-workspace">
              <PaneEdgeHighlights />
              <PaneSelectHint />
              <PaneTree node={layoutRoot(id)} path={[]} />
            </div>
          </div>
          <FailureBoundary region="The unsaved notice"><UnsavedSign /></FailureBoundary>
        </div>
        <WindowOverlays windowId={id}
          recovery={<FailureBoundary region="Unsaved recovery"><UnsavedRecovery windowId={id} /></FailureBoundary>} />
      </div>
    </WindowContext.Provider>
  );
}

/** The renderer src/workspaceWindows.ts installs (via main.tsx). */
export function renderWorkspaceWindowShell(windowId: string, mount: HTMLElement): () => void {
  return render(() => <WorkspaceWindowShell windowId={windowId} />, mount);
}
