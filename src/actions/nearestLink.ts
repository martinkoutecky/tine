// "The link at the caret", for GH #274 (Ctrl+O to open a page without the mouse).
//
// Transcribed from OG rather than invented, because this is a keyboard contract
// users already have muscle memory for:
// `frontend/handler/editor.cljs` `extract-nearest-link-from-text`, driven by
// `frontend/handler/editor.cljs` `get-nearest-page-or-url` / `get-nearest-page`
// and bound at `frontend/modules/shortcut/config.cljs:214` (`:editor/follow-link`,
// `mod+o`) and `:217` (`:editor/open-link-in-sidebar`, `mod+shift+o`).
//
// Note what OG's rule actually is, because it is not "the link under the caret":
// it collects EVERY candidate in the block and picks the one NEAREST the caret,
// so a caret anywhere in a block with a single link still follows it. That is
// friendlier than it sounds and it is the behaviour people are used to.

export type NearestLinkKind = "page" | "tag" | "block" | "url";

export interface NearestLink {
  kind: NearestLinkKind;
  /** The dereferenced target: page name, tag name, block uuid, or the written destination. */
  value: string;
  /** The parser's own link, for a destination that is no page and no block. */
  link?: LinkInline;
  /** Offsets of the whole match in the source text. */
  start: number;
  end: number;
}

import { parseBlock, blockRegions } from "../text/parse";
import { nested_reference_ranges } from "../interface/wasm/lsdoc_wasm.js";
import { fileNameFormat, linkTargetName, labelText, nestedRef } from "../text";
import { utf8ToUtf16Cursor } from "../text/utf16Cursor";
import type { Block, Inline, LinkInline, ListItem, Format } from "../text/ast";
import { writtenLink } from "../names";

const isPageFile = (path: string) => [".org", ".md", ".markdown"].some((ending) => path.toLowerCase().endsWith(ending));
const rank: Record<NearestLinkKind, number> = { page: 0, block: 1, tag: 2, url: 3 };
const candidatesByAst = new WeakMap<Block[], { codec: ReturnType<typeof fileNameFormat>; links: NearestLink[] }>();

/** Nearest accepted link, using OG's whole-block distance and kind tie policy.
 * No incomplete-token fallback: unaccepted syntax has no navigation target.
 * Cost O(block bytes × links) cold when nested spans revisit source prefixes;
 * warm selection is O(accepted links) after the parser-cache lookup, allocating
 * no candidates. Parser failures throw. Candidates share the bounded AST cache. */
export function nearestLink(text: string, caret: number, options: { includeUrls?: boolean; format: Format }): NearestLink | null {
  const blocks = parseBlock(text, options.format === "org");
  const codec = fileNameFormat();
  let cached = candidatesByAst.get(blocks);
  if (!cached || cached.codec !== codec) {
    const links: NearestLink[] = [];
    collectCandidates(links, blocks, text, options.format, 0);
    cached = { codec, links: links.sort((a, b) => a.start - b.start) };
    candidatesByAst.set(blocks, cached);
  }
  let best: NearestLink | null = null, bestScore = -Infinity;
  for (const candidate of cached.links) {
    if (candidate.kind === "url" && !options.includeUrls) continue;
    const { start, end, kind } = candidate;
    const score = caret < start ? caret - start : caret > end ? end - caret : 0;
    if (
      score > bestScore ||
      (score === bestScore && best && (
        rank[kind] < rank[best.kind] ||
        (rank[kind] === rank[best.kind] && score === 0 && (end - start) < (best.end - best.start))
      ))
    ) {
      best = candidate; bestScore = score;
    }
  }
  return best;
}

function collectCandidates(candidates: NearestLink[], blocks: Block[], text: string, format: Format, base: number): void {
  const cursor = utf8ToUtf16Cursor(text);
  const considerRange = (s0: number, s1: number, kind: NearestLinkKind, value: string, link?: LinkInline) => {
    if (!value.trim()) return;
    candidates.push({ kind, value: value.trim(), start: base + cursor(s0), end: base + cursor(s1), ...(link ? { link } : {}) });
  };
  const consider = (inline: Inline, kind: NearestLinkKind, value: string, link?: LinkInline) => {
    if (inline.span) considerRange(inline.span[0], inline.span[1], kind, value, link);
  };
  const inlines = (nodes: readonly Inline[]) => {
    for (const inline of nodes) {
      if (inline.k === "tag") {
        const nested = nestedRef(inline.children);
        consider(inline, "tag", nested?.name ?? labelText(inline.children, "bare"));
        if (nested) inlines(inline.children);
      } else if (inline.k === "link") {
        const link = writtenLink(inline, format);
        // An Org `[[file:Page.org]]` is a reference to that page: renames and backlinks count it so.
        const orgPage = format === "org" && link.kind === "file" && link.target.kind !== "drive"
          && isPageFile(link.target.path) && linkTargetName(inline, true);
        if (orgPage) consider(inline, "page", orgPage);
        else if (link.kind === "page") consider(inline, "page", link.name);
        else if (link.kind === "block") consider(inline, "block", link.id);
        // A picture with nothing to show has nothing to open.
        else if (link.kind !== "refused" && !(link.kind === "image" && !link.source)) consider(inline, "url", "dest" in link ? link.dest : inline.full, inline);
        if (inline.label) inlines(inline.label);
      } else if (inline.k === "nested_link" && inline.span) {
        const [spanStart, spanEnd] = inline.span;
        const source = text.slice(cursor(spanStart), cursor(spanEnd));
        const links: [number, number, string][] = JSON.parse(nested_reference_ranges(inline.content, source, spanStart, spanEnd));
        for (const [a, b, name] of links) considerRange(a, b, "page", name);
      } else if (inline.k === "emphasis" || inline.k === "subscript" || inline.k === "superscript") inlines(inline.children);
    }
  };
  const item = (node: ListItem) => {
    if (node.name) inlines(node.name);
    walk(node.content); node.items.forEach(item);
  };
  const walk = (nodes: readonly Block[]) => {
    for (const block of nodes) {
      if ("inline" in block) inlines(block.inline);
      else if (block.kind === "quote" || block.kind === "custom") walk(block.children);
      else if (block.kind === "list") block.items.forEach(item);
      else if (block.kind === "table") {
        block.header?.forEach(inlines); block.rows.forEach((row) => row.forEach(inlines));
      }
    }
  };
  walk(blocks);
  // Accepted properties own their value spans; the same reader handles links
  // in those values. Restrict the reparse to values with possible candidates.
  const valueCursor = utf8ToUtf16Cursor(text);
  for (const property of blockRegions(text, format).properties) {
    if (!property.primary || (!property.value.includes("[") && !property.value.includes("#"))) continue;
    const offset = valueCursor(property.value_range[0]);
    const end = valueCursor(property.value_range[1]);
    const value = text.slice(offset, end);
    const valueBlocks = parseBlock(value, format === "org");
    collectCandidates(candidates, valueBlocks, value, format, base + offset);
  }
}
