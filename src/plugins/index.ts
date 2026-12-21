export { type ManagedPlugin, installedPlugins, pluginManager } from "./manager";
export { type OwnedPluginBlockSnapshot, bindPluginBlockSnapshot, capturePluginGraphOwner, isPluginGraphOwnerCurrent } from "./ownership";
export { COMMUNITY_REGISTRY_ENABLED, type RegistryTheme, communityThemes, installCommunityTheme } from "./registry";
export { type PluginSettingValue, acceptsPluginColor } from "./settings";
export { startCommunityExtensions } from "./startup";
import { registerDynamicCommands } from "../actions";
import { loadedPage, node as docNode } from "../document";
import { registerSlashCommands } from "../editor";
import { editingId } from "../editorController";
import { pluginManager } from "./manager";
import { bindPluginBlockSnapshot, capturePluginGraphOwner, isPluginGraphOwnerCurrent, type OwnedPluginBlockSnapshot } from "./ownership";

function pluginFocusedBlock(): OwnedPluginBlockSnapshot | null {
  const owner = capturePluginGraphOwner();
  if (!owner) return null;
  const id = editingId();
  const node = id ? docNode(id) : undefined;
  if (!node) return null;
  let depth = 0;
  let parentId = node.parent;
  while (parentId && docNode(parentId) && depth < 1_000) { depth++; parentId = docNode(parentId).parent; }
  const format = loadedPage(node.page)?.format === "org" ? "org" : "md";
  if (!isPluginGraphOwnerCurrent(owner)) return null;
  const owned = bindPluginBlockSnapshot({ id: node.id, raw: node.raw, parentId: node.parent, depth, format });
  if (!owned || owned.owner.graphRoot !== owner.graphRoot || owned.owner.generation !== owner.generation) return null;
  return owned;
}

registerDynamicCommands("plugins", {
  captureFocusedBlock: pluginFocusedBlock,
  commands: () => pluginManager.commands().map(({ pluginId, contribution }) => ({
    id: `plugin:${pluginId}:${contribution.id}`,
    title: contribution.title,
    defaultBinding: contribution.defaultBinding,
    run: (block?: unknown) => pluginManager.invokeCommand(pluginId, contribution.id, (block as OwnedPluginBlockSnapshot | undefined) ?? pluginFocusedBlock() ?? undefined),
  })),
});
registerSlashCommands({
  list: () => pluginManager.slashCommands().map(({ pluginId, contribution: c }) => ({ pluginId, id: c.id, title: c.title, insertText: c.insertText })),
  invoke: (pluginId, contributionId, block) => {
    const snapshot = bindPluginBlockSnapshot(block);
    return snapshot && { raw: snapshot.block.raw, isCurrent: () => isPluginGraphOwnerCurrent(snapshot.owner), run: () => pluginManager.invokeSlashCommand(pluginId, contributionId, snapshot) };
  },
});
