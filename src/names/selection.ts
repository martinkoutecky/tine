import { absentLinkIsJournal } from "../journal";
import { resolveName } from "../nameIndex";
import { resolvedTarget } from "../pageIndex";
import type { PageKind, PageRead } from "../types";
import { canonicalDisplay, canonicalLink, isGuide, ownerFileOf, writtenDestination } from "./inventory";
import type {
  BrandedPageTarget, CaptureAction, CaptureCommand, FileTarget,
  FilterAddress, IntentBrand, LoadedSlotLike, MissingTargetDisposition,
  NamedPageLocation, NonEmptyPath, PageRouteLike, RouteLike, RowInput,
} from "./types";

const brandTarget = <T extends NamedPageLocation>(location: T): T & IntentBrand => location as T & IntentBrand;

/** Branded exact physical file target. Rejects blank widened paths at runtime. */
export function fromFile<P extends string>(path: NonEmptyPath<P>, name: string, pageKind: PageKind, block?: string): FileTarget & { block?: string } {
  if (typeof path !== "string" || !path.trim()) throw new Error("names.fromFile: file path cannot be blank");
  return { path: path as string, name, pageKind, ...(block === undefined ? {} : { block }) } as FileTarget & { block?: string };
}

/** Branded target from a typed row, stored route, or block reference.
 *  Empty or whitespace-only `path` yields a pathless target, never a blank exact file. */
export function fromRow(row: RowInput & { readonly block: string }): BrandedPageTarget & { block: string; blockPos?: number[] };
export function fromRow(row: RowInput): BrandedPageTarget & { block?: string; blockPos?: number[] };
export function fromRow(row: RowInput): BrandedPageTarget & { block?: string; blockPos?: number[] } {
  const path = row.path?.trim() ? row.path : undefined;
  const block = { ...(row.block !== undefined ? { block: row.block } : {}), ...(row.blockPos !== undefined ? { blockPos: row.blockPos } : {}) };
  if (row.day !== undefined && path !== undefined) {
    return { name: row.name, pageKind: "journal", path, day: row.day, ...(row.proposed !== undefined ? { proposed: row.proposed } : {}), ...block } as BrandedPageTarget & { block?: string; blockPos?: number[] };
  }
  return brandTarget({ name: row.name, pageKind: row.pageKind, ...(path !== undefined ? { path } : {}), ...(row.written ? { written: true } : {}), ...block });
}

/** Resolve a logical page target to its alias owner for placement. Exact files,
 *  journals, selected days and Guide routes retain their identity. Keyed O(1). */
export function resolveForPlacement(target: BrandedPageTarget): BrandedPageTarget {
  if (target.pageKind !== "page" || target.path || isGuide(target.name)) return target;
  const { name, kind } = "written" in target && target.written ? writtenDestination(target.name) : canonicalLink(target.name);
  return brandTarget({ name, pageKind: kind });
}

/** Whether a loaded working-set page slot holds `target` (exact day/proposal, pinned path,
 *  or inventory owner for a pathless target). O(1). */
export function matches(held: LoadedSlotLike | null | undefined, target: BrandedPageTarget): boolean {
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
export function sameDestination<R extends RouteLike>(a: R, b: R, exactEqual: (left: R, right: R) => boolean): boolean {
  if (exactEqual(a, b)) return true;
  if (a.kind !== "page" || b.kind !== "page") return false;
  const left = a as PageRouteLike, right = b as PageRouteLike;
  if (left.block !== right.block || left.blockPos !== right.blockPos) return false;
  if ((left.day !== undefined || right.day !== undefined) && left.path && right.path) {
    return left.path === right.path && (left.day === undefined || right.day === undefined || left.day === right.day);
  }
  if (left.pageKind !== right.pageKind) return false;
  const physicalPath = (r: PageRouteLike): string | undefined =>
    r.path ?? ownerFileOf(resolvedTarget(r.name, r.pageKind));
  const path = physicalPath(left);
  return path !== undefined && path === physicalPath(right);
}

/** Whether a pathless journal name is no longer valid under the current journal format. */
export function isObsoleteJournal(target: BrandedPageTarget): boolean {
  if (target.path || target.pageKind !== "journal") return false;
  const resolved = resolveName(target.name, target.pageKind);
  return resolved.kind === "unknown" ? !absentLinkIsJournal(target.name) : resolved.day === null;
}

/** Whether a loaded slot is an obsolete empty placeholder for `target`. */
export const isObsoletePlaceholder = (target: BrandedPageTarget, loaded: { readonly id?: string }): boolean =>
  !loaded.id && isObsoleteJournal(target);

/** Decide what a missing-target read produces: nothing for path-pinned routes,
 *  an empty placeholder for valid pathless targets, or retirement for obsolete journal names. */
export function missingTargetDisposition(target: BrandedPageTarget): MissingTargetDisposition {
  if (target.path) return { kind: "none" };
  return isObsoleteJournal(target) ? { kind: "retire", target } : { kind: "empty", name: target.name, pageKind: target.pageKind };
}

/** Dispatch a missing-target read through `missingTargetDisposition`. */
export function resolveMissingTarget<T>(target: BrandedPageTarget, createEmpty: (name: string, pageKind: PageKind) => T, retire: (target: BrandedPageTarget) => void): T | null {
  const disp = missingTargetDisposition(target);
  if (disp.kind === "empty") return createEmpty(disp.name, disp.pageKind);
  if (disp.kind === "retire") retire(disp.target);
  return null;
}

/** Whether a path-pinned page route adopts a read under the read's canonical case or kind. */
export const adoptsPathRead = (r: PageRouteLike, dto: PageRead | null): boolean =>
  !!(r.path && dto?.id && dto.id.toLowerCase() === r.path.toLowerCase()
    && (dto.id !== r.path || (dto.name === r.name && dto.kind !== r.pageKind)));

/** Whether an external reload reads by exact path or by typed name. */
export const externalReloadPath = (change: { readonly name: string; readonly path?: string }, loadedName: string | undefined, loaded: { readonly day?: number } | undefined, own: boolean): string | null =>
  change.path && loadedName && (loaded?.day !== undefined || own || loadedName !== change.name) ? change.path : null;

/** Branded page route when duplicating a Journals feed pane into a split. */
export const duplicateFeedRoute = (name: string, loaded: { readonly kind: PageKind } | undefined): PageRouteLike =>
  ({ kind: "page", name, pageKind: loaded?.kind ?? "journal" });

/** Saved filter address for Linked / Unlinked References. */
export const filters = (pageName: string, unlinked = false): FilterAddress => ({
  storageKey: unlinked ? `unlinked\0${pageName}` : pageName,
  canonical: canonicalDisplay,
  resolveMap: <V>(raw: Readonly<Record<string, V>>): Record<string, V> =>
    Object.fromEntries(Object.entries(raw).map(([entryName, state]) => [canonicalDisplay(entryName), state])),
}) as FilterAddress;

/** Branded capture/append operation preserving the N1 operation table. */
export const operation = (action: CaptureAction, name: string): CaptureCommand => ({
  action, name, pageKind: action === "capture-legacy-journal" ? "journal" : "page", followAdmitted: action === "capture-typed",
}) as CaptureCommand;
