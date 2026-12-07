import type { PageBacklinkCounts, PageEntry } from "../types";
import { pageListLabels } from "../pages";

// The All Pages view's list logic (GH #335): which rows, in what order, and which
// slice of them is on screen. Pure functions over the one shared page index
// (`pageIndex.ts`); nothing here reads the backend, so a sort or a filter costs
// no IPC and a row costs no call (I-22).

export type AllPagesSortKey = "title" | "updated" | "day" | "backlinks";
export interface AllPagesSort {
  key: AllPagesSortKey;
  desc: boolean;
}
export interface AllPagesRow {
  entry: PageEntry;
  /** The name, disambiguated with its folder when two pages share it. */
  label: string;
  /** Unix seconds the file was last modified, when the store knows it. */
  modified?: number;
  backlinks?: number;
}

/** Most recently updated first, as in Logseq's All pages (`:block/updated-at` descending). */
export const DEFAULT_SORT: AllPagesSort = { key: "updated", desc: true };

/** The key a row's count is held under: a file's graph-relative path, else
 *  (a reference-only page, path `""`) its name behind a NUL, which no path
 *  carries. `page_backlink_counts` answers files by path and reference-only
 *  pages by name. */
export function countKey(entry: PageEntry): string {
  return entry.path || `\0${entry.name}`;
}

/** The backend's counts by row key (`countKey`): files by path, reference-only
 *  pages by name. */
export function backlinkCountsByRow([files, references]: PageBacklinkCounts): Map<string, number> {
  const counts = new Map(files);
  for (const [name, count] of references) counts.set(countKey({ name, kind: "page", date_key: null, path: "" }), count);
  return counts;
}

/** Unix seconds of each page file by graph-relative path (`PageEntry.path`), from `page_modified`. */
export type ModifiedTimes = ReadonlyMap<string, number>;

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** Clicking the active column flips it; clicking another column starts it in its natural
 *  direction: names ascend, times and journal days start newest-first. */
export function nextSort(current: AllPagesSort, key: AllPagesSortKey): AllPagesSort {
  if (current.key === key) return { key, desc: !current.desc };
  return { key, desc: key !== "title" };
}

/** `20260312` shown as `2026-03-12`. A page without a journal day shows `—`: absent is not a date. */
export function formatPageDay(day: number | null | undefined): string {
  if (day === null || day === undefined || !Number.isFinite(day)) return "—";
  const text = String(Math.trunc(day)).padStart(8, "0");
  return `${text.slice(0, 4)}-${text.slice(4, 6)}-${text.slice(6, 8)}`;
}

/** `1781524800` as local `2026-06-15 14:00`. A page with no recorded time shows `—`. */
export function formatUpdated(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds)) return "—";
  const d = new Date(seconds * 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}`;
}

/** Rows of the inventory that this view lists. Pages always; journals only when asked,
 *  as in Logseq's All pages (whose journals toggle starts off). O(pages). */
export function listablePages(pages: readonly PageEntry[], includeJournals: boolean): PageEntry[] {
  return includeJournals ? pages.slice() : pages.filter((page) => page.kind === "page");
}

/** Filter by name (case-insensitive substring) then sort. A page without a day (or without a
 *  recorded time) sorts after every page that has one, in both directions of that column. Ties keep path order, so
 *  the order is total and stable. O(k log k) for the k kept pages. `label` is the
 *  disambiguator over ALL listed pages (`pageListLabels`): the caller builds it once
 *  per listing so a keystroke in the filter does not rescan every page. */
export function arrangeAllPages(
  pages: readonly PageEntry[],
  filter: string,
  sort: AllPagesSort,
  label: (page: PageEntry) => string = pageListLabels(pages as PageEntry[]),
  modified: ModifiedTimes = new Map(),
  backlinks: ReadonlyMap<string, number> = new Map(),
): AllPagesRow[] {
  const needle = filter.trim().toLowerCase();
  const kept = needle ? pages.filter((page) => page.name.toLowerCase().includes(needle)) : pages.slice();
  const direction = sort.desc ? -1 : 1;
  kept.sort((a, b) => {
    if (sort.key === "day") {
      const aHas = a.date_key !== null, bHas = b.date_key !== null;
      if (aHas !== bHas) return aHas ? -1 : 1;
      if (aHas && a.date_key !== b.date_key) return ((a.date_key as number) - (b.date_key as number)) * direction;
    } else if (sort.key === "updated" || sort.key === "backlinks") {
      const at = sort.key === "backlinks" ? backlinks.get(countKey(a)) : modified.get(a.path);
      const bt = sort.key === "backlinks" ? backlinks.get(countKey(b)) : modified.get(b.path);
      if ((at === undefined) !== (bt === undefined)) return at !== undefined ? -1 : 1;
      if (at !== undefined && at !== bt) return (at - (bt as number)) * direction;
    }
    const byName = collator.compare(a.name, b.name);
    if (byName !== 0) return (sort.key === "title" ? direction : 1) * byName;
    return a.path < b.path ? -1 : a.path > b.path ? 1 : 0;
  });
  return kept.map((entry) => ({ entry, label: label(entry), modified: modified.get(entry.path), backlinks: backlinks.get(countKey(entry)) }));
}

/** The slice of a fixed-row-height list that must exist in the DOM. `overscan` rows
 *  on each side keep a fast scroll from flashing blanks. Total work is O(1). */
export function visibleRange(
  scrollTop: number,
  viewportHeight: number,
  rowHeight: number,
  total: number,
  overscan = 8,
): { start: number; end: number } {
  const first = Math.floor(Math.max(0, scrollTop) / rowHeight);
  const last = Math.ceil((Math.max(0, scrollTop) + Math.max(0, viewportHeight)) / rowHeight);
  return {
    start: Math.max(0, Math.min(total, first - overscan)),
    end: Math.max(0, Math.min(total, last + overscan)),
  };
}
