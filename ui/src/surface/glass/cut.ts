// A long paragraph is shown as several lines (W10): wrapping one line of 100,000 characters costs ten frames a key; of the pieces, only the one that is written in costs.
// `cuts` are the places in a row's text, in rising order, where the screen has a line break and the text has none.

const PIECE = 1_000;
const LOOK_BACK = 200;
/** A piece may grow to this length before it is cut anew. */
export const TOO_LONG: number = 2 * PIECE;

/**
 * Never inside a pair of surrogates, nor before a mark that belongs to the letter in front of it, unless a piece has no other
 * letter: a thousand accents can stand on one.
 */
function betweenLetters(text: string, from: number, end: number): number {
  let at = end;
  while (at > from && /^[\uDC00-\uDFFF\p{M}\u200D]/u.test(text.slice(at, at + 1))) at--;
  if (at > from) return at;
  return /[\uDC00-\uDFFF]/.test(text.charAt(end)) ? end - 1 : end;
}

function cutParagraph(text: string, from: number, to: number, cuts: number[]): void {
  while (to - from > PIECE) {
    const end = from + PIECE;
    const blank = text.lastIndexOf(" ", end - 1);
    from = blank >= end - LOOK_BACK ? blank + 1 : betweenLetters(text, from, end);
    cuts.push(from);
  }
}

export function cutsOf(text: string): readonly number[] {
  const cuts: number[] = [];
  if (text.length <= PIECE) return cuts;
  for (let from = 0; from <= text.length; ) {
    const newline = text.indexOf("\n", from);
    const to = newline < 0 ? text.length : newline;
    cutParagraph(text, from, to, cuts);
    from = to + 1;
  }
  return cuts;
}

/** How many of the cuts `come` before a place: as they rise, all that do stand before the first that doesn't. Asked for every
 *  mark of a row, and a long row has many of both. */
export function howMany(cuts: readonly number[], come: (cut: number, before: number) => boolean): number {
  let [low, high] = [0, cuts.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (come(cuts[middle]!, middle)) low = middle + 1;
    else high = middle;
  }
  return low;
}

/** The text as it stands in the editor. */
export function withCuts(text: string, cuts: readonly number[]): string {
  if (!cuts.length) return text;
  return [0, ...cuts].map((from, i) => text.slice(from, cuts[i])).join("\n");
}

/** The text of a row, from what stands in the editor. */
export function withoutCuts(drawn: string, cuts: readonly number[]): string {
  if (!cuts.length) return drawn;
  return [0, ...cuts].map((from, i) => drawn.slice(from + i, cuts[i] === undefined ? undefined : cuts[i] + i)).join("");
}
