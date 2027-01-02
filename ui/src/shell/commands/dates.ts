import type { Priority } from "../../channel";
import { openCalendarFor, openDayToLink } from "../calendar";
import { plusDays, today } from "../days";
import { openPriority } from "../priority";
import type { Command } from "./command";

const priority = (name: "editor/priority-a" | "editor/priority-b" | "editor/priority-c" | "editor/priority-none", priority: Priority | null): Command => ({
  name,
  keys: [],
  act: { what: (on) => (on?.blocks.length ? { SetPriority: { page: on.page, blocks: [...on.blocks], priority } } : null) },
});

/** A link to the day that lies so many days ahead. */
const link = (name: "editor/link-today" | "editor/link-tomorrow" | "editor/link-yesterday" | "editor/link-this-day", ahead: number | null): Command => ({
  name,
  keys: [],
  act: {
    what: (on) => {
      const spot = on?.at?.spot;
      return spot ? { LinkToDay: { spot, day: ahead === null ? null : plusDays(today(), ahead) } } : null;
    },
  },
});

/** Chapter 06. In Logseq none of them has a key, and ours is free there. None with Ctrl+Alt: on Windows that is AltGr, which writes letters (18). */
export const dates: readonly Command[] = [
  { name: "editor/schedule", keys: ["mod+shift+d"], opens: (column, aim) => openCalendarFor(column, aim, "Scheduled") },
  { name: "editor/deadline", keys: [], opens: (column, aim) => openCalendarFor(column, aim, "Deadline") },
  { name: "editor/priority", keys: [], opens: (column, aim) => openPriority(column, aim) },
  priority("editor/priority-a", "A"),
  priority("editor/priority-b", "B"),
  priority("editor/priority-c", "C"),
  priority("editor/priority-none", null),
  link("editor/link-today", 0),
  link("editor/link-tomorrow", 1),
  link("editor/link-yesterday", -1),
  link("editor/link-this-day", null),
  { name: "editor/link-day", keys: [], opens: openDayToLink },
];
