import { settings } from "../prefs/settingsForm";
import { settingHint } from "../prefs/settingsForm";
import { Show, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { customCssDisabled, setCustomCssDisabled } from "../prefs/themes";
import { ownedWhen, readOwned } from "../owned";
import { openCssEditor, openCssInDefaultApp } from "../prefs/cssEditor";
import { t } from "../i18n";
import { platformKind } from "../platform";
import { isMac } from "../nativeChrome";
import { openDevtools, closeSettings } from "../ui";
import { Field, Toggle } from "../prefs/settingsForm";
import { Rich } from "../i18n/Rich";

/** Settings > Appearance > Custom CSS (GH #610/#372): the affordances that
 *  make graph and device CSS discoverable and recoverable.
 *  - Both fixed files open in Tine's guarded text editor on every platform.
 *  - Live reload needs no control: the watcher re-applies outside edits.
 *  - Disable custom CSS: a session-only safe mode (never persisted).
 *  - Developer tools (desktop): the inspector, to find what styles an element. */
export function CustomCssSettings(): JSX.Element {
  let alive = true;
  onCleanup(() => { alive = false; });
  const [desktop, setDesktop] = createSignal(false);
  onMount(() => {
    void readOwned(ownedWhen(() => alive), platformKind()).then((result) => {
      if (result.kind === "current") setDesktop(result.value === "desktop");
    });
  });
  return (
    <><div class="settings-section">{t("settings-custom-css")}</div>
        <Field
          setting={settings["css-edit-graph"]}

        >
          <button class="settings-btn" onClick={() => void openCssEditor(false, closeSettings)}>
            {t("css-edit-graph")}
          </button>
          <Show when={desktop()}>
            <button class="settings-btn" onClick={() => void openCssInDefaultApp(false)}>{t("css-open-default-app")}</button>
          </Show>
        </Field>
      <Field setting={settings["css-edit-global"]}>
        <button class="settings-btn" onClick={() => void openCssEditor(true, closeSettings)}>{t("css-edit-global")}</button>
        <Show when={desktop()}>
          <button class="settings-btn" onClick={() => void openCssInDefaultApp(true)}>{t("css-open-default-app")}</button>
        </Show>
      </Field>
      <Field
        setting={settings["settings-search-disable-custom-css"]}

      >
        <Toggle on={customCssDisabled()} onClick={() => setCustomCssDisabled(!customCssDisabled())} />
      </Field>
      <Show when={desktop()}>
        <Field
          setting={settings["settings-search-developer-tools"]}
          hint={<Rich message={settingHint(settings["settings-search-developer-tools"], { platform: isMac ? "mac" : "other" })} slots={{ "kbd": (children) => <kbd>{children}</kbd> }} />}
        ><button class="settings-btn" onClick={() => openDevtools()}>{t("settings-open-developer-tools")}</button>
        </Field>
      </Show>
    </>
  );
}
