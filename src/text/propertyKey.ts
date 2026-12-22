import { fold_property_keys } from "../interface/wasm/lsdoc_wasm.js";
import { clearOnBindingInvalidated } from "../binding";

// The spellings one graph uses; let go with the graph.
type PropertyKey = { identity: string; formats: number };
const factsBySpelling = new Map<string, PropertyKey>();
clearOnBindingInvalidated(() => factsBySpelling.clear());

/** Prepare keys in input order. O(keys), plus one core fold of the unseen key bytes. */
export function propertyKeyIdentities(keys: readonly string[]): string[] {
  return propertyKeyFacts(keys, "identity");
}

function propertyKeyFacts<K extends keyof PropertyKey>(keys: readonly string[], fact: K): PropertyKey[K][] {
  const cached = keys.map((key) => factsBySpelling.get(key)?.[fact]);
  if (cached.every((value): value is PropertyKey[K] => value !== undefined)) return cached;
  const missing = [...new Set(keys.filter((_, index) => cached[index] === undefined))];
  const identities = fold_property_keys(missing);
  const formats = identities.pop()!;
  identities.forEach((identity, index) => factsBySpelling.set(missing[index], { identity, formats: formats.charCodeAt(index) - 48 }));
  return keys.map((key) => factsBySpelling.get(key)![fact]);
}

/** Whether the spelling, or its core-approved fallback for a sheet write, can start a property line. */
export function propertyKeyCanCreate(key: string, format: "md" | "org", allowFolded = false): boolean {
  const formats = factsBySpelling.get(key)?.formats ?? propertyKeyFacts([key], "formats")[0];
  return ((formats | (allowFolded ? formats >> 2 : 0)) & (format === "org" ? 2 : 1)) !== 0;
}

type Property = readonly [key: string, value: string];
const snapshots = new WeakMap<readonly Property[], ReadonlyMap<string, Property>>();

/** Index the core's projected fields. O(key bytes) on the first read of a snapshot, O(1) on reuse. */
export function propertiesByIdentity(properties: readonly Property[]): ReadonlyMap<string, Property> {
  const cached = snapshots.get(properties);
  if (cached) return cached;
  const entries = new Map<string, Property>();
  const identities = propertyKeyIdentities(properties.map(([key]) => key));
  for (const [index, identity] of identities.entries()) {
    if (identity !== "id" || !entries.has("id")) entries.set(identity, properties[index]);
  }
  snapshots.set(properties, entries);
  return entries;
}
