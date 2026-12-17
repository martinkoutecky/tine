import { absentLinkIsJournal } from "../journal";
import { resolveName } from "../nameIndex";
import { resolvedTarget } from "../pageIndex";
import type { Route } from "../routeTypes";
import type { PageKind, PageRead } from "../types";
import { canonicalDisplay, canonicalLink, guideNameFor, isGuide, ownerFileOf, rowOpening } from "./inventory";
import type {
  AdmittedSlot, BrandedPageTarget, CaptureAction, CaptureCommand, FileTarget,
  FilterAddress, IntentBrand, LoadedSlotLike, MissingTargetDisposition, NameIntent, NameRefusal,
  NamedPageLocation, NonEmptyPath, PageRouteLike, PathUpdate, PlacementPort, PlacementWhere,
  RestoredRecord, RowInput,
} from "./types";

function brandTarget<T extends NamedPageLocation>(location: T): T & IntentBrand {
  return location as T & IntentBrand;
}

/** Branded exact physical file target. Rejects blank widened paths at runtime. */
export function fromFile<P extends string>(
  path: NonEmptyPath<P>,
  name: string,
  pageKind: PageKind,
  block?: string,
): FileTarget & { block?: string } {
  const trimmed = typeof path === "string" ? path.trim() : "";
  if (!trimmed) throw new Error("names.fromFile: file path cannot be blank");
  const location = { path: path as string, name, pageKind, ...(block === undefined ? {} : { block }) };
  return location as FileTarget & { block?: string };
}

/** Branded target from a typed row (inventory, switcher, query, Recent, namespace, reference).
 *  Empty or whitespace-only `path` yields a pathless target, never a blank exact file. */
export function fromRow(row: RowInput & { readonly block: string }): BrandedPageTarget & { block: string; blockPos?: number[] };
export function fromRow(row: RowInput): BrandedPageTarget & { block?: string; blockPos?: number[] };
export function fromRow(row: RowInput): BrandedPageTarget & { block?: string; blockPos?: number[] } {
  const path = row.path?.trim() ? row.path : undefined;
  return brandTarget({
    name: row.name,
    pageKind: row.pageKind,
    ...(path !== undefined ? { path } : {}),
    ...(row.block !== undefined ? { block: row.block } : {}),
    ...(row.blockPos !== undefined ? { blockPos: row.blockPos } : {}),
  });
}

/** Branded target for an inventory entity row, preserving an absent day's safe opening spelling. */
export function fromEntityRow(name: string, pageKind: PageKind, path?: string): BrandedPageTarget {
  const cleanPath = path?.trim() ? path : undefined;
  if (cleanPath) return fromFile(cleanPath, name, pageKind);
  const opening = rowOpening(name, pageKind);
  return brandTarget({ name: opening.name, pageKind: opening.kind });
}

/** Branded target for a bundled Guide page (`Tine-guide/...`). */
export function fromGuide(titleOrName: string, block?: string): BrandedPageTarget & { block?: string } {
  return fromRow({ name: guideNameFor(titleOrName), pageKind: "page", block });
}

/** Branded target for an ordinary named page (rename result, Welcome, PDF notes, etc.). */
export function fromNamedPage(
  name: string,
  opts?: { readonly block?: string; readonly blockPos?: number[] },
): BrandedPageTarget & { block?: string; blockPos?: number[] } {
  return fromRow({ name, pageKind: "page", ...opts });
}

/** Branded target for a journal day addressed by its formatted title. */
export function fromJournalTitle(
  name: string,
  opts?: { readonly block?: string; readonly blockPos?: number[] },
): BrandedPageTarget & { block?: string; blockPos?: number[] } {
  return fromRow({ name, pageKind: "journal", ...opts });
}

/** Branded target for a block reference on a page or exact file. */
export function fromBlockRef(
  ref: { readonly page: string; readonly pageKind: PageKind; readonly path?: string },
  block?: string,
  blockPos?: number[],
): BrandedPageTarget & { block?: string; blockPos?: number[] } {
  return fromRow({ name: ref.page, pageKind: ref.pageKind, path: ref.path, block, blockPos });
}

/** Brand an already-persisted page route without re-interpreting it. */
export function fromStoredRoute<T extends PageRouteLike>(route: T): T & IntentBrand {
  return route as T & IntentBrand;
}

/** Decode a persisted record or card update with explicit Keep/Clear/Set path semantics,
 *  stripping card-only fields (`collapsed`) and refusing blank widened file paths. */
export function restore(record: unknown): RestoredRecord {
  if (!record || typeof record !== "object") return { ok: false, reason: "invalid-record" };
  const raw = record as Record<string, unknown>;
  const name = typeof raw.name === "string" ? raw.name : "";
  const pageKind: PageKind | null = raw.pageKind === "page" || raw.pageKind === "journal"
    ? raw.pageKind
    : raw.kind === "page" || raw.kind === "journal" ? raw.kind : null;
  if (!name || !pageKind) return { ok: false, reason: "missing-identity" };
  let pathUpdate: PathUpdate;
  let path: string | undefined;
  if (!("path" in raw)) {
    pathUpdate = { op: "keep" };
  } else if (raw.path === undefined || raw.path === null || (typeof raw.path === "string" && !raw.path.trim())) {
    pathUpdate = { op: "clear" };
  } else if (typeof raw.path === "string") {
    pathUpdate = { op: "set", path: raw.path };
    path = raw.path;
  } else {
    return { ok: false, reason: "invalid-path" };
  }
  const block = typeof raw.block === "string" && raw.block ? raw.block : undefined;
  const blockPos = Array.isArray(raw.blockPos) && raw.blockPos.every(n => Number.isSafeInteger(n) && n >= 0)
    ? raw.blockPos.slice() as number[]
    : undefined;
  return { ok: true, target: fromRow({ name, pageKind, path, block, blockPos }), pathUpdate };
}

/** Resolve a logical page target to its alias owner for placement. Exact files,
 *  journals, selected days and Guide routes retain their identity. Keyed O(1). */
export function resolveForPlacement(target: BrandedPageTarget): BrandedPageTarget {
  if (target.pageKind !== "page" || target.path || isGuide(target.name)) return target;
  let { name, kind } = canonicalLink(target.name);
  if (kind === "page" && name !== target.name) ({ name, kind } = canonicalLink(name));
  return brandTarget({ name, pageKind: kind });
}

/** Place an intent through navigation's supplied placement port without importing navigation. */
export function open<TResult>(intent: NameIntent, where: PlacementWhere, port: PlacementPort<TResult>): TResult {
  const resolved = "origin" in intent || intent.block ? intent : resolveForPlacement(intent);
  return port.place(resolved, where);
}

/** Adopt a host read reply against a held target and produce a sealed `AdmittedSlot` or refusal. */
export function adopt(
  target: BrandedPageTarget,
  reply: PageRead | null,
): AdmittedSlot | NameRefusal {
  if (!reply) return { kind: "refused", reason: "missing" };
  if (target.day !== undefined && (reply.day !== target.day || (reply.id !== target.path && !target.proposed))) {
    return { kind: "refused", reason: "day-mismatch" };
  }
  if (target.path && target.day === undefined && reply.id.toLowerCase() !== target.path.toLowerCase()) {
    return { kind: "refused", reason: "path-mismatch" };
  }
  return {
    name: reply.name,
    kind: reply.kind,
    path: reply.id || null,
    ...(reply.day !== undefined ? { day: reply.day } : {}),
    ...(reply.proposed ? { proposed: true } : {}),
  } as AdmittedSlot;
}

/** Whether a loaded working-set page slot holds `target` (exact day/proposal, pinned path,
 *  or inventory owner for a pathless target). O(1). */
export function matches(
  held: LoadedSlotLike | null | undefined,
  target: BrandedPageTarget,
): boolean {
  if (target.day !== undefined) {
    return !!held && held.day === target.day && (held.id === target.path ||
      (target.proposed === true && held.proposalPath === target.path && held.day === target.day));
  }
  const path = target.path ?? ownerFileOf(resolvedTarget(target.name, target.pageKind));
  return !!held && held.name === target.name && held.kind === target.pageKind
    && (path === undefined || held.id === path);
}

/** Whether two routes reach the same destination for tab reuse (exact history equality
 *  remains separate). Never equates a same-name stray with its canonical owner. */
export function sameDestination(
  a: Route,
  b: Route,
  exactEqual: (left: Route, right: Route) => boolean,
): boolean {
  if (exactEqual(a, b)) return true;
  if (a.kind !== "page" || b.kind !== "page" || a.block !== b.block || a.blockPos !== b.blockPos) return false;
  if ((a.day !== undefined || b.day !== undefined) && a.path && b.path) {
    return a.path === b.path && (a.day === undefined || b.day === undefined || a.day === b.day);
  }
  if (a.pageKind !== b.pageKind) return false;
  const physicalPath = (r: typeof a): string | undefined =>
    r.path ?? ownerFileOf(resolvedTarget(r.name, r.pageKind));
  const path = physicalPath(a);
  return path !== undefined && path === physicalPath(b);
}

/** Whether a pathless journal name is no longer valid under the current journal format. */
export function isObsoleteJournal(target: BrandedPageTarget): boolean {
  if (target.path || target.pageKind !== "journal") return false;
  const resolved = resolveName(target.name, target.pageKind);
  return resolved.kind === "unknown" ? !absentLinkIsJournal(target.name) : resolved.day === null;
}

/** Whether a loaded slot is an obsolete empty placeholder for `target`. */
export function isObsoletePlaceholder(target: BrandedPageTarget, loaded: { readonly id?: string }): boolean {
  return !loaded.id && isObsoleteJournal(target);
}

/** Decide what a missing-target read produces: nothing for path-pinned routes,
 *  an empty placeholder for valid pathless targets, or retirement for obsolete journal names. */
export function missingTargetDisposition(target: BrandedPageTarget): MissingTargetDisposition {
  if (target.path) return { kind: "none" };
  if (isObsoleteJournal(target)) return { kind: "retire", target };
  return { kind: "empty", name: target.name, pageKind: target.pageKind };
}

/** Dispatch a missing-target read through `missingTargetDisposition`, creating an
 *  empty placeholder or retiring an obsolete journal target via caller hooks. */
export function resolveMissingTarget<T>(
  target: BrandedPageTarget,
  createEmpty: (name: string, pageKind: PageKind) => T,
  retire: (target: BrandedPageTarget) => void,
): T | null {
  const disp = missingTargetDisposition(target);
  if (disp.kind === "empty") return createEmpty(disp.name, disp.pageKind);
  if (disp.kind === "retire") retire(disp.target);
  return null;
}

/** Whether a path-pinned page route adopts a read under the read's canonical case or kind. */
export function adoptsPathRead(r: PageRouteLike, dto: PageRead | null): boolean {
  const path = r.path;
  return !!(path && dto?.id && dto.id.toLowerCase() === path.toLowerCase()
    && (dto.id !== path || (dto.name === r.name && dto.kind !== r.pageKind)));
}

/** Whether an external reload reads by exact path or by typed name. */
export function externalReloadPath(
  change: { readonly name: string; readonly path?: string },
  loadedName: string | undefined,
  loaded: { readonly day?: number } | undefined,
  own: boolean,
): string | null {
  return change.path && loadedName && (loaded?.day !== undefined || own || loadedName !== change.name)
    ? change.path
    : null;
}

/** Branded page route when duplicating a Journals feed pane into a split. */
export function duplicateFeedRoute(name: string, loaded: { readonly kind: PageKind } | undefined): PageRouteLike {
  const pageKind: PageKind = loaded?.kind ?? "journal";
  return { kind: "page", name, pageKind };
}

/** Saved filter address for Linked / Unlinked References: preserves the exact persisted
 *  storage key while resolving filter chips through the names owner. */
export function filters(pageName: string, unlinked = false): FilterAddress {
  const storageKey = unlinked ? `unlinked\0${pageName}` : pageName;
  return {
    storageKey,
    canonical: canonicalDisplay,
    resolveMap: <V>(raw: Readonly<Record<string, V>>): Record<string, V> =>
      Object.fromEntries(Object.entries(raw).map(([entryName, state]) => [canonicalDisplay(entryName), state])),
  } as FilterAddress;
}

/** Branded capture/append operation preserving the N1 operation table:
 *  typed page capture follows the admitted file; computed append and old journal label
 *  replay keep their own slot after admission. */
export function operation(action: CaptureAction, name: string): CaptureCommand {
  const pageKind: PageKind = action === "capture-legacy-journal" ? "journal" : "page";
  const followAdmitted = action === "capture-typed";
  return { action, name, pageKind, followAdmitted } as CaptureCommand;
}
