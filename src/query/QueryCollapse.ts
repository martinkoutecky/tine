import { resultRow } from "./queryResultIdentity";
import { blockWritable, collapseEpochOf, evictIfNeeded, node, loadedPage, pinPageWhileDrafting, blockHasFoldableBody, withUndoUnit, writeFoldBatch, noticeChangedResults, resolveResultRow, type ResultRow } from "../document";
import { loadSourcePage } from "../sourcePage";
import { graphOwner } from "../owned";
import { t } from "../i18n";
import { pushToast } from "../toasts";
import type { BlockDto, RefGroup } from "../types";

/** Read current source folds, including Undo; unopened sources use their answer.
 * This does not hydrate pages just to choose a menu label. */
export function queryResultsHaveCollapsed(groups: RefGroup[]): boolean {
  for (const group of groups) for (const block of group.blocks) {
    if (block.page_property || block.page_preamble) continue;
    const source = resolveResultRow(resultRow(group, block), "block");
    if (source) {
      const pending = [source.id];
      const seen = new Set<string>();
      while (pending.length) {
        const id = pending.pop()!;
        if (seen.has(id)) continue;
        seen.add(id);
        const current = node(id);
        if (!current?.children.length) continue;
        if (current.collapsed) return true;
        pending.push(...current.children);
      }
    } else {
      const pending: BlockDto[] = [block];
      while (pending.length) {
        const current = pending.pop()!;
        if (current.children.length && current.collapsed) return true;
        pending.push(...current.children);
      }
    }
  }
  return false;
}

/** The rows a fold of `groups` writes to, by key: the matches and, as an answer carries no block under a match, those the
 * list shows under them now, from the source pages in memory. O(blocks under the matches). */
function shownRows(groups: RefGroup[]): Map<string, ResultRow> {
  const rows = new Map<string, ResultRow>();
  for (const group of groups) for (const block of group.blocks) {
    if (block.page_property || block.page_preamble) continue;
    const match = resultRow(group, block), pending = [...resolveResultRow(match, "block")?.children ?? []];
    rows.set(match.id, match);
    while (pending.length) {
      const id = pending.pop()!, at = node(id);
      if (!at || rows.has(id)) continue;
      rows.set(id, resultRow({ ...group, readAt: at.givenAt }, { id, raw: at.raw, collapsed: at.collapsed, children: [] }));
      pending.push(...at.children);
    }
  }
  return rows;
}

/** Collapse is an ordinary source edit, never a new query property or writer. It writes to the blocks shown at the call
 * and to no other: what comes under them while their pages are read is left as it is. */
export async function collapseQueryResults(groups: RefGroup[], collapsed: boolean): Promise<ReadonlyMap<string, number> | null> {
  const shown = shownRows(groups);
  // The source pages stay loaded until the fold is applied: reading the 81st
  // would otherwise evict the first, and its rows would read as changed. The
  // cap bounds this memory; beyond it the fold is refused like any failed one.
  if (groups.length > COLLAPSE_MAX_SOURCE_PAGES) { pushToast(t("query-calm-fold-failed"), "error"); return null; }
  // A hold reads as unsaved work to a load that would replace it, so a page whose
  // name is taken is held once loaded (that load cannot grow the working set). A
  // new page is held first, or its own load would evict it past the cap. Two files
  // of one name cannot both be held; the later one replaces the earlier, whose
  // rows then read as changed, as without holds.
  const holds = new Map<string, { path: string | undefined; release: () => void }>();
  try {
    const owner = graphOwner();
    for (const group of groups) {
      const held = holds.get(group.page);
      if (held && held.path !== group.path) { holds.delete(group.page); held.release(); }
      const hold = () => { if (!holds.has(group.page)) holds.set(group.page, { path: group.path, release: pinPageWhileDrafting(() => group.page) }); };
      if (!loadedPage(group.page)) hold();
      if (!owner() || !await loadSourcePage({ page: group.page, pageKind: group.kind, path: group.path }, t("query-calm-fold-failed"))) return null;
      hold();
    }
    if (!owner()) return null;
    const changed = [...shown.values()].filter(row => !resolveResultRow(row, "block")).length;
    noticeChangedResults(changed);
    if (changed) return null;
    // A match without children has nothing to fold here, unless it stands under another one.
    const ids = [...shown.keys()].filter(id => {
      if (node(id).children.length) return true;
      let parent = node(id).parent;
      while (parent && !shown.has(parent)) parent = node(parent).parent;
      return !!parent;
    });
    if (ids.some(id => !blockWritable(id))) { pushToast(t("query-calm-fold-failed"), "error"); return null; }
    if (!ids.length) return new Map();
    const pages = [...new Set(ids.map(id => node(id).page))];
    const saved = withUndoUnit("query:collapse-results", pages, () => { writeFoldBatch(ids.filter(blockHasFoldableBody), collapsed, "collapse-all"); return true; });
    if (!saved) return null;
    const epochs = new Map(ids.map(id => [id, collapseEpochOf(id)]));
    return epochs;
  } finally {
    for (const { release } of holds.values()) release();
    // Only a load evicts: a big fold must not leave its pages resident until the next one.
    evictIfNeeded();
  }
}

const COLLAPSE_MAX_SOURCE_PAGES = 500;
