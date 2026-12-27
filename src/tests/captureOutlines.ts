// Outlines whose lines look like something else: the start of a block, a heading, a table, a fence, a property.
import type { CaptureBlock } from "../captureSeed";

const LINES = ["", "", " ", "word", "two words", "1. first", "2) second", "- item", "* star", "+ plus", "-", "- ", "\t- deep", "  - in", "\ttab",
  "# head", "| a | b |", "|---|---|", "| 1 | 2 |", "```", "```js", "- [ ] box", "TODO do", "id:: 6507cd0f-0000-4000-8000-000000000001", "key:: value",
  "> quote", "#+BEGIN_QUOTE", "#+END_QUOTE", ":LOGBOOK:", ":END:", "$$", "end  ", "žluť 🐎"];

/** The outline of `seed`: at most seven levels deep. */
export function generatedOutline(seed: number): CaptureBlock[] {
  let state = seed;
  const below = (n: number) => { state = (Math.imul(state, 1103515245) + 12345) & 0x7fffffff; return (state >> 8) % n; };
  const block = (level: number): CaptureBlock => ({
    raw: Array.from({ length: 1 + below(5) }, () => LINES[below(LINES.length)]).join("\n"),
    children: level < 6 ? Array.from({ length: below(3) }, () => block(level + 1)) : [],
  });
  return Array.from({ length: 1 + below(3) }, () => block(0));
}

const one = (raw: string, ...children: CaptureBlock[]): CaptureBlock => ({ raw, children });
/** The ones that people type. */
export const OUTLINES: readonly CaptureBlock[][] = [
  [one("para1\n\npara2")],
  [one("to do\n1. open\n2. close"), one("after")],
  [one("list\n- item\n- item")],
  [one("text\n# head")],
  [one("| a | b |\n|---|---|\n| 1 | 2 |")],
  [one("```\n- x\n\n\tindented\n```", one("below"))],
  [one("task\nkey:: value\nid:: 6507cd0f-0000-4000-8000-000000000001")],
  [one("1", one("2", one("3", one("4", one("5", one("6\n\n- six")))))), one("")],
];
