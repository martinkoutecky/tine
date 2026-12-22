import type { BlockDto, Format } from "../types";
import { blockRegions } from "../text/parse";
import { resolveResultRow, type Node, type ResultRow } from "../document";

/** The row `dto` of an answer group (or of a hit, which carries the same fields). */
export function resultRow({ page, kind, path, stamp }: Pick<ResultRow, "page" | "kind" | "path"> & { stamp?: string }, dto: BlockDto): ResultRow & { dto: BlockDto } {
  return { id: dto.id, page, kind, path, stamp, dto };
}

/** `resolveResultRow` for a surface that finds its rows by their answer key: a
 * block that moved under another key stays on its answer's copy until reread. */
export function liveResultRow(row: ResultRow): Node | null {
  const live = resolveResultRow(row);
  return live?.id === row.id ? live as Node : null;
}

/** Page-property hits are synthetic read-only rows. Validate their parser-owned
 * properties against the current physical header rather than a runtime node. */
export function samePagePropertyResult(hit: BlockDto, header: string | null, format: Format): boolean {
  if (!header) return false;
  const properties = (raw: string) => blockRegions(raw, format).properties
    .filter(property => property.primary).map(property => [property.key.toLowerCase(), property.value]);
  const selected = properties(hit.raw);
  return selected.length > 0 && JSON.stringify(selected) === JSON.stringify(properties(header));
}

/** Synthetic pre-block rows have no outline locator; validate their source
 * part. `source` is where the source page's header ends and its opening text:
 * `pageOpening` for a loaded page (it holds while the header is edited), the
 * DTO preamble's `splitPagePreamble` otherwise. */
export function samePreBlockResult(hit: BlockDto, source: { properties: string | null; content: string | null }, format: Format): boolean {
  return hit.page_preamble ? source.content === hit.raw
    : samePagePropertyResult(hit, source.properties, format);
}
