/** Code-fence state for the editor's raw-text decisions. Every answer is the parser's (I-12): lsdoc's
 *  accepted literal containers (`blockRegions(raw).literal_blocks`, fences, `#+BEGIN_SRC`, examples)
 *  presented in UTF-16, plus the one named editor-state policy of Rust `block_regions::open_fence`
 *  for a fence still being typed (no closer yet, so lsdoc forms no container). Nothing here
 *  recognizes a fence opener or closer: closer length/character, trailing blank lines, and which
 *  openers count (a `- ```js` line does not) are lsdoc's and OG's. Costs one cached parse of the
 *  text, skipped when the text holds none of the fence delimiters. */
import { blockRegions, parserReady } from "./parse";
import { utf8ToUtf16Cursor } from "./utf16Cursor";
import { literalSpans } from "./inlineLiteral";
import type { Format } from "./ast";

/** Is a code container with this authored language a calculator? Exact, as Logseq's `(= lang "calc")`: ```Calc is code. */
export const isCalcLang = (lang: string) => lang === "calc";

export interface LiteralContainer {
  kind: "src" | "example";
  /** Lower-cased language id of the info string ("" when none). */
  lang: string;
  /** Drawn and edited as a calculator ({@link isCalcLang}). */
  calc: boolean;
  /** UTF-16 offsets: whole container (trailing blank lines included, to the end of the text for an open fence). */
  start: number;
  end: number;
  /** After the opener line's newline; `raw.length + 1` when the opener ends the text. */
  openEnd: number;
  /** Start of the closer line; `raw.length + 1` for an open fence (the caret may sit at the very end). */
  closeStart: number;
  /** End of the opener's delimiter token; the info string follows it. */
  delimEnd: number;
  closed: boolean;
}

const clamp = (n: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, n));
let last: { raw: string; format: Format; fences: LiteralContainer[] } | undefined;

/** The code containers (fences, source, example) of `raw` in source order, closed ones first-class,
 *  an open fence last. Empty before the parser is ready or for a quarantined block. */
export function codeFences(raw: string, format: Format = "md"): LiteralContainer[] {
  if (!parserReady()) return [];
  if (last?.raw === raw && last.format === format) return last.fences;
  let fences: LiteralContainer[] = [];
  // Cheap pre-filter: a fence delimiter run holds a doubled character, so text with none of these
  // substrings has no fence container and no open fence (lsdoc decides the rest).
  if (raw.includes("``") || raw.includes("~~") || raw.includes("#+")) {
    const regions = blockRegions(raw, format);
    if (!regions.quarantined) {
      const at = utf8ToUtf16Cursor(raw);
      for (const b of regions.literal_blocks) {
        if (b.kind !== "src" && b.kind !== "example") continue;
        const start = at(b.range[0]);
        const delimEnd = at(b.delim_end);
        const openEnd = at(b.open_end);
        const closeStart = at(b.close_start);
        fences.push({ kind: b.kind, lang: b.lang.toLowerCase(), calc: isCalcLang(b.lang), start, end: at(b.range[1]), openEnd, closeStart, delimEnd, closed: true });
      }
      const o = regions.open_fence;
      if (o) {
        const start = at(o.start);
        const delimEnd = at(o.delim_end);
        const openEnd = at(o.open_end);
        fences.push({ kind: "src", lang: o.lang.toLowerCase(), calc: isCalcLang(o.lang), start, end: raw.length, openEnd: raw[openEnd - 1] === "\n" ? openEnd : raw.length + 1, closeStart: raw.length + 1, delimEnd, closed: false });
      }
    }
  }
  last = { raw, format, fences };
  return fences;
}

/** Whether a textarea caret offset is inside a code fence's content: strictly between the opener
 *  line and the closer line, or after the opener of a fence still being typed. */
export function caretInFence(raw: string, offset: number, format: Format = "md"): boolean {
  const at = clamp(offset, 0, raw.length);
  return codeFences(raw, format).some((f) => f.openEnd <= at && at < f.closeStart);
}

/** Whether a line that starts at `lineStart` begins inside a code fence (its closer line counts as
 *  inside), for completion triggers that must not fire in code. */
export function lineStartsInFence(raw: string, lineStart: number, format: Format = "md"): boolean {
  return codeFences(raw, format).some((f) => f.openEnd <= lineStart && lineStart <= f.closeStart);
}

/** Whether the caret is on an opening delimiter line after the delimiter token. The delimiter line
 * is outside `caretInFence` by design, but Enter/paste there must continue the source block instead
 * of splitting the outline (OG's `thing-at-point = source-block` behavior). */
export function caretOnOpeningFence(raw: string, offset: number, format: Format = "md"): boolean {
  const at = clamp(offset, 0, raw.length);
  return codeFences(raw, format).some((f) => f.delimEnd <= at && at < f.openEnd);
}

/** The double-Enter exit of a CLOSED fence: with the caret on a blank line directly above the
 *  closer line and nothing but blank lines after the closer, the text without that sentinel line. */
export function fenceExitTrim(text: string, lineStart: number, lineEnd: number, format: Format = "md"): string | null {
  const fence = codeFences(text, format).find((f) => f.closed && f.openEnd <= lineStart && f.closeStart === lineEnd + 1);
  if (!fence) return null;
  const closerEnd = text.indexOf("\n", fence.closeStart);
  if (closerEnd !== -1 && text.slice(closerEnd + 1).trim() !== "") return null;
  return text.slice(0, lineStart - 1) + text.slice(lineEnd);
}

const MATH_DELIM = "$$";

/** Display-math state after `raw[0, limit)`. Every `$$` toggles, so `$$x$$` on one line opens and
 * closes again (net outside) while a lone `$$` opens a multi-line environment. A `$$` that lsdoc
 * reads as literal source (a code fence, `` `$$` `` inline code, Org `~$$~`) toggles nothing: the
 * literal ranges are the parser's (I-12), not a scan for backticks here. */
function displayMathOpenBefore(raw: string, limit: number, format: Format): boolean {
  if (!raw.includes(MATH_DELIM)) return false;
  // lsdoc's literal ranges include math itself, whose own delimiters sit at a range's edges, so a
  // delimiter counts as literal text only when it lies strictly inside a range (code span or
  // container that opens before it and closes after it).
  // Parser block ranges include trailing line whitespace. It is outside the
  // math delimiter: counting it made a closing $$ look strictly interior to
  // its own literal range and left math open for the following prose (GH #862).
  const literals = literalSpans(raw, format, true);
  const fences = codeFences(raw, format);
  const literalAt = (p: number) =>
    literals.some(([a, b]) => a < p && p + MATH_DELIM.length < b) || fences.some((f) => f.start <= p && p < f.end);
  let open = false;
  let at = raw.indexOf(MATH_DELIM);
  while (at !== -1 && at < limit) {
    if (!literalAt(at)) open = !open;
    at = raw.indexOf(MATH_DELIM, at + MATH_DELIM.length);
  }
  return open;
}

/** Whether a caret offset sits inside an open `$$ … $$` display-math environment.
 *
 * This is a DELIBERATE DIVERGENCE FROM OG, not a parity fix (GH #278, Martin's
 * call). OG's Enter dwim recognises only ``` and `#+BEGIN_`
 * (`frontend/util/thingatpt.cljs` `admonition&src-at-point`), so pressing Enter
 * inside `$$ … $$` splits the bullet and breaks the environment there too. A
 * multi-line display-math block is one piece of content, so Tine keeps Enter
 * inside it the way it does for a code fence.
 *
 * Confined to the editor's Enter decision on purpose: the parser, the bytes on
 * disk, and property classification (`classifyLines`) are untouched, so nothing
 * about how a block is stored or read changes. `$$` inside a code fence is
 * literal text and opens nothing. */
export function caretInDisplayMath(raw: string, offset: number, format: Format = "md"): boolean {
  const at = clamp(offset, 0, raw.length);
  const inFenceLines = codeFences(raw, format).some((f) => {
    const closerEnd = f.closed ? raw.indexOf("\n", f.closeStart) : -1;
    return f.start <= at && at <= (closerEnd === -1 ? raw.length : closerEnd);
  });
  return !inFenceLines && displayMathOpenBefore(raw, at, format);
}

/** Display-math state after consuming `text` whole — for the double-Enter exit,
 * which asks "was the environment open before this blank line?". */
export function displayMathOpenAfter(text: string, format: Format = "md"): boolean {
  return displayMathOpenBefore(text, text.length, format);
}

/** Whether a line closes an open display-math environment. */
export function closesDisplayMath(line: string): boolean {
  return line.includes(MATH_DELIM);
}

/** End of editable UTF-16 payload in a closed parser fence, in constant time. */
export function codeBodyEnd(text: string, fence: LiteralContainer): number {
  const separatorSize = text.slice(fence.closeStart - 2, fence.closeStart) === "\r\n" ? 2 : 1;
  return Math.max(fence.openEnd, fence.closeStart - separatorSize);
}

/** On the info string's language: past the separator whitespace after the delimiter
 * (`#+BEGIN_SRC python`, "``` js"), so typing replaces or extends the language rather
 * than gluing text onto the delimiter. A bare Org source or example delimiter needs a
 * space when a language is typed, never just on activation. O(opener length). */
export function languageEntry(text: string, fence: LiteralContainer): { at: number; separator: string } {
  let at = fence.delimEnd;
  while (text[at] === " " || text[at] === "\t") at++;
  return { at, separator: (fence.kind === "src" || fence.kind === "example") && text.slice(fence.start, fence.delimEnd).trimStart().startsWith("#") && at === fence.delimEnd ? " " : "" };
}

/** Map a rendered fence's start byte in `text` to its language caret in this
 * fragment's visible source, or null for an unmappable span. O(fragment text),
 * cached parser regions; no writes. */
export function codeSourceCaret(text: string, format: Format, sourceByte: number): number | null {
  const start = utf8ToUtf16Cursor(text)(sourceByte);
  const fence = codeFences(text, format).find(f => f.start === start);
  return fence ? languageEntry(text, fence).at : null;
}
