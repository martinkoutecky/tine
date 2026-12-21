import { createContext } from "solid-js";
import { existingBlockId } from "../blockIdentity";
import { pushToast } from "../toasts";
import { t } from "../i18n";
import type { BlockDto, PageDto, PageKind } from "../types";
import { formatForPage, loadedPage, node, pageRoots, type ReadonlyNode } from "./model";
import { pageInstanceGeneration } from "./instance";
import { ResultsTicket } from "./queryResultsEpoch";
import { bindingCurrent, captureBinding } from "../binding";

export interface ResultRow { id: string; page: string; kind?: PageKind; path?: string; dto?: BlockDto; detached?: boolean }
const mounted = new WeakMap<BlockDto, { source: ReadonlyNode; instance: number | null }>();
const dtoIndexes = new WeakMap<PageDto, Map<string, BlockDto[]>>();
function dtoIndex(page: PageDto): Map<string, BlockDto[]> {
  let index = dtoIndexes.get(page);
  if (index) return index;
  index = new Map();
  const visit = (blocks: BlockDto[]) => { for (const block of blocks) {
    const matches = index!.get(block.id) ?? []; matches.push(block); index!.set(block.id, matches);
    visit(block.children);
  } };
  visit(page.blocks); dtoIndexes.set(page, index); return index;
}

/** A shallow reference has no live write ticket. Export only a unique exact source. */
resolveResultRow.reference = (row: BlockDto, page: PageDto): BlockDto | null => {
  const matches = dtoIndex(page).get(row.id);
  return matches?.length === 1 && matches[0].raw === row.raw ? matches[0] : null;
};

/** I-12: the only result -> live-node boundary. An already promoted node is
 * a live object, retained while its editor has ordinary unpublished input.
 * New promotions and actions require settled provenance; structural changes
 * retire retained objects too. Authored identities resolve uniquely. */
export function resolveResultRow(row: ResultRow, mode?: "action" | "mount"): ReadonlyNode | null;
export function resolveResultRow(row: ResultRow, mode: "action", sourcePage: PageDto & { id?: string }): BlockDto | null;
export function resolveResultRow(row: ResultRow, mode: "action" | "mount" = "action", sourcePage?: PageDto & { id?: string }): ReadonlyNode | BlockDto | null {
  if (row.detached) return null;
  if (sourcePage) {
    if (!row.dto || sourcePage.name !== row.page || sourcePage.kind !== row.kind || (row.path && sourcePage.id !== row.path)) return null;
    const format = sourcePage.format ?? "md";
    const index = dtoIndex(sourcePage);
    if (ResultsTicket.resultsTicketActionable(row.dto)) {
      const matches = index.get(row.dto.id) ?? [];
      return matches.length === 1 ? matches[0] : null;
    }
    const durable = existingBlockId(row.dto.raw, format);
    // Authored identity survives replacement, not a held or in-flight change.
    if (!durable || !ResultsTicket.actionable()) return null;
    const matches: BlockDto[] = [];
    const visit = (blocks: BlockDto[]) => { for (const block of blocks) {
      if (durable ? existingBlockId(block.raw, format) === durable : block.id === row.dto!.id) matches.push(block);
      visit(block.children);
    } };
    visit(sourcePage.blocks);
    return matches.length === 1 ? matches[0] : null;
  }
  const page = loadedPage(row.page);
  if (!page || (row.kind && page.kind !== row.kind) || (row.path && page.id !== row.path)) return null;
  if (!row.dto) { const source = node(row.id); return source?.page === row.page ? source : null; }
  const retained = mode === "mount" ? mounted.get(row.dto) : undefined;
  // Eviction is hydration, not an epoch: a retained source must still be live.
  // Display outlives an epoch while the source page instance is unchanged: a
  // structural edit elsewhere (Enter on today's journal) must not drop every
  // shown result to its stand-in until the rerun. Local edits never reassign a
  // runtime id; installing backend content over a loaded page (the only same-ID
  // merge, workingSet upsertPage) starts a new instance and retires the row.
  // Actions keep the strict epoch.
  if (retained && node(retained.source.id) === retained.source && retained.source.page === row.page
    && retained.instance === pageInstanceGeneration(row.page)) return retained.source;
  const current = ResultsTicket.resultsTicketActionable(row.dto);
  let live = current ? node(row.dto.id) : undefined;
  if (live?.page !== row.page) live = undefined;
  // Projected results already carry the parser's negative identity fact. Keep
  // missing positional rows cheap; older/unprojected DTOs still ask the parser.
  const durable = !live && row.dto.has_id !== false && ResultsTicket.actionable() && existingBlockId(row.dto.raw, formatForPage(row.page));
  if (durable) {
    const candidates: ReadonlyNode[] = [];
    const pending = [...pageRoots(row.page)];
    const seen = new Set<string>();
    while (pending.length) {
      const id = pending.pop()!;
      if (seen.has(id)) continue;
      seen.add(id);
      const candidate = node(id);
      if (!candidate || candidate.page !== row.page) continue;
      if (existingBlockId(candidate.raw, page.format) === durable) candidates.push(candidate);
      pending.push(...candidate.children);
    }
    if (candidates.length === 1) live = candidates[0];
  }
  if (!live || live.page !== row.page) return null;
  if (mode === "mount") mounted.set(row.dto, { source: live, instance: pageInstanceGeneration(row.page) });
  return live;
}

/** A query result surface's deferred-control target: `resultWriteTarget` for a
 * result locator, `liveWriteTarget` for a live ancestor/descendant shown with
 * it; undefined outside query results (ordinary source editing). */
export const ResultWriteTargetContext = createContext<(id: string) => (() => string | null) | undefined>(() => undefined);

/** A deferred control opened on a live block shown with a result (e.g. a
 * breadcrumb ancestor) has no result row of its own. Stores merge a same-ID
 * replacement into the existing node, so identity cannot tell; any result
 * change while the control is open refuses instead (invalidate, don't guess).
 * Epoch only, not settled: the user's own typing and saves leave results
 * unsettled without moving the epoch, and must not refuse. Also the query
 * editor's own pickers. */
export function liveWriteTarget(id: string): () => string | null {
  const epoch = ResultsTicket.epoch();
  const binding = captureBinding();
  return () => {
    const current = bindingCurrent(binding) && ResultsTicket.epoch() === epoch && !!node(id);
    if (!current) noticeChangedResults(1);
    return current ? id : null;
  };
}

export function noticeChangedResults(count: number): void {
  if (count) pushToast(t("query-calm-results-changed", { count }), "error");
}
