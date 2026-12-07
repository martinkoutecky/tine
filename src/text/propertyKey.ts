import { fold_property_keys } from "../render/wasm/lsdoc_wasm.js";

/** Prepare property keys for comparison through the core. O(key bytes). */
export const propertyKeyIdentities = fold_property_keys;

type Property = readonly [key: string, value: string];
const snapshots = new WeakMap<readonly Property[], ReadonlyMap<string, Property>>();

/** Identity to first authored entry. O(key bytes) on the first read of a snapshot, O(1) on reuse. */
export function propertiesByIdentity(properties: readonly Property[]): ReadonlyMap<string, Property> {
  const cached = snapshots.get(properties);
  if (cached) return cached;
  const entries = new Map<string, Property>();
  const identities = properties.length ? propertyKeyIdentities(properties.map(([key]) => key)) : [];
  for (const [index, identity] of identities.entries()) {
    if (!entries.has(identity)) entries.set(identity, properties[index]);
  }
  snapshots.set(properties, entries);
  return entries;
}
