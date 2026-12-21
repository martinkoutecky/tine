// Rendering one lsdoc plain text run: render-time typography, its source-span
// attributes (click-to-caret mapping), and the marks a margin comment's quote
// puts on it (vision §3.7).

import type { JSX } from "solid-js";
import type { Inline, Span } from "../text/ast";
import type { QuotedRange } from "../comments";
import { EmojiText } from "./emoji";
import { typographic, typographicSegments } from "./typography";
import { glyphsShown } from "../inpageFind";
import { plainSpanAttrs, glyphCopyAttrs, utf8ByteToUtf16Offset } from "./spans";
import { utf8ByteLength } from "../text/utf16Cursor";

/** A plain run as text with its source span attributes. */
export function renderPlain(sourceText: string, span: Span | undefined, spanMap: Extract<Inline, { k: "plain" }>["span_map"], spanMode: boolean): JSX.Element {
  // Keep both strings for Find and settings changes. Only mapped glyph draws
  // need the temporary trigger positions, including inside rich labels.
  const draw = (text: string) => {
    const attrs = spanMode
      ? text === sourceText
        ? plainSpanAttrs(span, spanMap)
        : span && glyphCopyAttrs(sourceText, span, spanMap, typographicSegments(sourceText))
      : undefined;
    return attrs ? <span {...attrs}><EmojiText text={text} /></span> : <EmojiText text={text} />;
  };
  const glyphs = typographic(sourceText);
  if (glyphs === sourceText) return draw(sourceText);
  // Only a run with a glyph redraws when glyphsShown() changes (Find opening, the setting).
  return <>{draw(glyphsShown() ? glyphs : sourceText)}</>;
}

// A passage a margin comment quotes (vision §3.7) is marked only when it lies
// inside ONE plain text run whose text is byte-identical to its source (no span
// map): anything spanning markup or escapes keeps its ordinary rendering, and the
// comment card still shows the quote. Each piece keeps its own source span, so
// click-to-caret mapping is unchanged. `drew` hears every comment a mark is drawn
// for (a thread quoting the same passage shares its mark), so entry points know
// which threads have no highlight (`QuoteCoverage`).
export function renderQuotedPlain(s: Extract<Inline, { k: "plain" }>, ranges: readonly QuotedRange[], drew?: (commentId: string) => void): JSX.Element | null {
  if (ranges.length === 0 || !s.span || (s.span_map && s.span_map.length > 0)) return null;
  const [from, to] = s.span;
  if (utf8ByteLength(s.text) !== to - from) return null;
  const hits = ranges.filter(([start, end]) => start >= from && end <= to && end > start)
    .slice().sort((x, y) => x[0] - y[0]);
  if (hits.length === 0) return null;
  const pieces: JSX.Element[] = [];
  let byte = from;
  let at = 0;
  let last: QuotedRange | undefined;
  for (const hit of hits) {
    const [start, end, commentId] = hit;
    if (last && start === last[0] && end === last[1]) drew?.(commentId); // same passage, same mark
    if (start < byte) continue; // overlaps the previous mark: keep the first
    last = hit;
    drew?.(commentId);
    const a = utf8ByteToUtf16Offset(s.text, start - from);
    const b = utf8ByteToUtf16Offset(s.text, end - from);
    if (a > at) pieces.push(renderPlain(s.text.slice(at, a), [byte, start], undefined, true));
    pieces.push(<span class="comment-quote-anchor" data-comment-id={commentId}>{renderPlain(s.text.slice(a, b), [start, end], undefined, true)}</span>);
    byte = end;
    at = b;
  }
  if (at < s.text.length) pieces.push(renderPlain(s.text.slice(at), [byte, to], undefined, true));
  return <>{pieces}</>;
}
