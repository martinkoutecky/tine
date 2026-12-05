import type { JournalDayAnswer, PageKind, PageRead } from "./types";

declare const selectedDay: unique symbol;

/** A target opened by day holds the ordinal and the owner's file or proposal.
 * On restore, the stored path is a hint until the day has been selected again. */
export type DayDestination = {
  readonly [selectedDay]: true;
  readonly name: string;
  readonly pageKind: PageKind;
  readonly path: string;
  readonly day: number;
  readonly proposed: boolean;
};

function destination(name: string, pageKind: PageKind, path: string, day: number, proposed: boolean): DayDestination {
  return { name, pageKind, path, day, proposed } as DayDestination;
}

/** Decode the day owner's direct answer, keeping the file's own ordinal. */
export function selectedJournalDay(answer: JournalDayAnswer) {
  if (answer.journal.unreadable) {
    const [path, reason] = answer.journal.unreadable;
    throw new Error(`${path}: ${reason}`);
  }
  const page = answer.page;
  if (!page || page.day !== answer.journal.day) return null;
  return { page, target: destination(page.name, page.kind, page.id, page.day, answer.journal.proposed) };
}

/** Decode a feed row produced by the day owner. */
export function journalFeedDestination(page: PageRead): DayDestination | undefined {
  if (page.day === undefined) return undefined;
  return destination(page.name, page.kind, page.id, page.day, page.proposed === true);
}

type LoadedDay = { name: string; kind: PageKind; day?: number; id?: string; proposalPath?: string };

/** Use the address of a file or proposal already admitted to the working set. */
export function loadedDayDestination(page: LoadedDay): DayDestination | undefined {
  const path = page.id ?? page.proposalPath;
  if (!path || page.day === undefined) return undefined;
  return destination(page.name, page.kind, path, page.day, page.id === undefined);
}

/** Restore a serialized day address for reselection. */
export function restoredDayDestination(name: string, kind: PageKind, path: string, day: unknown, proposed: unknown): DayDestination | undefined {
  if (typeof day !== "number" || !Number.isSafeInteger(day) || typeof proposed !== "boolean") return undefined;
  return destination(name, kind, path, day, proposed);
}

/** Check the held slot and path in O(1), including after a proposal's first save. */
export function holdsDayDestination(page: LoadedDay | undefined, target: DayDestination): boolean {
  return page?.name === target.name && page.day === target.day && (page.id ?? page.proposalPath) === target.path;
}
