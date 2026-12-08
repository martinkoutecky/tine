import { fold_property_keys } from "../render/wasm/lsdoc_wasm.js";
import { clearOnBindingInvalidated } from "../binding";

// The spellings one graph uses; let go with the graph.
const identitiesBySpelling = new Map<string, string>();
clearOnBindingInvalidated(() => identitiesBySpelling.clear());

/** Prepare keys in input order. O(keys), plus one core fold of the unseen key bytes. */
export function propertyKeyIdentities(keys: readonly string[]): string[] {
  const cached = keys.map((key) => identitiesBySpelling.get(key));
  if (cached.every((identity): identity is string => identity !== undefined)) return cached;
  const missing = [...new Set(keys.filter((_, index) => cached[index] === undefined))];
  fold_property_keys(missing).forEach((identity, index) => identitiesBySpelling.set(missing[index], identity));
  return keys.map((key) => identitiesBySpelling.get(key)!);
}

type Property = readonly [key: string, value: string];
const snapshots = new WeakMap<readonly Property[], ReadonlyMap<string, Property>>();

/** Identity to first authored entry. O(key bytes) on the first read of a snapshot, O(1) on reuse. */
export function propertiesByIdentity(properties: readonly Property[]): ReadonlyMap<string, Property> {
  const cached = snapshots.get(properties);
  if (cached) return cached;
  const entries = new Map<string, Property>();
  const identities = propertyKeyIdentities(properties.map(([key]) => key));
  for (const [index, identity] of identities.entries()) {
    if (!entries.has(identity)) entries.set(identity, properties[index]);
  }
  snapshots.set(properties, entries);
  return entries;
}
