import type { BlockDto, Format } from "./types";
import { blockRegions, type BlockIdentityFacts } from "./render/parse";
import { knownIdentityAbsent } from "./render/facets";

export const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function isBlockRefUuid(id: string): boolean {
  return UUID_RE.test(id);
}

export function isBlockRefSyntax(text: string): boolean {
  return text.length === 40 && text.startsWith("((") && text.endsWith("))") && UUID_RE.test(text.slice(2, -2));
}

export function blockDtoAuthoredId(block: Pick<BlockDto, "properties">): string | null {
  for (const [key, value] of block.properties ?? []) {
    if (key.trim().toLowerCase() !== "id") continue;
    const authored = value.trim();
    if (authored) return authored;
  }
  return null;
}

export function blockDtoExternalId(block: Pick<BlockDto, "id" | "properties">): string {
  return blockDtoAuthoredId(block) ?? block.id;
}

/** The block's existing durable `id` — a markdown `id:: <uuid>` trailer or an
 *  org `:PROPERTIES:` drawer `:id: <uuid>` line — case-insensitively, or null.
 *  Format-aware because in ORG `id:: x` is plain body text, NOT a property (lsdoc
 *  reads the drawer, not a `key::` line); so an org block's real id lives in its
 *  `:PROPERTIES:` drawer and must be matched there (GH #25). Optional editor
 *  facts take precedence; mismatched raw/format throws. Exact loaded parser facts
 *  skip known absence; unknown/possible ids keep the parser answer. Cost:
 *  O(block bytes) lookup, with a parse only when regions are not already cached. */
export function existingBlockId(raw: string, format: Format, facts?: BlockIdentityFacts): string | null {
  if (facts) {
    if (facts.raw !== raw || facts.format !== format) throw new Error("Identity facts belong to a different buffer");
    return facts.value?.trim() || null;
  }
  if (knownIdentityAbsent(raw, format)) return null;
  return blockRegions(raw, format).id?.value.trim() || null;
}
