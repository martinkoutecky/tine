// Which lines of a list of commands fit what was typed, and how well: for the list of all commands, the search box, Help, the
// menu at `/` and the list of keys.
import { begins, holds, nameKey, pageName } from "../surface";

/** Filler words ignored when searching commands so everyday questions ("how do I get back", "delete a page") match. */
const SMALL = /^(a|an|and|are|can|do|does|for|from|get|how|i|in|is|it|me|my|of|on|or|that|the|this|to)$/i;

/** Strips small filler words from a search, falling back to the raw words if nothing else remains. */
export function meaningful(typed: string): string {
  const words = typed.trim().replace(/\?+/g, " ").split(/\s+/).filter(Boolean);
  const kept = words.filter((w) => !SMALL.test(w));
  return (kept.length ? kept : words).join(" ");
}

/** Exact match on a command's words (either raw or without small filler words). */
export const isExactCommand = (words: string, typed: string, q: string): boolean =>
  (holds(typed, words) && holds(words, typed)) || (holds(q, meaningful(words)) && holds(meaningful(words), q));

/** Chinese is written without blanks, and one leaves out what does not matter: 删除页面 for 删除此页面. */
export function inOrder(name: string, typed: string): boolean {
  if (!/\p{Script=Han}/u.test(typed)) return false;
  // in Latin letters among the signs, capitals don't count, as the core has it for names
  const key = (text: string): string => nameKey(pageName(text));
  const all = key(name);
  let at = 0;
  for (const c of key(typed).replace(/\s/g, "")) {
    at = all.indexOf(c, at) + 1;
    if (!at) return false;
  }
  return true;
}

/**
 * The smaller, the better the fit; undefined: it does not fit. -1: it is one of its names; 0: one has the same words; 1: a name begins so, letter for letter;
 * 2: without the small words; 3: every typed word stands somewhere in what it is found by; 4: the Chinese signs stand in a
 * name, in this order. `found` has the names in it.
 */
export function fit(names: readonly string[], found: string, typed: string): number | undefined {
  const q = meaningful(typed);
  // whatever fits better holds the words too, and most commands hold none of them
  if (!holds(found, q)) return names.some((name) => inOrder(name, typed)) ? 4 : undefined;
  const own = nameKey(pageName(typed));
  if (names.some((name) => nameKey(pageName(name)) === own)) return -1;
  if (names.some((name) => isExactCommand(name, typed, q))) return 0;
  if (names.some((name) => begins(name, typed))) return 1;
  if (names.some((name) => begins(meaningful(name), q))) return 2;
  return 3;
}
