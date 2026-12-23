import { propertyKeyFacts } from "../propertyKey";

/** Prepare keys in input order. O(keys), plus one core fold of the unseen key bytes. */
export function propertyKeyIdentities(keys: readonly string[]): string[] {
  return propertyKeyFacts(keys, "identity");
}

/** Whether the spelling, or its core-approved fallback for a sheet write, can start a property line. */
export function propertyKeyCanCreate(key: string, format: "md" | "org", allowFolded = false): boolean {
  const formats = propertyKeyFacts([key], "formats")[0];
  return ((formats | (allowFolded ? formats >> 2 : 0)) & (format === "org" ? 2 : 1)) !== 0;
}

type Property = readonly [key: string, value: string];
const snapshots = new WeakMap<readonly Property[], ReadonlyMap<string, Property>>();

/** Index the core's projected fields: the last row of a name is its value in force, an `id` too. O(key bytes) on the first read of a snapshot, O(1) on reuse. */
export function propertiesByIdentity(properties: readonly Property[]): ReadonlyMap<string, Property> {
  const cached = snapshots.get(properties);
  if (cached) return cached;
  const entries = new Map<string, Property>();
  const identities = propertyKeyIdentities(properties.map(([key]) => key));
  for (const [index, identity] of identities.entries()) entries.set(identity, properties[index]);
  snapshots.set(properties, entries);
  return entries;
}
