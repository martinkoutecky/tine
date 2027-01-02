import { canCarry, canFetch, carryTasks, fetchTasks } from "../carrying";
import type { Command, CommandName } from "./command";

const fetch = (name: CommandName, days?: number): Command => ({
  name,
  keys: [],
  run(frame, { column }) {
    column.settle();
    fetchTasks(frame, days);
  },
});

/** Unfinished tasks go to today; without a number from as many days as the settings say. */
export const carrying: readonly Command[] = [
  { name: "page/carry-tasks", keys: [], page: carryTasks, now: (frame, name) => (canCarry(frame, name) ? {} : null) },
  { name: "page/fetch-tasks", keys: [], unlisted: true, page: (frame) => fetchTasks(frame), now: (frame, name) => (canFetch(frame, name) ? {} : null) },
  fetch("journal/carry"),
  fetch("journal/carry-last-day", 0),
  fetch("journal/carry-week", 7),
  fetch("journal/carry-month", 31),
  fetch("journal/carry-year", 366),
];
