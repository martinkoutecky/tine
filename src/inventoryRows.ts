// The pure readers of `page_inventory` rows: which file a resolved name opens
// (`ownerPath`) and what `[[name]]` opens (`linkTargetIn`). They hold no state
// and cache nothing: `pageIndex.ts` applies them to the app's held inventory.
import { pageIdentityKey } from "./pageIdentity";
import { journalTitle, localDayKey, parseJournalTitle } from "./journal";
import type { PageInventoryEntry, PageKind, ResolvedPage } from "./types";

/** Page-kind and journal-kind rows by `key` (the last row of a key wins, as
 *  the backend's list order leaves physical spelling twins equivalent). */
export interface InventoryRowIndex {
  readonly pages: Map<string, PageInventoryEntry>;
  readonly journals: Map<string, PageInventoryEntry>;
  readonly dayPaths: Map<number, string>;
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

/** A link or named route's name, kind and selected file when one exists. */
export interface LinkDestination { readonly name: string; readonly kind: PageKind; readonly path?: string }

/** Configured day lookup over the held typed rows; literal claims are checked first.
 *  `readKey` tracks the canonical bucket, including a currently missing row. */
export function journalRowIn(index: InventoryRowIndex | null | undefined, name: string, readKey?: (key: string) => void) {
  if (!/\d/.test(name)) return undefined;
  const day = parseJournalTitle(name);
  if (!day) return undefined;
  const title = journalTitle(day);
  const key = pageIdentityKey(title);
  readKey?.(key);
  return { row: index?.journals.get(key), title, day: localDayKey(day) };
}

/** Read the inventory's link destination by name or by exact day. With no
 *  selected file, the page read resolves the written spelling. O(1), no IPC. */
export function linkTargetIn(index: InventoryRowIndex | null | undefined, name: string, readKey?: (key: string) => void): LinkDestination {
  const key = pageIdentityKey(name);
  const page = index?.pages.get(key);
  if (page) return page.link ?? (page.target.kind === "existing"
    ? { name: page.name, kind: "page", path: page.target.id }
    : { name: page.target.kind === "absent" ? name : page.name, kind: "page" });
  const journal = index?.journals.get(key);
  if (journal) return journal.link ?? { name: journal.name, kind: "journal", path: ownerPath(journal.target) };
  const match = journalRowIn(index, name, readKey);
  if (!match) return { name, kind: "page" };
  const { row, title, day } = match;
  const path = index?.dayPaths.get(day);
  if (path) return { name: title, kind: "journal", path };
  if (row?.day !== day) return { name, kind: "journal" };
  return row.target.kind === "existing"
    ? { name: row.name, kind: "journal", path: row.target.id }
    : row.link ?? { name: row.name, kind: "journal", path: ownerPath(row.target) };
}
