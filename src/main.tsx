import { msg, t } from "./i18n";
import "./backends/installBrowserBackend";
import { render } from "solid-js/web";
import { App } from "./App";
import { installWorkspaceWindowSession, restoreSession } from "./navigation";
import { initParser } from "./text/parse";
import { applyTheme, applyAccent } from "./ui";
import { applyAuthorMarks } from "./prefs/state";
import { pushToast } from "./toasts";
import { startCommunityExtensions } from "./plugins";
import { backend, isTauri, isPublishedExport, isQuickShareViewer } from "./interface";
import { loadPublishedGraph } from "./backends/publishedBackend";
import { startUiLanguage } from "./i18n/preference";
import { installBackendClock } from "./journal";
import { QuickShareFailure, QuickShareBanner } from "./quickShare/viewer";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { installWorkspaceWindows, installWorkspaceWindowShell } from "./workspaceWindows";
import { renderWorkspaceWindowShell } from "./components/WorkspaceWindowShell";
// Full upstream Inter variable fonts retain OpenType stylistic sets/character
// variants. Fontsource's per-script static subsets stripped them (GH #298).
import "./styles/inter.css";
// Linux display emoji use Twemoji SVGs; editable controls use this safe fallback
// instead of system COLRv1 (WebKitGTK/Skia can abort, #76). Windows/Apple share
// their native color face between display and editing, with this fallback.
import "@fontsource-variable/noto-emoji/wght.css";
import "katex/dist/katex.min.css";
import "pdfjs-dist/web/pdf_viewer.css";
import "./styles/theme.css";
import "./plugins/lsShimInstall";
import "./shell/installFeatureCommands";
import "./shell/installRenderSlots";
import { installKeyboardInset, installSystemInsetOwner } from "./systemInsets";
import { installPlatformAttribute } from "./nativeChrome";
import { installEditableEmojiPlatform } from "./editableEmoji";
import { installRenderStallMonitor } from "./renderStalls";
import { textFieldOf, installMiddleClickPasteGuard } from "./actions";
import { installTextareaPrimarySelectionGuard } from "./editor";
import "./styles/editableEmoji.css";
import "./styles/app.css";
import "./styles/settingsRows.css"; // right after app.css: its Settings row primitives, split out
import "./styles/guideLevels.css"; // after app.css: reads its .block-children rule
import "./styles/touchGestures.css"; // after app.css: its .sel-toolbar-mobile overrides .sel-toolbar
import "./styles/topbar.css";
import "./styles/readiness.css";
import "./styles/themePresentation.css";
import "./styles/pdf-workspace.css";
import "./styles/settingsControls.css";
import "./styles/query.css";
import "./styles/query-calm.css";
import "./styles/conflicts.css";
import "./styles/allPages.css";
import "./styles/namespacesView.css";
import "./styles/comments.css";
import "./styles/region-failure.css";
import "./styles/published.css";
import "./styles/fitWindow.css";

// The ES5 check already explains GH #572; preserve its card and reveal the window.
if ((window as { __tineUnsupportedEngine?: boolean }).__tineUnsupportedEngine) {
  if (isTauri()) void getCurrentWindow().show().catch(() => console.error("failed to reveal unsupported-engine card"));
  throw new Error("Tine: unsupported web engine");
}

installPlatformAttribute();
if (isTauri()) installBackendClock(() => backend().localClock());
installSystemInsetOwner();
installKeyboardInset();
installEditableEmojiPlatform();
installTextareaPrimarySelectionGuard();
installMiddleClickPasteGuard();
if (!isPublishedExport()) installRenderStallMonitor(target => textFieldOf(target) !== null);
applyTheme();
applyAccent();
applyAuthorMarks();
// Workspace windows (desktop): wired before the session restore reopens them.
installWorkspaceWindowShell(renderWorkspaceWindowShell);
if (!isPublishedExport()) installWorkspaceWindows(installWorkspaceWindowSession);
if (isPublishedExport()) document.documentElement.classList.add("tine-published");
const communityExtensionsReady = isPublishedExport() ? Promise.resolve() : startCommunityExtensions()
  .then(({ pluginInitialization }) => {
    void pluginInitialization.catch((error) =>
      pushToast(msg("ui-main-plugins-unavailable", { value1: String(error) }), "error")
    );
  })
  .catch((error) => pushToast(msg("ui-main-community-extensions-unavailable", { value1: String(error) }), "error"));

// Restore the saved tab session before first paint, so tabs come back without a
// flash. Capped so a slow/stuck backend read can never block startup — worst
// case we paint the default journals tab and the session is simply not restored.
async function revealMainWindowAfterStableFrame(): Promise<void> {
  if (!isTauri()) return;
  // Start-minimized to the tray (GH #625): native created this window hidden on
  // purpose and shows it from the tray icon or a second launch. Nothing below
  // waits on a frame, so the app finishes loading while hidden.
  if ((globalThis as { __TINE_START_HIDDEN__?: boolean }).__TINE_START_HIDDEN__) return;
  // The window starts hidden, so the user never sees the default white webview,
  // unthemed controls, or an empty root. A hidden WebKit view may throttle
  // requestAnimationFrame indefinitely, so wait one microtask after Solid mounts
  // the themed App DOM, then map the native window; its first compositor frame
  // is the complete application rather than the backing surface.
  await new Promise<void>((resolve) => queueMicrotask(resolve));
  await getCurrentWindow().show();
}

const root = document.getElementById("root")!;
const mount = () => {
  // index.html owns the immediate, dependency-free readiness frame. Remove it
  // only when Solid is ready to synchronously install the real application.
  root.replaceChildren();
  const dispose = render(() => <App />, root);
  let disposeBanner: (() => void) | undefined;
  if (isQuickShareViewer()) {
    const banner = document.createElement("div");
    document.body.prepend(banner);
    const dispose = render(() => <QuickShareBanner />, banner);
    disposeBanner = () => { dispose(); banner.remove(); };
  }
  void revealMainWindowAfterStableFrame().catch((error) =>
    console.error("failed to reveal the main window")
  );
  return () => { dispose(); disposeBanner?.(); };
};
function PublishedGraphFailure(props: { error: unknown }) {
  return <p role="alert">{t("published-graph-unavailable", { error: String(props.error) })}</p>;
}

function showPublicationFailure(error: unknown) {
  root.replaceChildren();
  if (isQuickShareViewer()) render(() => <><QuickShareBanner /><QuickShareFailure error={error} /></>, root);
  else render(() => <PublishedGraphFailure error={error} />, root);
}

const publishedGraphReady = isPublishedExport() ? loadPublishedGraph() : Promise.resolve(undefined);
// Init the in-browser wasm parser before first paint so blocks render
// synchronously (no IPC, no fallback flash). A parser-init failure is caught so
// it can't block startup. Session restore starts only after init settles:
// restoring parses saved query views through the synchronous WASM page-identity
// and group-field owners (OG-DUPF05), which must not run before init.
const parserSettled = initParser().catch(() => console.error("lsdoc-wasm init failed"));
const languageReady = startUiLanguage().catch(() => console.error("ui language unavailable"));
void Promise.all([
  parserSettled,
  isPublishedExport() ? Promise.resolve() : parserSettled.then(() => Promise.race([restoreSession(), new Promise((r) => setTimeout(r, 1500))])),
  communityExtensionsReady,
  publishedGraphReady,
  languageReady,
]).then(([, , , publication]) => {
  const dispose = mount();
  void publication?.failure.then(error => {
    dispose();
    showPublicationFailure(error);
  });
}, async (error: unknown) => {
  if (isPublishedExport()) {
    await languageReady;
    showPublicationFailure(error);
  } else mount();
});
