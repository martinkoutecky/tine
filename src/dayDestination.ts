import type { JournalConflict, JournalDayAnswer, JournalFile, PageKind, PageRead } from "./types";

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

/** Use the address of a file or proposal already admitted to the working set. */
export function loadedDayDestination(page: { name: string; kind: PageKind; day?: number; id?: string; proposalPath?: string }): DayDestination | undefined {
  const path = page.id ?? page.proposalPath;
  if (!path || page.day === undefined) return undefined;
  return destination(page.name, page.kind, path, page.day, page.id === undefined);
}

/** Restore a serialized day address. A route read revalidates the address before editing. */
export function restoredDayDestination(name: string, kind: PageKind, path: string, day: unknown, proposed: unknown): DayDestination | undefined {
  if (typeof day !== "number" || !Number.isSafeInteger(day)) return undefined;
  return destination(name, kind, path, day, proposed === true);
}

/** Use the specific file picked from a duplicate-day listing. */
export function journalConflictDestination(conflict: JournalConflict, file: JournalFile): DayDestination | undefined {
  if (conflict.day === undefined) return undefined;
  return destination(conflict.title, "journal", file.path, conflict.day, false);
}
