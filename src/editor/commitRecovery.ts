import { onCleanup } from "solid-js";
import { node, pinPageWhileDrafting, registerEditExitGuard } from "../document";
import { msg } from "../i18n";
import { dismissToast, pushToast } from "../toasts";

/** A refused join retains the mounted buffer and uses existing error/Copy
 * recovery if its whole surface closes. Never save a projection that could
 * drop hidden history. State ends with this editor; no new persisted draft. */
export function editorCommitRecovery(
  id: string,
  editor: () => HTMLElement | undefined,
  current: () => boolean,
  text: () => string,
) {
  let release: (() => void) | undefined;
  let toast: number | undefined;
  let detail = "";
  const applied = () => { release?.(); release = undefined; };
  const report = (text: string) => {
    if (toast !== undefined) dismissToast(toast);
    // Separate editors own separate recovery copies, even for identical errors.
    // An owned dismissal also opts out of ordinary error-message deduplication.
    toast = pushToast(msg("editor-block-edit-refused", { detail }), "error", {
      copyText: text, onDismiss: () => { toast = undefined; },
    });
  };
  onCleanup(() => {
    // Routing/reload can remove the whole surface despite an edit-mode hold.
    // Retain the final buffer even if the earlier error was dismissed.
    const ref = editor();
    if (release && ref) report(text());
    applied();
  });
  const recovery = {
    applied,
    held: () => release !== undefined,
    /** Runs a commit's join: success releases a held edit, a throw is refused. */
    join<T>(run: () => T, text: string): T {
      let value: T;
      try { value = run(); } catch (error) { return recovery.refused(error, text); }
      applied();
      return value;
    },
    refused(error: unknown, text: string): never {
      if (!release) {
        const unpin = pinPageWhileDrafting(() => node(id)?.page);
        const unguard = registerEditExitGuard(() => {
          const ref = editor();
          if (!ref?.isConnected || !current()) return true;
          ref.focus();
          return false;
        });
        // A successful join can still be staging a synchronous outline patch.
        release = () => { unguard(); queueMicrotask(unpin); };
      }
      detail = error === "identity-change" ? "" : String(error);
      report(text);
      // Commit-first keyboard/blur/structural callers must stop here too.
      throw error;
    },
  };
  return recovery;
}
