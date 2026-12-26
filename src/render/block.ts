// Helpers to derive a block's *rendered* view from its raw text. Raw stays
// authoritative (round-trip); these are computed projections.

import type { Format } from "../text/ast";
import { MARKERS, headerTokens } from "../markers";
import { BUILTIN_HIDE, acceptedPropertyLine, firstBlockSourceLine, literalBlockLine, pagePropertyEntries, type PropFormat, labelText } from "../text";
import { blockRegions, parseBlock, parserReady, refusedRead, type BlockRegions } from "../text/parse";
import { reportUiFailure } from "../uiFailure";
import {
  authored_body_json,
  __tineReinstantiate,
  linkable_property_names,
  split_linkable_property as splitLinkableProperty,
  is_render_hidden_prop as isRenderHiddenPropNative,
} from "../interface/wasm/lsdoc_wasm.js";
import { PAGE_ICON_PROPERTIES } from "../graphConfigDefaults.gen";
import { propertyKeyNorm } from "../propertyKey";
export { splitLinkableProperty };

export { MARKERS };

export { propertyKeyNorm };

// Property keys NOT shown as rendered chips (id/uuid/collapsed + Logseq internals
// + display-only keys, `tine.*`, `logseq.table.*`, and the user's
// `:block-hidden-properties`). ONE answerer for Block.tsx's live chip filter,
// body.tsx's renderProps and the static export: crates/tine-render/src/render_facets.rs,
// reached through the WASM bridge (I-12, no TS twin of the key list).
//
// The editor and both rendered surfaces share Rust's built-ins. Each rendered
// surface adds OG's editable-property exceptions; query filters are separate.

/** Whether a property key is hidden from the rendered chips: a built-in internal
 *  key (case-insensitive) OR one the user listed in `:block-hidden-properties`. */
export function isRenderHiddenProp(key: string, userHidden: readonly string[] = []): boolean {
  return isRenderHiddenPropNative(key, userHidden as string[], false);
}
export { is_render_hidden_property_identity as isRenderHiddenPropertyIdentity } from "../interface/wasm/lsdoc_wasm.js";
export function isRenderHiddenPageProp(key: string, userHidden: readonly string[] = []): boolean {
  return isRenderHiddenPropNative(key, userHidden as string[], true);
}

export function isPropertyLine(line: string): boolean {
  return acceptedPropertyLine(line) !== null;
}

/** A page-property text's properties as `[key, value]` pairs, in file order,
 *  one value per field. The grammar is text/properties.ts `pagePropertyEntries`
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
function isQuotedPagePropertyValue(value: string): boolean {
  const trimmed = value.trim();
  return trimmed.length >= 2 && trimmed.startsWith('"') && trimmed.endsWith('"');
}

/** How a property value is drawn: its page-link names (a linkable key), its source as literal text
 *  (quoted, or an icon's), or its parsed inline text. One answer for the row renderer and for Find/Replace. */
export function propertyValueFace(key: string, value: string, format: Format, linkable: readonly string[]): string[] | "literal" | "icon" | "inline" {
  const quoted = isQuotedPagePropertyValue(value);
  const names = isLinkablePropertyKey(key, linkable) && !quoted ? linkable_property_names(value, format === "org") : [];
  return names.length ? names : PAGE_ICON_PROPERTIES.includes(propertyKeyNorm(key)) ? "icon" : quoted ? "literal" : "inline";
}

/** Normalize one implicit page value for alias resolution / display. */
export function normalizeImplicitPageName(value: string): string {
  let trimmed = value.trim();
  if (trimmed.startsWith("#[[") && trimmed.endsWith("]]")) trimmed = trimmed.slice(3, -2);
  else if (trimmed.startsWith("[[") && trimmed.endsWith("]]")) trimmed = trimmed.slice(2, -2);
  else if (trimmed.startsWith("#")) trimmed = trimmed.slice(1);
  return trimmed.trim();
}

type AuthoredBody = readonly [lines: readonly string[], blankCrumb: string | null, firstLineStart: number | null];
const authoredBodies = new WeakMap<BlockRegions, AuthoredBody>();

/** Authored display lines from one raw block. The core supplies the header tokens and metadata
 * regions. Preserve inline markup, omitting metadata lines and the display heading prefix.
 * A one-line body without possible metadata uses the light header read; the core's
 * `body_lines` alone says what shows. Other bodies are projected once per retained block parse. */
function authoredBody(raw: string, format: Format): AuthoredBody {
  const needsRegions = raw.includes("\n") || raw.includes(":");
  const parsed = needsRegions ? blockRegions(raw, format) : undefined;
  const regions = parsed?.quarantined ? undefined : parsed;
  const cached = regions && authoredBodies.get(regions);
  if (cached) return cached;
  const { marker, priority } = headerTokens(raw, format, regions?.header);
  const metadata = regions
    ? [...regions.property_regions, ...regions.planning.map(token => token.line), ...regions.drawers.map(drawer => drawer.range)].flat()
    : [];
  // With no regions, the core reads the line itself in the same call, and only where it can be a heading:
  // a heading's hashes are followed by space or the line's end.
  const unread = !needsRegions && format === "md" && /#(?=[\s#]|$)/.test(raw) && !refusedRead(raw, false);
  const read = (headings: Uint32Array | undefined) => JSON.parse(authored_body_json(raw, Uint32Array.from(metadata),
    marker?.end ?? 0, priority?.start ?? 0, priority?.end ?? 0, headings)) as AuthoredBody;
  let body: AuthoredBody;
  try {
    body = read(unread ? undefined : Uint32Array.from(regions?.headings ?? []));
  } catch (error) {
    if (!unread) throw error;
    __tineReinstantiate(); // the parser gave up on this line: it shows as written
    reportUiFailure("marker-read", error);
    body = read(new Uint32Array());
  }
  if (regions) authoredBodies.set(regions, body);
  return body;
}

export function visibleBody(raw: string, format: Format): readonly string[] {
  return parserReady() ? authoredBody(raw, format)[0] : raw.split("\n");
}

/** Where the first visible body line begins in the block (UTF-8 bytes); null when it is no one run of the block's text. */
export const authoredLineStart = (raw: string, format: Format): number | null => authoredBody(raw, format)[2];

export { firstBlockSourceLine, literalBlockLine };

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

/** Preview uses the supplied task marker only when the body has a known format. */
export function authoredPreviewExcerpt(block: { raw: string; marker?: string }, format?: Format): string {
  if (!format) return block.raw;
  const { marker, raw } = block;
  const body = authoredBlockExcerpt(raw, format);
  return marker ? (body ? marker + " " + body : marker) : body;
}

/** The line that labels a block as an ancestor in a breadcrumb: its first
 * visible body line, with inline markup kept, or `…` when that line is blank.
 * Formats one block body. */
export function crumbLineLabel(raw: string, format: Format): string {
  if (!parserReady()) return literalBlockLine(raw) || "…";
  const [lines, blank] = authoredBody(raw, format);
  return blank ?? lines[0];
}

const MAX_TITLE = 32;

/** Short plain-text summary of a zoomed-into block for tab labels: drops hidden
 *  property lines and reads the first non-empty line through the parser (I-12). */
export function blockSummary(raw: string, format: PropFormat, truncate = true): string {
  const line = firstBlockSourceLine(raw, format, BUILTIN_HIDE);
  const first = line && parserReady() ? parseBlock(line, format === "org")[0] : undefined;
  const text = first && "inline" in first && Array.isArray(first.inline) ? labelText(first.inline, "bare") : line;
  const marker = first && "marker" in first && first.marker ? `${first.marker} ` : "";
  const plain = (marker + text).replace(/\s+/g, " ").trim();
  return truncate && plain.length > MAX_TITLE ? plain.slice(0, MAX_TITLE - 1).trimEnd() + "…" : plain;
}
