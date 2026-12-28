import { msg, type Msg } from "./i18n";
import { configUnreadableText, errorFamily } from "./errorFamily";
import { listenEvent, type BackupFailed, type JournalConflict, type ShortcutBinding } from "./interface/ipc.gen";
import { reportUiFailure, reportUnreadableFiles } from "./uiFailure";
import { graphTransitioning, graphConfig, graphMeta, bumpGraphEpoch } from "./graphSession";
import { pushToast } from "./toasts";
import { acquireAssetBlob } from "./assetCache";
import { isMobilePlatform, setFocusFullscreen } from "./nativeChrome";
// Small global UI state: theme, left sidebar, and the quick-switcher modal.
import { createEffect, createRoot, createSignal } from "solid-js";
import type { MovedDayNotes } from "./renameHelpers";
import type { PageKind, RenameRefusal } from "./types";
import { blockPositionRef, installSidebar, planningTarget, type ExportNode, type PageFollower, type renamePageOnDisk, type RenameTarget } from "./document";
import type { Span } from "./text/ast";
import { backend, isTauri } from "./interface";
import { pageIdentityKey } from "./pageIdentity";
import { captureBinding, clearOnBindingInvalidated, graphScopedSignal } from "./binding";
import { type Owner, bindingOwner, graphOwner, ownedWhen, readOwned, readOwnedResource } from "./owned";
import { fromFile as file, fromRow } from "./names";
import { scheduleSessionSave, parseBlockPos, type PageLocation, type PageTarget, mobileDrawerMode } from "./navigation/leaf";
import { beginConflictRefresh, conflictQueue, conflictRefreshCurrent, forgetArrivalNotice, setConflictInventory, trackArrivalNotice } from "./conflictQueue";
export { conflictQueue, settleArtifactConflict, syncConflicts, setSyncConflicts } from "./conflictQueue";
import { favoriteOfDeleted } from "./favorites";
import { changeGraphSetting, theme, setAppearancePreference } from "./prefs/state";
import { DONE_MARKERS } from "./markers";
import { QUERY_MACRO_NAMES, type FieldId } from "./text";
import { pref, setPref, type PrefValue } from "./prefs";

export { appearancePreference, theme, resolveTheme, applyTheme, setAppearancePreference, type ThemePreference } from "./prefs/state";
import { mainWindow, isHTMLElementNode } from "./windowRealm";

export { workflow, setWorkflow, applyTaskWorkflow, changeWorkflow } from "./taskWorkflow";

export function changeTimetrackingEnabled(enabled: boolean) {
  changeGraphSetting("enable_timetracking", enabled, (next) => backend().setTimetrackingEnabled(next), msg("toast-save-time-tracking-failed"));
}

export function showBrackets(): boolean {
  return graphConfig().show_brackets;
}

export function changeShowBrackets(on: boolean) {
  changeGraphSetting("show_brackets", on, (next) => backend().setShowBrackets(next), msg("toast-save-brackets-failed"));
}

/** In document mode, should plain Enter retain the ordinary structural split?
 *  The default false follows OG's `:shortcut/doc-mode-enter-for-new-block?`
 *  switch (`src/main/frontend/state.cljs:714-717` at `6e7afa8eb`). */
export function docModeEnterForNewBlock(): boolean {
  return graphConfig().doc_mode_enter_for_new_block;
}

export function changeDocModeEnterForNewBlock(on: boolean) {
  changeGraphSetting("doc_mode_enter_for_new_block", on, (next) => backend().setDocModeEnterForNewBlock(next), msg("toast-save-document-enter-failed"));
}

export function changeLogicalOutdenting(on: boolean) {
  changeGraphSetting("logical_outdenting", on, (next) => backend().setLogicalOutdenting(next), msg("toast-save-outdenting-failed"));
}

// --- appearance: accent color, wide mode, document mode (all persisted) ---
export const [accentColor, setAccentColor] = createSignal(pref("accent"));
/** Apply (or clear) the accent color as the link/highlight CSS variables. */
export function applyAccent() {
  const c = accentColor();
  const root = document.documentElement;
  if (c) {
    root.style.setProperty("--accent", c);
    root.style.setProperty("--link-color", c);
  } else {
    root.style.removeProperty("--accent");
    root.style.removeProperty("--link-color");
  }
}
export function changeAccent(c: string | null) {
  setAccentColor(setPref("accent", c));
  applyAccent();
}

export const [wideMode, setWideMode] = createSignal(pref("wide"));
export const [documentMode, setDocumentMode] = createSignal(pref("documentMode"));
export function toggleWideMode() {
  setWideMode(setPref("wide", !wideMode()));
}
export function toggleDocumentMode() {
  setDocumentMode(setPref("documentMode", !documentMode()));
}

// --- typographic replacements (a "Differs from Logseq" opinion): render `->` as
// `→`, `--` as `–`, `---` as `—`, etc.
//   "render" = the file keeps the ASCII; the view and the CodeMirror editor draw
//              the glyphs, the editor showing the ASCII where the caret touches it
//              (the default; mirrors how \Delta→Δ works).
//   "type"   = rewrite the SOURCE as you type (the .md itself gets the glyphs);
//              the render pass is then off since the source already holds them.
//   "off"    = leave the ASCII everywhere, as in Logseq. Only non-default modes are
// stored; an absent key (also the old default "off", GH #583) reads as "render". ---
export type TypographyMode = PrefValue<"typography">;
export const [typographyMode, setTypographyModeSig] = createSignal(pref("typography"));
export function setTypographyMode(m: TypographyMode) {
  setTypographyModeSig(setPref("typography", m));
  bumpGraphEpoch(); // re-render open pages so the change is immediate
}

// --- editor auto-pairing (ON by default, OG parity, GH #291): typing `(`/`[`/
// `{`/`"`/backtick inserts the matching closer (caret between), wraps a selection,
// types-through a closer, and Backspace deletes an empty pair. The OG-style
// `[[`→`[[]]` page-ref pairing and `]` type-through stay on without it.
// Local editor pref: only an explicit opt-out is stored ("0"). ---
export const [autoPairing, setAutoPairingSig] = createSignal(pref("autoPairing"));
export function setAutoPairing(v: boolean) {
  setAutoPairingSig(setPref("autoPairing", v));
}

// --- first day of week (calendar + scheduled/deadline date pickers) ---
// Sourced from config.edn `:start-of-week` (Logseq's convention: 0=Monday …
// 6=Sunday, default 6=Sunday), so it round-trips with Logseq. The earlier
// Saturday-first bug was feeding that Monday-based index straight into JS
// getDay() (Sunday-based); convert with (L+1)%7. Changing it (Settings → all 7
// days) writes config.edn.
const LOGSEQ_TO_JS_DOW = (l: number): number => (l + 1) % 7;
/** First day of week as a JS getDay() index (0=Sunday … 6=Saturday). Reactive on
 *  graphMeta so the pickers re-render when it changes. */
export function firstDayOfWeek(): number {
  return LOGSEQ_TO_JS_DOW(graphConfig().start_of_week);
}
/** Persist a new first-day-of-week (Logseq index 0=Monday … 6=Sunday) to
 *  config.edn and update graphMeta optimistically so the calendar reflects it
 *  immediately; invalid indexes clamp to 0..6 and failed writes roll back with a toast. */
export function changeStartOfWeek(l: number) {
  const n = Math.min(6, Math.max(0, Math.floor(l)));
  changeGraphSetting("start_of_week", n, (next) => backend().setStartOfWeek(next), msg("toast-save-week-start-failed"));
}

/** Persist new-page format and update graphMeta optimistically. Existing files
 * keep their format; failed writes roll back with a toast. */
export function changePreferredFormat(fmt: "md" | "org") {
  changeGraphSetting("preferred_format", fmt, (next) => backend().setPreferredFormat(next), msg("toast-save-page-format-failed"));
}

export function journalMigrationSkipMessage(result: import("./interface/ipc.gen").MigrationResult): string | null {
  const count = result.skipped.length;
  if (!count) return null;
  // A graph read-only for an unreadable config.edn skips every file for that one reason.
  const why = (reason: string) => errorFamily(reason) === "config-unreadable" ? configUnreadableText(reason) : reason;
  return `${count} journal file${count === 1 ? "" : "s"} skipped during migration: ${result.skipped.map(({ file, reason }) => `${file} (${why(reason)})`).join("; ")}`;
}

// --- duplicate journal days (a date with >1 file, e.g. a date-stem file + a
// title-named one). The filename migration never clobbers, so these are left for
// the user to reconcile; we surface them rather than letting a day silently show
// twice in the feed. ---
export const [journalConflicts, setJournalConflicts] = createSignal<JournalConflict[]>([]);
// I-20: its reconcile actions take graph-relative paths; a switch empties it.
clearOnBindingInvalidated(() => setJournalConflicts([]));
/** Re-fetch the duplicate-journal-day list (Settings' fallback list and the
 *  in-page file rows). It no longer toasts: a duplicate day is a conflict-queue
 *  object, so it reaches the user through the badge, the overview and the day's
 *  own page like every other standing conflict (master 9dc54e4a7). */
export async function refreshJournalConflicts(): Promise<void> {
  const owner = bindingOwner();
  try {
    const result = await readOwned(owner, backend().listJournalConflicts());
    if (result.kind === "stale") return;
    setJournalConflicts(result.value);
  } catch (error) {
    // A failed listing must not read as "no duplicate days": say so, but only
    // for the graph that asked (a switch already emptied the list).
    if (owner()) pushToast(msg("ui-ui-could-not-check-for-duplicate-journal-days", { value1: String(error) }), "error");
  }
}

// --- the Concord conflict inventory (src/conflictQueue.ts): sync-tool conflict
// copies, marker-bearing pages, and the derived queue over both. The calm
// sidebar badge, the Conflicts route and the in-page resolver carry the standing
// inventory; like master, only a copy that ARRIVES mid-session is announced. ---
/** Fetch the backend's derived conflict inventory (never stored). With
 *  a Review action, toast for sync copies that newly arrived. A failed read
 *  keeps the last successful inventory and reports its failure. */
export async function refreshSyncConflicts(review?: (target: PageTarget) => void): Promise<void> {
  const owner = bindingOwner();
  const episode = beginConflictRefresh();
  try {
    const result = await readOwned(owner, backend().conflictInventory());
    if (result.kind === "stale" || !conflictRefreshCurrent(episode)) return;
    const previous = new Set(conflictQueue().map((conflict) => conflict.id));
    setConflictInventory(result.value);
    if (result.value.unreadable?.length) reportUnreadableFiles(result.value.unreadable);
    const arrived = result.value.queue.filter((c) => c.source === "sync-copy" && !previous.has(c.id));
    if (review && arrived.length) {
      const first = arrived[0];
      const toastId = pushToast(
        msg("ui-sync-conflicts", { count: arrived.length }),
        "info",
        { sticky: true, action: { label: msg("ui-review"), run: () => review(file(first.page_path, first.page_name, first.kind)) },
          onDismiss: () => forgetArrivalNotice(toastId) }
      );
      trackArrivalNotice(toastId, arrived.map((conflict) => conflict.id));
    }
  } catch (error) {
    if (owner() && conflictRefreshCurrent(episode)) reportUiFailure("conflict-inventory", error);
  }
}

/** Report native launch-backup failures for their owning graph binding. */
export function installBackupFailureFeedback(): () => void {
  let alive = true;
  let stopBackup: (() => void) | undefined;
  const [pendingBackup, setPendingBackup] = createSignal<BackupFailed[]>([]);
  const stopPending = createRoot((dispose) => {
    createEffect(() => {
      const pending = pendingBackup();
      if (graphTransitioning() || pending.length === 0) return;
      const generation = backend().graphBindingGeneration();
      setPendingBackup([]);
      for (const payload of pending) {
        if (payload.bindingGeneration === generation) reportUiFailure("backup-read", payload.failure);
      }
    });
    return dispose;
  });
  if (isTauri()) void readOwnedResource(ownedWhen(() => alive),
    listenEvent("backup-failed", ({ payload }) => {
      if (!alive) return;
      if (payload.bindingGeneration === backend().graphBindingGeneration()) reportUiFailure("backup-read", payload.failure);
      // Native backup can fail before load_graph's reply publishes its binding.
      else if (graphTransitioning()) setPendingBackup((pending) => [...pending, payload]);
    }), (stop) => stop(),
  ).then((result) => {
    if (result.kind === "current") { if (alive) stopBackup = result.value; else result.value(); }
  })
    .catch((error) => { if (alive) reportUiFailure("backup-feedback", error); });
  return () => {
    alive = false;
    stopBackup?.();
    stopPending();
  };
}

// --- focus mode (hide chrome + fullscreen) + dim-inactive-blocks ---
// Focus is a deliberate session mode → NOT persisted. Dim is an appearance
// preference → persisted, like wide/document. Focus composes with wide/document:
// it only hides the sidebars + topbar and goes fullscreen; it doesn't touch the
// content width or your other layout toggles.
export const [focusMode, setFocusMode] = createSignal(false);

export const [dimInactiveBlocks, setDimInactiveBlocks] = createSignal(pref("dim"));
export function toggleDimInactiveBlocks() {
  setDimInactiveBlocks(setPref("dim", !dimInactiveBlocks()));
}

// When on (default), entering focus mode auto-enables dim-inactive-blocks and
// exiting restores the prior dim state. The override is transient (it doesn't
// rewrite the persisted dim preference, so your manual `t b` choice is kept).
export const [dimInFocus, setDimInFocusSig] = createSignal(pref("dimInFocus"));
export function setDimInFocus(v: boolean) {
  setDimInFocusSig(setPref("dimInFocus", v));
}

// --- carry-unfinished-tasks settings (persisted) ---
// Default ON: move whole top-level blocks that contain an open task (keep their
// context), rather than pulling just the task out.
export const [carryKeepsContext, setCarryKeepsContextSig] = createSignal(pref("carryKeepsContext"));
export function setCarryKeepsContext(v: boolean) {
  setCarryKeepsContextSig(setPref("carryKeepsContext", v));
}
// Default OFF: prepend a "Carried over" header above the carried blocks.
export const [carryHeader, setCarryHeaderSig] = createSignal(pref("carryHeader"));
export function setCarryHeader(v: boolean) {
  setCarryHeaderSig(setPref("carryHeader", v));
}
/** Header text to insert, or null when disabled. */
export function carryHeaderText(): string | null {
  return carryHeader() ? "Carried over" : null;
}
// Show the carry-over action buttons on journal titles (default ON). Some
// people find them disruptive — turn off to fall back to the right-click menu.
export const [showCarryButtons, setShowCarryButtonsSig] = createSignal(pref("showCarryButtons"));
export function setShowCarryButtons(v: boolean) {
  setShowCarryButtonsSig(setPref("showCarryButtons", v));
}
// N for the "carry last N days" command (presets 7/30/365 don't use it).
export const [carryDays, setCarryDaysSig] = createSignal(pref("carryDays"));
export function setCarryDays(n: number) {
  setCarryDaysSig(setPref("carryDays", n));
}

// --- journal agenda ("Scheduled & Deadline") window (persisted) ---
// How many days BACK and AHEAD of today an item's SCHEDULED/DEADLINE date may be
// before it drops out of the agenda. Default 7/7 (the historical hard-coded
// window). The window is tested against the scheduled/deadline date itself —
// NOT the journal day the item happens to live on — and the query scans the
// whole graph, so an overdue item on an old page still shows while it's in range.
export const [agendaDaysBack, setAgendaDaysBackSig] = createSignal(pref("agendaDaysBack"));
export const [agendaDaysAhead, setAgendaDaysAheadSig] = createSignal(pref("agendaDaysAhead"));
export function setAgendaDaysBack(n: number) {
  setAgendaDaysBackSig(setPref("agendaDaysBack", n));
}
export function setAgendaDaysAhead(n: number) {
  setAgendaDaysAheadSig(setPref("agendaDaysAhead", n));
}
/**
 * The journal agenda's query DSL, built from the configured window. Matches a
 * block if its SCHEDULED date OR its DEADLINE date falls in
 * [today − back, today + ahead] — keyed off the date itself, not the page's
 * journal day, so a stale-deadline item on a recent day no longer shows and an
 * overdue item on an old page still does.
 *
 * Finished tasks are excluded: OG's `get-date-scheduled-or-deadlines` drops
 * DONE/CANCELED/CANCELLED markers (db/model.cljs), so the agenda only lists work
 * still to do. A scheduled item with no marker at all is kept (matches OG's
 * `:block/marker "NIL"` default).
 */
export function agendaQuery(): string {
  return `${QUERY_MACRO_NAMES[1]} ${agendaTql()}`;
}

/** The agenda's days ahead: the graph's `:scheduled/future-days` when its config.edn sets it, else this device's
 *  preference. */
export function agendaDaysAheadInEffect(): number {
  return graphConfig().scheduled_future_days ?? agendaDaysAhead();
}

/** Shared by the journal agenda and persisted agenda sections. */
export function agendaTql(): string {
  const lo = `-${agendaDaysBack()}d`;
  const ahead = agendaDaysAheadInEffect();
  const hi = `${ahead < 0 ? "" : "+"}${ahead}d`;
  return `@block and (scheduled between '${lo}' and '${hi}' or deadline between '${lo}' and '${hi}') and not (task in (${DONE_MARKERS.map((m) => `'${m}'`).join(", ")}))`;
}

// Block id of a "/Query" block whose QueryBuilder opens its add-filter picker once on mount.
export const [queryBuilderAutoOpen, setQueryBuilderAutoOpen] = graphScopedSignal<string>();
/** One graph-bound reviewed query export; a graph switch closes the dialog. */
export const [queryExportRequest, setQueryExportRequest] = graphScopedSignal<import("./types").QueryPublicationRequest>();
export function openQueryExport(request: import("./types").QueryPublicationRequest): void { setQueryExportRequest(request); }
export function closeQueryExport(): void { setQueryExportRequest(null); }

export type PropsPanelScope = { kind: "page"; name: string } | { kind: "block"; id: string };
/** The one open properties panel (GH #164) or null; page OR block scope despite the name (`name` = exact store page name, `id` = in-memory
 *  block id), at viewport x,y. open*Props leaves any open panel first (`leave`, set by the panel: false when the user keeps its unwritten text). `binding` = graph session at open: a graph switch closes the panel,
 *  and after a store reset or a reload of its page/block the panel refuses every write visibly and closes (PageProps.tsx writeOne).
 *  An unknown/unloaded block id or page opens a read-only notice, never an edit row. Nothing here persists; O(1). */
export const [pagePropsPanel, setPagePropsPanel] = createSignal<PropsPanel | null>(null);
interface PropsPanel { scope: PropsPanelScope; x: number; y: number; binding: ReturnType<typeof captureBinding>; leave?: () => true | Promise<boolean> }
function openPropsPanel(scope: PropsPanelScope, x: number, y: number) {
  const next: PropsPanel = { scope, x, y, binding: captureBinding() };
  const left = pagePropsPanel()?.leave?.() ?? true;
  if (left === true) setPagePropsPanel(next); else void left.then((gone) => gone && setPagePropsPanel(next));
}
export const openPageProps = (name: string, x: number, y: number) => openPropsPanel({ kind: "page", name }, x, y);
export const openBlockProps = (id: string, x: number, y: number) => openPropsPanel({ kind: "block", id }, x, y);
export function closePageProps() {
  setPagePropsPanel(null);
}

// "Copy / export as" modal — a live-preview text export of a block subtree or a
// multi-block selection, with indent-style + remove options (mirrors OG Logseq).
export type ExportRequest = { ids: string[] } | { nodes: ExportNode[]; count: number; groupedDepth?: true };
export const [exportModal, setExportModal] = graphScopedSignal<ExportRequest>();
/** Open the shared export modal for a selection of document block ids. */
export function openExportModal(ids: string[]) {
  if (ids.length) setExportModal({ ids });
}
/** Open the shared export modal for a read-only forest with its visible block
 * count. With grouped depth, the page labels sit above level 1. */
export function openExportNodesModal(nodes: ExportNode[], count: number, groupedDepth?: true) {
  if (nodes.length) setExportModal({ nodes, count, ...(groupedDepth && { groupedDepth }) });
}
export function closeExportModal() {
  setExportModal(null);
}

export function toggleFocusMode() {
  if (focusMode()) void exitFocusMode();
  else void enterFocusMode();
}
/** Enable focus and request fullscreen. Failure toasts without rollback; resolves after request. O(1) plus native latency. */
export async function enterFocusMode() {
  if (focusMode()) return;
  // When the setting is on, focus mode owns dim: on while focused, off when
  // exited (a transient signal change — it doesn't rewrite the t-b preference).
  if (dimInFocus()) setDimInactiveBlocks(true);
  setFocusMode(true);
  try {
    await setFocusFullscreen(true);
  } catch {
    pushToast(msg("ui-ui-could-not-enter-fullscreen-focus-mode"), "error");
  }
}
/** Disable focus and request fullscreen exit. Failure toasts without rollback; resolves after request. O(1) plus native latency. */
export async function exitFocusMode() {
  if (!focusMode()) return;
  setFocusMode(false);
  if (dimInFocus()) setDimInactiveBlocks(false);
  try {
    await setFocusFullscreen(false);
  } catch {
    pushToast(msg("ui-ui-could-not-leave-fullscreen-focus-mode"), "error");
  }
}

/** Toggle the resolved palette between Light and Dark. A System choice becomes
 * the opposite manual palette; persistence and native appearance follow. */
export function toggleTheme() {
  setAppearancePreference(theme() === "light" ? "dark" : "light");
}

// Left sidebar open/collapsed — persisted (default open; store only when collapsed).
// In phone drawer mode the left drawer never starts open (OG mobile neither);
// leaving drawer mode restores the roomy-window choice, so a desktop window
// that is briefly narrow at launch keeps its sidebar.
let roomyLeftOpen = pref("leftSidebarOpen");
let lastDrawerMode = mobileDrawerMode();
export const [sidebarOpen, setSidebarOpen] = createSignal(!mobileDrawerMode() && roomyLeftOpen);
export const [favoritesSectionExpanded, setFavoritesSectionExpanded] = createSignal(true);
export const [recentSectionExpanded, setRecentSectionExpanded] = createSignal(true);

export function toggleFavoritesSection() {
  setFavoritesSectionExpanded((open) => !open);
  scheduleSessionSave();
}

export function toggleRecentSection() {
  setRecentSectionExpanded((open) => !open);
  scheduleSessionSave();
}

/** Reset graph-scoped disclosure preferences before another graph's persisted
 * session is restored. A legacy/missing session therefore defaults expanded
 * instead of inheriting the graph that was open previously. */
export function resetLeftSidebarSections() {
  setFavoritesSectionExpanded(true);
  setRecentSectionExpanded(true);
}

function persistLeftOpen(v: boolean) {
  roomyLeftOpen = setPref("leftSidebarOpen", v);
  setSidebarOpen(roomyLeftOpen);
  scheduleSessionSave();
}
export function setLeftSidebarOpen(v: boolean, trigger?: HTMLElement | null) {
  if (v && mobileDrawerMode()) {
    setRightSidebarOpen(false);
    captureDrawerOpener(trigger);
  }
  persistLeftOpen(v);
}
export function toggleSidebar(trigger?: HTMLElement | null) {
  setLeftSidebarOpen(!sidebarOpen(), trigger);
}

/** The sidebars' part of a saved session, Recent included. */
export interface SidebarSession {
  leftSidebar?: boolean;
  rightSidebar?: boolean;
  rightSidebarItems?: SidebarItem[];
  favoritesSectionExpanded?: boolean;
  recentSectionExpanded?: boolean;
  recentPages?: RecentItem[];
}

/** The sidebars as a session saves them. */
export function sidebarSession(): SidebarSession {
  return {
    leftSidebar: sidebarOpen(),
    rightSidebar: rightSidebarOpen(),
    rightSidebarItems: rightSidebar().map((item) => item.kind === "block" ? blockPositionRef(item) : persistedCard(item)),
    favoritesSectionExpanded: favoritesSectionExpanded(),
    recentSectionExpanded: recentSectionExpanded(),
    recentPages: recentPages(),
  };
}

/** A saved session's list `field` with a rename followed, if the sidebars own that field. */
export function sidebarFieldAfterRename(field: string | undefined, value: readonly unknown[], follow: PageFollower): readonly unknown[] | undefined {
  if (field === "recentPages") return recentAfterRename(value as RecentItem[], follow);
  if (field === "rightSidebarItems") return cardsAfterRename(value as SidebarItem[], follow);
}

/** Apply the sidebars' part of a restored session (router.restoreSession); without a
 *  saved Recent, the list from before sessions kept one. Sets the signals directly — no save
 *  trigger, so restoring can't loop back into another save. */
export function applySidebarSession(s: SidebarSession) {
  if (typeof s.leftSidebar === "boolean") setSidebarOpen((roomyLeftOpen = s.leftSidebar) && !mobileDrawerMode());
  const items = Array.isArray(s.rightSidebarItems) ? s.rightSidebarItems.filter(validSidebarItem) : undefined;
  // Session application can replace the mounted collection before it changes
  // the open signal. Prepare the old surfaces first, while their textarea blur
  // handlers and controller ownership are still live.
  const collectionPrepared = !!items
    && rightSidebarOpen()
    && !sameSidebarItems(rightSidebar(), items)
    && prepareRightSidebarMountedSurfaces();
  if (items) setRightSidebarRaw(rankCards(items, true));
  // Session restoration is also a whole-panel close path, but must not schedule
  // another session save. Keep it on the same visibility boundary as scrim,
  // Escape, Back, toolbar, and explicit close instead of writing the signal.
  if (typeof s.rightSidebar === "boolean") {
    setRightSidebarOpenState(s.rightSidebar, { saveSession: false, prepared: collectionPrepared });
  }
  setFavoritesSectionExpanded(s.favoritesSectionExpanded ?? true);
  setRecentSectionExpanded(s.recentSectionExpanded ?? true);
  setRecentPages(s.recentPages === undefined ? legacyRecent : sanitizeRecent(s.recentPages));
  normalizeSidebarDrawers();
}

export { sidebarWidth, setSidebarWidth, rightSidebarWidth, setRightSidebarWidth } from "./sidebarSizing";

// Favorites live in ./favorites (one arrangement tree, one identity key).
export { favorites, isFavorite, seedFavorites, setFavorites, toggleFavorite, type FavItem } from "./favorites";
/** Recents and sidebar only: a deleted file whose name lives on keeps its favorite (GH #978). */
export function removeDeletedFileFromNavigation(target: PageLocation, { pathlessOnly = false } = {}): void {
  const { name, pageKind: kind } = target;
  const matchesPath = (path: string | undefined) => target.path === path || (!pathlessOnly && target.path === undefined);
  const nextRecents = recentPages().filter((r) => !(
    r.name === name && r.kind === kind && matchesPath(r.path)
  ));
  if (nextRecents.length !== recentPages().length) {
    setRecentPages(nextRecents);
    scheduleSessionSave();
  }
  const nextSidebar = rightSidebar().filter((item) => {
    if (item.kind === "page" && item.written) return true;
    const sameLogical = item.kind === "page"
      ? item.name === name && item.pageKind === kind
      : item.page === name && item.pageKind === kind;
    return !sameLogical || !matchesPath(item.path);
  });
  if (nextSidebar.length !== rightSidebar().length) setRightSidebar(nextSidebar);
}

/** Re-key a page's name in Recent and the sidebar. O(recents² + sidebar items). */
export function renamePageInNavigation(from: string, to: string): void {
  followPagesInNavigation((page) => page.pageKind === "page" && page.name === from ? { name: to, pageKind: "page" } : null);
}

/** Recent, shown or saved, after a rename: `rows` itself when it moved none. One row for a name (a merge makes two). */
function recentAfterRename(rows: readonly RecentItem[], follow: PageFollower): readonly RecentItem[] {
  let moved = false;
  const next = rows.map((item): RecentItem => {
    const to = typeof item?.name === "string" ? follow({ name: item.name, pageKind: item.kind, path: item.path }) : null;
    if (!to) return item;
    moved = true;
    return { name: to.name, kind: to.pageKind, ...(to.path ? { path: to.path } : {}) };
  });
  return !moved ? rows : next.filter((row, i) => next.findIndex((seen) => seen?.kind === row?.kind && seen?.name === row?.name) === i);
}

/** The sidebar, shown or saved, after a rename: `cards` itself when it moved none. A moved card takes the place of another
 * card with that name, as it may be the one being typed in. Cards the rename left alone, or this build cannot read, stay. */
function cardsAfterRename(cards: readonly SidebarItem[], follow: PageFollower): readonly SidebarItem[] {
  const moved = new Map<string, SidebarItem>();
  const next = cards.map((item): SidebarItem => {
    if (!validSidebarItem(item) || (item.kind === "page" && item.written)) return item;
    const to = follow({ name: item.kind === "page" ? item.name : item.page, pageKind: item.pageKind, path: item.path });
    if (!to) return item;
    const card = copyCard(item, item.kind === "page"
      ? { kind: "page", collapsed: item.collapsed, name: to.name, pageKind: to.pageKind, path: to.path }
      : { ...item, page: to.name, pageKind: to.pageKind, path: to.path });
    if (!moved.has(sidebarItemKey(card))) moved.set(sidebarItemKey(card), card);
    return card;
  });
  return !moved.size ? cards : next.filter((card) => !validSidebarItem(card) || (moved.get(sidebarItemKey(card)) ?? card) === card);
}

/** Re-key the recent and sidebar entries of every page `follow` moved (a
 * rename's `followRename` map). O(recents² + sidebar items). */
export function followPagesInNavigation(follow: PageFollower): void {
  const recent = recentAfterRename(recentPages(), follow);
  if (recent !== recentPages()) {
    setRecentPages([...recent]);
    scheduleSessionSave();
  }
  const cards = cardsAfterRename(rightSidebar(), follow);
  if (cards !== rightSidebar()) setRightSidebar([...cards]);
}
// Recently-visited pages (navigation history), newest first. Unlike Favorites,
// Recent is graph-scoped session state and may retain one exact physical owner.
export interface RecentItem {
  name: string;
  kind: PageKind;
  path?: string;
}
function sanitizeRecent(value: unknown): RecentItem[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((entry): RecentItem[] => {
    if (!entry || typeof entry !== "object") return [];
    const item = entry as Record<string, unknown>;
    if (typeof item.name !== "string" || item.name.length > 4096) return [];
    if (item.kind !== "page" && item.kind !== "journal") return [];
    if (item.path !== undefined && (typeof item.path !== "string" || item.path.length > 4096)) return [];
    return [{ name: item.name, kind: item.kind, ...(item.path ? { path: item.path } : {}) }];
  }).slice(0, 20);
}
let legacyRecent = sanitizeRecent(pref("legacyRecent"));
export const [recentPages, setRecentPages] = createSignal<RecentItem[]>([]);
export function clearLegacyRecentSource() {
  legacyRecent = [];
  setPref("legacyRecent", []);
}
/** Drop the recent-pages list. Called on a graph SWITCH so the previous graph's
 *  pages don't linger in quick-switch (Ctrl-K) / the sidebar "recent" list. */
export function clearRecent() {
  setRecentPages([]);
}
export function pushRecent(target: PageLocation): void;
export function pushRecent(name: string, kind?: PageKind): void;
export function pushRecent(targetOrName: PageLocation | string, kind: PageKind = "page") {
  const target: RecentItem = typeof targetOrName === "string"
    ? { name: targetOrName, kind }
    : { name: targetOrName.name, kind: targetOrName.pageKind, ...(targetOrName.path ? { path: targetOrName.path } : {}) };
  const first = recentPages()[0];
  if (first?.name === target.name && first.kind === target.kind && first.path === target.path) return;
  // One visually indistinguishable same-name row: the latest selected physical
  // owner replaces the previous one rather than leaving duplicate labels.
  const cur = recentPages().filter((r) => !(r.name === target.name && r.kind === target.kind));
  const next = [target, ...cur].slice(0, 20);
  setRecentPages(next);
  scheduleSessionSave();
}

// User keyboard-shortcut overrides set from the Settings modal. Persisted
// locally and layered on top of config.edn `:shortcuts` (which is itself on top
// of the built-in defaults). Values use OG's string or vector of alternatives.
export const [shortcutOverrides, setShortcutOverrides] =
  createSignal(pref("shortcuts") as Record<string, ShortcutBinding>);
function persistShortcuts(next: Record<string, ShortcutBinding>) {
  setShortcutOverrides(setPref("shortcuts", next) as typeof next);
}
export function setShortcutOverride(id: string, binding: ShortcutBinding) {
  persistShortcuts({ ...shortcutOverrides(), [id]: binding });
}
export function resetShortcutOverride(id: string) {
  const next = { ...shortcutOverrides() };
  delete next[id];
  persistShortcuts(next);
}

// Date picker: planning, journal-link insertion, and typed sheet date properties.
// Journal callback receives the configured title only on commit, never cancellation.
export type DatePickerTarget =
  | "scheduled"
  | "deadline"
  | { insertJournal: (title: string) => void }
  | { field: `prop:${string}`; fieldType: "date" | "datetime" };
export const [datePicker, setDatePicker] = graphScopedSignal<
  { blockId: string; which: DatePickerTarget; x: number; y: number; plan?: ReturnType<typeof planningTarget>; resolveWriteTarget?: () => string | null }
>();
export function openDatePicker(blockId: string, which: DatePickerTarget, x: number, y: number, resolveWriteTarget?: () => string | null) {
  const plan = planningTarget(typeof which === "string" ? { blockId, which, row: resolveWriteTarget } : null);
  setDatePicker({ blockId, which, x, y, plan, resolveWriteTarget: plan?.resolve ?? resolveWriteTarget });
}
export function closeDatePicker() {
  planningTarget(null);
  setDatePicker(null);
}

// Sheet formula/filter editor popup. Mounted at the app root like DatePicker so
// table/board menus can open one positioned editor without owning popup state.
export type FormulaEditorHome = { kind: "block"; id: string } | { kind: "page"; name: string };
export type FormulaEditorMode = "add" | "edit" | "filter";
export interface FormulaEditorTarget {
  mode: FormulaEditorMode;
  ownerId: string;
  schemaPage?: string;
  x: number;
  y: number;
  name?: string;
  expr: string;
  formulas: readonly [string, string][];
  fields: readonly string[];
  home?: FormulaEditorHome | null;
}
/** Graph-scoped (I-20): a graph switch closes the editor; `save` refuses a stale target. */
export const [formulaEditor, setFormulaEditor] = graphScopedSignal<FormulaEditorTarget>();
export function openFormulaEditor(target: FormulaEditorTarget) {
  setFormulaEditor(target);
}
export function closeFormulaEditor() {
  setFormulaEditor(null);
}

// Right sidebar: a stack of items opened for reference (shift-click anything).
//
// "Everything is a block": every reference resolves to one of two universal
// targets — a *page* (by name) or a *block* (by stable uuid). Both are LIVE
// references, not snapshots: the sidebar loads the target's page into the shared
// working set and renders the same editable <Block> the main view uses, so an
// edit in the sidebar is an edit to the one underlying node and shows up
// everywhere (OG's single-source-of-truth model, kept lazy).
export type SidebarPage = PageLocation & {
  kind: "page";
  written?: true;
  collapsed?: boolean;
};
/** Like pane routes, restore a proposal by spelling under the next session's settings. */
function persistedCard(item: SidebarItem): SidebarItem {
  if (item.kind !== "page" || item.day === undefined) return item;
  const { day, proposed, path, ...rest } = item;
  return proposed ? { ...rest, written: true } : { ...rest, path };
}
export interface SidebarBlock {
  kind: "block";
  uuid: string; // stable block id — the live handle into the store
  page: string; // the page it lives on (loaded on demand)
  pageKind: "journal" | "page";
  /** Exact graph-relative owner. Absent on legacy entries, which resolve by name. */
  path?: string;
  /** Sibling-index path to an ID-less block, saved by a session instead of writing an
   * `id::` (navigation never mutates the graph); settled into `uuid` once resolved. */
  blockPos?: number[];
  collapsed?: boolean;
}
/** The open-comment-threads review: an unsaved query the sidebar runs without a block, scoped
 * to one page or the whole graph. It stores only the scope and the author filter; the query text
 * is derived (`commentReviewQuery.ts`), so nothing in the graph changes. */
export interface SidebarQuery {
  kind: "query";
  scope: "page" | "graph";
  /** The page of a page-scoped review; "" for the graph. */
  page: string;
  pageKind: "journal" | "page";
  /** Exact graph-relative owner of the page. Absent on the graph scope. */
  path?: string;
  /** Only threads written by this author (`tine.author`). Absent: every author. */
  author?: string;
  collapsed?: boolean;
}

const sameSidebarQuery = (a: SidebarQuery, b: SidebarQuery): boolean =>
  a.scope === b.scope && a.page === b.page && a.pageKind === b.pageKind && a.path === b.path && a.author === b.author;

/** Restore check. A kind this build does not know (written by a newer one) never reaches here:
 * the caller drops it, so a restore never throws or renders a half-understood item. */
function validSidebarQuery(o: Record<string, unknown>): boolean {
  return (o.scope === "graph" || o.scope === "page") && typeof o.page === "string"
    && (o.pageKind === "journal" || o.pageKind === "page")
    && (o.scope === "graph" || o.page !== "")
    && (o.author === undefined || (typeof o.author === "string" && o.author !== ""));
}

export type SidebarItem = SidebarPage | SidebarBlock | SidebarQuery;

interface HistorySidebarContext {
  open: boolean;
  items: SidebarItem[];
}

const sidebarCards = new WeakMap<SidebarItem, number>();
let sidebarCardCount = 0;
/** A card's address for editing, focus and Find: its number. It says nothing about
 * what the card shows, so it stays when the page gets another name (`sameCard`). */
export function sidebarSurface(item: SidebarItem): `sidebar:${number}` {
  if (!sidebarCards.has(item)) sidebarCards.set(item, ++sidebarCardCount);
  return `sidebar:${sidebarCards.get(item)!}`;
}
/** `next` is the card `item` with other content. */
function sameCard<T extends SidebarItem>(item: SidebarItem, next: T): T {
  sidebarSurface(item);
  sidebarCards.set(next, sidebarCards.get(item)!);
  return next;
}

/** One slot per page (the names owner's key), as OG keeps one card per page (`state.cljs` `sidebar-add-block!`). */
export function sidebarItemKey(item: SidebarItem): string {
  if (item.kind === "block") return `block:${item.uuid}`;
  if (item.kind === "query" && item.scope === "graph") return "query:graph";
  if (item.kind === "page" && item.written) return `written:${pageIdentityKey(item.name)}`;
  return `${item.kind}:${item.pageKind}:${pageIdentityKey(item.kind === "page" ? item.name : item.page)}`;
}

function sameBlockPos(a: readonly number[] | undefined, b: readonly number[] | undefined): boolean {
  return a === b || (!!a && !!b && a.length === b.length && a.every((n, i) => n === b[i]));
}

function sameSidebarItems(left: readonly SidebarItem[], right: readonly SidebarItem[]): boolean {
  return left.length === right.length && left.every((item, index) => {
    const other = right[index];
    if (!other || item.kind !== other.kind || item.collapsed !== other.collapsed) return false;
    if (item.kind === "page" && other.kind === "page") {
      return item.written === other.written && item.day === other.day && item.proposed === other.proposed && item.name === other.name && item.pageKind === other.pageKind && item.path === other.path;
    }
    if (item.kind === "query") return other.kind === "query" && sameSidebarQuery(item, other);
    return item.kind === "block" && other.kind === "block"
      && item.uuid === other.uuid && item.page === other.page && item.pageKind === other.pageKind
      && item.path === other.path && sameBlockPos(item.blockPos, other.blockPos);
  });
}

// What's open in the right sidebar — persisted across restarts. Items are plain
// JSON (page name / block uuid). Page items always restore; block items resolve
// only if their block still carries a stable uuid (a ref target with `id::`) —
// `pruneSidebarBlocks` drops the rest after the graph loads (see graph.ts), so
// stale entries don't linger.
function validSidebarItem(i: unknown): i is SidebarItem {
  if (!i || typeof i !== "object") return false;
  const o = i as Record<string, unknown>;
  if (o.collapsed !== undefined && typeof o.collapsed !== "boolean") return false;
  if (o.path !== undefined && typeof o.path !== "string") return false;
  if (o.kind === "page") return typeof o.name === "string" && (o.written === undefined || (o.written === true && o.path === undefined));
  if (o.kind === "block") {
    return typeof o.uuid === "string" && typeof o.page === "string"
      && (o.blockPos === undefined || parseBlockPos(o.blockPos) !== null);
  }
  if (o.kind === "query") return validSidebarQuery(o);
  return false;
}
// Opening or toggling one card sets priority. Bulk disclosure, history and drag order
// keep it. A fresh session starts from stack order, newest first.
const sidebarOrder = new WeakMap<SidebarItem, number>();
let sidebarSequence = 0;
function rankCards(items: SidebarItem[], restored = false) {
  for (let i = items.length - 1; i >= 0; i--) {
    if (restored || !sidebarOrder.has(items[i])) sidebarOrder.set(items[i], ++sidebarSequence);
  }
  return items;
}
function copyCard(item: SidebarItem, copy: SidebarItem = { ...item }) {
  sidebarOrder.set(copy, sidebarOrder.get(item) ?? 0);
  return sameCard(item, copy);
}
const [rightSidebar, setRightSidebarRaw] = createSignal(rankCards(pref("rightSidebarItems").filter(validSidebarItem)));
const [rightSidebarFocusRequest, setRightSidebarFocusRequest] = graphScopedSignal<{ surface: ReturnType<typeof sidebarSurface> }>();
export { rightSidebar, rightSidebarFocusRequest };
export function focusOpenedSidebarItem() {
  const item = rightSidebar()[0];
  if (item) setRightSidebarFocusRequest({ surface: sidebarSurface(item) });
}

// The right sidebar has its own open/closed state (persisted), independent of
// whether it currently holds items — so it can be toggled (icon / `t r`) and
// shows an empty hint when open but empty. Opening an item forces it open.
// The device preference follows every change, session restores included, so the
// first draw (before a session can be read) is what was last on screen.
const [rightSidebarOpen, setRightSidebarOpenSignal] = createSignal(pref("rightSidebarOpen"));
export { rightSidebarOpen };
let prepareRightSidebarClose: (() => void) | undefined;
let preparingRightSidebarClose = false;
/** RightSidebar installs its real editor/surface teardown here.  Every whole
 * panel close (mobile scrim/Escape/Back and desktop toolbar) uses this seam. */
export function registerRightSidebarClosePreparation(prepare: () => void): () => void {
  prepareRightSidebarClose = prepare;
  return () => { if (prepareRightSidebarClose === prepare) prepareRightSidebarClose = undefined; };
}

/** Invoke the mounted RightSidebar's real blur/controller teardown exactly
 * before a visibility or collection transition can unmount its surfaces. */
function prepareRightSidebarMountedSurfaces(): boolean {
  const prepare = prepareRightSidebarClose;
  if (!prepare || preparingRightSidebarClose) return false;
  preparingRightSidebarClose = true;
  try {
    prepare();
    return true;
  } finally {
    preparingRightSidebarClose = false;
  }
}

export type DrawerSide = "left" | "right";
export type DrawerDismissReason = "explicit" | "scrim" | "escape" | "back" | "navigation";

let opener: HTMLElement | null = null;
/** The open sidebar signals in ui.ts are the sole active-drawer source.  This
 * module deliberately owns only transient focus restoration, never visibility. */
function captureDrawerOpener(trigger?: HTMLElement | null) {
  opener = trigger?.isConnected ? trigger : null;
}
export function takeDrawerOpener() { const value = opener; opener = null; return value; }
function clearDrawerOpener() { opener = null; }
/** Give the keyboard to the page of the pane the user is in, never another's: a
 * focus that lands in a pane moves the user there. A split marks that pane (one
 * pane has no mark); a pane without a page scroller, a PDF, takes no focus. */
export function focusMainContent() {
  const split = mainWindow.document.querySelector(".pane-focused");
  const main = split
    ? split.querySelector<HTMLElement>(".main-content")
    : mainWindow.document.querySelector<HTMLElement>(".main-content");
  main?.focus?.();
}
export function restoreDrawerFocus(reason: DrawerDismissReason) {
  const candidate = takeDrawerOpener();
  if ((reason === "explicit" || reason === "escape") && candidate?.isConnected && !candidate.inert) {
    candidate.focus();
  } else {
    focusMainContent();
  }
}
export function activeDrawer(): DrawerSide | null {
  if (!mobileDrawerMode()) return null;
  if (rightSidebarOpen()) return "right";
  return sidebarOpen() ? "left" : null;
}

function setRightSidebarOpenState(
  v: boolean,
  options: { trigger?: HTMLElement | null; saveSession?: boolean; prepared?: boolean } = {}
): boolean {
  if (rightSidebarOpen() === v) return false;
  if (!v && !options.prepared) prepareRightSidebarMountedSurfaces();
  if (v && mobileDrawerMode()) {
    persistLeftOpen(false);
    captureDrawerOpener(options.trigger);
  }
  setRightSidebarOpenSignal(v);
  setPref("rightSidebarOpen", v);
  if (options.saveSession !== false) scheduleSessionSave();
  return true;
}
function setRightSidebarOpenRaw(v: boolean, trigger?: HTMLElement | null): boolean {
  return setRightSidebarOpenState(v, { trigger });
}
export function setRightSidebarOpen(v: boolean, trigger?: HTMLElement | null) {
  setRightSidebarOpenRaw(v, trigger);
}
/** Shared, idempotent whole-panel close boundary. */
export function closeRightSidebarSafely() {
  return setRightSidebarOpenRaw(false);
}
export function toggleRightSidebar(trigger?: HTMLElement | null) {
  setRightSidebarOpenRaw(!rightSidebarOpen(), trigger);
}
export function setRightSidebar(items: SidebarItem[]) {
  // Graph transitions and close-all clear the mounted collection without
  // necessarily closing the panel. They share the same pre-unmount boundary;
  // a preceding explicit preparation is harmless because editor teardown is
  // idempotent and the second pass sees no live edit owner.
  if (rightSidebarOpen() && rightSidebar().length > 0 && items.length === 0) {
    prepareRightSidebarMountedSurfaces();
  }
  setRightSidebarRaw(rankCards(items));
  setPref("rightSidebarItems", items.map(persistedCard));
  scheduleSessionSave();
}

/** History captures the same sidebar-open/item app state as OG does at
 * `src/main/frontend/modules/editor/undo_redo.cljs:261-272`
 * (OG commit 6e7afa8eb). */
export function captureHistorySidebarContext(): HistorySidebarContext {
  return { open: rightSidebarOpen(), items: rightSidebar().map(item => copyCard(item)) };
}

export function restoreHistorySidebarContext(context: HistorySidebarContext) {
  const items = context.items.filter(validSidebarItem).map(item => copyCard(item));
  setRightSidebar(items);
  setRightSidebarOpen(context.open);
}

export function openWrittenSidebar(name: string) {
  setRightSidebarOpen(true);
  const card: SidebarPage = { kind: "page", name, pageKind: "page", written: true };
  setRightSidebar([card, ...rightSidebar().filter(i => i.kind !== "page" || !i.written || sidebarItemKey(i) !== sidebarItemKey(card))]);
  focusOpenedSidebarItem();
}

/** Place an already-resolved branded target in the right sidebar (W11: raw name/path resolution stays in `src/names`). */
export function openSidebarTarget(target: PageTarget): void {
  setRightSidebarOpen(true);
  placeSidebarCard({ kind: "page", ...target });
  focusOpenedSidebarItem();
}

function sameSlot(item: SidebarItem, card: SidebarPage | SidebarBlock) {
  return card.kind === "block"
    ? item.kind === "block" && item.uuid === card.uuid
    : item.kind === "page" && !item.written && sidebarItemKey(item) === sidebarItemKey(card);
}

function conflicts(item: SidebarItem, card: SidebarPage | SidebarBlock) {
  if (item.kind === "page" && item.written) return false;
  if (sameSlot(item, card)) return true;
  const itemName = item.kind === "page" ? item.name : item.page;
  const cardName = card.kind === "page" ? card.name : card.page;
  return item.pageKind === card.pageKind && itemName === cardName && item.path !== card.path;
}

/** Check before the read can change the working set, including on retries. */
export function claimSidebarSlot(pending: SidebarPage, card: SidebarPage): boolean {
  const items = rightSidebar();
  if (!items.includes(pending)) return false;
  const order = sidebarOrder.get(pending) ?? 0;
  if (!items.some(i => (sidebarOrder.get(i) ?? 0) > order && conflicts(i, card))) return true;
  setRightSidebar(items.filter(i => i !== pending));
  return false;
}

/** One name slot across page, block and query cards: the working set holds one
 * file per page name. Promotion replaces only the pending card, without jumping
 * ahead of more recent gestures. */
export function placeSidebarCard(card: SidebarPage | SidebarBlock, pending?: SidebarPage) {
  const items = rightSidebar();
  if (pending && !items.includes(pending)) return;
  const compatible = items.filter(item => item === pending || !conflicts(item, card));
  if (pending) {
    setRightSidebar(compatible.map(i => i === pending ? copyCard(pending, card) : i));
  } else {
    setRightSidebar([items.some(i => sameSlot(i, card)) ? { ...card, collapsed: false } : card, ...compatible]);
  }
}

export function openBlockInSidebar(ref: {
  uuid: string;
  page: string;
  pageKind: "journal" | "page";
  path?: string;
  blockPos?: readonly number[];
}) {
  setRightSidebarOpen(true);
  placeSidebarCard({
    kind: "block", uuid: ref.uuid, page: ref.page, pageKind: ref.pageKind,
    ...(ref.path ? { path: ref.path } : {}),
    ...(ref.blockPos ? { blockPos: [...ref.blockPos] } : {}),
  });
  focusOpenedSidebarItem();
}

/** Restored desktop state can contain both panels.  Entering drawer mode has a
 * deliberate winner: the contextual right sidebar. */
export function normalizeSidebarDrawers() {
  if (lastDrawerMode && !mobileDrawerMode()) setSidebarOpen(roomyLeftOpen);
  lastDrawerMode = mobileDrawerMode();
  if (!mobileDrawerMode()) {
    // A compact opener must not survive a resize into persistent-sidebar mode
    // and later steal focus after an unrelated programmatic drawer open.
    clearDrawerOpener();
    return;
  }
  if (rightSidebarOpen()) {
    if (sidebarOpen()) persistLeftOpen(false);
  }
}

export function dismissMobileDrawer(_reason: "explicit" | "scrim" | "escape" | "back" | "navigation"): boolean {
  const active = activeDrawer();
  if (!active) return false;
  if (active === "right") setRightSidebarOpenRaw(false);
  else persistLeftOpen(false);
  return true;
}

/** The only completion boundary for ordinary in-window navigation originating
 * in the left sidebar.  Sidebar rows call this after their destination has
 * opened (and graph rows only after the awaited graph outcome proves success).
 * At regular widths there is no active drawer, so navigation retains the
 * persistent desktop sidebar and does not move focus. */
export function completeActiveLeftNavigation(): boolean {
  if (activeDrawer() !== "left") return false;
  if (!dismissMobileDrawer("navigation")) return false;
  restoreDrawerFocus("navigation");
  return true;
}
export function setRightSidebarItemCollapsed(idx: number, collapsed: boolean) {
  setRightSidebar(rightSidebar().map((item, i) => i === idx ? sameCard(item, { ...item, collapsed }) : item));
}
export function setAllRightSidebarItemsCollapsed(collapsed: boolean) {
  setRightSidebar(rightSidebar().map(item => copyCard(item, { ...item, collapsed })));
}
export function closeRightSidebarItem(idx: number) {
  setRightSidebar(rightSidebar().filter((_, i) => i !== idx));
}
export function closeAllRightSidebarItems() {
  setRightSidebar([]);
}
/** Keep only item `idx`, expanded (GH #462; og-1.0.0 state.cljs `sidebar-remove-rest!`). */
export function closeOtherRightSidebarItems(idx: number) {
  const item = rightSidebar()[idx];
  if (item) setRightSidebar([sameCard(item, { ...item, collapsed: false })]);
}
/** Collapse every item except `idx`, which is left as it is (GH #462; og-1.0.0
 *  state.cljs `sidebar-block-collapse-rest!`). */
export function collapseOtherRightSidebarItems(idx: number) {
  setRightSidebar(rightSidebar().map((item, i) => i === idx ? item : copyCard(item, { ...item, collapsed: true })));
}
/** Move a right-sidebar item to a new position (GH #211 drag-reorder). Order
 *  persists through the same setRightSidebar owner (localStorage + session). */
export function moveRightSidebarItem(from: number, to: number) {
  const items = rightSidebar();
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) return;
  const next = [...items];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  setRightSidebar(next);
}

/** Remove block items whose live targets were structurally deleted. Their
 * collapse preference lives on the item, so no parallel stale-state map can
 * survive the removal. */
function removeDeletedBlocksFromSidebar(uuids: ReadonlySet<string>) {
  if (!uuids.size) return;
  const next = rightSidebar().filter((item) => item.kind !== "block" || !uuids.has(item.uuid));
  if (next.length !== rightSidebar().length) setRightSidebar(next);
}

/** Swap a restored positional sidebar item for its settled form (same slot). */
export function replaceSidebarBlock(from: SidebarBlock, to: SidebarBlock): void {
  const items = rightSidebar();
  if (!items.includes(from)) return;
  setRightSidebar(items.map((item) => (item === from ? to : item)));
}

/** Resolve block items in parallel; remove and save only confirmed missing targets.
 * Failed lookups remain and toast; pages are untouched. O(block items) backend calls plus save. */
export async function pruneSidebarBlocks(): Promise<void> {
  const root = graphMeta()?.root;
  const owner = graphOwner(() => graphMeta()?.root === root);
  // A positional item names an ID-less block, which the backend cannot resolve by
  // uuid; the sidebar settles or drops it when its page loads.
  const blocks = rightSidebar().filter((i): i is SidebarBlock => i.kind === "block" && !i.blockPos);
  if (!blocks.length) return;
  const result = await readOwned(owner, Promise.allSettled(blocks.map((b) => backend().resolveBlock(b.uuid))));
  if (result.kind === "stale") return;
  const resolved = result.value;
  const dead = new Set(blocks.filter((_, i) =>
    resolved[i].status === "fulfilled" && !resolved[i].value));
  if (resolved.some((result) => result.status === "rejected")) {
    pushToast(msg("ui-ui-could-not-check-some-sidebar-blocks-try-again-after-the"), "error");
  }
  if (dead.size) {
    setRightSidebar(rightSidebar().filter((i) => i.kind !== "block" || !dead.has(i)));
  }
}

// Right-click context menu — universal over its target (a block or a page),
// mirroring the sidebar's two reference kinds.
/** Structural-removal context for a sheet cell's right-click menu. `rowId` is the
 *  row block to drop (works for grid + table, sort-safe). `gridId`/`col` enable a
 *  positional column delete (grid only; tables remove columns via "Remove from
 *  schema" on the header instead). */
export interface RefOccurrence {
  /** The block whose text contains the occurrence. */
  host: string;
  /** The rendered token's span in the host's raw text (UTF-8 bytes). */
  span: Span;
  /** "ref" for `((uuid))` / `[label](((uuid)))`, "embed" for `{{embed …}}`. */
  kind: "ref" | "embed";
  /** Text the occurrence must contain: the uuid of a reference, the target of an embed. */
  target: string;
  /** The host's whole text when the occurrence was taken from the rendered view;
   *  the span addresses this text and no other. */
  raw: string;
}

export type OwnedOccurrence = RefOccurrence & { owner: string | null };

/** What a cell's menu can delete: its row, and (`column`) the column the cell stands in. */
export type SheetCellRemoveCtx = { rowId?: string; column?: boolean };

export type CtxTarget =
  | { kind: "block"; blockId: string; row?: object }
  | {
      kind: "page";
      name: string;
      pageKind: "journal" | "page";
      path?: string;
      written?: boolean;
      fileActions?: boolean;
      /** Exact title-row owner for focus restoration after menu dismissal. */
      focusOwner?: HTMLElement;
    }
  | { kind: "blockref"; uuid: string; page: string; pageKind: "journal" | "page"; path?: string; occurrence?: OwnedOccurrence }
  | { kind: "sheet-cell"; blockId: string; surfaceId: string; remove?: SheetCellRemoveCtx }
  | {
      kind: "sheet";
      ownerId: string;
      surface: "grid" | "table" | "board";
      /** The sheet as it is now, asked at each click; null once nothing shows it that way there. */
      read: () => SheetMenuState | null;
    }
  | { kind: "action-menu"; items: readonly ContextMenuAction[] };
/** What the sheet's menu offers its rows from. */
interface SheetMenuState {
  rowSource: "children" | "query";
  groupBy?: string | null;
  groupFields?: readonly FieldId[];
  schemaPage?: string;
  fields?: readonly string[];
  formulas?: readonly [string, string][];
  filter?: string | null;
}
export interface ContextMenuAction {
  label: string;
  run?: () => void;
  disabled?: boolean;
  danger?: boolean;
  children?: readonly ContextMenuAction[];
}
export const [contextMenu, setContextMenu] = graphScopedSignal<
  { x: number; y: number } & CtxTarget
>();
/** `row`: the drawn row the menu was opened on, for the menu alone to read. */
export function openContextMenu(x: number, y: number, blockId: string, row?: object) {
  setContextMenu({ x, y, kind: "block", blockId, row });
}
export function openWrittenContextMenu(x: number, y: number, name: string) {
  setContextMenu({ x, y, kind: "page", name, pageKind: "page", written: true, fileActions: false });
}

export function openPageContextMenu(
  x: number,
  y: number,
  target: PageTarget,
  fileActions?: boolean,
  focusOwner?: HTMLElement,
): void;
export function openPageContextMenu(
  x: number,
  y: number,
  name: string,
  pageKind?: "journal" | "page",
  fileActions?: boolean,
  focusOwner?: HTMLElement,
): void;
export function openPageContextMenu(
  x: number,
  y: number,
  targetOrName: PageTarget | string,
  pageKindOrFileActions: PageKind | boolean = "page",
  fileActionsOrFocus?: boolean | HTMLElement,
  focusOwner?: HTMLElement,
) {
  const target: PageTarget = typeof targetOrName === "string"
    ? fromRow({ name: targetOrName, pageKind: pageKindOrFileActions as PageKind })
    : targetOrName;
  const fileActions = typeof targetOrName === "string"
    ? (typeof fileActionsOrFocus === "boolean" ? fileActionsOrFocus : false)
    : (typeof pageKindOrFileActions === "boolean" ? pageKindOrFileActions : false);
  const owner = typeof targetOrName === "string"
    ? focusOwner
    : (isHTMLElementNode(fileActionsOrFocus) ? fileActionsOrFocus : undefined);
  setContextMenu({ x, y, kind: "page", ...target, fileActions, focusOwner: owner });
}
export function openBlockRefContextMenu(
  x: number, y: number, uuid: string, page: string,
  pageKind: "journal" | "page" = "page", path?: string, occurrence?: OwnedOccurrence,
) {
  setContextMenu({ x, y, kind: "blockref", uuid, page, pageKind, path, occurrence });
}
export function openSheetCellContextMenu(x: number, y: number, blockId: string, remove: SheetCellRemoveCtx | undefined, surfaceId: string) {
  setContextMenu({ x, y, kind: "sheet-cell", blockId, surfaceId, remove });
}
export function openSheetContextMenu(
  x: number,
  y: number,
  ownerId: string,
  surface: "grid" | "table" | "board",
  read: () => SheetMenuState | null
) {
  setContextMenu({ x, y, kind: "sheet", ownerId, surface, read });
}
export function openActionContextMenu(x: number, y: number, items: readonly ContextMenuAction[]) {
  setContextMenu({ x, y, kind: "action-menu", items });
}
export function closeContextMenu() {
  setContextMenu(null);
}

// A navigation surface can request that the ordinary per-block referrer panel
// open when its target block mounts. The monotonically increasing token makes a
// repeated request for the same block observable after the user closed it.
let blockReferencesRequestToken = 0;
export const [blockReferencesRequest, setBlockReferencesRequest] = graphScopedSignal<{
  id: string;
  token: number;
}>();
export function requestBlockReferences(id: string) {
  setBlockReferencesRequest({ id, token: ++blockReferencesRequestToken });
}

import type { SettingDescriptor } from "./prefs/settingsForm";
export const [settingsOpen, setSettingsOpen] = createSignal(false);

export const [settingsTabRequest, setSettingsTabRequest] = createSignal<SettingDescriptor["tab"] | "toolbar" | null>(null);
export function openSettings(tab?: SettingDescriptor["tab"] | "toolbar") {
  if (tab) setSettingsTabRequest(tab);
  setSettingsOpen(true);
}
export function closeSettings() {
  setSettingsOpen(false);
}
export function clearSettingsTabRequest() {
  setSettingsTabRequest(null);
}

export const [helpPopupOpen, setHelpPopupOpen] = createSignal(false);
export function toggleHelpPopup() {
  setHelpPopupOpen((open) => !open);
}
export function closeHelpPopup() {
  setHelpPopupOpen(false);
}

export const [welcomeOpen, setWelcomeOpen] = createSignal(false);
export function openWelcome() {
  setWelcomeOpen(true);
}
export function closeWelcome() {
  setWelcomeOpen(false);
}

// Full-screen image lightbox (click an inline image to zoom).
export const [lightbox, setLightbox] = createSignal<string | null>(null);
// The images the viewer can page through (GH #501), starting at the opened one,
// and which of them is showing. `lightbox()` stays the single source of truth for
// the displayed src; when it does not match the gallery slot (a plain
// setLightbox(src) caller) the viewer shows just that image.
export const [lightboxGallery, setLightboxGallery] = createSignal<string[]>([]);
export const [lightboxIndex, setLightboxIndex] = createSignal(0);
/** Show a picture full screen: a URL the caller holds, or a source as written, whose
 *  attachment is read and held for as long as the viewer shows it. */
export function openLightbox(src: string | { asset?: string; web?: string }, gallery?: string[]): void {
  if (typeof src !== "string") {
    if (src.asset) void showAttachment(src.asset);
    else openLightbox(src.web!);
    return;
  }
  const list = gallery && gallery.length > 0 ? gallery : [src];
  setLightboxGallery(list);
  setLightboxIndex(0);
  setLightbox(src);
}
async function showAttachment(name: string): Promise<void> {
  const read = await readOwned(graphOwner(), acquireAssetBlob(name));
  if (read.kind === "stale") return;
  const { url, release } = read.value;
  if (!url) { release(); pushToast(msg("render-couldn-t-open", { label: name }), "error"); return; }
  openLightbox(url);
  createRoot((dispose) => createEffect(() => { if (lightbox() !== url) { release(); dispose(); } }));
}

// Expanded audio player overlay (the "Expand" button on an inline audio embed):
// a dimmed, ~90%-wide panel with a waveform scrubber + skip controls. The source is shared with the inline player. Null = closed.
export const [audioPlayer, setAudioPlayer] =
  createSignal<{ source: import("./names").MediaSource; name: string } | null>(null);

export const [switcherOpen, setSwitcherOpen] = createSignal(false);
export interface PluginBlockSnapshot {
  id: string;
  raw: string;
  parentId: string | null;
  depth: number;
  format?: "md" | "org";
}

/** A plugin call is owned by the graph binding, not the render epoch: a display-only
 * repaint (rename, typography, title format) must not drop plugin work in flight. */
interface PluginGraphOwner {
  readonly graphRoot: string;
  readonly generation: string;
}

export interface OwnedPluginBlockSnapshot {
  readonly owner: PluginGraphOwner;
  readonly block: PluginBlockSnapshot;
}

export const [switcherPluginBlock, setSwitcherPluginBlock] = createSignal<OwnedPluginBlockSnapshot | null>(null);
// "all" = full Ctrl-K (pages/create/commands/blocks); "commands" = command
// palette (⌘⇧P), commands only.
export type SwitcherMode = "all" | "commands" | "current-page" | "pages" | "content";
export const [switcherMode, setSwitcherMode] = createSignal<SwitcherMode>("all");
export const [switcherEmbryo, setSwitcherEmbryo] =
  createSignal<{ paneId: string; prefill: string } | null>(null);
/** The query an ordinary switcher opens with (`tine://search?q=`, ADR 0073). */
export const [switcherPrefill, setSwitcherPrefill] = createSignal("");
export function openSwitcher(opts?: { mode?: "embryo" | "current-page" | "pages" | "content"; paneId?: string; prefill?: string; pluginBlock?: OwnedPluginBlockSnapshot | null }) {
  setSwitcherMode(opts?.mode && opts.mode !== "embryo" ? opts.mode : "all");
  setSwitcherPrefill(opts?.mode === "embryo" ? "" : opts?.prefill ?? "");
  setSwitcherPluginBlock(opts?.pluginBlock ?? null);
  setSwitcherEmbryo(opts?.mode === "embryo" && opts.paneId
    ? { paneId: opts.paneId, prefill: opts.prefill ?? "" }
    : null);
  setSwitcherOpen(true);
}
/** Toggle the WebView developer tools (WebKit Web Inspector) for theme/CSS
 *  debugging (GH #31). No-op in the mock; on a release build it works because the
 *  `devtools` Cargo feature is enabled. */
export function openDevtools() {
  void backend().openDevtools();
}
export function openCommandPalette(pluginBlock: OwnedPluginBlockSnapshot | null = null) {
  setSwitcherMode("commands");
  setSwitcherEmbryo(null);
  setSwitcherPluginBlock(pluginBlock);
  setSwitcherOpen(true);
}
export function closeSwitcher() {
  setSwitcherOpen(false);
  setSwitcherEmbryo(null);
  setSwitcherPluginBlock(null);
}

// PDF export: the page whose export-options dialog is open (null = closed). Set by
// the page context menu / the "Export current page to PDF" command; the dialog
// collects options and calls exportPagePdf.
export const [pdfExportPage, setPdfExportPage] = graphScopedSignal<string>();
export function openPdfExport(name: string) {
  if (isMobilePlatform) {
    pushToast(msg("ui-ui-pdf-export-needs-the-desktop-app-a-mobile-webview-cannot"), "info");
    return;
  }
  setPdfExportPage(name);
}
export function closePdfExport() {
  setPdfExportPage(null);
}

/** Effective graph-local OG accent-removal setting for frontend search views. */
export function searchRemoveAccents(): boolean {
  return graphConfig().enable_search_remove_accents;
}

installSidebar({
  pin(pin) {
    for (const it of rightSidebar()) {
      const name = it.kind === "page" ? it.name : it.page;
      if (name) pin.add(name); // a graph-scoped review query names no page
    }
  },
  capture() {
    const snapshot = captureHistorySidebarContext();
    return () => restoreHistorySidebarContext(snapshot);
  },
  deleting(target, file) {
    const forgetFavorite = file ? undefined : favoriteOfDeleted(target.name, target.pageKind);
    return () => { forgetFavorite?.(); removeDeletedFileFromNavigation(target); };
  },
  removeBlocks: removeDeletedBlocksFromSidebar,
});

export const [inPageFindOpen, setInPageFindOpen] = createSignal(false);
export const [inPageFindPreservesEditorBlur, setPreserveEditorBlur] = createSignal(false);
/** Whether typographic glyphs are drawn now, in the reading view and the editor. While Find is open they are not:
 * its index and its highlighter both count source text, and with a glyph drawn they would name different
 * occurrences, so Replace could write one that is not highlighted. Read it inside tracked drawing. */
export const glyphsShown = () => typographyMode() === "render" && !inPageFindOpen();

export type RenameOutcome = Exclude<Awaited<ReturnType<typeof renamePageOnDisk>>, "stale"> | "cancelled" | { refused: RenameRefusal }
  | MovedDayNotes;

interface PageActions {
  share(page: string): void;
  switchGraph(): void;
  requestDailyJournalTemplate(date: Date): void;
  dailyTemplate: () => string | null;
  pendingJournalTemplate: () => string | null;
  renameOrMergePage(from: string, to: string, target?: RenameTarget, refreshed?: (owner: Owner) => void,
    recovered?: (outcome: "renamed" | "merged") => void): Promise<RenameOutcome>;
  renameOutcomeMessage(outcome: RenameOutcome, from: string, to: string): Msg | null;
}
export let pageActions: PageActions;
export function installPageActions(actions: PageActions) { pageActions = actions; }
