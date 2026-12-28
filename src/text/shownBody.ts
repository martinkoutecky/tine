// What a block shows a reader, whole and folded to its title.
import { graphConfig } from "../graphSession";
import type { Format } from "./ast";
import { headerTokens } from "../markers";
import { parseBody, stripPlanningLines } from "./facets";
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
  const body = JSON.parse(authored_body_json(raw, format === "org", Uint32Array.from(metadata),
    marker?.end ?? 0, priority?.start ?? 0, priority?.end ?? 0)) as AuthoredBody;
  if (regions) authoredBodies.set(regions, body);
  return body;
}

/** The source up to the end of the first shown line, or null: no second shown line, a body with a query (OG
 *  `block.cljs` keeps it shown), or no first line to title it (code, table, quote). */
function titleOf(raw: string, format: Format): string | null {
  if (!raw.includes("\n") || !parserReady()) return null;
  const [lines, , start] = authoredBody(raw, format);
  if (start === null || !lines.slice(1).some((line) => line.trim())) return null;
  const first = parseBlock(raw, format === "org").find((block) =>
    !(block.kind === "properties" || block.kind === "drawer" || (block.kind === "bullet" && !block.inline.length)));
  if (!first || !["bullet", "paragraph", "heading", "raw_html", "hiccup"].includes(first.kind)) return null;
  const end = raw.indexOf("\n", utf8ByteToUtf16Offset(raw, start));
  const title = raw.slice(0, end);
  return end < 0 || (queryMacroExtent(raw) && !queryMacroExtent(title)) ? null : title;
}

/** The source of the one `#+BEGIN_QUERY` container that is all the block's body, or null. The block's own rows (task
 *  word, properties, drawers, planning) may stand on either side of it; the parser says which lines are those. */
function queryContainerOf(raw: string, format: Format): string | null {
  if (!raw.includes("#+") || !parserReady()) return null;
  const [own, more] = stripPlanningLines(parseBody(raw, format), raw).filter((block) =>
    !(block.kind === "properties" || block.kind === "drawer" || ("inline" in block && !block.inline.length)));
  if (more || own?.kind !== "custom" || own.name.toLowerCase() !== "query" || !own.span) return null;
  return raw.slice(utf8ByteToUtf16Offset(raw, own.span[0]), utf8ByteToUtf16Offset(raw, own.span[1]));
}

/** What block text `raw` shows, each part read when asked for: at most one parse of the block, retained. */
export const shownBody = (raw: string, format: Format) => ({
  /** The body lines, inline markup kept; the text's own lines before the parser is ready. */
  get lines(): readonly string[] { return parserReady() ? authoredBody(raw, format)[0] : raw.split("\n"); },
  /** What labels a block whose first line is blank. */
  get blankCrumb() { return authoredBody(raw, format)[1]; },
  /** Where the first line begins (UTF-8 bytes); null when it is no one run of the text. */
  get firstLineStart() { return authoredBody(raw, format)[2]; },
  /** The source of the BEGIN_QUERY container that is its whole body, or null. */
  get queryContainer(): string | null { return queryContainerOf(raw, format); },
  /** The source a folded block still draws (GH #1135), or null when a fold hides none of its text, as in every graph
   *  without `:outliner/block-title-collapse-enabled?`. */
  get title(): string | null { return graphConfig().block_title_collapse ? titleOf(raw, format) : null; },
});
