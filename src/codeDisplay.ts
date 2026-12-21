import { msg } from "./i18n";
/** Device-local code wrapping, shared by every rendered code card and editor.
 * Persistence is O(1); viewport capture scans mounted reading blocks.
 * Startup and changes use the existing app-settings
 * door. Failures report a toast; a delayed startup read cannot undo a user change.
 * Language/body structure remains the parser's answer, never this preference.
 */
import { createSignal } from "solid-js";
import { backend } from "./interface";
import { filePref, readFileString } from "./prefs";
import { pushToast } from "./toasts";
import { advanceRevision, currentRevision, readOwned, revisionOwner, writeOwned } from "./owned";

const SETTING = filePref("code_line_wrapping");
const slot = {};
const [codeWrapping, setWrapping] = createSignal(SETTING.defaultValue === "1");
export { codeWrapping };

export async function initCodeDisplay(): Promise<void> {
  try {
    const loaded = await readOwned(revisionOwner(slot, currentRevision(slot)), readFileString(backend(), SETTING));
    if (loaded.kind === "current") setWrapping(loaded.value === "1");
  } catch (error) {
    pushToast(msg("code-display-could-not-load-code-wrapping", { error: String(error) }), "error");
  }
}

export function changeCodeWrapping(value: boolean): void {
  // The global preference reflows every mounted surface; the reader's place (navigation/readingPlace) holds through it.
  setWrapping(value);
  const owner = revisionOwner(slot, advanceRevision(slot));
  void writeOwned(owner, backend().setAppString(SETTING.key, value ? "1" : "0"))
    .catch(error => pushToast(msg("code-display-could-not-remember-code-wrapping", { error: String(error) }), "error"));
}
