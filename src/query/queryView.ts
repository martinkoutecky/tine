import type { PageKind } from "../types";
import type { PageRow } from "./queryIr";

type SortDir = "asc" | "desc";
export type ViewKind = (typeof VIEW_KINDS)[number];
/** The choices used by the route normalizer and the view pickers. */
export const VIEW_KINDS = ["search", "list", "table", "board"] as const;
export type AggFn = "count" | "sum" | "avg";

/** A sort/group/column/aggregate target, kept as the user wrote it. */
export type Field = string;

export interface ViewSettings {
  view?: ViewKind;
  sort?: [Field, SortDir][];
  group_by?: Field;
  columns?: Field[];
  aggregates?: [Field, AggFn][];
  sample?: number;
}

export type QueryDisplayDraft = Omit<ViewSettings, "view">;
export type FriendlyPageMatchScope = "names" | "content" | "both";

/** Page/block presentation state read from a saved query's scoped `tine.*` properties. */
export interface ScopedDisplaySettings {
  page_presentation?: ViewKind;
  page_display?: QueryDisplayDraft;
  block_presentation?: ViewKind;
  block_display?: QueryDisplayDraft;
  page_match_scope?: FriendlyPageMatchScope;
  unreadable_settings?: string[];
}

/** The value shown for a page field in cards and tables. `fallbackDay` is the
 * catalog's `date_key` for a page whose hydrated row is absent. O(properties on the row). */
export function pageRowFieldValue(
  page: { name: string; kind: PageKind },
  row: PageRow | undefined,
  field: string,
  fallbackDay?: number | null,
): string {
  const name = field.startsWith("prop:") ? field.slice(5) : field;
  if (name === "name") return page.name;
  if (name === "kind") return page.kind === "journal" ? "Journal" : "Page";
  if (name === "day" || name === "journal-day" || name === "journal_day")
    return String(row?.journal_day ?? fallbackDay ?? "");
  const key = name.trim().toLowerCase();
  return row?.properties.find(([property]) => property.trim().toLowerCase() === key)?.[1] ?? "";
}
