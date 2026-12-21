import type { BlockDto, Format } from "../types";
import { blockRegions } from "../text/parse";
import { loadedPage, node, noticeChangedResults, pageInstanceGeneration, resolveResultRow, ResultsTicket, type Node as ReadonlyNode, type ResultRow } from "../document";
import { bindingCurrent, captureBinding } from "../binding";

export type { ResultRow };

const mountedSynthetic = new WeakMap<BlockDto, number | null>();
/** Whether a synthetic result row (a page's properties or the prose before its
 * first block, which have no live node of their own) is live. The rule is
 * resolveResultRow's "mount" rule: live when its ticket is actionable, then kept
 * while the source page instance is unchanged, so a structural edit's epoch
 * move does not drop it; a page replacement does. */
export function syntheticResultRowLive(dto: BlockDto, page: string): boolean {
  const instance = pageInstanceGeneration(page);
  if (ResultsTicket.resultsTicketActionable(dto)) { mountedSynthetic.set(dto, instance); return true; }
  return mountedSynthetic.has(dto) && mountedSynthetic.get(dto) === instance;
}

/** An already-open property draft owns the exact live block and page instance,
 * not its old positional result. Hydration/replacement retires that ownership;
 * unrelated epochs can settle without discarding the user's input. */
export function captureResultDraft(row: ResultRow): () => ReadonlyNode | null {
  const source = resolveResultRow(row);
  const page = loadedPage(row.page);
  const binding = captureBinding();
  const instance = pageInstanceGeneration(row.page);
  return () => source && bindingCurrent(binding) && ResultsTicket.actionable()
    && loadedPage(row.page) === page && node(source.id) === source && pageInstanceGeneration(row.page) === instance ? source : null;
}

/** Deferred controls keep the opening descriptor, and resolve again at commit. */
export function resultWriteTarget(row: ResultRow): () => string | null {
  const opening = { ...row };
  const binding = captureBinding();
  const sourceAtOpen = !opening.dto ? resolveResultRow(opening) : null;
  const pageAtOpen = !opening.dto ? loadedPage(opening.page) : null;
  const instance = pageInstanceGeneration(opening.page);
  return () => {
    let source = bindingCurrent(binding) ? resolveResultRow(opening) : null;
    if (!opening.dto && (source !== sourceAtOpen || loadedPage(opening.page) !== pageAtOpen || pageInstanceGeneration(opening.page) !== instance)) source = null;
    if (!source) noticeChangedResults(1);
    return source?.id ?? null;
  };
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
