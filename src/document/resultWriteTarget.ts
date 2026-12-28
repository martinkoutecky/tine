import { readSchedule } from "./edits/properties";
import { setRaw } from "./edits/blocks";
import { withUndoUnit } from "./history";
import { BUILTIN_HIDE, joinProps, splitProps } from "../text";
import { existingBlockId } from "../blockIdentity";
import { sameBlockId } from "../names";
import { pushToast } from "../toasts";
import { t } from "../i18n";
import type { BlockDto, PageDto, PageKind, RefGroup } from "../types";
import { formatForBlock, loadedPage, node, type ReadonlyNode } from "./model";
import { foldMarkedPageHeader, hadText } from "./convert";
import { pageClock } from "./queryResultsEpoch";
import { resolveBlockRef } from "./edits/identity";
import { untrack } from "solid-js";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated } from "../binding";

type RowSource = Pick<RefGroup, "page" | "path"> & { kind?: PageKind };
/** One shown answer row. `embed`: the root row of a whole-block embed, which stands for its
 * block only while the id the embed names is still that block's alone (GH #1032). */
export type ResultRow = RowSource & { id: string; embed?: boolean } & (
  /** `readAt`: the page clock when the answer that shows `dto` was asked for. */
  { dto?: undefined; detached?: undefined } | { dto: BlockDto; readAt: number; detached?: undefined }
  /** Evaluated from `dto` alone (the static export); never acts. */
  | { dto: BlockDto; detached: true });

/** What a question about a block covers: the block alone, or it with all under it. A command asks for as much as it writes. */
type Reach = "block" | "tree";

/** I-12: the only result -> live-node boundary. A row acts on the block it shows, the
 * one its key names with the text shown (or typed here since), or answers null. Reactive;
 * O(1), or one lookup in the page's id index for an embed. With `read`, the same question
 * of a page read but not loaded (Copy / export): one walk of that page for all its rows. */
export function resolveResultRow(row: ResultRow, reach: "block", read: PageDto & { id?: string }): BlockDto | null;
export function resolveResultRow(row: ResultRow, reach: Reach): ReadonlyNode | null;
export function resolveResultRow(row: ResultRow, reach: Reach, read?: PageDto & { id?: string }): ReadonlyNode | BlockDto | null {
  if (row.detached) return null;
  const loaded = loadedPage(row.page), page = read ?? loaded;
  if (!page || page.name !== row.page || (row.kind && page.kind !== row.kind) || (row.path && page.id !== row.path)) return null;
  if (read) return blockInRead(row, read);
  const live = node(row.id);
  if (live?.page !== row.page) return null;
  // An embed shows the block itself. Any other row waited since its answer was read, or, if later, its page came into memory.
  if (row.dto && !row.embed && untrack(() => !stands(row.id, Math.max(row.readAt, loaded!.loadedAt), reach) || !hadText(live, row.dto.raw))) return null;
  if (row.embed && row.dto) {
    const uuid = (row.dto.has_id === false ? null : existingBlockId(row.dto.raw, page.format ?? "md")) ?? row.id;
    if (resolveBlockRef({ uuid, page: page.name, pageKind: page.kind, ...(page.id ? { path: page.id } : {}) }, { navigation: true }) !== row.id) return null;
  }
  return live;
}

/** A read page's blocks by key, built once, when first asked. */
const readIndex = new WeakMap<PageDto, Map<string, BlockDto>>();

function blockInRead({ id, dto }: ResultRow, page: PageDto): BlockDto | null {
  let index = readIndex.get(page);
  if (!index) {
    const built = index = new Map<string, BlockDto>();
    const visit = (blocks: BlockDto[]) => blocks.forEach((block) => { built.set(block.id, block); visit(block.children); });
    visit(page.blocks);
    readIndex.set(page, built);
  }
  const block = index.get(id);
  return block && block.raw === dto?.raw ? block : null;
}

/** Whether block `id` is there and still the one that was shown when the page clock stood at `since`, or it and all
 * under it. Where another program's text came in decided it (`marksOf`); nothing here compares a text. O(1). */
const stands = (id: string, since: number, reach: Reach): boolean => {
  const at = node(id);
  return !!at && at.givenAt <= since && (reach === "block" || at.underAt <= since);
};

/** What a deferred control writes to, asked at its commit: the block it was opened on, unless that is gone or another
 * program changed it since; then null, after a notice. */
export function liveWriteTarget(from: string | ResultRow, reach: Reach): () => string | null {
  const binding = captureBinding(), row = typeof from === "string" ? null : { ...from }, id = typeof from === "string" ? from : from.id;
  const since = pageClock(), cold = row && !node(id);
  return () => {
    const live = bindingCurrent(binding) && (cold || stands(id, since, reach)) && (!row || resolveResultRow(row, reach));
    if (!live) row?.dto ? noticeChangedResults(1) : pushToast(t("document-block-changed"), "error");
    return live ? id : null;
  };
}

/** Taken when the user chooses blocks: whether a command that comes later may change them, or them and all
 * that stands under them. False, after a notice, when one is gone or another program changed one, or anything below, since. */
export function heldBlocks(): Held {
  const binding = captureBinding(), since = pageClock();
  const standing = (ids: () => readonly string[], reach: Reach) => since === pageClock() || ids().every(id => stands(id, since, reach));
  return Object.assign((ids: readonly string[], reach: Reach) => {
    const may = bindingCurrent(binding) && ids.length > 0 && ids.every(id => stands(id, since, reach));
    if (!may) pushToast(t("document-block-changed"), "error");
    return may;
  }, { standing });
}
/** Whether a command may go, after a notice when not; `standing`: the same question, with no notice. */
type Held = ((ids: readonly string[], reach: Reach) => boolean) & { standing: (ids: () => readonly string[], reach: Reach) => boolean };

/** The blocks an open date picker or a recording writes to later: their pages stay loaded. */
const targets = new Set<{ readonly id: string }>();
clearOnBindingInvalidated(() => targets.clear());
export const heldTargets = () => [...targets].map(({ id }) => id);

/** The block a recording began in. `key` is that block while it stands, or while the one `id::` it began with stands
 * there. `append` adds a last line to it, before its hidden property lines, as its own
 * undo step; false, with nothing written, when it is gone, not writable, or a save would take it into the page header.
 * O(block bytes). */
export function recordingTarget(id: string): { key: () => string | null; append: (line: string) => boolean; release: () => void } {
  const binding = captureBinding(), target = { id }, since = pageClock();
  const named = () => {
    const at = node(id), uuid = at && existingBlockId(at.raw, formatForBlock(id)), page = uuid && loadedPage(at.page);
    return page && resolveBlockRef({ uuid, page: page.name, pageKind: page.kind }) === id ? uuid : null;
  }, was = named();
  const key = () => bindingCurrent(binding) && (stands(id, since, "block") || sameBlockId(was, named())) ? id : null;
  const append = (line: string) => {
    const page = key() ? loadedPage(node(id).page) : undefined;
    if (!page || (page.roots[0] === id && foldMarkedPageHeader(page, true)?.rootIds[0] !== id)) return false;
    const { raw } = node(id), format = formatForBlock(id), { visible, hidden } = splitProps(raw, BUILTIN_HIDE, format);
    return !!withUndoUnit("voice-memo", [page.name], () => {
      setRaw(id, joinProps(visible ? `${visible}\n${line}` : line, hidden, format, raw), { timetracking: false });
      return true;
    });
  };
  targets.add(target);
  return { key, append, release: () => { targets.delete(target); } };
}

let plan: { readonly id: string } | undefined;
/** What the one open date picker of a Scheduled or Deadline line shows first and writes to, wherever the line is
 * shown. A sheet row keeps its own descriptor (`row`) instead. Null releases it. O(1). */
export function planningTarget(open: { blockId: string; which: "scheduled" | "deadline"; row?: () => string | null } | null) {
  if (plan) targets.delete(plan);
  if (!open) return;
  if (!open.row) targets.add(plan = { id: open.blockId });
  return { initial: readSchedule(open.blockId, open.which), resolve: open.row ?? liveWriteTarget(open.blockId, "block") };
}

export function noticeChangedResults(count: number): void {
  if (count) pushToast(t("query-calm-results-changed", { count }), "error");
}
