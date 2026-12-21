// Line presentation of the shared Rust block-region door (I-12). No recognizers.
import { blockRegions, parserReady } from "./parse";
import { utf8ByteToUtf16Offset } from "./utf16Cursor";
import type { Format } from "./ast";

export function literalBlockOfLine(raw: string, format: Format = "md"): number[] {
  const lines = raw.split("\n");
  // Before init, edits must refuse. This mask conservatively treats all bytes as
  // literal; editBlock supplies the visible refusal for structural mutations.
  if (!parserReady()) return lines.map(() => 1);
  const literal = new Array<boolean>(lines.length).fill(false);
  const starts = [0];
  for (let i = 0; i < raw.length; i++) if (raw[i] === "\n") starts.push(i + 1);
  for (const [start,end] of blockRegions(raw,format).literals) {
    const a = utf8ByteToUtf16Offset(raw,start);
    const b = utf8ByteToUtf16Offset(raw,Math.max(start,end-1));
    for (let i = 0; i < starts.length; i++) {
      if (starts[i] <= b && (i+1 === starts.length || starts[i+1] > a)) literal[i] = true;
    }
  }
  let run = 0;
  return literal.map((on,i) => on ? (i > 0 && literal[i-1] ? run : ++run) : -1);
}

const LIST_LINE_MD = /^(\s*)([+*]|\d+[.)])(\s+)(\[[ xX]\]\s+)?/;
const LIST_LINE_ORG = /^(\s*)([-+]|\d+[.)])(\s+)(\[[ xX]\]\s+)?/;

/** If the caret sits on an in-block list line (`+`/`*`/ordered in Markdown, `-`/`+`/ordered in Org),
 *  return its parts, for caret-context list editing. A line inside literal source is never a list line. */
export function listLineAt(
  text: string,
  caret: number,
  format: "md" | "org" = "md",
): { indent: string; marker: string; hasCheckbox: boolean; lineStart: number; prefixLen: number } | null {
  const lineStart = text.lastIndexOf("\n", caret - 1) + 1;
  let lineEnd = text.indexOf("\n", caret);
  if (lineEnd === -1) lineEnd = text.length;
  const re = format === "org" ? LIST_LINE_ORG : LIST_LINE_MD;
  const m = re.exec(text.slice(lineStart, lineEnd));
  if (!m) return null;
  // A line of literal source (fence, `#+BEGIN_SRC`, example, `$$`) is code, not a list: lsdoc decides (I-12).
  if (literalBlockOfLine(text, format)[text.slice(0, lineStart).split("\n").length - 1] !== -1) return null;
  return { indent: m[1], marker: m[2], hasCheckbox: !!m[4], lineStart, prefixLen: m[0].length };
}
