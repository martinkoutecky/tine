import { activeLocale, msg } from "../i18n";
// Device-local spellcheck preferences (persisted in tine-settings.json via the
// generic app_bool/app_string backend for atomic, WebView-independent state).
// Read at startup by initSpellcheckSettings(); the
// `spellcheckEnabled` signal gates the editor <textarea spellcheck> attribute,
// and `applySpellcheck` pushes the toggle + languages onto the native WebKitGTK
// spell checker live (no restart — unlike Logseq, which needs a relaunch).
//
// Defaults match Logseq: spellcheck ON, and an EMPTY language list ⇒ follow the
// OS locale. Beyond Logseq: list several locale codes (e.g. "en_US, cs_CZ") and
// WebKitGTK checks every dictionary at once, so words valid in ANY listed
// language aren't flagged — proper bilingual editing. (Each language needs its
// hunspell dictionary installed; a missing one is silently ignored.)

import { createSignal } from "solid-js";
import { backend } from "../interface";
import { filePref, readFileBool } from "./index";
import { latestOwner, readOwned } from "../owned";
import { loadPreference, writePreference } from "./preferenceWrites";
import { pushToast } from "../toasts";

const ENABLED = filePref("spellcheck_enabled");
const LANGUAGES = filePref("spellcheck_languages");

const [enabled, setEnabledSig] = createSignal(ENABLED.defaultValue);
const [languages, setLanguagesSig] = createSignal<string[]>([]);
const [dictionaries, setDictionaries] = createSignal<string[]>([]);
const dictionaryScope = {};

/** Reactive: locale codes of the spell-check dictionaries installed on this
 *  machine (from the backend), so the UI can offer a pick-list. */
export const spellcheckDictionaries = dictionaries;

/** Reactive: is spellcheck on? Gates the editor `<textarea spellcheck>`. ON by
 *  default, like Logseq. */
export const spellcheckEnabled = enabled;
/** Reactive: the selected locale codes (decoded by the native owner). Empty
 *  ⇒ follow the OS locale, like Logseq. */
export const spellcheckLanguages = languages;

function apply(): void {
  void backend().applySpellcheck(enabled(), languages())
    .catch(() => pushToast(msg("settings-could-not-apply-spellcheck-settings"), "error"));
}

/** Apply immediately; native spellcheck runs without awaiting. Queue a device
 * write; failure rolls back and toasts. Native failure also toasts. Return
 * confirms neither asynchronous result. O(1) plus native and settings calls. */
export function setSpellcheckEnabled(on: boolean): void {
  writePreference(enabled, (next) => { setEnabledSig(next); apply(); }, on,
    (next) => backend().setAppBool(ENABLED.key, next), msg("toast-save-spellcheck-failed"));
}

function setSpellcheckLanguages(value: string[]): void {
  writePreference(languages, (next) => { setLanguagesSig(next); apply(); }, value,
    (next) => backend().setAppString(LANGUAGES.key, next.join(", ")), msg("toast-save-spellcheck-languages-failed"));
}

/** Tick/untick one dictionary in the selection (preserving the others). */
export function toggleSpellcheckLanguage(code: string, on: boolean): void {
  const set = new Set(languages());
  if (on) set.add(code);
  else set.delete(code);
  setSpellcheckLanguages([...set]);
}

/** Human-readable name for a locale code via the platform's own language data —
 *  e.g. "en_US" → "English (United States)", "cs_CZ" → "Czech (Czechia)". Falls back to
 *  the raw code if Intl can't resolve it. */
export function languageDisplayName(code: string): string {
  const bcp = code.replace(/_/g, "-");
  try {
    const dn = new Intl.DisplayNames([activeLocale()], {
      type: "language",
      languageDisplay: "standard",
    });
    return dn.of(bcp) ?? code;
  } catch {
    return code;
  }
}

/** (Re)load the installed dictionaries from the backend. Cheap; call on startup
 *  and from a "Rescan" button (the user may install a dictionary mid-session). */
export async function loadDictionaries(): Promise<void> {
  const owner = latestOwner(dictionaryScope, "dictionaries");
  try {
    const result = await readOwned(owner, backend().listSpellcheckDictionaries());
    if (result.kind === "current") setDictionaries(result.value);
  } catch {
    if (owner()) {
      setDictionaries([]);
      pushToast(msg("settings-could-not-load-spellcheck-dictionaries"), "error");
    }
  }
}

/** Read device preferences into this WebView unless superseded by local writes.
 * Failed reads toast and resolve. Dictionary refresh and native application
 * run without awaiting; native failures toast. O(1) backend and native calls. */
export async function initSpellcheckSettings(): Promise<void> {
  const loadedEnabled = loadPreference(enabled, setEnabledSig, () => readFileBool(backend(), ENABLED), (v) => v, msg("settings-could-not-load-spellcheck-preference"));
  const loadedLanguages = loadPreference(languages, setLanguagesSig, () => backend().getSpellcheckLanguages(), (v) => v, msg("settings-could-not-load-spellcheck-languages"));
  await Promise.all([loadedEnabled, loadedLanguages]);
  void loadDictionaries();
  apply();
}
