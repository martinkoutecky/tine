import type { PageInventoryEntry, PageKind, ResolvedPage } from "./types";

/** Page-kind and journal-kind rows by `key` (the last row of a key wins, as
 *  the backend's list order leaves physical spelling twins equivalent). */
export interface InventoryRowIndex {
  readonly pages: Map<string, PageInventoryEntry>;
  readonly journals: Map<string, PageInventoryEntry>;
}

/** The file a resolved name opens: the claimant order's owner for
 *  `existing` (its `id`), the page an alias-only name opens for `alias` (the
 *  backend lists owners each once in relative-path order and the first is the
 *  owner, D-20261019-AL2/CI4), nothing for `absent`. The backend decides; this
 *  is the frontend's one reader of that answer (CM step 2, I-12; a guard test
 *  forbids reading `owners[0]` anywhere else). */
export function ownerPath(
  target: ResolvedPage | { readonly kind: "alias"; readonly owners: readonly string[] } | null | undefined,
): string | undefined {
  if (target?.kind === "existing") return target.id;
  if (target?.kind === "alias") return target.owners[0];
  return undefined;
}

/** Where a link or a named route goes: a page name and its kind. */
export interface LinkDestination { readonly name: string; readonly kind: PageKind }
