import type { PageKind } from "./types";
import type { FriendlyPageMatchScope, ViewKind, QueryDisplayDraft } from "./query";
import type { DayDestination } from "./dayDestination";
import { openingAnswer, type Target } from "./nameIndex";

type AbsentOpening = Extract<Target, { kind: "absent" }>;
type JournalOpening = (AbsentOpening & { day: number }) | { kind: "cold"; day: number };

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
);
export type PageTarget = NamedPageTarget | DayDestination;

/** A held or saved view can still carry a legacy journal title. */
export type PageLocation = NamedPageLocation | PageTarget;

/** Use the file when one is known, or open the written name. */
export function pageOpenTarget(location: PageLocation): PageTarget {
  return carriesOpening(location) ? location : { ...location, pageKind: "page" };
}

function carriesOpening(location: PageLocation): location is PageTarget {
  return location.pageKind === "page" || !!location.path ||
    (openingAnswer in location && location[openingAnswer]?.day != null);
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
