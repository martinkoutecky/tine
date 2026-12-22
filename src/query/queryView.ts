import type { PageKind } from "../types";
import type { PageRow } from "./queryIr";
import type { ViewKind } from "../interface/ipc.gen";
import { propertiesByIdentity } from "../text";
import { propertyKeyNorm } from "../propertyKey";

/** The choices used by the route normalizer and the view pickers. */
export const VIEW_KINDS = ["search", "list", "table", "board"] as const satisfies readonly ViewKind[];
export type { AggFn, DisplayDraft as QueryDisplayDraft, Field, FriendlyPageMatchScope, ViewKind, ViewSettings } from "../interface/ipc.gen";

/** A query's scoped block presentation takes precedence over the surface's fallback. */
export const queryBlockFace = <T extends ViewKind | "grid" | null>(presentation: ViewKind | null | undefined, fallback: T): ViewKind | T =>
  presentation ?? fallback;

export const isQuerySheetFace = (face: ViewKind | "grid" | null): face is "table" | "board" =>
  face === "table" || face === "board";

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
  return propertiesByIdentity(row?.properties ?? []).get(propertyKeyNorm(name))?.[1] ?? "";
}
