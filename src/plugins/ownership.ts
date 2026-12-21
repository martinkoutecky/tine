import { bindingIdentity } from "../binding";
import { graphMeta, graphTransitioning } from "../graphSession";
import type { OwnedPluginBlockSnapshot, PluginBlockSnapshot } from "../ui";

export function capturePluginGraphOwner(): OwnedPluginBlockSnapshot["owner"] | null {
  const root = graphMeta()?.root;
  if (!root || graphTransitioning()) return null;
  return Object.freeze({ graphRoot: root, generation: bindingIdentity() });
}

export function isPluginGraphOwnerCurrent(owner: OwnedPluginBlockSnapshot["owner"]): boolean {
  return !graphTransitioning()
    && graphMeta()?.root === owner.graphRoot
    && bindingIdentity() === owner.generation;
}

export function bindPluginBlockSnapshot(block: PluginBlockSnapshot): OwnedPluginBlockSnapshot | null {
  const owner = capturePluginGraphOwner();
  if (!owner || !isPluginGraphOwnerCurrent(owner)) return null;
  return Object.freeze({ owner, block: Object.freeze({ ...block }) });
}
