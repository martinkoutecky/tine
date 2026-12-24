import { settings } from "../prefs/settingsForm";
import { KNOBS, installedThemes, galleryThemes } from "../prefs/themes";
import { MEDIA_EDITORS } from "../mediaEditors";
import { COMMUNITY_REGISTRY_ENABLED, communityThemes, installedPlugins } from "../plugins";
import { spellingSetting } from "./spelling";
import { communityThemeSetting, galleryThemeSetting, installedThemeSetting, knobSetting, mediaEditorSetting, pluginSetting, type SettingDescriptor } from "../prefs/settingsForm";

/** Reactive registry snapshot. These are the same registries and descriptor
 * adapters consumed by their controls, including installs made while open. */
export function settingEntries(): SettingDescriptor[] {
  return [
    ...Object.values(settings).map(spellingSetting),
    ...KNOBS.flatMap(knob => knob.type === "heading" ? [] : [knobSetting(knob)]),
    ...MEDIA_EDITORS.map(mediaEditorSetting),
    ...galleryThemes.map(galleryThemeSetting),
    ...installedThemes().map(installedThemeSetting),
    ...(COMMUNITY_REGISTRY_ENABLED ? communityThemes().map(communityThemeSetting) : []),
    ...installedPlugins().flatMap(plugin => (plugin.manifest.settings ?? []).map(definition => pluginSetting(plugin, definition))),
  ];
}
