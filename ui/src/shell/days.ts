// Days as a calendar counts them, and times as a hand writes them. No clock of the browser is asked but for today.
import { each } from "../channel";
import type { Day, Time } from "../channel";
import { asciiDigits, formatDate, languageNow } from "../speech";
import { now } from "../surface";

/** The browser's own counting, at noon of a day without summer time. */
const asDate = ({ year, month, day }: Day): Date => {
  const date = new Date(Date.UTC(2000, month - 1, day, 12));
  date.setUTCFullYear(year, month - 1, day);
  return date;
};
const ofDate = (d: Date): Day => ({ year: d.getUTCFullYear(), month: d.getUTCMonth() + 1, day: d.getUTCDate() });

export const today = (): Day => now().day;
/** How often the clock is looked at, in ms: no timer goes on while the computer sleeps, and a clock can be set. */
const LOOK = 5_000;

const lookers = new Set<() => void>();
const lookAll = (): void => each(lookers, (look) => look());
let timer = 0;

/** Tells when today is another day than before: at midnight, or as soon as one looks again; all who asked hear it at once. The answer ends it. */
export function onNewDay(tell: (day: Day) => void): () => void {
  let last = today();
  const look = (): void => {
    const day = today();
    if (isSameDay(day, last)) return;
    last = day;
    tell(day);
  };
  if (!lookers.size) {
    timer = window.setInterval(lookAll, LOOK);
    window.addEventListener("focus", lookAll);
    document.addEventListener("visibilitychange", lookAll);
  }
  lookers.add(look);
  return () => {
    if (!lookers.delete(look) || lookers.size) return;
    clearInterval(timer);
    window.removeEventListener("focus", lookAll);
    document.removeEventListener("visibilitychange", lookAll);
  };
}

export const isSameDay = (a: Day, b: Day): boolean => a.year === b.year && a.month === b.month && a.day === b.day;

/** `2026-03-09` */
export const isoOf = ({ year, month, day }: Day): string => `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;

export function plusDays(day: Day, n: number): Day {
  const date = asDate(day);
  date.setUTCDate(date.getUTCDate() + n);
  return ofDate(date);
}

/** The same day of another month, or its last. */
export function plusMonths({ year, month, day }: Day, n: number): Day {
  const at = year * 12 + month - 1 + n;
  const first = { year: Math.floor(at / 12), month: (at % 12) + 1, day: 1 };
  const next = plusDays({ ...first, day: 28 }, 4); // some day of the month behind it
  return { ...first, day: Math.min(day, plusDays({ ...next, day: 1 }, -1).day) };
}

/** 0 for Monday to 6 for Sunday, as the settings of a graph count them. */
export const weekday = (day: Day): number => (asDate(day).getUTCDay() + 6) % 7;

/** The first day of its week, if weeks begin on this weekday. */
export const weekOf = (day: Day, first: number): Day => plusDays(day, -((weekday(day) - first + 7) % 7));

/** The six weeks that show the month of this day. */
export function monthOf(day: Day, first: number): Day[][] {
  const start = weekOf({ ...day, day: 1 }, first);
  return [0, 1, 2, 3, 4, 5].map((week) => [0, 1, 2, 3, 4, 5, 6].map((n) => plusDays(start, week * 7 + n)));
}

export const said = (day: Day, how: Intl.DateTimeFormatOptions): string => formatDate(asDate(day), { ...how, timeZone: "UTC" });

/** Short column heading in the small calendar: 2-letter English, 1-character Chinese and Persian. */
export const weekdayHeader = (day: Day): string =>
  languageNow() === "en" ? said(day, { weekday: "short" }).slice(0, 2) : said(day, { weekday: "narrow" });

/** `9`, `9:`, `9:30`, `0930`, `9.30`, `5pm`; null: nothing; undefined: it is no time of day. */
export function readTime(text: string): Time | null | undefined {
  const clean = asciiDigits(text).trim();
  if (!clean) return null;
  const found = /^(\d{1,2})[:.]?(\d{2})?\s*([ap]m)?$/i.exec(clean);
  if (!found) return undefined;
  const half = found[3];
  const [hour, minute] = [Number(found[1]), Number(found[2] ?? 0)];
  if (minute > 59 || (half ? hour < 1 || hour > 12 : hour > 23)) return undefined;
  return { hour: half ? (hour % 12) + (/^p/i.test(half) ? 12 : 0) : hour, minute };
}

export const saidTime = ({ hour, minute }: Time): string => `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
