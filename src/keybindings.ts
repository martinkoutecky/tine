import { requestAppQuit } from "./appQuit";
import { pageOpenTarget } from "./routeTypes";
import { bindingAlternatives, type ShortcutBinding } from "./shortcutBindings";
import { installMouseHistory } from "./mouseHistory";
import { setCurrentPageCollapsed, toggleCurrentPageCollapsed } from "./pageCollapse";
import { ensureSeenAvailability, markGraphSeenNow, markPageSeenNow, seenAvailable } from "./seen/seenState";
import { seenStepAvailable, stepSeenChange } from "./seen/stepper";
import { changeCodeWrapping, codeWrapping } from "./codeDisplay";
import { openWorkspaceCreation } from "./workspaceCreation";
import { showWorkspaces } from "./navSettings";
import { adjustSidebarWidth } from "./sidebarSizing";
import { openJournalDay, openTodayInSidebar } from "./journalsNavigation";
import { openCssEditor, openCssInDefaultApp } from "./cssEditor";
import { isMobilePlatform } from "./nativeChrome";
import { openWorkspaceWindow, workspaceWindowsSupported } from "./workspaceWindows";
import { browserPlatform } from "./browserPlatform";
// Configurable keyboard shortcuts. Defaults mirror OG Logseq command ids and
// bindings; users override them via config.edn `:shortcuts {:cmd "binding"}`
// or OG vectors such as `:shortcuts {:cmd ["mod+k" "mod+j"]}`.
// (delivered in GraphMeta.shortcuts). "mod" = Ctrl (Cmd on macOS). Bindings may
// be a single chord ("mod+k") or a sequence of chords ("g j").
//
// The global dispatcher (src/actions/dispatch.ts) and the in-editor key handler
// (Block.tsx) resolve keys through the same merged binding table, so every
// listed command is remappable from config.edn.

import { openSwitcher, closeSwitcher, openCommandPalette, openDevtools, toggleTheme, toggleSidebar, openSettings, toggleHelpPopup, toggleRightSidebar, toggleWideMode, toggleDocumentMode, toggleFocusMode, toggleDimInactiveBlocks, focusMode, exitFocusMode, carryDays, showBrackets, changeShowBrackets, openPdfExport, dismissMobileDrawer } from "./ui";
import {
  current as currentRouter, makeQueryRoute, open, pageTargetFromRoute, closePane, adjustPaneSize, focusPane, focusedPaneId,
  layoutHasMultiplePanes, layoutPaneIds, layoutRoot, moveActiveTabInDirection, splitPane, splitPaneAtSeam,
  splitRootAtEdge, togglePaneMaximize,
} from "./navigation";
import { pushToast } from "./toasts";
import { msg, render, renderEnglish, type UiText, type Msg } from "./i18n";
import { customCssDisabled, setCustomCssDisabled } from "./customCss";
import { KNOBS, setKnob, styleKnobValues } from "./styleKnobs";
import { restoreDrawerFocus } from "./mobileDrawers";
import { isTauri } from "./backend";
import { zoomReset } from "./zoom";
import { zoomInOnTarget, zoomOutOneLevel } from "./zoomCommands";
import { activeWindowId, MAIN_WINDOW_ID, onEachWindow, queryAllWindows } from "./windowRealm";
import { carryDaysBack } from "./carry";
import { localDateFromDayKey, localDayKey } from "./journal";
import { undo, redo, pageVisibleOrder, visibleOrder, toggleUndoRedoMode, node as docNode, loadedPage } from "./document";
import { hasSelection, selectionScope, clearSelection, singleSelectedId, selectBlock, paneSurface, installBindings, installDispatch, matchesCommand } from "./actions";
import { editingId, startEditing } from "./editorController";
import { openRenderedSelectionInEditor, releaseHeldHandoffKey, swallowHeldHandoffRepeat } from "./editor/renderedSelectionDelete";
import { followLinkUnderCaret, openLinkUnderCaretInSidebar } from "./followLink";
import { openInPageFind } from "./inpageFind";
import { toggleCommentMargin } from "./commentMargin";
import { stepPageComment } from "./commentReview";
import { openCommentReviewForFocusedPage, openCommentReviewInSidebar } from "./commentReviewQuery";
import { toggleAuthorMarks } from "./authorMarksPref";
import { commentOnPaletteSelection, rememberEditorSelectionForPalette } from "./commentActions";
import { cellBlockId, handleCellSelectionKey, handleSheetPasteEvent } from "./sheet/selection";
import { enterGridEdit, openGridTarget } from "./sheet/gridEditMove";
import { containingGridCell } from "./sheet/gridNeighbour";
import { decodeNavIntent } from "./navProtocol";
import {
  enterPaneSelect,
  exitPaneSelect,
  movePaneSelection,
  nearestPaneInDirection,
  paneSel,
  previousPaneSelectionTarget,
  readingOrderPanes,
  takeBlockSelectionForPaneReturn,
  type PaneDirection,
} from "./paneSelect";
import { openGuide } from "./guide";
import { copyTargetBlockRefs, duplicateTargetBlocks, insertChildIntoTarget, mergeSelectedBlocks, searchSelectedText, runSetDepth, setTargetChildrenCollapsed, removeAuthor } from "./blockRefActions";
import { dispatchFocusedEditorCommand } from "./editorCommandBridge";
import { installPlainPasteMenu } from "./editor/plainPasteMenu";
import { goHome } from "./homePage";
import { favoritesPageShown, writeFavoritesToConfig } from "./favorites";
import { pluginManager } from "./plugins/manager";
import { bindPluginBlockSnapshot, capturePluginGraphOwner, isPluginGraphOwnerCurrent, type OwnedPluginBlockSnapshot } from "./plugins/ownership";

/** Open the adjacent journal route (+1 next, -1 previous) from the current
 * journal date, or today's local date on another route. O(1) before navigation;
 * the page loader owns any read error. No page is written here. */
export function goAdjacentJournal(dir: 1 | -1): void {
  const router = currentRouter();
  const current = router.route();
  const day = current.kind === "page" && current.pageKind === "journal"
    ? current.day ?? loadedPage(current.name)?.day
    : undefined;
  const date = localDateFromDayKey(day ?? localDayKey());
  date.setDate(date.getDate() + dir);
  void openJournalDay(localDayKey(date), "here", router);
}
function pluginFocusedBlock(): OwnedPluginBlockSnapshot | undefined {
  const owner = capturePluginGraphOwner();
  if (!owner) return undefined;
  const id = editingId();
  const node = id ? docNode(id) : undefined;
  if (!node) return undefined;
  let depth = 0;
  let parentId = node.parent;
  while (parentId && docNode(parentId) && depth < 1_000) {
    depth++;
    parentId = docNode(parentId).parent;
  }
  const format = loadedPage(node.page)?.format === "org" ? "org" : "md";
  if (!isPluginGraphOwnerCurrent(owner)) return undefined;
  const owned = bindPluginBlockSnapshot({ id: node.id, raw: node.raw, parentId: node.parent, depth, format });
  if (!owned || owned.owner.graphRoot !== owner.graphRoot || owned.owner.generation !== owner.generation) return undefined;
  return owned;
}

export type ShortcutScope = "global" | "editor" | "select";

interface CommandDef {
  /** Keep bindable commands in Shortcuts while omitting them from launchers. */
  paletteHidden?: boolean;
  /** A hidden feature omits its command from launchers and shortcut settings. */
  hidden?: () => boolean;
  id: string;
  binding: string;
  /** Human label for the palette and the Settings reference: a catalog message
   *  (`command-` + the id with `/` as `-`, D4), or a plugin's own title. */
  label: UiText;
  /** Global commands run from the window dispatcher; editor commands are
   *  matched by Block.tsx inside the textarea handler. */
  scope: "global" | "editor";
  run?: () => void;
  /** Offered in the palette only while this holds (e.g. a desktop-only command). */
  available?: () => boolean;
  /** A SECOND default chord that runs the same command (Logseq's second key, or a
   *  platform convention a user will certainly try), so the key reaches the
   *  command it obviously means without taking a second row in Settings. An
   *  alias is a default, not an override: the
   *  moment the user binds the command themselves, their chord is the only one,
   *  because an alias they can neither see in the recorder nor reset must not
   *  outlive their choice. Global scope only; it loses every collision with a
   *  primary binding. */
  alias?: string;
  /** When false (default), a global command does not fire while typing in an
   *  editor unless its chord includes a modifier. */
  global?: boolean;
}

const isMac = typeof navigator !== "undefined" && browserPlatform("", navigator.platform).macKeyboard;
function focusPaneByNumber(n: number) {
  if (!layoutHasMultiplePanes()) return;
  const pane = readingOrderPanes(layoutRoot())[n - 1];
  if (pane) focusPane(pane.paneId);
}

function editSelectedBlock(): boolean {
  const id = singleSelectedId();
  if (!id || !docNode(id)) return false;
  if (editSelectedGridChild(id, "start")) return true;
  clearSelection();
  startEditing(id);
  return true;
}

function editSelectedGridChild(id: string, caret: "start" | "end"): boolean {
  const scope = selectionScope();
  // A cell scope excludes its fixed host; an ordinary zoom includes its root.
  if (!scope?.forceExpandedRoot || scope.roots.includes(scope.forceExpandedRoot)) return false;
  const cell = containingGridCell(id);
  if (!cell || cellBlockId(cell) !== scope.forceExpandedRoot) return false;
  const surface = focusedGridSurface(cell.gridId);
  if (surface === null) return false;
  openGridTarget({ blockId: id, cell: { ...cell, surfaceId: surface }, caret });
  return true;
}

function focusPaneInDirection(dir: PaneDirection) {
  if (!layoutHasMultiplePanes()) return;
  const target = nearestPaneInDirection(layoutRoot(), focusedPaneId(), dir);
  if (target) focusPane(target);
}

// With no pane in the requested direction, panes.ts grows the layout instead
// of no-op'ing (GH #282), so the focus commands' single-pane gate does not apply.
function moveActiveTab(dir: PaneDirection) {
  moveActiveTabInDirection(focusedPaneId(), dir);
}

function enterPaneSelectFromFocus() {
  const ids = layoutPaneIds();
  const focused = focusedPaneId();
  enterPaneSelect(ids.includes(focused) ? focused : ids[0] ?? "main");
}

function seenRoutedPage(): string | null {
  const route = currentRouter().route();
  return route.kind === "page" ? route.name : null;
}

/** The page menu's "Open in sidebar" for the focused pane's page. */
function openCurrentPageInSidebar(): void {
  const target = pageTargetFromRoute(currentRouter().route()); if (target) open(pageOpenTarget(target), "sidebar");
}

function firstVisibleBlockInFocusedPane(): string | null {
  const currentRoute = currentRouter().route();
  return currentRoute.kind === "page"
    ? pageVisibleOrder(currentRoute.name)[0] ?? null
    : visibleOrder()[0] ?? null;
}

function restoreBlockSelectionAfterPaneReturn(previous: string | null) {
  if (hasSelection()) return;
  const target = previous && docNode(previous) ? previous : firstVisibleBlockInFocusedPane();
  if (target) selectBlock(target, null, paneSurface(focusedPaneId()));
}

// Materialize a split at the selected seam/edge. Two flavors (Martin's Jul 8
// ruling): Enter = a plain MIRROR split (the new pane keeps the duplicated
// content, no dialog — the quick "same thing side by side"); typing = an
// embryo split with the switcher prefilled with the typed char (the quick
// "open/create THAT page in a new split"; embryo mode already hides commands).
function materializePaneSelection(prefill: string | null) {
  const target = paneSel();
  if (!target || target.kind === "pane") return;
  const source = previousPaneSelectionTarget() ?? focusedPaneId();
  const paneId =
    target.kind === "seam"
      ? splitPaneAtSeam(target.path, source)
      : target.kind === "pane-edge"
        ? // Split ONLY that pane, new pane on the chosen side.
          splitPane(target.paneId, target.side === "left" || target.side === "right" ? "row" : "col", {
            position: target.side === "left" || target.side === "top" ? "before" : "after",
          })
        : splitRootAtEdge(target.side, source);
  if (!paneId) return;
  exitPaneSelect();
  if (prefill === null) focusPane(paneId); // mirror split — done
  else openSwitcher({ mode: "embryo", paneId, prefill });
}

// Exported for src/navModel.contract.test.ts — the shared nav-model invariants
// (ADR 0034) drive this handler and the sheet's handleCellSelectionKey with the
// same key sequences.
export function handlePaneSelectKey(e: KeyboardEvent): boolean {
  const target = paneSel();
  if (!target) return false;
  // Ctrl+K on a seam/edge = split with an empty embryo switcher (same gesture
  // as typing, for people who reach for Ctrl+K by reflex). On a pane target it
  // falls through to the global handler, which now acts on the selected pane.
  // A mod-chord, so it is a surface command, not nav — handled before decoding.
  if (matchesCommand(e, "go/search")) {
    if (target.kind !== "pane") {
      materializePaneSelection("");
      return true;
    }
    exitPaneSelect(); // switcher takes over; a lingering ring would lie
    return false;
  }
  const intent = decodeNavIntent(e);
  if (!intent) return false;
  switch (intent.kind) {
    // Span extension (tree-aligned widening rungs) is backlogged; until it
    // exists, shift+arrow steps like a plain arrow rather than going dead.
    case "extend":
    case "step": {
      const next = movePaneSelection(layoutRoot(), intent.dir);
      // Focus follows pane selection: Ctrl+K (and every focused-pane command)
      // acts on the pane you SEE selected, not a stale earlier focus.
      if (next.kind === "pane") focusPane(next.paneId);
      return true;
    }
    case "dismiss":
      const previous = takeBlockSelectionForPaneReturn();
      exitPaneSelect();
      restoreBlockSelectionAfterPaneReturn(previous);
      return true;
    case "activate":
      if (target.kind === "pane") {
        const previous = takeBlockSelectionForPaneReturn();
        exitPaneSelect();
        focusPane(target.paneId);
        restoreBlockSelectionAfterPaneReturn(previous);
      } else {
        materializePaneSelection(null); // Enter on a seam/edge = mirror split
      }
      return true;
    case "remove":
      if (target.kind !== "pane") return false;
      if (closePane(target.paneId)) enterPaneSelect(focusedPaneId()); // stay in the mode on the survivor
      return true;
    case "overtype":
      if (target.kind !== "pane") materializePaneSelection(intent.char);
      return true; // swallow stray typing even on a pane target
  }
}

function openSwitcherKeepingSelection(opts: Parameters<typeof openSwitcher>[0]): void {
  rememberEditorSelectionForPalette();
  openSwitcher(opts);
}

// Default command table. Editor command ids mirror OG Logseq where practical.
const COMMANDS: CommandDef[] = [
  // OG 6e7afa8eb uses Electron's native Quit menu role, not a shortcut-table
  // command. Tine additionally exposes app/quit for remapping. macOS keeps Cmd+Q
  // in its native menu, with no second default handler here.
  { id: "app/quit", binding: isMac || isMobilePlatform ? "" : "mod+q", label: msg("command-app-quit"), scope: "global", available: () => isTauri() && !isMobilePlatform, run: () => { if (!isMobilePlatform) requestAppQuit(); }, global: true },
  { id: "ui/toggle-code-block-wrap", binding: "", label: msg("command-ui-toggle-code-block-wrap"), scope: "global", run: () => changeCodeWrapping(!codeWrapping()), global: true },
  { id: "editor/edit-selected-block", binding: "", label: msg("command-editor-edit-selected-block"), scope: "global", run: () => { editSelectedBlock(); }, global: true },
  { id: "go/search", binding: "mod+k", label: msg("command-go-search"), scope: "global", run: () => openSwitcherKeepingSelection({ pluginBlock: pluginFocusedBlock() ?? null }), global: true },
  { id: "go/search-pages", binding: "", label: msg("command-go-search-pages"), scope: "global", run: () => openSwitcher({ mode: "pages" }), global: true },
  { id: "go/search-content", binding: "", label: msg("command-go-search-content"), scope: "global", run: () => openSwitcher({ mode: "content" }), global: true },
  { id: "go/search-current-page", binding: "mod+shift+k", label: msg("command-go-search-current-page"), scope: "global", run: () => openSwitcherKeepingSelection({ mode: "current-page", pluginBlock: pluginFocusedBlock() ?? null }), global: true },
  // GH #633: search for the selected text. Unbound: mod+shift+f is OG's
  // :command/toggle-favorite (config.cljs:493), so the chord is left to the user.
  { id: "go/search-selection", binding: "", label: msg("command-go-search-selection"), scope: "global", run: searchSelectedText, global: true },
  { id: "guide/open", binding: "", label: msg("command-guide-open"), scope: "global", run: () => void openGuide(), global: true },
  { id: "go/find-in-page", binding: "mod+f", label: msg("command-go-find-in-page"), scope: "global", run: openInPageFind, global: true },
  // GH #274 / OG parity: `:editor/follow-link` (mod+o) and
  // `:editor/open-link-in-sidebar` (mod+shift+o) in OG's shortcut config.
  // Global rather than editor-scoped because the handler reads the focused
  // textarea itself and is a no-op when nothing is being edited.
  { id: "editor/follow-link", binding: "mod+o", label: msg("command-editor-follow-link"), scope: "global", run: () => { followLinkUnderCaret(); }, global: true },
  { id: "editor/open-link-in-sidebar", binding: "mod+shift+o", label: msg("command-editor-open-link-in-sidebar"), scope: "global", run: () => { openLinkUnderCaretInSidebar(); }, global: true },
  // GH #928, unbound by decision. "Today" is OG's `:sidebar/open-today-page` (config.cljs:396, alt+shift+j,
  // mod+shift+j on mac, which is Toggle devtools here); "current page" is the page menu's "Open in sidebar".
  { id: "sidebar/open-today", binding: "", label: msg("command-sidebar-open-today"), scope: "global", run: openTodayInSidebar, global: true },
  { id: "sidebar/open-current-page", binding: "", label: msg("command-sidebar-open-current-page"), scope: "global", available: () => pageTargetFromRoute(currentRouter().route()) !== null, run: openCurrentPageInSidebar, global: true },
  { id: "command-palette/toggle", binding: "mod+shift+p", label: msg("command-command-palette-toggle"), scope: "global", run: () => { rememberEditorSelectionForPalette(); openCommandPalette(pluginFocusedBlock() ?? null); }, global: true },
  // Margin dialogue (vision §3.7): the palette form of Ctrl/Cmd+R. Opening the
  // palette blurs the editor, so the selection is remembered as it opens.
  { id: "comment/on-selection", binding: "", label: msg("command-comment-on-selection"), scope: "global", run: commentOnPaletteSelection, global: true },
  { id: "comment/next", binding: "", label: msg("command-comment-next"), scope: "global", run: () => stepPageComment(1), global: true },
  { id: "comment/previous", binding: "", label: msg("command-comment-previous"), scope: "global", run: () => stepPageComment(-1), global: true },
  { id: "comment/review", binding: "", label: msg("command-comment-review"), scope: "global", run: openCommentReviewForFocusedPage, global: true },
  { id: "comment/review-graph", binding: "", label: msg("command-comment-review-graph"), scope: "global", run: () => openCommentReviewInSidebar("graph"), global: true },
  // Toggle the WebKit Web Inspector for theme/CSS debugging (GH #31). The usual
  // Ctrl+Shift+I / F12 / Ctrl+Shift+C are all swallowed by WebKitGTK itself (its
  // built-in inspector keys, handled in the web process below where the app can
  // intercept), so they never reach this dispatcher. Ctrl+Shift+J — Chrome's other
  // devtools shortcut (console) — is NOT grabbed by WebKit, so it works here. A
  // mod-chord, so it fires even while editing; remap it in Settings if you like.
  { id: "ui/toggle-devtools", binding: "mod+shift+j", label: msg("command-ui-toggle-devtools"), scope: "global", run: openDevtools, global: true },
  { id: "ui/toggle-custom-css", binding: "", label: msg("command-ui-toggle-custom-css"), scope: "global", run: () => setCustomCssDisabled(!customCssDisabled()), global: true },
  { id: "ui/toggle-embed-breadcrumbs", binding: "", label: msg("command-ui-toggle-embed-breadcrumbs"), scope: "global", run: () => setKnob(KNOBS.find(knob => knob.id === "embed-breadcrumbs")!, styleKnobValues()["embed-breadcrumbs"] !== true), global: true },
  // "Changed since you last looked" (ADR 0079): offered only once a git read answered for this graph.
  { id: "seen/mark-page", binding: "", label: msg("command-seen-mark-page"), scope: "global", available: () => { ensureSeenAvailability(); return seenAvailable() === true && seenRoutedPage() !== null; }, run: () => { const name = seenRoutedPage(); if (name) void markPageSeenNow(name); } },
  { id: "seen/next-change", binding: "", label: msg("command-seen-next-change"), scope: "global", available: () => seenStepAvailable(seenRoutedPage()), run: () => stepSeenChange(seenRoutedPage(), 1) },
  { id: "seen/previous-change", binding: "", label: msg("command-seen-previous-change"), scope: "global", available: () => seenStepAvailable(seenRoutedPage()), run: () => stepSeenChange(seenRoutedPage(), -1) },
  { id: "seen/mark-graph", binding: "", label: msg("command-seen-mark-graph"), scope: "global", available: () => { ensureSeenAvailability(); return seenAvailable() === true; }, run: () => void markGraphSeenNow() },
  { id: "go/journals", binding: "g j", label: msg("command-go-journals"), scope: "global", run: () => open({ kind: "journals" }) },
  { id: "go/all-graphs", binding: "g shift+g", label: msg("command-go-all-graphs"), scope: "global", run: () => open({ kind: "all-graphs" }) },
  { id: "go/home", binding: "g h", label: msg("command-go-home"), scope: "global", run: goHome },
  { id: "go/journal-next", binding: "g n", label: msg("command-go-journal-next"), scope: "global", run: () => goAdjacentJournal(1) },
  { id: "go/journal-prev", binding: "g p", label: msg("command-go-journal-prev"), scope: "global", run: () => goAdjacentJournal(-1) },
  { id: "go/keyboard-shortcuts", binding: "g s", label: msg("command-go-keyboard-shortcuts"), scope: "global", run: () => openSettings("shortcuts") },
  // Browser-style history nav (per-tab back/forward). Special-cased in the
  // dispatcher so they fire even while editing a block; remappable like any other.
  { id: "go/backward", binding: "alt+left", alias: isMac ? "mod+[" : "", label: msg("command-go-backward"), scope: "global", run: () => currentRouter().goBack(), global: true },
  { id: "go/forward", binding: "alt+right", alias: isMac ? "mod+]" : "", label: msg("command-go-forward"), scope: "global", run: () => currentRouter().goForward(), global: true },
  // mod+w is a mod-chord, so it clears the while-editing guard and reaches the
  // generic dispatch loop below — closes the active tab even mid-edit (like a
  // browser). The last tab can't be closed, so this never quits the app.
  { id: "tab/close", binding: "mod+w", label: msg("command-tab-close"), scope: "global", run: () => currentRouter().closeActiveTab(), global: true },
  // Reopen the most-recently-closed tab (browser-style). mod-chord ⇒ fires even
  // mid-edit, like mod+w.
  { id: "tab/reopen-closed", binding: "mod+shift+t", label: msg("command-tab-reopen-closed"), scope: "global", run: () => currentRouter().reopenClosedTab(), global: true },
  // Browser-style tab cycling (Ctrl+PgDn / Ctrl+PgUp on Linux/Windows; Cmd on
  // macOS). mod-chords, so they fire mid-edit; remappable like everything here.
  { id: "tab/next", binding: "mod+pagedown", label: msg("command-tab-next"), scope: "global", run: () => currentRouter().activateNextTab(), global: true },
  { id: "tab/previous", binding: "mod+pageup", label: msg("command-tab-previous"), scope: "global", run: () => currentRouter().activatePrevTab(), global: true },
  // mod+1..9 belong to pane focus. Leave these browser-style slots bindable.
  ...Array.from({ length: 9 }, (_, i): CommandDef => ({
    id: `tab/activate-${i + 1}`,
    paletteHidden: true,
    binding: "",
    label: i === 8 ? msg("command-tab-activate-last") : msg("command-tab-activate-n", { index: i + 1 }),
    scope: "global",
    global: true,
    run: () => {
      const router = currentRouter();
      const tabs = router.tabs();
      const tab = tabs[i === 8 ? tabs.length - 1 : i];
      if (tab) router.setActiveTab(tab.id);
    },
  })),
  { id: "pane/split-right", binding: "mod+alt+\\", label: msg("command-pane-split-right"), scope: "global", run: () => void splitPane(focusedPaneId(), "row"), global: true },
  { id: "pane/split-down", binding: "mod+alt+shift+\\", label: msg("command-pane-split-down"), scope: "global", run: () => void splitPane(focusedPaneId(), "col"), global: true },
  { id: "pane/close", binding: "", label: msg("command-pane-close"), scope: "global", run: () => void closePane(focusedPaneId()), global: true },
  { id: "pane/toggle-maximize", binding: "mod+alt+m", label: msg("command-pane-toggle-maximize"), scope: "global", run: () => { togglePaneMaximize(); }, global: true },
  { id: "window/open-in-new-window", binding: "", label: msg("command-window-open-in-new-window"), scope: "global", available: () => workspaceWindowsSupported(), run: () => { if (workspaceWindowsSupported()) openWorkspaceWindow({ snapshot: currentRouter().duplicateActiveSnapshot() }); }, global: true },
  { id: "sidebar/grow-width", paletteHidden: true, binding: "", label: msg("command-sidebar-grow-width"), scope: "global", run: () => adjustSidebarWidth("left", true), global: true },
  { id: "sidebar/shrink-width", paletteHidden: true, binding: "", label: msg("command-sidebar-shrink-width"), scope: "global", run: () => adjustSidebarWidth("left", false), global: true },
  { id: "right-sidebar/grow-width", paletteHidden: true, binding: "", label: msg("command-right-sidebar-grow-width"), scope: "global", run: () => adjustSidebarWidth("right", true), global: true },
  { id: "right-sidebar/shrink-width", paletteHidden: true, binding: "", label: msg("command-right-sidebar-shrink-width"), scope: "global", run: () => adjustSidebarWidth("right", false), global: true },
  { id: "go/search-tab", binding: "", label: msg("command-go-search-tab"), scope: "global", run: () => { closeSwitcher(); open(makeQueryRoute(""), "tab"); }, global: true },
  { id: "pane/grow-width", paletteHidden: true, binding: "", label: msg("command-pane-grow-width"), scope: "global", run: () => { adjustPaneSize(focusedPaneId(), "width", true); }, global: true },
  { id: "pane/shrink-width", paletteHidden: true, binding: "", label: msg("command-pane-shrink-width"), scope: "global", run: () => { adjustPaneSize(focusedPaneId(), "width", false); }, global: true },
  { id: "pane/grow-height", paletteHidden: true, binding: "", label: msg("command-pane-grow-height"), scope: "global", run: () => { adjustPaneSize(focusedPaneId(), "height", true); }, global: true },
  { id: "pane/shrink-height", paletteHidden: true, binding: "", label: msg("command-pane-shrink-height"), scope: "global", run: () => { adjustPaneSize(focusedPaneId(), "height", false); }, global: true },
  // Palette-discoverable entry into pane-select (it's otherwise only reachable
  // via Esc-with-nothing-open, which users won't guess — Martin didn't).
  { id: "pane/select-mode", binding: "", label: msg("command-pane-select-mode"), scope: "global", run: enterPaneSelectFromFocus, global: true },
  ...Array.from({ length: 9 }, (_, i): CommandDef => ({
    id: `pane/focus-${i + 1}`,
    paletteHidden: true,
    binding: `mod+${i + 1}`,
    label: msg("command-pane-focus-n", { index: i + 1 }),
    scope: "global",
    run: () => focusPaneByNumber(i + 1),
    global: true,
  })),
  { id: "pane/focus-left", binding: "mod+alt+left", label: msg("command-pane-focus-left"), scope: "global", run: () => focusPaneInDirection("left"), global: true },
  { id: "pane/focus-right", binding: "mod+alt+right", label: msg("command-pane-focus-right"), scope: "global", run: () => focusPaneInDirection("right"), global: true },
  { id: "pane/focus-up", binding: "mod+alt+up", label: msg("command-pane-focus-up"), scope: "global", run: () => focusPaneInDirection("up"), global: true },
  { id: "pane/focus-down", binding: "mod+alt+down", label: msg("command-pane-focus-down"), scope: "global", run: () => focusPaneInDirection("down"), global: true },
  { id: "pane/move-tab-left", binding: "mod+alt+shift+left", label: msg("command-pane-move-tab-left"), scope: "global", run: () => moveActiveTab("left"), global: true },
  { id: "pane/move-tab-right", binding: "mod+alt+shift+right", label: msg("command-pane-move-tab-right"), scope: "global", run: () => moveActiveTab("right"), global: true },
  { id: "pane/move-tab-up", binding: "mod+alt+shift+up", label: msg("command-pane-move-tab-up"), scope: "global", run: () => moveActiveTab("up"), global: true },
  { id: "pane/move-tab-down", binding: "mod+alt+shift+down", label: msg("command-pane-move-tab-down"), scope: "global", run: () => moveActiveTab("down"), global: true },
  { id: "ui/toggle-theme", binding: "t t", label: msg("command-ui-toggle-theme"), scope: "global", run: toggleTheme },
  { id: "ui/reset-zoom", binding: "", label: msg("command-ui-reset-zoom"), scope: "global", run: zoomReset, global: true },
  // GH #797: the native webview reload (Ctrl/Cmd+R, F5) is consumed in the app
  // (see isWebviewReloadChord), so a stray key never reloads Tine.
  // This is the explicit way to reload, unbound; bind it here to get a reload key.
  { id: "ui/reload-window", binding: "", label: msg("command-ui-reload-window"), scope: "global", available: () => activeWindowId() === MAIN_WINDOW_ID, run: () => window.location.reload(), global: true },
  { id: "ui/toggle-brackets", binding: "mod+c mod+b", label: msg("command-ui-toggle-brackets"), scope: "global", run: () => changeShowBrackets(!showBrackets()), global: true },
  { id: "ui/toggle-left-sidebar", binding: "t l", label: msg("command-ui-toggle-left-sidebar"), scope: "global", run: toggleSidebar },
  { id: "ui/toggle-right-sidebar", binding: "t r", label: msg("command-ui-toggle-right-sidebar"), scope: "global", run: toggleRightSidebar },
  { id: "ui/open-settings", binding: "t s", alias: "mod+,", label: msg("command-ui-open-settings"), scope: "global", run: openSettings },
  { id: "appearance/edit-custom-css", binding: "", label: msg("command-appearance-edit-custom-css"), scope: "global", run: () => void openCssEditor(false) },
  { id: "appearance/open-custom-css-default-app", binding: "", label: msg("command-appearance-open-custom-css-default-app"), scope: "global", available: () => !isMobilePlatform, run: () => { if (!isMobilePlatform) void openCssInDefaultApp(false); } },
  { id: "appearance/edit-global-css", binding: "", label: msg("command-appearance-edit-global-css"), scope: "global", run: () => void openCssEditor(true) },
  { id: "appearance/open-global-css-default-app", binding: "", label: msg("command-appearance-open-global-css-default-app"), scope: "global", available: () => !isMobilePlatform, run: () => { if (!isMobilePlatform) void openCssInDefaultApp(true); } },
  { id: "graph/export-html", binding: "", label: msg("command-graph-export-html"), scope: "global", run: () => openSettings("graph") },
  {
    id: "page/export-pdf",
    binding: "",
    label: msg("command-page-export-pdf"),
    scope: "global",
    run: () => {
      const r = currentRouter().route();
      if (r.kind === "page") openPdfExport(r.name);
      else pushToast(msg("commands-open-a-page-first-to-export-it"), "warn");
    },
  },
  { id: "ui/toggle-wide-mode", binding: "t w", label: msg("command-ui-toggle-wide-mode"), scope: "global", run: toggleWideMode },
  { id: "ui/toggle-document-mode", binding: "t d", label: msg("command-ui-toggle-document-mode"), scope: "global", run: toggleDocumentMode },
  // GH #845: the comment margin, a view state like wide and document mode (OG binds no "t m").
  { id: "ui/toggle-comment-margin", binding: "t m", label: msg("command-ui-toggle-comment-margin"), scope: "global", run: toggleCommentMargin },
  { id: "ui/toggle-author-marks", binding: "", label: msg("command-ui-toggle-author-marks"), scope: "global", run: toggleAuthorMarks },
  { id: "ui/toggle-focus-mode", binding: "t f", label: msg("command-ui-toggle-focus-mode"), scope: "global", run: toggleFocusMode },
  { id: "ui/toggle-dim-blocks", binding: "t b", label: msg("command-ui-toggle-dim-blocks"), scope: "global", run: toggleDimInactiveBlocks },
  // Web KeyboardEvent reports Shift+/ as key "?", so the binding must use the
  // shifted character. OG stores "shift+/" and rewrites it for display; Tine
  // matches eventToChord's actual output instead.
  { id: "ui/toggle-help", binding: "shift+?", label: msg("command-ui-toggle-help"), scope: "global", run: toggleHelpPopup },
  // Saved-workspace management belongs to the main window; secondary workspace
  // windows have no switcher or saved-layout registry controls.
  { id: "workspace/new", binding: "", label: msg("command-workspace-new"), scope: "global", hidden: () => !showWorkspaces(), available: () => activeWindowId() === MAIN_WINDOW_ID, run: openWorkspaceCreation },
  // Carry the Settings-configured number of days.
  { id: "task/carry-n", binding: "", label: msg("command-task-carry-n"), scope: "global", run: () => void carryDaysBack(carryDays()) },
  { id: "editor/undo", binding: "mod+z", label: msg("command-editor-undo"), scope: "global", run: undo, global: true },
  // Logseq binds redo to mod+shift+z and mod+y (GH #491, #1044). The first is the binding Settings shows and
  // remaps; the second rides along as an alias, so the shortcuts list keeps one Redo row: Ctrl+Y on Windows
  // and Linux, Cmd+Y on macOS (physical Ctrl+Y there stays the system's Emacs-style yank in every text field).
  { id: "editor/redo", binding: "mod+shift+z", alias: isMac ? "mod+y" : "ctrl+y", label: msg("command-editor-redo"), scope: "global", run: redo, global: true },
  // Palette-only, matching OG's empty binding and mode report at
  // `src/main/frontend/modules/shortcut/config.cljs:355-356` and
  // `src/main/frontend/modules/editor/undo_redo.cljs:232-237`
  // (OG commit 6e7afa8eb).
  {
    id: "editor/toggle-undo-redo-mode",
    binding: "",
    label: msg("command-editor-toggle-undo-redo-mode"),
    scope: "global",
    run: () => pushToast(msg("commands-undo-redo-mode", { mode: toggleUndoRedoMode() })),
  },
  // Block commands (R2 B1). OG binds none of these, so none has a default key;
  // each acts on the block selection, else on the block being edited.
  { id: "select/copy-block-ref", binding: "", label: msg("command-select-copy-block-ref"), scope: "global", run: () => { copyTargetBlockRefs(); }, global: true },
  { id: "editor/duplicate-block", binding: "", label: msg("command-editor-duplicate-block"), scope: "global", run: () => void duplicateTargetBlocks(), global: true },
  { id: "editor/duplicate-block-above", binding: "", label: msg("command-editor-duplicate-block-above"), scope: "global", run: () => void duplicateTargetBlocks("above"), global: true },
  { id: "editor/insert-child-block", binding: "", label: msg("command-editor-insert-child-block"), scope: "global", run: () => { insertChildIntoTarget(); }, global: true },
  // GH #764 (D-20261101-L5): palette and keymap only, no default key. Acts on a block selection.
  { id: "editor/merge-selected-blocks", binding: "", label: msg("command-editor-merge-selected-blocks"), scope: "global", run: () => { mergeSelectedBlocks(); }, global: true },
  // GH #918: the block context menu's Remove author. Always listed; with no authored block it says so.
  { id: "editor/remove-author", binding: "", label: msg("command-editor-remove-author"), scope: "global", run: () => removeAuthor(), global: true },
  { id: "favorites/write-to-config", binding: "", label: msg("command-favorites-write-to-config"), scope: "global", run: () => void writeFavoritesToConfig(), available: favoritesPageShown, global: true },
  { id: "editor/select-embedding-block", binding: "", label: msg("command-editor-select-embedding-block"), scope: "global", run: () => { dispatchFocusedEditorCommand("editor/select-embedding-block"); }, global: true },
  { id: "editor/collapse-children", binding: "", label: msg("command-editor-collapse-children"), scope: "global", run: () => { setTargetChildrenCollapsed(true); }, global: true },
  { id: "editor/expand-children", binding: "", label: msg("command-editor-expand-children"), scope: "global", run: () => { setTargetChildrenCollapsed(false); }, global: true },
  // GH #794: Set depth 0 to 9 on the block(s) in play. No default chords: Mod+digit is pane focus.
  ...Array.from({ length: 10 }, (_, depth): CommandDef => ({
    id: `editor/set-depth-${depth}`,
    binding: "",
    label: msg("command-editor-set-depth-n", { depth }),
    scope: "global",
    run: () => { runSetDepth(depth); },
    global: true,
  })),
  // GH #799 (OG `:editor/zoom-in` / `:editor/zoom-out`, config.cljs:349-353). Unbound:
  // OG's non-Mac chords alt+right / alt+left are Tine's Forward / Back, and its Mac
  // mod+, is Settings. Both go through the router's one zoom path (zoomCommands.ts).
  { id: "editor/zoom-in", binding: "", label: msg("command-editor-zoom-in"), scope: "global", run: () => { zoomInOnTarget(); }, global: true },
  { id: "editor/zoom-out", binding: "", label: msg("command-editor-zoom-out"), scope: "global", run: () => { zoomOutOneLevel(); }, global: true },
  { id: "editor/toggle-open-blocks", binding: "t o", label: msg("command-editor-toggle-open-blocks"), scope: "global", run: toggleCurrentPageCollapsed },
  { id: "editor/collapse-all", binding: "", label: msg("command-editor-collapse-all"), scope: "global", run: () => setCurrentPageCollapsed(true), global: true },
  { id: "editor/expand-all", binding: "", label: msg("command-editor-expand-all"), scope: "global", run: () => setCurrentPageCollapsed(false), global: true },
  // GH #448: the clipboard's URL or block ref becomes a link around the selection.
  {
    id: "editor/paste-as-link",
    binding: "",
    label: msg("command-editor-paste-as-link"),
    scope: "global",
    run: () => { if (!dispatchFocusedEditorCommand("editor/paste-as-link")) pushToast(msg("commands-select-text-in-a-block-then-use"), "warn"); },
    global: true,
  },
  // Editor commands (resolved in Block.tsx / selection handler).
  { id: "editor/indent", binding: "tab", label: msg("command-editor-indent"), scope: "editor" },
  { id: "editor/outdent", binding: "shift+tab", label: msg("command-editor-outdent"), scope: "editor" },
  // OG's non-Mac default (alt+shift+arrow). Super+arrow (the old "meta+up"
  // binding) is grabbed by most Linux compositors for window tiling, so it never
  // reached the app.
  { id: "editor/move-block-up", binding: "alt+shift+up", label: msg("command-editor-move-block-up"), scope: "editor" },
  { id: "editor/move-block-down", binding: "alt+shift+down", label: msg("command-editor-move-block-down"), scope: "editor" },
  { id: "editor/collapse", binding: "mod+up", label: msg("command-editor-collapse"), scope: "editor" },
  { id: "editor/expand", binding: "mod+down", label: msg("command-editor-expand"), scope: "editor" },
  { id: "editor/select-block-up", binding: "shift+up", label: msg("command-editor-select-block-up"), scope: "editor" },
  { id: "editor/select-block-down", binding: "shift+down", label: msg("command-editor-select-block-down"), scope: "editor" },
  // Ctrl/Cmd+A ladder (GH #262): first press selects the block's text natively,
  // then the block's subtree, then each ancestor's subtree, then the outline.
  { id: "editor/select-all", binding: "mod+a", label: msg("command-editor-select-all"), scope: "editor" },
  // GH #818: a new block at this block's level after its whole subtree. Alt+Enter is free in
  // OG and in Tine's block editors (sheet cells keep their own Alt+Enter, "add a child").
  { id: "editor/new-sibling-after-subtree", binding: "alt+enter", label: msg("command-editor-new-sibling-after-subtree"), scope: "editor" },
  { id: "editor/cycle-todo", binding: "mod+enter", label: msg("command-editor-cycle-todo"), scope: "editor" },
  // Quick-capture mini-window only: file the capture to today's journal. Acts
  // only when CaptureCtx is present (Block.tsx); a no-op in the main app. Default
  // mod+shift+enter avoids mod+enter (cycle-todo) and shift+enter (soft newline).
  { id: "editor/quick-capture-file", binding: "mod+shift+enter", label: msg("command-editor-quick-capture-file"), scope: "editor" },
  // Inline formatting toggles.
  { id: "editor/bold", binding: "mod+b", label: msg("command-editor-bold"), scope: "editor" },
  { id: "editor/italics", binding: "mod+i", label: msg("command-editor-italics"), scope: "editor" },
  { id: "editor/strike-through", binding: "mod+shift+s", label: msg("command-editor-strike-through"), scope: "editor" },
  { id: "editor/highlight", binding: "mod+shift+h", label: msg("command-editor-highlight"), scope: "editor" },
  { id: "editor/insert-link", binding: "mod+l", label: msg("command-editor-insert-link"), scope: "editor" },
  { id: "editor/insert-youtube-timestamp", binding: "mod+shift+y", label: msg("command-editor-insert-youtube-timestamp"), scope: "editor" },
  // Margin dialogue (vision §3.7): a child comment quoting the selected text.
  // Consumed in the editor, so it never reaches the webview's reload.
  { id: "editor/comment", binding: "mod+r", label: msg("command-editor-comment"), scope: "editor" },
  // GH #279: the embed counterpart of builtin Mod+C (copy block ref) — with a
  // text selection the handler declines so the platform's ordinary copy runs.
  { id: "editor/copy-embed", binding: "mod+shift+c", label: msg("command-editor-copy-embed"), scope: "editor" },
  // Clear block and the Emacs-style cursor/kill motions, with OG's chords (config.cljs). On macOS
  // Option+letter types a symbol (¬, ∑, ∂ …) and Control+K already kills to the
  // line's end, so the Mac keys are OG's Control chords or none (GH #1040).
  { id: "editor/clear-block", binding: isMac ? "ctrl+l" : "alt+l", label: msg("command-editor-clear-block"), scope: "editor" },
  { id: "editor/kill-line-before", binding: isMac ? "ctrl+u" : "alt+u", label: msg("command-editor-kill-line-before"), scope: "editor" },
  { id: "editor/kill-line-after", binding: isMac ? "" : "alt+k", label: msg("command-editor-kill-line-after"), scope: "editor" },
  { id: "editor/backward-word", binding: isMac ? "ctrl+shift+b" : "alt+b", label: msg("command-editor-backward-word"), scope: "editor" },
  { id: "editor/forward-word", binding: isMac ? "ctrl+shift+f" : "alt+f", label: msg("command-editor-forward-word"), scope: "editor" },
  { id: "editor/backward-kill-word", binding: isMac ? "" : "alt+w", label: msg("command-editor-backward-kill-word"), scope: "editor" },
  { id: "editor/forward-kill-word", binding: isMac ? "ctrl+w" : "alt+d", label: msg("command-editor-forward-kill-word"), scope: "editor" },
];

export interface BuiltinKeyDef {
  id: string;
  scope: ShortcutScope;
  binding: string;
  label: Msg;
  details?: Msg;
}

// Hardcoded keys that are intentionally not remappable. Keep this next to
// COMMANDS so shortcut behavior and shortcut documentation drift together.
export const BUILTIN_KEYS: BuiltinKeyDef[] = [
  {
    id: "builtin/global/escape",
    scope: "global",
    binding: "esc",
    label: msg("command-builtin-global-escape"),
    details: msg("commands-closes-search-settings-first-outside-overlays"),
  },
  {
    id: "builtin/editor/enter",
    scope: "editor",
    binding: "enter",
    label: msg("command-builtin-editor-enter"),
    details: msg("commands-normally-splits-the-current-block-continues-an"),
  },
  {
    id: "builtin/editor/soft-newline",
    scope: "editor",
    binding: "shift+enter",
    label: msg("command-builtin-editor-soft-newline"),
  },
  {
    id: "builtin/editor/escape",
    scope: "editor",
    binding: "esc",
    label: msg("command-builtin-editor-escape"),
  },
  {
    id: "builtin/editor/backspace-start",
    scope: "editor",
    binding: "backspace",
    label: msg("command-builtin-editor-backspace-start"),
    details: msg("commands-at-the-start-of-a-block-merges"),
  },
  {
    id: "builtin/editor/arrow-cross-block",
    scope: "editor",
    binding: "up / down / ctrl+p / ctrl+n",
    label: msg("command-builtin-editor-arrow-cross-block"),
    details: msg("commands-from-the-first-or-last-visual-row"),
  },
  {
    id: "builtin/editor/copy-block-ref",
    scope: "editor",
    binding: "mod+c",
    label: msg("command-builtin-editor-copy-block-ref"),
  },
  // GH #857 / #513 / #81. macOS reads plain text explicitly; other desktop
  // platforms use the native paste event with the shared one-shot latch.
  {
    id: "builtin/editor/paste-plain",
    scope: "editor",
    binding: isMac ? "mod+shift+v / alt+mod+shift+v" : "mod+shift+v",
    label: msg("command-builtin-editor-paste-plain"),
    details: msg("commands-inserts-the-clipboard-s-plain-text-as-typed"),
  },
  {
    id: "builtin/editor/ac-nav",
    scope: "editor",
    binding: "up / down / ctrl+p / ctrl+n",
    label: msg("command-builtin-editor-ac-nav"),
  },
  {
    id: "builtin/editor/ac-accept",
    scope: "editor",
    binding: "enter / tab / shift+tab",
    label: msg("command-builtin-editor-ac-accept"),
  },
  {
    id: "builtin/editor/ac-close",
    scope: "editor",
    binding: "esc",
    label: msg("command-builtin-editor-ac-close"),
  },
  {
    id: "builtin/select/escape",
    scope: "select",
    binding: "esc",
    label: msg("command-builtin-select-escape"),
  },
  {
    id: "builtin/select/move",
    scope: "select",
    binding: "up / down / ctrl+p / ctrl+n",
    label: msg("command-builtin-select-move"),
  },
  {
    id: "builtin/select/extend",
    scope: "select",
    binding: "shift+up / shift+down",
    label: msg("command-builtin-select-extend"),
  },
  {
    id: "builtin/select/delete",
    scope: "select",
    binding: "backspace / delete",
    label: msg("command-builtin-select-delete"),
  },
  {
    id: "builtin/select/copy",
    scope: "select",
    binding: "mod+c",
    label: msg("command-builtin-select-copy"),
  },
  {
    id: "builtin/select/cut",
    scope: "select",
    binding: "mod+x",
    label: msg("command-builtin-select-cut"),
  },
  {
    id: "builtin/select/edit",
    scope: "select",
    binding: "enter",
    label: msg("command-builtin-select-edit"),
  },
  {
    id: "builtin/sheet/select-cell",
    scope: "select",
    binding: "click",
    label: msg("command-builtin-sheet-select-cell"),
    details: msg("commands-double-click-enter-or-f2-edits-the-selected"),
  },
  {
    id: "builtin/sheet/move",
    scope: "select",
    binding: "arrow keys",
    label: msg("command-builtin-sheet-move"),
    details: msg("commands-esc-leaves-a-sheet-typing-replaces-the"),
  },
  {
    id: "builtin/sheet/range",
    scope: "select",
    binding: "drag / shift+click / shift+arrows",
    label: msg("command-builtin-sheet-range"),
  },
  {
    id: "builtin/sheet/copy-cut",
    scope: "select",
    binding: "mod+c / mod+x / paste",
    label: msg("command-builtin-sheet-copy-cut"),
  },
  {
    id: "builtin/sheet/fill",
    scope: "select",
    binding: "mod+d / mod+r",
    label: msg("command-builtin-sheet-fill"),
  },
];

function shortcutScope(c: CommandDef): ShortcutScope {
  if (c.scope === "editor") return "editor";
  if (!c.global && c.binding.trim()) return "select";
  return "global";
}

function pluginCommandDefs(): CommandDef[] {
  return pluginManager.commands().map(({ pluginId, contribution }) => ({
    id: `plugin:${pluginId}:${contribution.id}`,
    binding: contribution.defaultBinding ?? "",
    label: msg("command-plugin", { title: contribution.title }),
    scope: "global",
    global: true,
    run: () => {
      void pluginManager
        .invokeCommand(pluginId, contribution.id, pluginFocusedBlock())
        .catch((error) => pushToast(msg("commands-plugin-command-failed", { error: String(error) }), "error"));
    },
  }));
}

let overridesApplied: Record<string, ShortcutBinding> = {};

/** Runnable global commands for the command palette / Ctrl-K Commands group:
 *  every global command with a run handler, with its effective binding. The
 *  switcher itself is excluded (no point launching the launcher). */
export function paletteCommands(
  focusedPluginBlock: OwnedPluginBlockSnapshot | null = pluginFocusedBlock() ?? null
): { id: string; label: string; english: string; binding: string; run: () => void }[] {
  const builtIn = COMMANDS.filter((c) => c.scope === "global" && c.run && !c.paletteHidden && !c.hidden?.() && c.id !== "go/search" && (!c.available || c.available()))
    .map((c) => ({
      id: c.id,
      label: render(c.label),
      english: renderEnglish(c.label),
      binding: bindingAlternatives(overridesApplied[c.id] ?? c.binding).join(", "),
      run: c.run!,
    }));
  const plugins = pluginManager.commands().map(({ pluginId, contribution }) => ({
    id: `plugin:${pluginId}:${contribution.id}`,
    label: contribution.title,
    english: contribution.title,
    binding: bindingAlternatives(overridesApplied[`plugin:${pluginId}:${contribution.id}`] ?? contribution.defaultBinding ?? "").join(", "),
    run: () => {
      void pluginManager
        .invokeCommand(pluginId, contribution.id, focusedPluginBlock ?? undefined)
        .catch((error) => pushToast(msg("commands-plugin-command-failed", { error: String(error) }), "error"));
    },
  }));
  return [...builtIn, ...plugins];
}

export function runGlobalCommand(id: string): boolean {
  const cmd = COMMANDS.find((c) => c.id === id && c.scope === "global" && c.run);
  if (!cmd?.run || cmd.hidden?.()) return false;
  cmd.run();
  return true;
}

/** Built-in command defaults (id + label + default binding) for the Settings
 *  remap UI, which computes the effective binding reactively from these plus
 *  config.edn and the user's local overrides. Call from a reactive consumer:
 *  `label` is in the active UI language, `english` is for search. */
export function commandDefaults(): { id: string; label: string; english: string; binding: string; alias?: string; scope: ShortcutScope }[] {
  return [...COMMANDS, ...pluginCommandDefs()].filter(c => !c.hidden?.()).map((c) => ({ id: c.id, label: render(c.label), english: renderEnglish(c.label), binding: c.binding, alias: c.alias, scope: shortcutScope(c) }));
}

function focusedGridSurface(gridId: string): string | null {
  const paneId = focusedPaneId(), expected = paneSurface(paneId);
  if (typeof document === "undefined") return expected;
  const esc = (value: string) =>
    typeof CSS !== "undefined" && CSS.escape ? CSS.escape(value) : value.replace(/["\\]/g, "\\$&");
  const pane = queryAllWindows<HTMLElement>(`[data-pane-id="${esc(paneId)}"]`);
  if (!pane) return expected;
  const surfaces = new Set(
    [...pane.querySelectorAll<HTMLElement>(`[data-sheet-grid-id="${esc(gridId)}"][data-sheet-surface-id]`)]
      .map((grid) => grid.dataset.sheetSurfaceId)
      .filter((surface): surface is string => !!surface)
  );
  return surfaces.size === 1 ? [...surfaces][0] : null;
}

export interface Command {
  id: string;
  binding: string;
  run: () => void;
  global?: boolean;
}

/** Install the global shortcut handler, merging config overrides over defaults.
 *  Returns a disposer. */
export function installKeybindings(overrides: Record<string, ShortcutBinding> = {}): () => void {
  overridesApplied = overrides;
  const allCommands = [...COMMANDS, ...pluginCommandDefs()];
  const knownIds = new Set(allCommands.map((command) => command.id));
  if (Object.keys(overrides).some((id) => !knownIds.has(id))) {
    // Keep user-authored config values out of console sinks (I-5). The original
    // entries remain in config.edn/device overrides for inspection and repair.
    console.warn("[shortcuts] Ignoring unknown command ids; check shortcut configuration.");
  }
  const commands = installBindings(allCommands, overrides);
  type MouseHistoryDirection = "back" | "forward";
  // The native build says who owns side-button presses (native_mouse_history.rs); a user agent can be changed (#948).
  const mouseHistorySource = (globalThis as { __TINE_MOUSE_HISTORY__?: string }).__TINE_MOUSE_HISTORY__;
  const nativeMainHistory = "__TAURI_INTERNALS__" in window && (mouseHistorySource === "gtk" || mouseHistorySource === "webview2");
  const webview2MouseHistory = nativeMainHistory && mouseHistorySource === "webview2";
  let mainMouse: ReturnType<typeof installMouseHistory> | undefined;
  const navigateMouseHistory = (direction: MouseHistoryDirection) => {
    if (direction === "back") currentRouter().goBack();
    else currentRouter().goForward();
  };
  let disposed = false;
  const uninstallPlainPasteMenu = installPlainPasteMenu();
  let unlistenNativeMouseHistory = () => {};
  if ("__TAURI_INTERNALS__" in window) {
    void Promise.all([import("@tauri-apps/api/event"), import("@tauri-apps/api/window")]).then(
      async ([{ listen }, { getCurrentWindow }]) => {
        const target = getCurrentWindow().label;
        const unlisten = await listen<{ direction: MouseHistoryDirection; target: string }>(
          "history-navigate",
          (e) => {
            if (!nativeMainHistory || e.payload?.target !== target) return;
            if ((e.payload.direction === "back" || e.payload.direction === "forward") && mainMouse?.acceptNative(e.payload.direction) !== false) {
              navigateMouseHistory(e.payload.direction);
            }
          },
        );
        if (disposed) unlisten();
        else unlistenNativeMouseHistory = unlisten;
      },
    );
  }

  // One set of listeners per Tine window (OG-MULTIWINDOW P1): a shortcut typed
  // in a workspace window reaches the same handler, and its window's listeners
  // go away with it. The dispatcher's are registered first, so each window keeps develop's listener order.
  const uninstallDispatch = installDispatch(commands, overrides, { swallowHeldHandoffRepeat, openRenderedSelectionInEditor,
    dismissMobileDrawer, restoreDrawerFocus, handlePaneSelectKey, enterPaneSelectFromFocus, focusMode, exitFocusMode,
    handleCellSelectionKey, handleSheetPasteEvent, editSelectedBlock, editSelectedGridChild, focusedGridSurface,
    enterGridEdit, currentRouter });
  const uninstallWindows = onEachWindow((win, id) => {
    win.addEventListener("keyup", releaseHeldHandoffKey, true);
    win.addEventListener("blur", releaseHeldHandoffKey);
    // GTK consumes graph-webview presses before they can reach the DOM.
    // On Windows the native hook filters commands forwarded from WebView2.
    const gtkMainHistory = nativeMainHistory && !webview2MouseHistory && id === MAIN_WINDOW_ID;
    const historySource = gtkMainHistory ? "gtk" : webview2MouseHistory ? "webview2" : "dom";
    const disposeMouse = installMouseHistory(win, win.document, navigateMouseHistory, historySource);
    if (id === MAIN_WINDOW_ID) mainMouse = disposeMouse;
    return () => {
      win.removeEventListener("keyup", releaseHeldHandoffKey, true);
      win.removeEventListener("blur", releaseHeldHandoffKey);
      if (mainMouse === disposeMouse) mainMouse = undefined;
      disposeMouse();
    };
  });
  return () => {
    disposed = true;
    uninstallPlainPasteMenu();
    unlistenNativeMouseHistory();
    uninstallDispatch();
    uninstallWindows();
  };
}
