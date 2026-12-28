import { takeHistoryEditorSelectionFor } from "../document";

/** Where a text offset lands after `before` was rewritten into `after` by something other than the user's typing: a
 *  time-tracking clock-in appended to the block (GH #741), or another program's change of the block that is open.
 *
 *  The caret stays behind the letter it stands behind. The words both texts have, in order, are unchanged, so an offset
 *  in or right behind one of them moves with it; between two of them the stretch is one replaced span ([`inSpan`]).
 *  Cost O(words of `before` × words of `after`), O(length) beyond a million pairs, where the whole text is one span. */
export function offsetThroughRewrite(before: string, after: string, offset: number): number {
  if (before === after) return offset;
  const a = words(before), b = words(after), width = b.length + 1;
  if (a.length * b.length > 1e6) return inSpan(before, after, offset);
  // How many words the texts have in common from word i of `before` and word j of `after` on.
  const common = new Uint32Array((a.length + 1) * width);
  for (let i = a.length; i--;) for (let j = b.length; j--;) {
    const at = i * width + j;
    common[at] = a[i] === b[j] ? common[at + width + 1] + 1 : Math.max(common[at + width], common[at + 1]);
  }
  // x and y: the offsets of the words i and j; the open stretch began at fromX and fromY.
  let i = 0, j = 0, x = 0, y = 0, fromX = 0, fromY = 0;
  for (;;) {
    const ends = i === a.length && j === b.length;
    if (ends || i < a.length && j < b.length && a[i] === b[j]) {
      if (offset <= x) return fromY + inSpan(before.slice(fromX, x), after.slice(fromY, y), offset - fromX);
      if (ends) return y;
      if (offset <= x + a[i].length) return y + offset - x;
      x += a[i++].length; y += b[j++].length;
      fromX = x; fromY = y;
    } else if (j < b.length && (i === a.length || common[i * width + j + 1] >= common[(i + 1) * width + j])) y += b[j++].length;
    else x += a[i++].length;
  }
}

/** The words, line ends and blanks of `text`, one after the other; in Chinese and Japanese each sign is a word. */
const words = (text: string): string[] =>
  text.match(/\n|[^\S\n]+|[\u3040-\u30ff\u3400-\u9fff\uf900-\ufaff]|[^\s\u3040-\u30ff\u3400-\u9fff\uf900-\ufaff]+/gu) ?? [];

/** One replaced span: the longest common prefix and suffix are unchanged, so an offset in the prefix stays, one in the
 *  suffix moves by the length change, and one between them goes to the end of the replacement. */
function inSpan(before: string, after: string, offset: number): number {
  const limit = Math.min(before.length, after.length);
  let prefix = 0;
  while (prefix < limit && before.charCodeAt(prefix) === after.charCodeAt(prefix)) prefix++;
  let suffix = 0;
  while (
    suffix < limit - prefix &&
    before.charCodeAt(before.length - 1 - suffix) === after.charCodeAt(after.length - 1 - suffix)
  ) suffix++;
  if (offset <= prefix) return offset;
  if (offset >= before.length - suffix) return offset + after.length - before.length;
  return after.length - suffix;
}

/** The selection the editor of block `id` opens with after a replay, a move or another program's change of the page. One
 *  that counts in the text the block had before such a change (`before`) goes between the same letters of the text `now`
 *  in the editor; `visible` gives a block's text as this editor shows it. */
export function takeSelectionThroughRewrite(id: string, surface: string, now: string, visible: (raw: string) => string) {
  const taken = takeHistoryEditorSelectionFor(id, surface);
  if (taken?.before === undefined) return taken;
  const was = visible(taken.before), at = (offset: number) => offsetThroughRewrite(was, now, offset);
  return { start: at(taken.start), end: at(taken.end), codeBodyStart: taken.codeBodyStart === undefined ? undefined : at(taken.codeBodyStart) };
}
