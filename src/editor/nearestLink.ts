// "The link at the caret", for GH #274 (Ctrl+O to open a page without the mouse).
//
// Transcribed from OG rather than invented, because this is a keyboard contract
// users already have muscle memory for:
// `frontend/util/thingatpt.cljs` `extract-nearest-link-from-text`, driven by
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
  /** The dereferenced target: page name, tag name, block uuid, or the URL. */
  value: string;
  file?: true;
  /** Offsets of the whole match in the source text. */
  start: number;
  end: number;
}

import { parseBlock, blockRegions } from "../render/parse";
import { nested_reference_ranges } from "../render/wasm/lsdoc_wasm.js";
import { fileNameFormat, linkTargetName } from "../render/pageRefs";
import { inlineLabel } from "../render/inlineLabel";
import { utf8ToUtf16Cursor } from "../render/utf16Cursor";
import type { Block, Inline, ListItem, Format } from "../render/ast";
import { localTarget } from "../names";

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
    cached = { codec, links: collectCandidates(text, blocks, options.format ?? "md") };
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

function collectCandidates(text: string, blocks: Block[], format: Format): NearestLink[] {
  const candidates: NearestLink[] = [];
  const cursor = utf8ToUtf16Cursor(text);
  const considerRange = (s0: number, s1: number, kind: NearestLinkKind, value: string, file = false) => {
    if (!value.trim()) return;
    candidates.push({ kind, value: value.trim(), start: cursor(s0), end: cursor(s1), ...(file ? { file: true as const } : {}) });
  };
  const consider = (inline: Inline, kind: NearestLinkKind, value: string, file = false) => {
    if (inline.span) considerRange(inline.span[0], inline.span[1], kind, value, file);
  };
  const inlines = (nodes: readonly Inline[]) => {
    for (const inline of nodes) {
      if (inline.k === "tag") consider(inline, "tag", inlineLabel(inline.children, "bare"));
      else if (inline.k === "link" && !inline.image) {
        const url = inline.url;
        if (url.type === "page_ref" || url.type === "search" || url.type === "file") {
          const check = url.type === "file" || (format === "org" && url.type === "page_ref" && (url.v.includes(":") || url.v.includes("%")));
          const refused = check && localTarget({ url, full: inline.full }, format === "org" ? (inline.label?.length ? "org-link" : "org-bare") : "md-link").route.kind === "refused_malformed";
          if (!refused) {
            const name = linkTargetName(url.type, url.v, inline.label ? inlineLabel(inline.label, "bare") : "", format === "org");
            if (name) consider(inline, "page", name, url.type === "file");
          }
        }
        else if (url.type === "block_ref") consider(inline, "block", url.v);
        else if (url.type === "complex") {
          const target = localTarget({ url, full: inline.full }, format === "org" ? (inline.label?.length ? "org-link" : "org-bare") : "md-link");
          if (target.route.kind !== "refused_malformed") consider(inline, "url", target.dest);
        }
        if (inline.label) inlines(inline.label);
      } else if (inline.k === "nested_link" && inline.span) {
        const [spanStart, spanEnd] = inline.span;
        const ranges = nested_reference_ranges(inline.content);
        if (ranges.length === 0) {
          considerRange(spanStart, spanEnd, "page", inline.content);
        } else {
          const exact = text.slice(cursor(spanStart), cursor(spanEnd)) === inline.content;
          const inner = utf8ToUtf16Cursor(inline.content);
          for (let i = 0; i + 1 < ranges.length; i += 2) {
            const n0 = ranges[i], n1 = ranges[i + 1];
            const name = inline.content.slice(inner(n0), inner(n1));
            if (exact) considerRange(spanStart + n0 - 2, spanStart + n1 + 2, "page", name);
            else considerRange(spanStart, spanEnd, "page", name);
          }
        }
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
    for (const candidate of collectCandidates(value, valueBlocks, format)) {
      candidates.push({ ...candidate, start: offset + candidate.start, end: offset + candidate.end });
    }
  }
  candidates.sort((a, b) => a.start - b.start);
  return candidates;
}
