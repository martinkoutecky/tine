import { absentLinkIsJournal, journalTitle, parseJournalTitle } from "../journal";
import { pageIdentityKey } from "../pageIdentity";
import { allPages, hasPageInventory, pageNameForPath, readInventoryKey, resolvedTarget } from "../pageIndex";
import type { PageInventoryEntryWire, ResolvedWire } from "../ipc.gen";
import type { PageKind } from "../types";
import type { Description } from "./types";

export const GUIDE_DISPLAY_PREFIX = "Tine-guide/";

let guideTitles: Readonly<Record<string, string>> = {};

/** Register bundled Guide titles when `guide.ts` loads them, keeping `src/names` free of a `guide.ts` import. */
export function registerGuideTitles(titles: ReadonlyMap<string, string>): void {
  const next: Record<string, string> = {};
  for (const [k, v] of titles) next[k] = v;
  guideTitles = next;
}

/** Whether `name` addresses a bundled in-app Guide page (`Tine-guide/...`). */
export function isGuide(name: string | undefined | null): boolean {
  return !!name && name.startsWith(GUIDE_DISPLAY_PREFIX);
}

/** Strip the Guide display prefix when present. */
export function guideTitleFrom(name: string): string {
  return isGuide(name) ? name.slice(GUIDE_DISPLAY_PREFIX.length) : name;
}

/** Prefix a bare Guide title with `Tine-guide/` unless already prefixed. */
export function guideNameFor(title: string): string {
  return isGuide(title) ? title : `${GUIDE_DISPLAY_PREFIX}${title}`;
}

/** Resolve a link written inside a bundled Guide page to its Guide target when one exists. */
export function resolveGuideLinkName(target: string, sourcePage?: string): string {
  if (!isGuide(sourcePage)) return target;
  const key = target.trim().toLowerCase();
  const title = Object.prototype.hasOwnProperty.call(guideTitles, key) ? guideTitles[key] : undefined;
  return title ? `${GUIDE_DISPLAY_PREFIX}${title}` : target;
}

/** The file a resolved name opens: the claimant order's owner for `existing`, or
 *  the first active alias owner (the store orders `owners` by relative path).
 *  This is the window's single reader of `ResolvedWire.owners[0]`. */
export function ownerFileOf(target: ResolvedWire | null | undefined): string | undefined {
  if (target?.kind === "existing") return target.id;
  if (target?.kind === "alias") return target.owners[0];
  return undefined;
}

function readRowForWritten(name: string, key: string): PageInventoryEntryWire | undefined {
  const index = readInventoryKey(key);
  const literal = index?.pages.get(key) ?? index?.journals.get(key);
  if (literal) return literal;
  const day = parseJournalTitle(name);
  if (!day) return undefined;
  const canonical = pageIdentityKey(journalTitle(day));
  const dayIndex = readInventoryKey(canonical);
  return dayIndex?.journals.get(canonical);
}

/** Where a written link `[[name]]` opens over the held inventory (store's `link`
 *  or Rust's `absent_link_is_journal` on unlisted names). Keyed O(1), no IPC. */
export function writtenDestination(name: string): { readonly name: string; readonly kind: PageKind } {
  const key = pageIdentityKey(name);
  const row = readRowForWritten(name, key);
  if (row) {
    return row.link ?? {
      name: !row.is_journal && row.target.kind === "absent" ? name : row.name,
      kind: row.is_journal ? "journal" : "page",
    };
  }
  return { name, kind: absentLinkIsJournal(name) ? "journal" : "page" };
}

/** Presentation description for a written/file/day reference: resolved name, kind,
 *  physical owner path, missing-page cue eligibility, and Guide flag. Keyed O(1). */
export function describeWritten(
  name: string,
  opts?: { readonly file?: boolean; readonly day?: number; readonly tag?: boolean; readonly sourcePage?: string },
): Description {
  const effective = resolveGuideLinkName(name, opts?.sourcePage);
  if (isGuide(effective)) {
    return { name: effective, kind: "page", missing: false, guide: true, existing: true, alias: false };
  }
  if (opts?.file) {
    const resolved = resolvedTarget(effective, "page");
    return {
      name: effective,
      kind: "page",
      path: ownerFileOf(resolved),
      missing: opts.day === undefined && !opts.tag && resolved?.kind === "absent",
      guide: false,
      existing: resolved?.kind === "existing",
      alias: resolved?.kind === "alias",
    };
  }
  const dest = writtenDestination(effective);
  const resolved = resolvedTarget(dest.name, dest.kind);
  return {
    name: dest.name,
    kind: dest.kind,
    path: ownerFileOf(resolved),
    missing: opts?.day === undefined && !opts?.tag && resolved?.kind === "absent",
    guide: false,
    existing: resolved?.kind === "existing",
    alias: resolved?.kind === "alias",
  };
}

/** Canonical display name a page or alias opens under, over the held inventory. O(1). */
export function canonicalDisplay(name: string): string {
  if (!hasPageInventory()) return name;
  const key = pageIdentityKey(name);
  const answer = readInventoryKey(key);
  const entry = answer?.pages.get(key) ?? answer?.journals.get(key);
  if (!entry) return writtenDestination(name).name;
  const target = entry.target;
  if (!target || target.kind === "absent") return name;
  if (target.kind === "alias" && entry.link) return entry.link.name;
  const id = ownerFileOf(target);
  return (id === undefined ? undefined : pageNameForPath(id)) ?? name;
}

/** Canonical destination `{ name, kind }` for an ordinary named route. Keyed O(1). */
export function canonicalLink(name: string): { readonly name: string; readonly kind: PageKind } {
  if (!hasPageInventory()) return { name, kind: "page" };
  const key = pageIdentityKey(name);
  const answer = readInventoryKey(key);
  const entry = answer?.pages.get(key) ?? answer?.journals.get(key);
  if (entry?.target.kind === "existing") {
    const id = ownerFileOf(entry.target);
    return {
      name: (id === undefined ? undefined : answer?.nameById.get(id)) ?? entry.name,
      kind: entry.is_journal ? "journal" : "page",
    };
  }
  if (entry?.target.kind === "alias" && !entry.link) {
    return { name: canonicalDisplay(name), kind: "page" };
  }
  return writtenDestination(name);
}

/** Typed entity opening spelling: preserves an absent day's safe opening spelling. O(1). */
export function rowOpening(name: string, kind: PageKind): { readonly name: string; readonly kind: PageKind } {
  const key = pageIdentityKey(name);
  const answer = readInventoryKey(key);
  const entry = (kind === "journal" ? answer?.journals : answer?.pages)?.get(key);
  return kind === "journal" && entry?.target.kind === "absent" && entry.link
    ? entry.link
    : { name, kind };
}

/** Inventory row for a namespace entry (`kind` selects that typed row). Keyed O(1). */
export function namespaceEntryRow(name: string, kind?: PageKind): PageInventoryEntryWire | undefined {
  const key = pageIdentityKey(name);
  if (kind) {
    const answer = readInventoryKey(key);
    return (kind === "journal" ? answer?.journals : answer?.pages)?.get(key);
  }
  return readRowForWritten(name, key);
}

/** Typed namespace identity of `name`; with `kind`, `null` when absent or alias-only. Keyed O(1). */
export function namespaceEntryTarget(name: string, kind?: PageKind): { readonly name: string; readonly kind: PageKind } | null {
  const entry = namespaceEntryRow(name, kind);
  if (kind && (!entry || entry.namespace_excluded)) return null;
  return { name: entry?.name ?? name, kind: entry?.is_journal ? "journal" : "page" };
}

/** Owner file path for format lookup or admission checks (typed when `kind` given, else page-then-journal). */
export function ownerFilePath(name: string, kind?: PageKind): string | undefined {
  return ownerFileOf(kind ? resolvedTarget(name, kind) : resolvedTarget(name) ?? resolvedTarget(name, "journal"));
}

/** Owner file path for a page-bucket name (alias or existing). */
export function pageOwnerPath(name: string): string | undefined {
  return ownerFileOf(resolvedTarget(name));
}

/** Owner file path supplying `value` as a page icon (loaded file, existing owner, or matching declarer). */
export function iconOwnerPath(
  name: string,
  value: string,
  loadedPath: string | undefined,
  lookupIcon: (ownerName: string) => string | null,
): string {
  if (loadedPath) return loadedPath;
  const target = resolvedTarget(name);
  if (target?.kind === "existing") return target.id;
  if (target?.kind === "alias") {
    for (const path of target.owners) {
      const ownerName = pageNameForPath(path);
      if (ownerName && lookupIcon(ownerName) === value) return path;
    }
  }
  return "";
}

/** Replacement home page shown instead of Journals when journals are disabled and the home resolves. */
export function replacementHome(enableJournals: boolean, configuredHome: string | null): string | null {
  if (enableJournals || !configuredHome) return null;
  if (allPages() === undefined) return configuredHome;
  const dest = writtenDestination(configuredHome);
  const target = resolvedTarget(dest.name, dest.kind);
  return target && target.kind !== "absent" ? configuredHome : null;
}

/** Graph read precedes the bundled Guide fallback for embeds and previews. */
export function presentPageRead<T>(
  pageName: string,
  graphRead: T | null,
  guideFallback: (name: string) => T | null,
): T | null {
  return graphRead ?? guideFallback(pageName);
}
