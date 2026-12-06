import { msg, renderEnglish } from "./i18n";
// Device-local view/navigation preferences (persisted in tine-settings.json via the
// generic app_bool backend).

import { createSignal } from "solid-js";
import { backend } from "./backend";
import { filePref, readFileBool } from "./prefs";
import { writePreference, loadPreference, seedPreference, preferenceRevision, preferenceReadCurrent } from "./preferenceWrites";
import { pushToast } from "./toasts";

const REUSE_TABS = filePref("nav_reuse_tabs");
const SHOW_WORKSPACES = filePref("show_workspaces");
const [showWorkspacesSig, setShowWorkspacesSig] = createSignal(SHOW_WORKSPACES.defaultValue);

/** Reactive device preference for saved-Workspace controls; reading is O(1). */
export const showWorkspaces = showWorkspacesSig;

/** Show or hide controls without changing workspace data. One device write;
 * failure rolls back and toasts through the shared preference writer. */
export function setShowWorkspaces(on: boolean): void {
  writePreference(showWorkspacesSig, setShowWorkspacesSig, on, next => backend().setAppBool(SHOW_WORKSPACES.key, next), msg("toast-save-workspaces-failed"));
}

const SHOW_HELP_BUTTON = filePref("show_help_button");
const [showHelpButtonSig, setShowHelpButtonSig] = createSignal(SHOW_HELP_BUTTON.defaultValue);

/** Reactive device preference for the corner "?" button (GH #926); reading is O(1).
 *  Off hides only the button: the help menu still opens from the palette and
 *  Settings → Help & diagnostics lists the same entries. */
export const showHelpButton = showHelpButtonSig;

/** One device write; failure rolls back and toasts through the shared preference writer. */
export function setShowHelpButton(on: boolean): void {
  writePreference(showHelpButtonSig, setShowHelpButtonSig, on, next => backend().setAppBool(SHOW_HELP_BUTTON.key, next), msg("toast-save-help-button-failed"));
}

const QUERY_TEXT_OPEN = filePref("query_text_open");

const MOBILE_NAV_BOTTOM = filePref("mobile_navigation_at_bottom");

const SEARCH_OPENS_HERE = filePref("search_results_open_in_this_tab");

const [reuseTabs, setReuseTabsSig] = createSignal(REUSE_TABS.defaultValue);
const [queryTextOpenSig, setQueryTextOpenSig] = createSignal(QUERY_TEXT_OPEN.defaultValue);
const [mobileNavBottom, setMobileNavBottomSig] = createSignal(MOBILE_NAV_BOTTOM.defaultValue);
const [searchOpensHere, setSearchOpensHereSig] = createSignal(SEARCH_OPENS_HERE.defaultValue);

/** Reactive: a plain click or Enter on a Search-tab result navigates the Search
 *  tab itself (GH #796) instead of opening a new tab beside it (GH #416, the
 *  default). Modifier and middle-click destinations are the shared link contract
 *  either way. Device-local, survives a restart. */
export const searchResultsOpenInThisTab = searchOpensHere;

/** Apply now and queue a device-local write; failure rolls back and toasts. O(1) plus backend write. */
export function setSearchResultsOpenInThisTab(on: boolean): void {
  writePreference(searchOpensHere, setSearchOpensHereSig, on, (next) => backend().setAppBool(SEARCH_OPENS_HERE.key, next), msg("toast-save-search-results-failed"));
}

/** Test seam: set the destination without persisting. */
export function resetSearchResultsOpenInThisTabForTests(on = false): void {
  setSearchOpensHereSig(on);
  seedPreference(searchOpensHere);
}

/** Reactive: on a phone or tablet app, Sidebar / Search / Back / Forward sit in a
 *  bottom row (GH #598) instead of the top bar (GH #716). Default off, device-local,
 *  survives a restart; desktop ignores it. */
export const mobileNavigationAtBottom = mobileNavBottom;

/** Apply now and queue a device-local write; failure rolls back and toasts. O(1) plus backend write. */
export function setMobileNavigationAtBottom(on: boolean): void {
  writePreference(mobileNavBottom, setMobileNavBottomSig, on, (next) => backend().setAppBool(MOBILE_NAV_BOTTOM.key, next), msg("toast-save-navigation-buttons-failed"));
}

/** Test seam: set the placement without persisting. */
export function resetMobileNavigationAtBottomForTests(on = false): void {
  setMobileNavBottomSig(on);
  seedPreference(mobileNavBottom);
}

/** Reactive: the query sheet's "Edit as text" pane is remembered open (GH #619
 *  item 4; default closed, device-local, survives a restart). */
export const queryTextOpen = queryTextOpenSig;

/** Apply now and queue a device-local write; failure rolls back and toasts. O(1) plus backend write. */
export function setQueryTextOpen(on: boolean): void {
  writePreference(queryTextOpenSig, setQueryTextOpenSig, on, (next) => backend().setAppBool(QUERY_TEXT_OPEN.key, next), msg("toast-save-query-text-failed"));
}

/** Test seam: set the remembered state without persisting. */
export function resetQueryTextOpenForTests(on = false): void {
  setQueryTextOpenSig(on);
  seedPreference(queryTextOpenSig);
}

/** Reactive: user navigations focus an already-open exact route instead of
 *  replacing the active tab / opening a duplicate. */
export const navReuseTabs = reuseTabs;

/** Apply now and queue a device-local write. Failure rolls back and toasts;
 * return does not confirm persistence. O(1) plus backend write. */
export function setNavReuseTabs(on: boolean): void {
  writePreference(reuseTabs, setReuseTabsSig, on, (next) => backend().setAppBool(REUSE_TABS.key, next), msg("toast-save-reuse-tabs-failed"));
}

/** Load the device preference at startup (default ON); read failure toasts and resolves. */
export async function initNavSettings(): Promise<void> {
  loadPreference(showWorkspacesSig, setShowWorkspacesSig, () => readFileBool(backend(), SHOW_WORKSPACES), v => v, renderEnglish(msg("settings-show-workspaces")));
  loadPreference(showHelpButtonSig, setShowHelpButtonSig, () => readFileBool(backend(), SHOW_HELP_BUTTON), v => v, renderEnglish(msg("settings-show-help-button")));
  loadPreference(queryTextOpenSig, setQueryTextOpenSig, () => readFileBool(backend(), QUERY_TEXT_OPEN), (v) => v, "query text preference");
  loadPreference(mobileNavBottom, setMobileNavBottomSig, () => readFileBool(backend(), MOBILE_NAV_BOTTOM), (v) => v, "navigation buttons preference");
  loadPreference(searchOpensHere, setSearchOpensHereSig, () => readFileBool(backend(), SEARCH_OPENS_HERE), (v) => v, "search results preference");
  const revision = preferenceRevision(reuseTabs);
  try {
    const value = await readFileBool(backend(), REUSE_TABS);
    if (preferenceReadCurrent(reuseTabs, revision)) { setReuseTabsSig(value); seedPreference(reuseTabs); }
  } catch {
    pushToast(msg("settings-could-not-load-tab-reuse-preference"), "error");
  }
}
