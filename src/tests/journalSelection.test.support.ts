import { journalTitle, localDateFromDayKey } from "../journal";
import type { JournalDayAnswer } from "../types";

export function journalSelection(day: number, proposed: boolean): JournalDayAnswer {
  const name = journalTitle(localDateFromDayKey(day));
  return {
    journal: { day, proposed, unreadable: null },
    page: {
      id: `journals/${day}.md`, day, name, title: name, kind: "journal", format: "md",
      pre_block: null, blocks: [], read_only: false, guide: false, rev: "test",
    },
  };
}
