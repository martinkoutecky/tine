import type { BlockDto, Format } from "./types";
import { blockRegions, type BlockIdentityFacts, type RegionProperty } from "./render/parse";
import { knownIdentityAbsent } from "./render/facets";

/**
 * The durable identity shipped by the backend for a block result. The DTO's
 * `id` remains the live/runtime identity; its authored `id` property is what
 * persisted references and routes must carry.
 */
export function blockDtoExternalId(block: Pick<BlockDto, "id" | "properties">): string {
  for (const [key, value] of block.properties ?? []) {
    if (key.trim().toLowerCase() !== "id") continue;
    const authored = value.trim();
    if (authored) return authored;
  }
  return block.id;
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

// Paste's reads of a row's value (its ids, its fold, a translated row) take the text after the row's delimiter,
// not the parser's value, which skips characters (U+001A, a byte-order mark, edge spaces) that text keeps.
const RUST_LEAD = /^(?:[^\S\uFEFF]|\u0085)+/;
const RUST_TAIL = /(?:[^\S\uFEFF]|\u0085)+$/;
/** Rust's `trim` (Unicode White_Space: JavaScript's `\s` but U+FEFF, and U+0085). */
export const rustTrim = (text: string) => text.replace(RUST_LEAD, "").replace(RUST_TAIL, "");
/** Each row's text after its delimiter (`::`, or the `:` after a drawer entry's or a `#+` directive's key) to its
 *  line end, the terminator dropped; `lead`: with the leading space Rust's `trim_start` drops, unless that is all
 *  of it, also dropped. O(block bytes). */
export function rowTextsAfterDelimiter(raw: string, rows: readonly RegionProperty[], lead = false): string[] {
  const bytes = new TextEncoder().encode(raw);
  const decoder = new TextDecoder();
  return rows.map((row) => {
    const before = bytes[row.key_range[0] - 1];
    const delimiter = before === 0x3a || before === 0x2b ? 1 : 2;
    const text = decoder.decode(bytes.subarray(row.key_range[1] + delimiter, row.line[1])).replace(/\r?\n$/, "");
    return lead ? text.replace(RUST_LEAD, "") || text : text;
  });
}
/** The id paste reads for `raw`: its first primary id row's text after the delimiter, trimmed, or null. */
export function pastedBlockId(raw: string, format: Format): string | null {
  const id = blockRegions(raw, format).id;
  return id ? rustTrim(rowTextsAfterDelimiter(raw, [id])[0]).trim() || null : null;
}

const reservedIds = new WeakMap<ReturnType<typeof blockRegions>, readonly string[]>();
/** Conservative collision policy: reserve every parser-accepted id property,
 * including a recognized drawer of the other format or a non-primary drawer.
 * Unlike external identity (existingBlockId), reservation is not publication.
 * Literal id examples are never properties. O(block bytes) cold; warm reads
 * reuse the parser's bounded cache and allocate nothing. */
export function acceptedBlockIdentityClaims(raw: string, format: Format): readonly string[] {
  const regions = blockRegions(raw, format);
  let ids = reservedIds.get(regions);
  if (!ids) {
    const rows = regions.properties.filter((property) => property.key.toLowerCase() === "id");
    ids = rowTextsAfterDelimiter(raw, rows).map((text) => rustTrim(text).trim()).filter(Boolean);
    reservedIds.set(regions, ids);
  }
  return ids;
}
