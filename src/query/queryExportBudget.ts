import { msg } from "../i18n";
/** Device-local asset allowance. A null override delegates the 1 GiB default
 * to Rust's query publisher, the single answerer for that default. Preferences
 * use the shared revision/queued-write door; failed writes roll back and toast. */
import { createSignal } from "solid-js";
import { backend } from "../backend";
import { filePref, readFileString } from "../prefs";
import { preferenceRevision, preferenceReadCurrent, seedPreference, writePreference } from "../preferenceWrites";
import { readOwned, revisionOwner } from "../owned";
import { pushToast } from "../toasts";

const SETTING = filePref("query_export_asset_budget_mib");
const [budget, applyBudget] = createSignal(decodeBudget(SETTING.defaultValue));
export const queryExportBudgetMiB = budget;
export const queryExportBudgetBytes = () => budget() === null ? undefined : budget()! * 1024 * 1024;
function normalize(value: number): number { return Math.min(1024 * 1024, Math.max(1, Math.round(value))); }
function decodeBudget(stored: string): number | null {
  const parsed = Number(stored);
  return stored.trim() && Number.isFinite(parsed) ? normalize(parsed) : null;
}
export function changeQueryExportBudgetMiB(value: number | null): void {
  if (value !== null && !Number.isFinite(value)) return;
  const next = value === null ? null : normalize(value);
  writePreference(budget, applyBudget, next, (n) => backend().setAppString(SETTING.key, n === null ? SETTING.defaultValue : String(n)), msg("toast-save-query-export-limit-failed"));
}
let loaded: Promise<void> | undefined;
/** Load once before using the setting; a concurrent preference write wins. */
export function initQueryExportBudget(): Promise<void> {
  return loaded ??= (async () => {
    const revision = preferenceRevision(budget);
    try {
      const result = await readOwned(revisionOwner(budget, revision, () => preferenceReadCurrent(budget, revision)), readFileString(backend(), SETTING));
      if (result.kind === "current") {
        applyBudget(decodeBudget(result.value));
        seedPreference(budget);
      }
    } catch { if (preferenceReadCurrent(budget, revision)) pushToast(msg("query-export-budget-could-not-load-query-export-size-limit"), "error"); }
  })();
}
