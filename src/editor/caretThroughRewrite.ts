import { editBlock } from "../text/parse";
import type { PropFormat as Format } from "../text";

/** Where a text offset lands after `before` was rewritten into `after` by a
 *  programmatic canonicalisation (a time-tracking clock-in appended to the
 *  block, GH #741) rather than by the user typing.
 *
 *  The rewrite is treated as one replaced span: the longest common prefix and
 *  suffix are unchanged, so an offset in the prefix stays, an offset in the
 *  suffix moves by the length change, and an offset inside the replaced span
 *  goes to the end of its replacement. Cost O(min(len)). */
export function offsetThroughRewrite(before: string, after: string, offset: number): number {
  if (before === after) return offset;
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

/** Where a caret of `before` stands after a title change: at the same place of the title's text, whose line may have
 *  moved to the top, or of its own line, which may hold another date. Which line is the title is the parser's answer
 *  (an empty `append` only puts it first). O(length), one parse. */
export function caretThroughTitle(before: string, after: string, caret: number, format: Format): number {
  if (before === after) return caret;
  const from = before.split("\n"), [title, ...rows] = after.split("\n");
  const words = editBlock(before, format, { kind: "title", append: "" }).split("\n", 1)[0].trim();
  const own = from.findIndex((line) => line.trim() === words), at = before.slice(0, caret).split("\n").length - 1;
  const line = from[at], col = caret - (before.lastIndexOf("\n", caret - 1) + 1), tail = line.slice(col);
  // Blank lines above the title go, and a caret on one goes to the title.
  if (own < 0 || at === own || at < own && !line.trim()) return title.endsWith(tail) ? title.length - tail.length : offsetThroughRewrite(line, title, col);
  const kept = from.filter((text, i) => i !== own && (i > own || text.trim()));
  const index = at - (at > own ? 1 : 0) - from.slice(0, Math.min(at, own)).filter((text) => !text.trim()).length;
  const row = [index, index + rows.length - kept.length, rows.indexOf(line)].find((i) => rows[i] === line) ?? index;
  return [title, ...rows.slice(0, row)].join("\n").length + 1 + offsetThroughRewrite(line, rows[row] ?? "", col);
}
