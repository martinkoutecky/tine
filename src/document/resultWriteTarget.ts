import { createContext } from "solid-js";
import { existingBlockId } from "../blockIdentity";
import { pushToast } from "../toasts";
import { t } from "../i18n";
import type { BlockDto, PageDto, PageKind, RefGroup } from "../types";
import { loadedPage, node, type ReadonlyNode } from "./model";
import { outlineKnown, pageInstanceGeneration } from "./instance";
import { resolveBlockRef } from "./edits/identity";
import { bindingCurrent, captureBinding } from "../binding";

type RowSource = Pick<RefGroup, "page" | "path" | "stamp"> & { kind?: PageKind };
/** One shown answer row. `stamp` is its page's outline when the row was read. */
export interface ResultRow extends RowSource { id: string; dto?: BlockDto; detached?: boolean }

/** I-12: the only result -> live-node boundary. A row acts on the block it
 * shows. Its key names that block when the loaded page is, or descends by this
 * window's edits from, the outline the row was read from (`outlineKnown`).
 * Otherwise only a unique `id::` on the row's own text does; any other row
 * answers null until its answer is read again. Reactive; O(1), or one lookup
 * in the page's id index. A row with no DTO is a live key already. With `read`,
 * the same question of a page read but not loaded (Copy / export), O(page). */
export function resolveResultRow(row: ResultRow, read: PageDto & { id?: string }): BlockDto | null;
export function resolveResultRow(row: ResultRow): ReadonlyNode | null;
export function resolveResultRow(row: ResultRow, read?: PageDto & { id?: string }): ReadonlyNode | BlockDto | null {
  if (row.detached) return null;
  const page = read ?? loadedPage(row.page);
  if (!page || page.name !== row.page || (row.kind && page.kind !== row.kind) || (row.path && page.id !== row.path)) return null;
  if (read) return blockInRead(row, read);
  const at = (id: string | null) => { const live = id === null ? undefined : node(id); return live?.page === row.page ? live : null; };
  if (!row.dto) return at(row.id);
  const live = outlineKnown(row.page, row.stamp) ? at(row.dto.id) : null;
  const id = !live && row.dto.has_id !== false && existingBlockId(row.dto.raw, page.format ?? "md");
  if (!id) return live;
  const named = at(resolveBlockRef({ uuid: id, page: page.name, pageKind: page.kind, ...(page.id ? { path: page.id } : {}) }));
  // `loadedRaw`: the shown text may have been typed over since the page loaded.
  return named && [named.raw, named.loadedRaw].includes(row.dto.raw) ? named : null;
}

function blockInRead({ id, stamp, dto }: ResultRow, page: PageDto): BlockDto | null {
  const authored = (raw = "") => existingBlockId(raw, page.format ?? "md"), named = authored(dto?.raw);
  const matches: BlockDto[] = [];
  const visit = (blocks: BlockDto[]) => { for (const block of blocks) {
    if (page.stamp === stamp ? block.id === id : !!named && authored(block.raw) === named) matches.push(block);
    visit(block.children);
  } };
  visit(page.blocks);
  return matches.length === 1 && matches[0].raw === dto?.raw ? matches[0] : null;
}

/** What a deferred control writes to, asked at its commit; null after a notice.
 * A result row is resolved again from its opening descriptor. A live id (an open
 * property draft, a breadcrumb ancestor, the query editor's own pickers) keeps
 * that exact block while its page is the same loaded instance: hydration or
 * replacement retires it, the user's own edits do not. */
export function liveWriteTarget(from: string | ResultRow): () => string | null {
  const binding = captureBinding();
  const [id, row] = typeof from === "string" ? [from] : from.dto ? [from.id, { ...from }] : [from.id];
  const opened = node(id), instance = opened && pageInstanceGeneration(opened.page);
  return () => {
    const live = !bindingCurrent(binding) ? null : row ? resolveResultRow(row)
      : opened && node(id) === opened && pageInstanceGeneration(opened.page) === instance ? opened : null;
    if (!live) noticeChangedResults(1);
    return live?.id ?? null;
  };
}

/** A query result surface's deferred-control target: `liveWriteTarget` of the
 * result row, or of a live ancestor/descendant shown with it; undefined outside query results (ordinary source editing). */
export const ResultWriteTargetContext = createContext<(id: string) => (() => string | null) | undefined>(() => undefined);

export function noticeChangedResults(count: number): void {
  if (count) pushToast(t("query-calm-results-changed", { count }), "error");
}
