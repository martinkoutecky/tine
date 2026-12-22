// Tine's own property keys (D-20261102-PNS, Discussion #825): every property with
// a Tine-specific meaning is `tine.<name>`. The page markers stable wrote in a
// slash form (`tine/favorites:: true` …) are still read, through the ONE alias
// table, `tine_text::tine_keys::LEGACY_KEY_ALIASES`, which the window reads
// alongside the generated graph defaults. Tine
// writes only the canonical spelling. Beta-only keys (`quote::`, `author::`,
// `export::`) were renamed with no alias: reading the old name would keep the
// collision with users' own properties.
import { propertyKeyNorm } from "./propertyKey";
import { LEGACY_KEY_ALIASES } from "./graphConfigDefaults.gen";

export { JOURNAL_SECTIONS_MARKER } from "./graphConfigDefaults.gen"; // for Settings.tsx and TodaySections.tsx, until Settings.tsx is free

/** `key` normalized, with a legacy spelling mapped to the key it stands for. */
export function canonicalPropertyKey(key: string): string {
  const norm = propertyKeyNorm(key);
  return LEGACY_KEY_ALIASES.find(([legacy]) => legacy === norm)?.[1] ?? norm;
}

/** Every spelling a reader accepts for `canonical`: itself, then its legacy spellings. */
export function keySpellings(canonical: string): string[] {
  return [canonical, ...LEGACY_KEY_ALIASES.filter(([, c]) => c === canonical).map(([legacy]) => legacy)];
}

/** Whether a page's header properties carry `marker:: true` in any accepted spelling. */
export function hasMarker(properties: readonly (readonly [string, string])[], marker: string): boolean {
  return properties.some(([key, value]) => canonicalPropertyKey(key) === marker && value.trim().toLowerCase() === "true");
}

/** The engine query locating every page marked `marker:: true`, in any accepted spelling. */
export function markerQuery(marker: string): string {
  const terms = keySpellings(marker).map((key) => `(page-property ${key} true)`);
  return terms.length === 1 ? terms[0] : `(or ${terms.join(" ")})`;
}

/** The change keys a marker reader depends on (every accepted spelling). */
export function markerChangeKeys(marker: string): string[] {
  return keySpellings(marker).map((key) => `prop:${key}`);
}
