import { msg } from "../i18n";
// Desktop system tray settings (GH #625). Three device-local preferences, stored
// in tine-settings.json through the generic app_bool
// door (like `native_window_frame` in nativeChrome.ts) so native startup can
// read them before any webview exists. The native side (src-tauri/src/tray.rs)
// owns what they DO; this module only names the keys, the Settings note and
// the persist-then-apply step. Absent on mobile: the native `tray_apply` reports
// `supported: false` there and the Settings section renders nothing.
import { filePref } from ".";
import { backend } from "../interface";
import { pushToast } from "../toasts";
import type { TrayStatus } from "../interface/ipc.gen";

export const TRAY_SHOW = filePref("tray_show");
export const TRAY_MINIMIZE = filePref("tray_minimize");
export const TRAY_START_MINIMIZED = filePref("tray_start_minimized");

/** The one-line Settings note: shown only when the icon was requested and the
 *  desktop could not show it. O(1). */
export function trayNote(show: boolean, status: TrayStatus | null): string | null {
  return show && status?.supported && status.problem ? status.problem : null;
}

/** Ask the native side to make the icon match the stored settings and report
 *  whether it exists. The one door for the Settings mount call (lateLanding
 *  guard: a device call with no graph or route to land in). */
export async function applyTray(): Promise<TrayStatus> {
  return backend().trayApply();
}

/** Persist one tray preference, then apply it so no restart is needed. A
 *  failed write rejects, so `writePreference` rolls the toggle back and toasts;
 *  a failed apply (the preference IS saved) toasts here and leaves the
 *  toggle where the user put it. Resolves to the fresh status. */
export async function persistTrayPreference(setting: typeof TRAY_SHOW, next: boolean): Promise<TrayStatus | void> {
  await backend().setAppBool(setting.key, next);
  try {
    return await backend().trayApply();
  } catch {
    pushToast(msg("tray-the-tray-setting-was-saved-but-could-not"), "error");
  }
}
