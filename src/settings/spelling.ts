// What Settings says about spell checking on each system (GH #1115). Tine picks
// dictionaries only on Linux (spellcheck.rs); elsewhere the system checks.
import { msg } from "../i18n";
import { operatingSystem } from "../nativeChrome";
import type { SettingDescriptor } from "../prefs/settingsForm";

const SYSTEM_NAMES = { windows: "Windows", macos: "macOS", android: "Android", ios: "iOS" } as const;

export const dictionariesOffered = (): boolean => operatingSystem() === "linux";

/** `setting` with the description that is true on this system, for the field
 * and for Settings search alike; any other setting is returned as it is. */
export function spellingSetting(setting: SettingDescriptor): SettingDescriptor {
  const os = operatingSystem();
  if (os === "linux") return setting;
  if (setting.id === "settings-ui-spellcheck-languages") {
    return { ...setting, description: msg("settings-spelling-checked-by-system", { system: SYSTEM_NAMES[os] }) };
  }
  if (setting.id === "settings-ui-spell-checker" && (os === "android" || os === "ios")) {
    return { ...setting, description: msg("settings-spelling-underline-on-a-phone") };
  }
  return setting;
}
