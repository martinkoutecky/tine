import { msg } from "../i18n";
// Device-local policy for the `[[…]]` / `#…` completion default action. This is
// deliberately app UI state (tine-settings.json), not graph configuration.
import { createSignal } from "solid-js";
import { backend } from "../backend";
import { filePref, readFileString } from "../prefs";
import { latestOwner, readOwned } from "../owned";
import type { LinkAutocompletePolicy } from "./autocomplete";
import { writePreference, seedPreference } from "../preferenceWrites";
import { pushToast } from "../toasts";

export type { LinkAutocompletePolicy } from "./autocomplete";

const POLICY = filePref("link_autocomplete_policy");
const validPolicies = new Set<LinkAutocompletePolicy>(["adaptive", "existing", "typed"]);
const [policy, setPolicy] = createSignal(migrateLinkAutocompletePolicy(POLICY.defaultValue, filePref("link_first_match").defaultValue));
// `initLinkDefault` is called again whenever persistent Quick Capture is shown.
// Reads can overlap, so only the most recently started refresh may mutate this
// WebView's shared signal. A direct Settings update also invalidates older reads.
const refreshScope = {};

export const linkAutocompletePolicy = policy;

/** Pure, restart-stable migration for the former boolean preference. A legacy
 * true meant prefer an existing match; false/missing was historically called
 * "OG" but now maps to the actual OG adaptive behavior. */
export function migrateLinkAutocompletePolicy(value: unknown, legacy?: boolean | null): LinkAutocompletePolicy {
  if (typeof value === "string" && validPolicies.has(value as LinkAutocompletePolicy)) {
    return value as LinkAutocompletePolicy;
  }
  return legacy === true ? "existing" : "adaptive";
}

/** Apply now and queue the generic string key only. A failed write rolls back
 * and toasts; return does not confirm persistence. O(1) plus backend write. */
export function setLinkAutocompletePolicy(next: LinkAutocompletePolicy): void {
  latestOwner(refreshScope, "policy");
  writePreference(policy, setPolicy, next, (value) => backend().setAppString(POLICY.key, value), msg("toast-save-link-autocomplete-failed"));
}

/** Refresh this WebView from the device-local string key; Quick Capture refreshes
 * on each show. Missing or invalid values fall back to the legacy boolean
 * (true = existing, otherwise adaptive), possibly writing a migrated string.
 * Only the latest refresh applies. Read errors toast and resolve. O(1) reads
 * plus an optional migration write. */
export async function initLinkDefault(): Promise<void> {
  const owner = latestOwner(refreshScope, "policy");
  const applyIfCurrent = (next: LinkAutocompletePolicy) => {
    if (owner()) { setPolicy(next); seedPreference(policy); }
  };
  try {
    const storedResult = await readOwned(owner, readFileString(backend(), POLICY));
    if (storedResult.kind === "stale") return;
    const stored = storedResult.value;
    if (validPolicies.has(stored as LinkAutocompletePolicy)) {
      applyIfCurrent(stored as LinkAutocompletePolicy);
      return;
    }
    let legacy: boolean | undefined;
    try {
      const result = await readOwned(owner, backend().getLinkFirstMatch());
      if (result.kind === "stale") return;
      legacy = result.value;
    } catch {
      if (owner()) pushToast(msg("editor-could-not-load-legacy-link-preference"), "error");
    }
    const migrated = migrateLinkAutocompletePolicy(stored, legacy);
    applyIfCurrent(migrated);
    if (legacy !== undefined && owner()) {
      void backend().setAppString(POLICY.key, migrated)
        .catch(() => pushToast(msg("editor-could-not-save-migrated-link-autocomplete-policy"), "error"));
    }
  } catch {
    applyIfCurrent("adaptive");
    pushToast(msg("editor-could-not-load-link-autocomplete-policy"), "error");
  }
}
