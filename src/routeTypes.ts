import type { PageKind } from "./types";
import type { FriendlyPageMatchScope, ViewKind, QueryDisplayDraft } from "./query";
import { resolveLegacyJournal, resolveName, type Target } from "./nameIndex";
import { localDayKey, parseJournalTitle } from "./journal";
import { displayedName, ownerPath, resolvedTarget } from "./pageIndex";
import { parserReady } from "./render/parse";

declare const pageTarget: unique symbol;
declare const selectedDay: unique symbol;
export const openingAnswer = Symbol("opening answer");

type AbsentOpening = Extract<Target, { kind: "absent" }>;
type JournalOpening = (AbsentOpening & { day: number }) | { kind: "cold"; day: number } | { kind: "legacy"; day?: never };

interface NamedPageLocation {
  name: string;
  pageKind: PageKind;
  path?: string;
  [openingAnswer]?: AbsentOpening | JournalOpening;
  day?: never;
  proposed?: never;
}

/** A written or exact-file request, or a selected journal with its ordinal and proposal state. */
export type NamedPageTarget = NamedPageLocation & (
  { pageKind: "page" } | { path: string } |
  { [openingAnswer]: JournalOpening }
) & { readonly [pageTarget]: true };
export type PageTarget = NamedPageTarget | DayDestination;
export type DayDestination = {
  readonly [selectedDay]: true;
  readonly name: string;
  readonly pageKind: PageKind;
  readonly path: string;
  readonly day: number;
  readonly proposed: boolean;
};

/** A held or saved view can still carry a legacy journal title. */
export type PageLocation = NamedPageLocation | PageTarget;
type HeldTitle = Omit<NamedPageLocation, "pageKind"> & { pageKind?: PageKind };

/** Text entered by the user or written in the graph. */
export function writtenPage(name: string): NamedPageTarget {
  return { name, pageKind: "page" } as NamedPageTarget;
}

export function filePage(name: string, pageKind: PageKind, path: string): NamedPageTarget & { path: string } {
  return { name, pageKind, path } as NamedPageTarget & { path: string };
}

export function dayPage(name: string, pageKind: PageKind, path: string, day: number, proposed: boolean): DayDestination {
  return { name, pageKind, path, day, proposed } as DayDestination;
}

/** A control's held address, including title-only journal locations from older views. */
export function heldPage(location: NamedPageLocation | HeldTitle): NamedPageTarget;
export function heldPage(location: PageLocation): PageTarget;
export function heldPage(location: PageLocation | HeldTitle): PageTarget {
  const { name } = location;
  const path = "path" in location ? location.path : undefined;
  if ("day" in location && location.day !== undefined) {
    return dayPage(name, location.pageKind, location.path, location.day, location.proposed);
  }
  const pageKind = location.pageKind ?? heldTitleKind(name);
  if (path) return filePage(name, pageKind, path);
  const answer = openingAnswer in location ? location[openingAnswer] : undefined;
  if (answer || pageKind === "journal") return {
    name, pageKind, [openingAnswer]: answer ?? { kind: "legacy" },
  } as NamedPageTarget;
  return writtenPage(name);
}

function heldTitleKind(name: string): PageKind {
  const displayed = displayedName(name);
  return displayed.name === name ? displayed.kind : "page";
}

/** Transport a written opening and the proposal that belongs to it. */
export function namedTarget(name: string): NamedPageTarget {
  const answer = resolveName(name);
  if (answer.kind === "unknown") {
    const date = parserReady() && parseJournalTitle(name);
    return date ? journalOpening(name, localDayKey(date)) : writtenPage(name);
  }
  if (answer.kind === "absent") return {
    name, pageKind: answer.day === null ? "page" : "journal", [openingAnswer]: answer,
  } as NamedPageTarget;
  const destination = answer.destination;
  return destination ? filePage(destination.title, destination.kind, destination.path) : writtenPage(name);
}

/** Resolve a title request once, keeping the destinations already carried by file and day targets. */
export function resolveOpening(target: PageTarget): PageTarget {
  if (target.path) return target;
  const carried = openingAnswer in target ? target[openingAnswer] : undefined;
  if (!carried) return namedTarget(target.name);
  if (carried.kind !== "legacy") return target;
  const answer = resolveLegacyJournal(target.name);
  const destination = "destination" in answer ? answer.destination : null;
  return destination ? filePage(destination.title, destination.kind, destination.path) : target;
}

function journalOpening(name: string, day: number): NamedPageTarget {
  return { name, pageKind: "journal", [openingAnswer]: { kind: "cold", day } } as NamedPageTarget;
}

/** Decode the page part of a tab or sidebar row from the existing session format. */
export function decodeSavedPage(location: NamedPageLocation): NamedPageTarget {
  return heldPage(location);
}

/** Reuse the opening of a route that already has a destination. */
export const targetOfRoute = heldPage;

/** Match a held file or day against a loaded page, using the keyed row for a title-only target. */
export function pageTargetMatchesLoaded(
  target: PageLocation,
  page: { name: string; kind: PageKind; id?: string; day?: number; proposalPath?: string } | null | undefined,
): boolean {
  if (target.day !== undefined) return !!page && page.day === target.day && (page.id === target.path ||
    (target.proposed === true && page.proposalPath === target.path));
  const opening = target[openingAnswer];
  if (opening?.kind === "absent" && opening.day !== null) {
    return page?.day === opening.day && (page.id !== undefined || page.proposalPath === opening.id);
  }
  const path = target.path ?? ownerPath(resolvedTarget(target.name, target.pageKind));
  return !!page && page.name === target.name && page.kind === target.pageKind
    && (path === undefined || page.id === path);
}

/** A named rename can guard a file while its initiating route remains pathless. */
export type RenameTarget = PageLocation & { expectedPath?: string };

/** Where a page now lives, for a view that showed `page`; null when it is not
 *  the page that moved. A rename's one answer for views of a moved page. */
export type PageFollower = (page: PageLocation) => PageLocation | null;

export type QueryPresentation = ViewKind;

export interface QueryRoute {
  kind: "query";
  id: string;
  sourceKind: "search" | "dsl";
  source: string;
  presentation: QueryPresentation;
  /** Each family inherits `presentation` until its own choice is set. */
  pagePresentation?: QueryPresentation;
  blockPresentation?: QueryPresentation;
  /** A present draft, including `{}`, replaces that family's inherited display. */
  pageDisplay?: QueryDisplayDraft;
  blockDisplay?: QueryDisplayDraft;
  /** Omitted means the historical names/aliases-only page membership. */
  pageMatchScope?: FriendlyPageMatchScope;
  /** A query opened from a block that asks for "Pages and blocks" shows both families; omitted
   *  means the query's own anchor decides which one is shown (dsl workspaces only). */
  resultKinds?: "pages-and-blocks";
}

/** One reader tab. viewId identifies the tab's view, while filename identifies
 * the asset; page and scale are saved per view in the graph session. */
export interface PdfRoute {
  kind: "pdf";
  viewId: string;
  filename: string;
  label: string;
  page?: number;
  scale?: number;
}

/** A bad saved PDF tab stays closable without discarding its containing pane. */
export interface InvalidRoute {
  kind: "invalid";
  title: string;
  message: string;
}

export type Route =
  | { kind: "journals" }
  /** The Concord overview: a view of the derived conflict queue, never a file. */
  | { kind: "conflicts" }
  /** The full All Pages list: a view of the page inventory, never a file. */
  | { kind: "all-pages" }
  /** The full Namespaces tree: a view of the page-name inventory, never a file. */
  | { kind: "namespaces" }
  | { kind: "all-graphs" }
  | QueryRoute
  | PdfRoute
  | InvalidRoute
  | (PageLocation & {
    kind: "page";
    block?: string;
    /** Sibling-index path to `block`, saved in a session for an ID-less block (navigation
     * never writes an `id::`); resolved by position on restore, then settled into `block`. */
    blockPos?: number[];
  });

/** A persisted sibling-index path (`blockPos`), or null when malformed. Bounded so
 * a hostile or corrupt session cannot make a restore walk an enormous path. */
export function parseBlockPos(raw: unknown): number[] | null {
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > 256) return null;
  return raw.every((n) => Number.isSafeInteger(n) && n >= 0 && n <= 1_000_000) ? raw.slice() as number[] : null;
}
