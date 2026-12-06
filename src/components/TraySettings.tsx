import { settings } from "./settingDefinitions";
import { msg, type Msg } from "../i18n";
import { createSignal, onCleanup, onMount, Show, type JSX } from "solid-js";
import { readFileBool } from "../prefs";
import { backend } from "../backend";
import { pushToast } from "../toasts";
import type { TrayStatus } from "../backendTypes";
import { writePreference, loadPreference } from "../preferenceWrites";
import {
  TRAY_MINIMIZE,
  TRAY_SHOW,
  TRAY_START_MINIMIZED,
  applyTray,
  persistTrayPreference,
  trayNote,
} from "../tray";
import { Field, Toggle } from "./settingsField";

/** Desktop system-tray settings (GH #625): three device toggles, all off by
 *  default. Rendered only where the native side reports a tray (never on
 *  Android/iOS or in the mock). Every change persists the key and then asks
 *  the native side to create/remove the icon, so no restart is needed. */
export function TraySettings(): JSX.Element {
  const [status, setStatus] = createSignal<TrayStatus | null>(null);
  const [show, setShow] = createSignal(TRAY_SHOW.defaultValue);
  const [minimize, setMinimize] = createSignal(TRAY_MINIMIZE.defaultValue);
  const [start, setStart] = createSignal(TRAY_START_MINIMIZED.defaultValue);
  let alive = true;
  onCleanup(() => { alive = false; });

  let loaded = false;
  const load = () => {
    if (loaded) return;
    loaded = true;
    toggleShow = bind(show, setShow, TRAY_SHOW, "tray icon preference", msg("toast-save-tray-show-failed"));
    toggleMinimize = bind(minimize, setMinimize, TRAY_MINIMIZE, "minimize-to-tray preference", msg("toast-save-tray-minimize-failed"));
    toggleStart = bind(start, setStart, TRAY_START_MINIMIZED, "start-minimized preference", msg("toast-save-tray-start-failed"));
  };
  const publish = (next: TrayStatus | void) => {
    if (!alive || !next) return;
    setStatus(next);
    if (next.supported) load();
  };
  const bind = (read: () => boolean, set: (value: boolean) => void, setting: typeof TRAY_SHOW, label: string, failure: Msg) => {
    loadPreference(read, set, () => readFileBool(backend(), setting), (value) => value, label, () => alive);
    return () => writePreference(read, set, !read(), async (next) => publish(await persistTrayPreference(setting.key, next)), failure);
  };
  let toggleShow = () => {};
  let toggleMinimize = () => {};
  let toggleStart = () => {};
  onMount(() => {
    applyTray().then(publish).catch(() => { if (alive) pushToast(msg("settings-could-not-read-the-system-tray-state"), "error"); });
  });

  return (
    <Show when={status()?.supported}>
      <Field
        setting={settings["settings-prose-show-tine-in-the-system-tray"]}

      >
        <Toggle on={show()} onClick={() => toggleShow()} />
      </Field>
      <Field
        setting={settings["settings-prose-minimize-to-tray"]}

      >
        <Toggle on={minimize()} disabled={!show()} onClick={() => toggleMinimize()} />
      </Field>
      <Field
        setting={settings["settings-prose-start-minimized-to-tray"]}

      >
        <Toggle on={start()} disabled={!show()} onClick={() => toggleStart()} />
      </Field>
      <Show when={trayNote(show(), status())}>
        {(note) => <div class="settings-hint settings-field-hint" role="status" data-tray-note>{note()}</div>}
      </Show>
    </Show>
  );
}
