import { fold_property_keys } from "./interface/wasm/lsdoc_wasm.js";
import { clearOnBindingInvalidated } from "./binding";

// The spellings one graph uses; let go with the graph.
type PropertyKey = { identity: string; formats: number };
const factsBySpelling = new Map<string, PropertyKey>();
clearOnBindingInvalidated(() => factsBySpelling.clear());

/** What the core answers about each key, in input order. O(keys), plus one core call over the unseen keys. */
export function propertyKeyFacts<K extends keyof PropertyKey>(keys: readonly string[], fact: K): PropertyKey[K][] {
  const cached = keys.map((key) => factsBySpelling.get(key)?.[fact]);
  if (cached.every((value): value is PropertyKey[K] => value !== undefined)) return cached;
  const missing = [...new Set(keys.filter((_, index) => cached[index] === undefined))];
  const identities = fold_property_keys(missing);
  const formats = identities.pop()!;
  identities.forEach((identity, index) => factsBySpelling.set(missing[index], { identity, formats: formats.charCodeAt(index) - 48 }));
  return keys.map((key) => factsBySpelling.get(key)![fact]);
}

/** One key's comparison form: the core's fold (`tine_base::property_key::fold_property_key`). */
export function propertyKeyNorm(key: string): string {
  return factsBySpelling.get(key)?.identity ?? propertyKeyFacts([key], "identity")[0];
}
