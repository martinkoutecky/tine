// The lines a reader sees in one block: what the core's `body_lines` says, with header tokens and metadata left out.
import type { Format } from "./ast";
import { headerTokens } from "../markers";
import { blockRegions, parseBlock, parserReady, type BlockRegions } from "./parse";
import { queryMacroExtent } from "./queryMacro";
import { utf8ByteToUtf16Offset } from "./utf16Cursor";
import { authored_body_json } from "../interface/wasm/lsdoc_wasm.js";

type AuthoredBody = readonly [lines: readonly string[], blankCrumb: string | null, firstLineStart: number | null];
const authoredBodies = new WeakMap<BlockRegions, AuthoredBody>();

/** Authored display lines from one raw block. The core supplies the header tokens and metadata
 * regions. Preserve inline markup, omitting metadata lines and the display heading prefix.
 * A one-line body without possible metadata uses the light header read; the core's
 * `body_lines` alone says what shows. Other bodies are projected once per retained block parse. */
export function authoredBody(raw: string, format: Format): AuthoredBody {
  const needsRegions = raw.includes("\n") || raw.includes(":");
  const parsed = needsRegions ? blockRegions(raw, format) : undefined;
  const regions = parsed?.quarantined ? undefined : parsed;
  const cached = regions && authoredBodies.get(regions);
  if (cached) return cached;
  const { marker, priority } = headerTokens(raw, format, regions?.header);
  const metadata = regions
    ? [...regions.property_regions, ...regions.planning.map(token => token.line), ...regions.drawers.map(drawer => drawer.range)].flat()
    : [];
  const body = JSON.parse(authored_body_json(raw, format === "org", Uint32Array.from(metadata),
    marker?.end ?? 0, priority?.start ?? 0, priority?.end ?? 0)) as AuthoredBody;
  if (regions) authoredBodies.set(regions, body);
  return body;
}

export function visibleBody(raw: string, format: Format): readonly string[] {
  return parserReady() ? authoredBody(raw, format)[0] : raw.split("\n");
}

/** Where the first visible body line begins in the block (UTF-8 bytes); null when it is no one run of the block's text. */
export const authoredLineStart = (raw: string, format: Format): number | null => authoredBody(raw, format)[2];

/** GH #1135, `:outliner/block-title-collapse-enabled?`: the source a folded block still draws, up to the end of its
 *  first shown line (OG `block.cljs`), or null when folding hides none of its text: no second shown line, a body with a
 *  query (stays shown), or no first line to title it (code, table, quote). O(1) for a one-line block, else one parse. */
export function titleSource(raw: string, format: Format): string | null {
  if (!raw.includes("\n") || !parserReady()) return null;
  if (!visibleBody(raw, format).slice(1).some((line) => line.trim())) return null;
  const start = authoredLineStart(raw, format);
  if (start === null) return null;
  const first = parseBlock(raw, format === "org").find((block) =>
    !(block.kind === "properties" || block.kind === "drawer" || (block.kind === "bullet" && !block.inline.length)));
  if (!first || !["bullet", "paragraph", "heading", "raw_html", "hiccup"].includes(first.kind)) return null;
  const end = raw.indexOf("\n", utf8ByteToUtf16Offset(raw, start));
  const title = raw.slice(0, end);
  if (end < 0 || (queryMacroExtent(raw) && !queryMacroExtent(title))) return null;
  return title;
}
