import { readSchedule } from "./edits/properties";
import { setRaw } from "./edits/blocks";
import { withUndoUnit } from "./history";
import { BUILTIN_HIDE, joinProps, splitProps } from "../text";
import { existingBlockId } from "../blockIdentity";
import { pushToast } from "../toasts";
import { t } from "../i18n";
import type { BlockDto, PageDto, PageKind, RefGroup } from "../types";
import { formatForBlock, loadedPage, node, type ReadonlyNode } from "./model";
import { foldMarkedPageHeader } from "./convert";
import { outlineKnown, pageInstanceGeneration, type Hold } from "./instance";
import { resolveBlockRef } from "./edits/identity";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated } from "../binding";

type RowSource = Pick<RefGroup, "page" | "path"> & { kind?: PageKind };
/** One shown answer row. `stamp` is its page's outline when the row was read;
 * a required key, so no row can be built that forgets it. `embed`: the root row
 * of a whole-block embed, which stands for its block only while the id the embed
 * names is still that block's alone (GH #1032). */
export interface ResultRow extends RowSource { id: string; stamp: string | undefined; dto?: BlockDto; detached?: boolean; embed?: boolean }

/** I-12: the only result -> live-node boundary. A row acts on the block it
 * shows. Its key names that block when the loaded page is, or descends by this
 * window's edits from, the outline the row was read from (`outlineKnown`).
 * Otherwise only a unique `id::` on the row's own text does; any other row
 * answers null until its answer is read again. Reactive; O(1), or one lookup
 * in the page's id index. A row with no DTO is a live key already. With `read`,
 * the same question of a page read but not loaded (Copy / export): one walk of
 * that page for all its rows. */
export function resolveResultRow(row: ResultRow, read: PageDto & { id?: string }): BlockDto | null;
export function resolveResultRow(row: ResultRow): ReadonlyNode | null;
export function resolveResultRow(row: ResultRow, read?: PageDto & { id?: string }): ReadonlyNode | BlockDto | null {
  if (row.detached) return null;
  const page = read ?? loadedPage(row.page);
  if (!page || page.name !== row.page || (row.kind && page.kind !== row.kind) || (row.path && page.id !== row.path)) return null;
  if (read) return blockInRead(row, read);
  const at = (id: string | null) => { const live = id === null ? undefined : node(id); return live?.page === row.page ? live : null; };
  if (!row.dto) return at(row.id);
  const dto = row.dto, authored = () => dto.has_id === false ? null : existingBlockId(dto.raw, page.format ?? "md");
  const named = (uuid: string, navigation = false) =>
    resolveBlockRef({ uuid, page: page.name, pageKind: page.kind, ...(page.id ? { path: page.id } : {}) }, { navigation });
  if (row.embed && named(authored() ?? dto.id, true) !== dto.id) return null;
  const live = outlineKnown(row.page, row.stamp, dto.id) ? at(dto.id) : null;
  const id = live ? null : authored();
  if (!id) return live;
  const other = at(named(id));
  // `loadedRaw`: the shown text may have been typed over since the page loaded.
  return other && [other.raw, other.loadedRaw].includes(dto.raw) ? other : null;
}

/** A read page's blocks by key, and by `id::`; each built once, when first asked. */
const readIndexes = { key: new WeakMap<PageDto, Map<string, BlockDto[]>>(), named: new WeakMap<PageDto, Map<string, BlockDto[]>>() };

function blockInRead({ id, stamp, dto }: ResultRow, page: PageDto): BlockDto | null {
  const by = page.stamp === stamp ? "key" : "named";
  const keyOf = (block: Pick<BlockDto, "id" | "raw">) => by === "key" ? block.id : existingBlockId(block.raw, page.format ?? "md");
  let index = readIndexes[by].get(page);
  if (!index) {
    const built = index = new Map<string, BlockDto[]>();
    const visit = (blocks: BlockDto[]) => { for (const block of blocks) {
      const key = keyOf(block), same = key ? built.get(key) : undefined;
      if (same) same.push(block); else if (key) built.set(key, [block]);
      visit(block.children);
    } };
    visit(page.blocks);
    readIndexes[by].set(page, built);
  }
  const key = dto && keyOf({ id, raw: dto.raw }), matches = key ? index.get(key) : undefined;
  return matches?.length === 1 && matches[0].raw === dto?.raw ? matches[0] : null;
}

/** What a deferred control writes to, asked at its commit; null after a notice.
 * A result row is resolved again from its opening descriptor. A live id (an open
 * property draft, a breadcrumb ancestor, a block menu, the query editor's own pickers) keeps
 * that exact block while its page is the same loaded instance: hydration or
 * replacement retires it, the user's own edits do not. */
export function liveWriteTarget(from: string | ResultRow): () => string | null {
  const binding = captureBinding();
  const [id, row] = typeof from === "string" ? [from] : from.dto ? [from.id, { ...from }] : [from.id];
  const opened = node(id), instance = opened ? pageInstanceGeneration(opened.page) : null;
  return () => {
    const live = !bindingCurrent(binding) ? null : row ? resolveResultRow(row)
      : opened && node(id) === opened && pageInstanceGeneration(opened.page) === instance ? opened : null;
    if (!live) row ? noticeChangedResults(1) : pushToast(t("document-block-changed"), "error");
    return live?.id ?? null;
  };
}

/** The blocks that recordings began in, each held like the date picker's from
 * the start until its link is placed: an install carries it to the block's new
 * key or loses it, and its page stays loaded. A local edit, move or undo keeps
 * the key. Once lost (seen at an install or when asked) it stays lost, so a key
 * given out again names no target. `key` is that block, O(1). `append` adds a
 * last line to it, before its hidden property lines, as its own undo step; false,
 * with nothing written, when it is lost, not writable, or a save would take it
 * into the page header. O(block bytes). */
const recordings = new Set<Hold>();
clearOnBindingInvalidated(() => recordings.clear());
export const recordingHolds = () => recordings;
export function recordingTarget(blockId: string): { key: () => string | null; append: (line: string) => boolean; release: () => void } {
  const binding = captureBinding();
  let key = blockId;
  let opened: ReadonlyNode | undefined = node(key), instance = opened ? pageInstanceGeneration(opened.page) : null;
  const standing = () => {
    const live = opened && bindingCurrent(binding) ? node(key) : undefined;
    if (!live || (live !== opened && pageInstanceGeneration(live.page) !== instance)) opened = undefined;
    return opened ? key : null;
  };
  const hold: Hold = {
    // Read before every install, while the key still says what it named.
    get ids() { const id = standing(); return id ? [id] : []; },
    advance(change) {
      const id = opened ? change.resolve(key) : null;
      opened = id ? node(id) : undefined;
      if (opened) { key = id!; instance = pageInstanceGeneration(opened.page); }
    },
  };
  const append = (line: string) => {
    const id = standing(), page = id ? loadedPage(node(id)!.page) : undefined;
    if (!id || (page!.roots[0] === id && foldMarkedPageHeader(page!, true)?.rootIds[0] !== id)) return false;
    const { raw } = node(id)!, format = formatForBlock(id), { visible, hidden } = splitProps(raw, BUILTIN_HIDE, format);
    return !!withUndoUnit("voice-memo", [node(id)!.page], () => {
      setRaw(id, joinProps(visible ? `${visible}\n${line}` : line, hidden, format, raw), { timetracking: false });
      return true;
    });
  };
  recordings.add(hold);
  return { key: standing, append, release: () => { recordings.delete(hold); } };
}

/** The open date picker's block. A sheet row keeps its own descriptor (`row`) instead. */
let plan: Hold | undefined;
clearOnBindingInvalidated(() => { plan = undefined; });
export const planningHold = () => plan;

/** What the one open date picker of a Scheduled or Deadline line shows first and writes to, wherever the line is
 * shown. An install carries it to the block's new key, or it refuses from then on. Null releases it. O(1). */
export function planningTarget(open: { blockId: string; which: "scheduled" | "deadline"; row?: () => string | null } | null) {
  plan = undefined;
  if (!open) return;
  let resolve = open.row ?? liveWriteTarget(open.blockId);
  const hold: Hold = { ids: [open.blockId], advance(change) {
    const id = change.resolve(hold.ids[0]);
    hold.ids = id ? [id] : [];
    resolve = liveWriteTarget(id ?? "");
  } };
  if (!open.row) plan = hold;
  return { initial: readSchedule(open.blockId, open.which), resolve: () => resolve() };
}

export function noticeChangedResults(count: number): void {
  if (count) pushToast(t("query-calm-results-changed", { count }), "error");
}
