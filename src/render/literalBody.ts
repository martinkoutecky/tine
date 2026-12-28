import type { Span } from "../text/ast";

const UTF8 = new TextEncoder();
/** Symmetric delimiter body span for inline code/verbatim; shared with spans.ts. */
export function literalBodySpan(text: string, span: Span | undefined): Span | undefined {
  if (!span) return undefined;
  const extra = span[1] - span[0] - UTF8.encode(text).length;
  if (extra < 2 || extra % 2 !== 0) return undefined;
  const delimiter = extra / 2;
  return [span[0] + delimiter, span[1] - delimiter];
}
