// Helpers to derive a block's *rendered* view from its raw text. Raw stays
// authoritative (round-trip); these are computed projections.

import type { Format } from "./ast";
import { MARKERS, headerTokens } from "../markers";
import { acceptedPropertyLine, pagePropertyEntries, splitProps, type HidePolicy } from "../text";
import { blockRegions, parserReady, type BlockRegions } from "./parse";
import { utf8ToUtf16Cursor } from "./utf16Cursor";
import {
  split_linkable_property as splitLinkableProperty,
  is_render_hidden_prop as isRenderHiddenPropNative,
} from "./wasm/lsdoc_wasm.js";
import { propertyKeyNorm } from "../propertyKey";
export { splitLinkableProperty };

export { MARKERS };

export { propertyKeyNorm };

// Property keys NOT shown as rendered chips (id/uuid/collapsed + Logseq internals
// + display-only keys, `tine.*`, `logseq.table.*`, and the user's
// `:block-hidden-properties`). ONE answerer for Block.tsx's live chip filter,
// body.tsx's renderProps and the static export: crates/tine-core/src/render_facets.rs,
// reached through the WASM bridge (I-12, no TS twin of the key list).
//
// The editor and both rendered surfaces share Rust's built-ins. Each rendered
// surface adds OG's editable-property exceptions; query filters are separate.

/** Whether a property key is hidden from the rendered chips: a built-in internal
 *  key (case-insensitive) OR one the user listed in `:block-hidden-properties`. */
export function isRenderHiddenProp(key: string, userHidden: readonly string[] = []): boolean {
  return isRenderHiddenPropNative(key, userHidden as string[], false);
}
export { is_render_hidden_property_identity as isRenderHiddenPropertyIdentity } from "./wasm/lsdoc_wasm.js";
export function isRenderHiddenPageProp(key: string, userHidden: readonly string[] = []): boolean {
  return isRenderHiddenPropNative(key, userHidden as string[], true);
}

export function isPropertyLine(line: string): boolean {
  return acceptedPropertyLine(line) !== null;
}

/** A page-property text's properties as `[key, value]` pairs, in file order,
 *  duplicates kept. The grammar is text/properties.ts `pagePropertyEntries`
 *  (fence-aware Markdown header; Org `#+KEY:` directives and `:PROPERTIES:`
 *  drawer lines, keys lowercased), the one answerer every page-property reader
 *  derives from. Cost O(text). */
export function pageProperties(
  preBlock: string | null | undefined,
  format: Format = "md"
): [string, string][] {
  return pagePropertyEntries(preBlock, format).map((entry) => [entry.key, entry.value]);
}

/** OG `property-cp`: a property in `linkable` (the backend's effective
 *  `linkable_property_keys`: built-ins plus `:property/separated-by-commas`,
 *  minus ignored-reference keys) shows each comma item as a page link. */
export function isLinkablePropertyKey(key: string, linkable: readonly string[]): boolean {
  return linkable.includes(propertyKeyNorm(key));
}

/** A whole quoted property value is literal text, including its commas. */
export function isQuotedPagePropertyValue(value: string): boolean {
  const trimmed = value.trim();
  return trimmed.length >= 2 && trimmed.startsWith('"') && trimmed.endsWith('"');
}

/** Normalize one implicit page value for alias resolution / display. */
export function normalizeImplicitPageName(value: string): string {
  let trimmed = value.trim();
  if (trimmed.startsWith("#[[") && trimmed.endsWith("]]")) trimmed = trimmed.slice(3, -2);
  else if (trimmed.startsWith("[[") && trimmed.endsWith("]]")) trimmed = trimmed.slice(2, -2);
  else if (trimmed.startsWith("#")) trimmed = trimmed.slice(1);
  return trimmed.trim();
}

const authoredBodies = new WeakMap<BlockRegions, readonly string[]>();

/** Authored display lines from one raw block. The core supplies the header tokens and metadata
 * regions. Preserve inline markup, omitting metadata lines and the display heading prefix.
 * A one-line body without possible metadata uses the light header read. Other bodies are
 * projected once per retained block parse. */
export function visibleBody(raw: string, format: Format): readonly string[] {
  const parsed = parserReady() && (raw.includes("\n") || raw.includes(":")) ? blockRegions(raw, format) : undefined;
  const regions = parsed?.quarantined ? undefined : parsed;
  const cached = regions && authoredBodies.get(regions);
  if (cached) return cached;
  // Recognize against the whole raw, as the source block does. Looking only at
  // line one mistakes `TODO\nbody` for a task and misses leading blank lines.
  const { marker, priority } = headerTokens(raw, format, regions?.header);
  const from = marker ? marker.end + (raw[marker.end] === " " ? 1 : 0) : 0;
  // The accepted priority token (only whitespace can precede it) is facet, not body text.
  const cut = priority && priority.start >= from
    ? { start: priority.start, end: priority.end + (/\s/.test(raw[priority.end] ?? "") ? 1 : 0) }
    : null;
  let meta: number[][] = [];
  if (regions) {
    const toUtf16 = utf8ToUtf16Cursor(raw);
    meta = [...regions.property_regions, ...regions.planning.map((token) => token.line), ...regions.drawers.map((drawer) => drawer.range)]
      .sort((a, b) => a[0] - b[0])
      .map(([start, end]) => [toUtf16(start), toUtf16(end)]);
  }
  let region = 0;
  const lines: string[] = [];
  let pos = 0;
  for (const line of raw.split("\n")) {
    const start = pos;
    const end = start + line.length;
    pos = end + 1;
    if (end < from) continue; // before the header token (a skipped leading line)
    while (region < meta.length && meta[region][1] <= start) region++;
    if (start >= from && region < meta.length && meta[region][0] < pos) continue;
    const head = Math.max(from - start, 0);
    lines.push(cut && cut.start >= start && cut.start <= end
      ? line.slice(head, cut.start - start) + line.slice(Math.min(cut.end, end) - start)
      : line.slice(head));
  }
  if (lines.length === 0) lines.push("");
  // Strip the heading prefix from the first line (`TODO ## x` keeps its heading after the marker).
  const heading = format === "md" ? /^(#{1,6}) /.exec(lines[0]) : null;
  if (heading) lines[0] = lines[0].slice(heading[1].length + 1);
  const first = lines.findIndex((line) => line.trim() !== "");
  const body = first === 0 ? lines : lines.slice(first);
  if (regions) authoredBodies.set(regions, body);
  return body;
}

/** Trimmed physical first line, retaining all authored syntax. */
export const literalBlockLine = (raw: string): string => raw.split("\n", 1)[0].trim();

/** First nonblank authored line after applying the supplied property policy. */
export function firstBlockSourceLine(raw: string, format: Format, hide: HidePolicy): string {
  return literalBlockLine(splitProps(raw, hide, format).visible.trimStart());
}

/** First visible body line, retaining inline markup. With no source format,
 * use the supplied text. A supplied blank fallback replaces whitespace-only text.
 * Formats one block body. */
export function authoredBlockLine(raw: string, format: Format | null | undefined, blank?: string): string {
  const line = format ? visibleBody(raw, format)[0] : raw;
  return blank === undefined || line.trim() ? line : blank;
}

/** Visible body joined for single-line displays, retaining inline markup.
 * With no source format, keep the supplied text. Formats one block body. */
export function authoredBlockExcerpt(raw: string, format: Format | null | undefined): string {
  return format ? visibleBody(raw, format).join(" ") : raw;
}

/** The line that labels a block as an ancestor in a breadcrumb: its first
 * visible body line, with inline markup kept, or `…` when that line is blank.
 * Formats one block body. */
export function crumbLineLabel(raw: string, format: Format): string { return authoredBlockLine(raw, format, "…"); }
