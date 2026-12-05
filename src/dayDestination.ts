import type { JournalDayAnswer, PageDto, PageKind, PageRead } from "./types";
import { dayPage, type DayDestination } from "./routeTypes";
export type { DayDestination } from "./routeTypes";

export const sidebarDay = Symbol("sidebar day");

/** Use the day and path carried by a fileless written date. */
export function withJournalProposal(page: PageDto, day: number, path: string) {
  return { ...page, day, proposalPath: path };
}

/** Decode the day owner's direct answer, keeping the file's own ordinal. */
export function selectedJournalDay(answer: JournalDayAnswer) {
  if (answer.journal.unreadable) {
    const [path, reason] = answer.journal.unreadable;
    throw new Error(`${path}: ${reason}`);
  }
  const page = answer.page;
  if (!page || page.day !== answer.journal.day) return null;
  return { page, target: dayPage(page.name, page.kind, page.id, page.day, answer.journal.proposed) };
}

/** Decode a feed row produced by the day owner. */
export function journalFeedDestination(page: PageRead): DayDestination | undefined {
  if (page.day === undefined) return undefined;
  return dayPage(page.name, page.kind, page.id, page.day, page.proposed === true);
}

type LoadedDay = { name: string; kind: PageKind; day?: number; id?: string; proposalPath?: string };

/** Use the address of a file or proposal already admitted to the working set. */
export function loadedDayDestination(page: LoadedDay): DayDestination | undefined {
  const path = page.id ?? page.proposalPath;
  if (!path || page.day === undefined) return undefined;
  return dayPage(page.name, page.kind, path, page.day, page.id === undefined);
}

/** Check the held slot and path in O(1), including after a proposal's first save. */
export function holdsDayDestination(page: LoadedDay | undefined, target: DayDestination): boolean {
  return page?.name === target.name && page.day === target.day && (page.id ?? page.proposalPath) === target.path;
}
