import { For, Show, createMemo, onMount, type JSX } from "solid-js";
import { msg, t } from "../i18n";
import { Rich } from "../i18n/Rich";
import { Field, settingHint, settings } from "../prefs/settingsForm";
import { languageDisplayName, loadDictionaries, spellcheckDictionaries, spellcheckLanguages, toggleSpellcheckLanguage } from "../prefs/state";
import { dictionariesOffered, spellingSetting } from "./spelling";

/** Settings → Editor → Spellcheck languages: the dictionaries to tick on
 * Linux; elsewhere only the sentence saying who checks (GH #1115). */
export function SpellcheckLanguagesSetting(): JSX.Element {
  // Re-scan installed dictionaries each time Settings opens (the user may have
  // just installed one). The rows are the union of installed ∪ already-selected,
  // so a selected-but-uninstalled language still shows (flagged) instead of
  // silently vanishing.
  onMount(() => void loadDictionaries());
  const dictRows = createMemo(() => {
    const installed = new Set(spellcheckDictionaries());
    const selected = new Set(spellcheckLanguages());
    const codes = [...new Set([...installed, ...selected])].sort((a, b) =>
      languageDisplayName(a).localeCompare(languageDisplayName(b)),
    );
    return codes.map((code) => ({
      code,
      name: languageDisplayName(code),
      selected: selected.has(code),
      installed: installed.has(code),
    }));
  });
  const setting = spellingSetting(settings["settings-ui-spellcheck-languages"]);
  return (
    <Field setting={setting} hint={<><Rich message={settingHint(setting)} /></>}>
      <Show when={dictionariesOffered()}>
        <div class="spellcheck-dicts">
          <For each={dictRows()}>
            {(row) => (
              <label class="spellcheck-dict">
                <input
                  type="checkbox"
                  checked={row.selected}
                  onChange={(e) => toggleSpellcheckLanguage(row.code, e.currentTarget.checked)}
                />
                <span class="spellcheck-dict-name">{row.name}</span>
                <code>{row.code}</code>
                <Show when={!row.installed}>
                  <span class="spellcheck-dict-missing">{t("settings-ui-not-installed")}</span>
                </Show>
              </label>
            )}
          </For>
          <Show when={dictRows().length === 0}>
            <div class="spellcheck-empty"><Rich message={msg("settings-ui-no-dictionaries-found-install-one-e-g-hunspell-en")} /></div>
          </Show>
          <button class="spellcheck-rescan" type="button" onClick={() => void loadDictionaries()}>{t("settings-ui-rescan")}</button>
        </div>
      </Show>
    </Field>
  );
}
