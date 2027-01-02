// Unfinished tasks go to today (chapter 06): from a past day, or fetched from the days before. How, the settings say; the core
// does it in one step, says how many came, and Undo takes it back.
import type { Carry, Day, FromDays, PageName, SectionPage } from "../channel";
import type { Offer } from "../surface";
import { say } from "../speech";
import { isoOf, today } from "./days";
import type { Frame } from "./frame";

/** The setting that means the last day with notes, however long ago that is. */
const LAST_WITH_NOTES = 0;

const send = (frame: Frame, from: FromDays): void => {
  const { carries_outline: with_outline, carries_heading: under_heading } = frame.device;
  const wish: Carry = { from, with_outline, under_heading };
  frame.window.wish({ Carry: wish }, "Nothing", null, null);
};

/** To today, from so many days before it. */
export function fetchTasks(frame: Frame, days: number = frame.device.carries_from): void {
  send(frame, days === LAST_WITH_NOTES ? "LastWithNotes" : { Last: days });
}

type Way = "carry" | "fetch";
/** null: it is no day, or one that is still to come. */
function wayOf(day: Day | null): Way | null {
  if (!day) return null;
  const [its, now] = [isoOf(day), isoOf(today())];
  if (its === now) return "fetch";
  return its < now ? "carry" : null;
}
const wayOfPage = (frame: Frame, name: PageName): Way | null => wayOf(frame.window.near.day_named(name));

export const canCarry = (frame: Frame, name: PageName): boolean => wayOfPage(frame, name) === "carry";
export const canFetch = (frame: Frame, name: PageName): boolean => wayOfPage(frame, name) === "fetch";

/** The tasks of a past day go to today. */
export async function carryTasks(frame: Frame, name: PageName): Promise<boolean> {
  if (!canCarry(frame, name)) return false;
  send(frame, { Page: await frame.window.page(name, frame.window.signal) });
  return true;
}

/** Beside the title of a day: a past one has it only if there is something to carry. It does what it says, whatever the time is by now. */
export function offerToCarry(frame: Frame, { page, day, read_only, waiting, has_open_tasks }: SectionPage): Offer | null {
  const way = wayOf(day);
  if (!frame.device.offers_to_carry || !way || read_only || waiting || (way === "carry" && !has_open_tasks)) return null;
  return { page, words: say(`page.${way}Tasks`), does: () => (way === "fetch" ? fetchTasks(frame) : send(frame, { Page: page })) };
}
