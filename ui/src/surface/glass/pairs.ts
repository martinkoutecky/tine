// Brackets and quotes come in pairs (chapter 02, Typing): they close themselves, are stepped over, vanish together, and stand
// round what is selected. What a letter does, from the text of its line alone.

/** The text round the cursor in its line, and what is selected. */
export interface Around {
  readonly before: string;
  readonly chosen: string;
  readonly behind: string;
}

/** Instead of the letter: so much goes before the cursor and behind it, and this comes, with the cursor between. */
export interface Paired {
  readonly erase: readonly [before: number, behind: number];
  readonly before: string;
  readonly behind: string;
}

const PAIRS: Readonly<Record<string, string>> = { "(": ")", "[": "]", "{": "}", '"': '"', "`": "`" };
/** Only round what is selected; the words of a language that these stand in don't close them. */
const ROUND: Readonly<Record<string, string>> = { ...PAIRS, "'": "'", "*": "*", _: "_", "~": "~", "=": "=", "^": "^" };
/** In Org also these. */
const ROUND_IN_ORG: Readonly<Record<string, string>> = { ...ROUND, "/": "/", "+": "+" };
/** The brackets of a keyboard for Chinese: typed twice they are the plain ones, twice. */
const WIDE: Readonly<Record<string, string>> = { "【": "[", "（": "(" };

const count = (text: string, sign: string): number => text.split(sign).length - 1;

/** null: it is a letter like any other. `closes`: else only `[[` closes itself, and what is selected gets its two signs. */
export function paired(letter: string, { before, chosen, behind }: Around, closes = true, isOrg = false): Paired | null {
  if (chosen) {
    const close = (isOrg ? ROUND_IN_ORG : ROUND)[letter];
    return close ? { erase: [0, 0], before: letter, behind: close } : null;
  }
  const wide = widened(before + letter, behind);
  if (wide) return { ...wide, erase: [wide.erase[0] - letter.length, wide.erase[1]] };
  if (!closes && letter !== "[" && letter !== "]") return null;
  if (behind.startsWith(letter) && isClosing(letter, before + behind)) return { erase: [0, letter.length], before: letter, behind: "" };
  const close = PAIRS[letter];
  // the second of two like brackets closes both, also before a letter, if the first did not
  if (close && close !== letter && before.endsWith(letter) && !behind.startsWith(close) && !isClosed(letter, behind)) return { erase: [0, 0], before: letter, behind: close + close };
  if (!closes || !close || !/^(?:$|[\s)\]}>,.;:!?"'])/.test(behind)) return null;
  if (close === letter && (new RegExp(`[\\p{L}\\p{N}\\\\${letter}]$`, "u").test(before) || count(before, letter) % 2)) return null;
  // one that stands there alone is closed by this
  if (behind.startsWith(close) && count(before + behind, close) > count(before + behind, letter)) return null;
  return { erase: [0, 0], before: letter, behind: close };
}

/** Do two of the closing brackets come before any two that open? */
function isClosed(open: string, behind: string): boolean {
  const [end, next] = [behind.indexOf(PAIRS[open]!.repeat(2)), behind.indexOf(open.repeat(2))];
  return end >= 0 && (next < 0 || end < next);
}

/** It ends what is open in this line, and isn't the first half of one more. */
function isClosing(letter: string, line: string): boolean {
  const open = Object.keys(PAIRS).find((k) => PAIRS[k] === letter);
  if (open === undefined) return false;
  return open === letter ? count(line, letter) % 2 === 0 : count(line, letter) >= count(line, open);
}

/** The same if a name was written behind them since: a keyboard may begin to compose one at once. What goes before the cursor, and the name
 * comes again. */
export function widenedBefore(before: string, behind: string): (Paired & { readonly name: string }) | null {
  const name = /[^【】（）]*$/.exec(before)![0];
  const wide = widened(before.slice(0, before.length - name.length), behind);
  return wide && { ...wide, erase: [wide.erase[0] + name.length, wide.erase[1]], name };
}

/** Two full-width brackets before the cursor become plain ones; also after a word was composed. */
export function widened(before: string, behind: string): Paired | null {
  const open = WIDE[before.slice(-1)];
  if (!open || before.at(-2) !== before.at(-1)) return null;
  const closing = /^[】）]{0,2}/.exec(behind)![0].length;
  return { erase: [2, closing], before: open.repeat(2), behind: isClosed(open, behind.slice(closing)) ? "" : PAIRS[open]!.repeat(2) };
}

/** So many signs on each side of the cursor make an empty pair, which Backspace takes away whole: a bracket or a quote, or the
 * two and two of a formatting. One and one of those are letters: nothing has closed them by itself. */
export function emptyPair(before: string, behind: string, closes = true): number {
  const close = PAIRS[before.slice(-1)];
  if (!closes && close !== undefined && close !== "]") return 0;
  if (close !== undefined) return behind.startsWith(close) ? 1 : 0;
  const [left, right] = [/([*~=^])\1*$/.exec(before)?.[0], /^([*~=^])\1*/.exec(behind)?.[0]];
  return left === right && left?.length === 2 ? 2 : 0;
}
