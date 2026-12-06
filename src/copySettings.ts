import { msg } from "./i18n";
// Device-local copy/paste behavior preferences (persisted in tine-settings.json via
// the generic app_bool backend for atomic, WebView-independent state). Read once at
// startup by initCopySettings(); the signals drive both the copy logic
// (document's selectionMarkdown) and the Settings toggles.
//
// copyStripCollapsed: Tine default ON (drop `collapsed::` from copied text — it's
//     UI state, not content). OG keeps it → turn OFF to match Logseq.

import { createSignal } from "solid-js";
import { backend } from "./backend";
import { filePref, readFileBool } from "./prefs";
import { writePreference, seedPreference, preferenceRevision, preferenceReadCurrent } from "./preferenceWrites";
import { pushToast } from "./toasts";

const COLLAPSED = filePref("copy_strip_collapsed");
const REF_ZOOM = filePref("ref_click_zoom");

const [stripCollapsed, setStripCollapsedSig] = createSignal(COLLAPSED.defaultValue);
const [refZoom, setRefZoomSig] = createSignal(REF_ZOOM.defaultValue);

/** Reactive: strip `collapsed::` from copied text? ON = Tine default (cleaner
 *  paste); OFF = Logseq (keeps it). `id::` is always stripped regardless. */
export const copyStripCollapsed = stripCollapsed;
/** Reactive: plain-click an inline block ref → zoom into it (OG) vs scroll to it
 *  in context (Tine default OFF). */
export const refClickZoom = refZoom;

/** Apply now and queue a device-local write. Failure rolls back and toasts;
 * return does not confirm persistence. O(1) plus backend write. */
export function setRefClickZoom(on: boolean): void {
  writePreference(refZoom, setRefZoomSig, on, (next) => backend().setAppBool(REF_ZOOM.key, next), msg("toast-save-reference-click-failed"));
}

/** Apply now and queue a device-local write. Failure rolls back and toasts;
 * return does not confirm persistence. O(1) plus backend write. */
export function setCopyStripCollapsed(on: boolean): void {
  writePreference(stripCollapsed, setStripCollapsedSig, on, (next) => backend().setAppBool(COLLAPSED.key, next), msg("toast-save-copy-collapsed-failed"));
}

/** Load device preferences at startup: ref-click zoom OFF,
 * strip-collapsed ON. Failed reads toast and resolve. */
export async function initCopySettings(): Promise<void> {
  const collapsedRevision = preferenceRevision(stripCollapsed);
  const zoomRevision = preferenceRevision(refZoom);
  try {
    const value = await readFileBool(backend(), COLLAPSED);
    if (preferenceReadCurrent(stripCollapsed, collapsedRevision)) { setStripCollapsedSig(value); seedPreference(stripCollapsed); }
  } catch {
    pushToast(msg("settings-could-not-load-collapsed-copy-preference"), "error");
  }
  try {
    const value = await readFileBool(backend(), REF_ZOOM);
    if (preferenceReadCurrent(refZoom, zoomRevision)) { setRefZoomSig(value); seedPreference(refZoom); }
  } catch {
    pushToast(msg("settings-could-not-load-block-reference-preference"), "error");
  }
}
