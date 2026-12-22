import type { JournalDayAnswer, PageKind, PageRead } from "../types";
import type { BrandedPageTarget, NamedPageLocation } from "../names";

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
/** A named rename can guard a file while its initiating route remains pathless. */
export type RenameTarget = PageLocation & { expectedPath?: string };
/** Where a page now lives, for a view that showed `page`; null when it is not the page that moved. */
export type PageFollower = (page: PageLocation) => PageLocation | null;

function dayDestination(name: string, pageKind: PageKind, path: string, day: number, proposed: boolean): DayDestination {
  return { name, pageKind, path, day, proposed } as DayDestination;
}

/** The served claims, after a miss. Ordinary drafts remain pathless. */
export function writtenProposal([name, path, day]: NonNullable<import("../interface/ipc.gen").Commands["written_proposal"]["result"]>): BrandedPageTarget {
  return day === null ? ({ name, pageKind: "page" } as BrandedPageTarget) : dayDestination(name, "journal", path, day, true);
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

type LoadedSlot = { id?: string; proposalPath?: string };
type LoadedDay = LoadedSlot & { name: string; kind: PageKind; day?: number };

/** The address a loaded slot holds: its file, else the proposal it will be created as. */
export const loadedAddress = (page: LoadedSlot | undefined): string | undefined => page?.id ?? page?.proposalPath;
export const holdsLoadedAddress = (page: LoadedSlot | undefined, path: string | undefined): boolean =>
  !!page && loadedAddress(page) === path;
/** Whether the slot holds the file `at` (null: no file yet, whatever it proposes). */
export const holdsCommittedFile = (page: LoadedSlot | undefined, at: string | null): boolean =>
  !!page && (page.id ?? null) === at;

/** Whether the day destination selected now matches the one held (path and file state). */
export function sameDayDestination(held: Pick<DayDestination, "path" | "proposed">, now: DayDestination): boolean {
  return held.path === now.path && held.proposed === now.proposed;
}

/** Use the address of a file or proposal already admitted to the working set. */
export function loadedDayDestination(page: LoadedDay): DayDestination | undefined {
  const path = loadedAddress(page);
  if (!path || page.day === undefined) return undefined;
  return dayDestination(page.name, page.kind, path, page.day, page.id === undefined);
}

/** Check the held slot and path in O(1), including after a proposal's first save. */
export function holdsDayDestination(page: LoadedDay | undefined, target: DayDestination): boolean {
  return page?.name === target.name && page.day === target.day && holdsLoadedAddress(page, target.path);
}
