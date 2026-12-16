import type { JournalDayAnswer, PageKind, PageRead } from "./types";
import type { FriendlyPageMatchScope, ViewKind, QueryDisplayDraft } from "./query";
import type {
  BrandedPageTarget, FileTarget, IntentBrand, NamedPageLocation, NonEmptyPath,
} from "./names";

declare const selectedDay: unique symbol;

/** A journal route holds the owner's exact file or creation proposal. */
export type DayDestination = {
  readonly [selectedDay]: true;
  readonly name: string;
  readonly pageKind: PageKind;
  readonly path: string;
  readonly day: number;
  readonly proposed: boolean;
};

export type PageLocation = NamedPageLocation | DayDestination;

/** The page address supplied to a route, including any file or day the caller holds. */
export type PageTarget = BrandedPageTarget;

export function file<P extends string>(path: NonEmptyPath<P>, name: string, pageKind: PageKind, block?: string): FileTarget & { block?: string } {
  const trimmed = typeof path === "string" ? path.trim() : "";
  if (!trimmed) throw new Error("names.fromFile: file path cannot be blank");
  const location = { path: path as string, name, pageKind, ...(block === undefined ? {} : { block }) };
  return location as FileTarget & { block?: string };
}

export function stored<T extends Extract<Route, { kind: "page" }>>(route: T): T & IntentBrand {
  return route as T & IntentBrand;
}

export function blockPageTarget(ref: { page: string; pageKind: PageKind; path?: string }, block?: string): BrandedPageTarget & { block?: string } {
  const path = ref.path?.trim() ? ref.path : undefined;
  return {
    name: ref.page,
    pageKind: ref.pageKind,
    ...(path !== undefined ? { path } : {}),
    ...(block !== undefined ? { block } : {}),
  } as BrandedPageTarget & { block?: string };
}

/** The served claims, after a miss. Ordinary drafts remain pathless. */
export function writtenProposal([name, path, day]: NonNullable<import("./ipc.gen").Commands["written_proposal"]["result"]>): PageTarget {
  return day === null
    ? ({ name, pageKind: "page" } as BrandedPageTarget)
    : dayDestination(name, "journal", path, day, true);
}

function dayDestination(name: string, pageKind: PageKind, path: string, day: number, proposed: boolean): DayDestination {
  return { name, pageKind, path, day, proposed } as DayDestination;
}

/** Decode the day owner's direct answer, keeping the file's own ordinal. */
export function selectedJournalDay(answer: JournalDayAnswer) {
  if (answer.journal!.unreadable) {
    const [path, reason] = answer.journal!.unreadable;
    throw new Error(`${path}: ${reason}`);
  }
  const page = answer.page;
  if (!page || page.day !== answer.journal!.day) return null;
  return { page, target: dayDestination(page.name, page.kind, page.id, page.day, answer.journal!.proposed) };
}

/** Decode a feed row produced by the day owner. */
export function journalFeedDestination(page: PageRead): DayDestination | undefined {
  if (page.day === undefined) return undefined;
  return dayDestination(page.name, page.kind, page.id, page.day, page.proposed === true);
}

type LoadedDay = { name: string; kind: PageKind; day?: number; id?: string; proposalPath?: string };

/** Use the address of a file or proposal already admitted to the working set. */
export function loadedDayDestination(page: LoadedDay): DayDestination | undefined {
  const path = page.id ?? page.proposalPath;
  if (!path || page.day === undefined) return undefined;
  return dayDestination(page.name, page.kind, path, page.day, page.id === undefined);
}

/** Check the held slot and path in O(1), including after a proposal's first save. */
export function holdsDayDestination(page: LoadedDay | undefined, target: DayDestination): boolean {
  return page?.name === target.name && page.day === target.day && (page.id ?? page.proposalPath) === target.path;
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
  /** No page commands can target this spelling until activation selects a destination. */
  | { kind: "written"; text: string }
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
