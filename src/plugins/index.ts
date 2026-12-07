export { type ManagedPlugin, installedPlugins, pluginManager } from "./manager";
export { type OwnedPluginBlockSnapshot, bindPluginBlockSnapshot, capturePluginGraphOwner, isPluginGraphOwnerCurrent } from "./ownership";
export { COMMUNITY_REGISTRY_ENABLED, type RegistryTheme, communityThemes, installCommunityTheme } from "./registry";
export { type PluginSettingValue, acceptsPluginColor } from "./settings";
export { startCommunityExtensions } from "./startup";
export { PluginsTab } from "./view/PluginsTab";
