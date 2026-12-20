import { msg } from "../i18n";
// Device-local Settings dialog size. The signal lives beyond the dialog mount
// so a remembered size applies before the next open.
import { createSignal } from "solid-js";
import { backend } from "../interface";
import { filePref, readFileBool } from "./index";
import { pushToast } from "../toasts";
import { advanceRevision, currentRevision, readOwned, revisionOwner, writeOwned } from "../owned";

const SETTING = filePref("settings_dialog_maximized");
const [maximized, setMaximized] = createSignal(SETTING.defaultValue);
const preferenceKey = {};

/** Whether Settings should occupy the near-viewport desktop geometry.
 * O(1), no I/O. */
export const settingsMaximized = maximized;

/** Remember the dialog size for future opens and launches. The current size
 * changes immediately; a failed device-local write is reported. O(1). */
export function setSettingsMaximized(on: boolean): void {
  const revision = advanceRevision(preferenceKey);
  setMaximized(on);
  void writeOwned(revisionOwner(preferenceKey, revision), backend().setAppBool(SETTING.key, on))
    .catch((error) => pushToast(msg("settings-could-not-remember-settings-size", { error: String(error) }), "error"));
}

/** Hydrate the remembered size once at startup. A user's later choice wins a
 * delayed read; read failures keep the small default and report an error. */
export async function initSettingsLayout(): Promise<void> {
  const owner = revisionOwner(preferenceKey, currentRevision(preferenceKey));
  try {
    const loaded = await readOwned(owner, readFileBool(backend(), SETTING));
    if (loaded.kind === "current") setMaximized(loaded.value);
  } catch (error) {
    pushToast(msg("settings-could-not-load-settings-size", { error: String(error) }), "error");
  }
}
