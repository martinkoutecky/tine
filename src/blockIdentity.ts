import type { Format } from "./types";
import type { Inline } from "./text/ast";
import { is_block_id, parse_inline_json } from "./interface/wasm/lsdoc_wasm.js";
import { blockRegions, parserReady, type BlockIdentityFacts } from "./text/parse";
import { knownIdentityAbsent } from "./text";

/** Whether a reference can name a block by `id`: the core's one shape (`AuthoredId::parse`). */
export { is_block_id as isBlockRefUuid } from "./interface/wasm/lsdoc_wasm.js";

/** Whether the parser reads `text` as one bare `((id))` with an id a block can have. O(1): any other length is refused unread. */
export function isBlockRefSyntax(text: string): boolean {
  if (text.length !== 40 || !text.startsWith("((") || !parserReady()) return false;
  const [link, more] = (JSON.parse(parse_inline_json(text, false)) ?? []) as Inline[];
  return !more && link?.k === "link" && !link.label && link.url.type === "block_ref" && is_block_id(link.url.v);
}

/** The parser's first nonblank authored ID, including Markdown and Org drawers.
 *  Format-aware because in ORG `id:: x` is plain body text, NOT a property (lsdoc
 *  reads the drawer, not a `key::` line); so an org block's real id lives in its
 *  `:PROPERTIES:` drawer and must be matched there (GH #25). Optional editor
 *  facts take precedence; mismatched raw/format throws. Exact loaded parser facts
 *  skip known absence; unknown/possible ids keep the parser answer. Cost:
 *  O(block bytes) lookup, with a parse only when regions are not already cached. */
export function existingBlockId(raw: string, format: Format, facts?: BlockIdentityFacts): string | null {
  if (facts) {
    if (facts.raw !== raw || facts.format !== format) throw new Error("Identity facts belong to a different buffer");
    return facts.value;
  }
  if (knownIdentityAbsent(raw, format)) return null;
  return blockRegions(raw, format).id?.value ?? null;
}
