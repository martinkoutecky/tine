import { createEffect, createSignal, untrack } from "solid-js";
import { GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";
import { absent_link_is_journal, format_journal_date, journal_day_json, parse_journal_format_json } from "./interface/wasm/lsdoc_wasm.js";
import { onAppReturn } from "./windowRealm";
import type { LocalClock } from "./interface/ipc.gen";

/** Journal dates and title formatting. `journalTitle` and `parseJournalTitle`
 * read the graph's active formats set by `setJournalFormats`;
 * `formatJournal` and `parseJournalWith` take an explicit format. All operations
 * are independent of graph size and write no files. Parsing returns null for
 * unrecognized/invalid titles.
 * Await initParser() before formatting/parsing, as app boot does. Parser init
 * failures propagate; there is no alternate date grammar. */

let titleFormat = GRAPH_CONFIG_DEFAULTS.journal_page_title_format;
let fileFormat = GRAPH_CONFIG_DEFAULTS.journal_file_name_format;

/** The app's wall clock (GH #607). The backend's time-zone rules are the
 * calendar authority: journal membership, the feed's `as_of_day` and relative
 * queries all use them. A WebView can carry older zone rules than the OS (the
 * AppImage bundles its own ICU, which still applied Mexico City's abolished
 * daylight saving time), and a frontend "today" read from `new Date()` then
 * disagreed with the backend's for an hour a night, stalling the journal feed.
 * `journalClock.now()` is `new Date()` shifted by the difference between the two zone
 * offsets at one instant: zero whenever both sides agree, so it changes nothing
 * for a WebView with current rules. Its local getters read the backend's wall
 * clock. Every frontend read of "now" goes through here
 * (`src/appClock.guard.test.ts`). O(1), no I/O. */
let zoneSkewMs = 0;

/** Stale zone rules move an offset by an hour or two (a DST rule, a zone
 *  re-basing); a wider disagreement is likelier a backend that failed to detect
 *  the zone at all (and fell back to UTC), where the WebView is the better
 *  witness. */
const MAX_ZONE_SKEW_MINUTES = 180;

function skewFor(clock: LocalClock): number {
  const browserOffset = -new Date(clock.unix_ms).getTimezoneOffset();
  const skew = clock.offset_minutes - browserOffset;
  return Math.abs(skew) > MAX_ZONE_SKEW_MINUTES ? 0 : skew * 60_000;
}

{
  const injected = (globalThis as { __TINE_LOCAL_CLOCK__?: LocalClock }).__TINE_LOCAL_CLOCK__;
  if (injected && Number.isFinite(injected.offset_minutes) && Number.isFinite(injected.unix_ms)) {
    zoneSkewMs = skewFor(injected);
  }
}

/** Calendar callers use corrected local getters. Persisted UTC instants must
 * use the unshifted clock: a zone-rule correction is not elapsed time. */
declare const selection: unique symbol;
export type Selected = Readonly<{ at: Date; day: number; [selection]: true }>;
type CalendarPage = { day?: number; kind: string; name: string };

export const journalClock = {
  now: (): Date => new Date(Date.now() + zoneSkewMs),
  instant: (): Date => new Date(Date.now()),
  select(): Selected {
    const at = journalClock.now();
    return { at, day: localDayKey(at) } as Selected;
  },
  shown,
  title: (day?: number): string => journalTitle(day === undefined ? journalClock.now() : localDateFromDayKey(day)),
  isToday(page: CalendarPage | number, key = shown()): boolean {
    const day = typeof page === "number" ? page : page.day;
    return day !== undefined ? day === key : typeof page !== "number" && page.kind === "journal" && page.name === journalClock.title(key);
  },
  matches: (at: Date, view: { y: number; m: number }, d: number): boolean =>
    view.y === at.getFullYear() && view.m === at.getMonth() && d === at.getDate(),
} as const;

/** Adopt a fresh backend clock sample and re-derive the reactive day key. The
 *  sample is the one periodic clock read (every ten minutes, below), so it also
 *  bounds how late the day key can lag a resume from sleep or a time-zone
 *  change that no focus or visibility event announced. O(1). */
export function setBackendClock(clock: LocalClock): void {
  if (!Number.isFinite(clock.offset_minutes) || !Number.isFinite(clock.unix_ms)) return;
  zoneSkewMs = skewFor(clock);
  resyncDay();
}

let clockSourceInstalled = false;
/** Keep the correction current: now, on focus/visibility, and every ten minutes
 *  (a zone transition moves both offsets at once for an agreeing WebView, so a
 *  stale sample can only err where the correction was already needed). */
export function installBackendClock(read: () => Promise<LocalClock>): void {
  if (clockSourceInstalled || typeof window === "undefined") return;
  clockSourceInstalled = true;
  const refresh = () => void read().then(setBackendClock, () => {});
  refresh();
  window.setInterval(refresh, 10 * 60_000);
  onAppReturn(refresh);
}

/** Stable local calendar day, also across DST changes. */
export function localDayKey(now = journalClock.now()): number {
  return now.getFullYear() * 10_000 + (now.getMonth() + 1) * 100 + now.getDate();
}

/** Inverse for a valid local yyyymmdd key, returning local midnight. Invalid
 * keys normalize as JS dates do; nonfinite keys produce an invalid Date. */
export function localDateFromDayKey(key: number): Date {
  const date = new Date(0);
  date.setHours(0, 0, 0, 0);
  date.setFullYear(Math.floor(key / 10_000), Math.floor((key % 10_000) / 100) - 1, key % 100);
  return date;
}

/** Milliseconds until the next local midnight plus margin, clamped to at least 1. */
export function localDayRolloverDelay(now = journalClock.now(), marginMs = 25): number {
  const next = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  return Math.max(1, next.getTime() - now.getTime() + marginMs);
}

const [dayKey, setDayKey] = createSignal(localDayKey());
let dayKeyArmed = false;
let dayTimer: number | undefined;

/** Test-only override of the reactive day signal until the next clock sync or
 * rollover timer; the real clock is unchanged. */
export function setCurrentDayKeyForTest(key: number): void { setDayKey(key); }

/** Test-only: resynchronize the day signal and re-arm its midnight timer from
 * the current (possibly fake) clock, as a wake does. */
export function resyncCurrentDayForTest(): void { shown(); resyncDay(); }

/** Re-read the local day and re-arm the next-midnight timer from now. Sleep
 * pauses timers and a zone change moves midnight, so every wake/focus/
 * visibility return and every backend clock sample comes through here, not
 * only the timer. O(1); the signal notifies only when the day changed. */
function resyncDay(): void {
  setDayKey(localDayKey());
  if (!dayKeyArmed) return;
  if (dayTimer !== undefined) window.clearTimeout(dayTimer);
  dayTimer = window.setTimeout(resyncDay, localDayRolloverDelay());
}

/** Reactive local day for controls that stay mounted through midnight: the
 * app's one date-change signal (card hB3Lv8). O(1), without file I/O. The
 * first browser call synchronizes from the clock and installs one midnight
 * timer plus focus/visibility listeners for the module lifetime; later calls
 * read the signal. There is no disposer. */
function shown(): number {
  if (!dayKeyArmed && typeof window !== "undefined") {
    dayKeyArmed = true;
    resyncDay();
    onAppReturn(resyncDay);
  }
  return dayKey();
}

/** Run `onDay` whenever the window's active calendar day advances (midnight or
 * wake from sleep). Call inside a Solid reactive root; O(1). */
export function onDayRollover(onDay: () => void): void {
  let day = untrack(shown);
  createEffect(() => {
    const today = shown();
    if (today === day) return;
    day = today;
    onDay();
  });
}

/** The day a query view asks its question for, part of its run key (card
 * hB3Lv8). `day` starts at today; `follow(asOfDay)` moves it to the current day
 * only when the answer on screen (the backend's `as_of_day`) was resolved for
 * another day, so a day-relative answer is re-asked once after the date
 * changes and a date-independent one (no `asOfDay`) never is. A view mounted
 * after midnight starts at the new day, so it cannot adopt yesterday's cached
 * answer. Two steps because the run key needs `day` before the answer it
 * follows exists. Call inside a component; O(1) per change. */
export function createAnswerDay(): { day: () => number; follow: (asOfDay: () => number | null | undefined) => void } {
  const [followed, setFollowed] = createSignal(untrack(shown));
  const follow = (asOfDay: () => number | null | undefined) => createEffect(() => {
    const asOf = asOfDay();
    const today = shown();
    if (asOf != null && asOf !== today) setFollowed(today);
  });
  return { day: () => { followed(); return untrack(shown); }, follow };
}

export type JournalDateParts = { readonly y: number; readonly m: number; readonly d: number };

/// Set the active journal title format (effective format from `GraphMeta.journal_page_title_format`).
export function setJournalTitleFormat(fmt: string): void {
  titleFormat = fmt;
}

/// Set both journal formats from GraphMeta: the title format renders titles;
/// both feed the one date answerer (`parseJournalTitle`).
export function setJournalFormats(title: string, file: string): void {
  setJournalTitleFormat(title);
  fileFormat = file;
}

/** Active effective journal formats `(file, title)` for native date-token resolution. */
export const journalFormats = () => ({ file: fileFormat, title: titleFormat });

/** Native format grammar with a bounded compiled-pattern cache. O(format + title), no I/O. */
export function formatJournal(d: Date, fmt: string): string {
  return format_journal_date(d.getFullYear(), d.getMonth() + 1, d.getDate(), fmt);
}

/** Construct local calendar parts without Date's 1900 offset for years 0–99.
 * Reject impossible dates. O(1), no I/O; month is zero-based. */
export function localCalendarDate(y: number, m: number, d: number): Date | null {
  const date = new Date(2000, 0, 1);
  date.setFullYear(y, m, d);
  return date.getFullYear() === y && date.getMonth() === m && date.getDate() === d ? date : null;
}

/// The journal page title for a date, in the graph's configured title format.
export function journalTitle(d: Date): string {
  return formatJournal(d, titleFormat);
}

/// Try to parse `s` as a date in pattern `fmt` (the inverse of formatJournal, for
/// the token subset Logseq uses). Mirrors the Rust `Format::parse` so a
/// `[[journal title]]` link can be routed to the journal page rather than opened
/// as an empty regular page. Returns the date iff the whole string is valid.
// Fixed-capacity pure cache: no graph state, no per-lookup key allocation.
const parsedTitles: ({fmt:string; input:string; parts:JournalDateParts|null} | undefined)[] = Array(64);
let parsedTitleSlot = 0;
export function parseJournalWith(s: string, fmt: string): JournalDateParts | null {
  const cached = parsedTitles.find(entry => entry?.fmt === fmt && entry.input === s);
  if (cached) return cached.parts;
  const parts = JSON.parse(parse_journal_format_json(s, fmt)) as JournalDateParts | null;
  if (parts) Object.freeze(parts);
  parsedTitles[parsedTitleSlot] = {fmt, input:s, parts};
  parsedTitleSlot = (parsedTitleSlot + 1) % parsedTitles.length;
  return parts;
}

const parsedDays: ({file:string; title:string; input:string; parts:JournalDateParts|null} | undefined)[] = Array(64);
let parsedDaySlot = 0;

/** The graph's one date answerer, `tine_index::date::JournalFormat::parse`
 * run through wasm (the same Rust code the backend runs; D-20261102-JDL: the
 * native list, the configured file-name format included). Explicit formats,
 * for callers that are not the open graph (the browser mock). O(name), no I/O. */
export function parseJournalDayIn(name: string, file: string, title: string): JournalDateParts | null {
  if (!/\d/.test(name)) return null;
  const cached = parsedDays.find(entry => entry?.file === file && entry.title === title && entry.input === name);
  if (cached) return cached.parts;
  const parts = JSON.parse(journal_day_json(name, file, title)) as JournalDateParts | null;
  if (parts) Object.freeze(parts);
  parsedDays[parsedDaySlot] = {file, title, input:name, parts};
  parsedDaySlot = (parsedDaySlot + 1) % parsedDays.length;
  return parts;
}

function journalParts(name: string): JournalDateParts | null {
  return parseJournalDayIn(name, fileFormat, titleFormat);
}

/** The kind of a link target the page inventory does not list (no file,
 * alias or reference claims it): a journal iff the name is a date, decided by
 * the Rust rule `JournalFormat::absent_link_is_journal` through wasm. */
export function absentLinkIsJournal(name: string): boolean {
  return absent_link_is_journal(name, fileFormat, titleFormat);
}

/// A `[[name]]` link / quick-switch pick opens the journal (not an empty page)
/// when `name` is a journal date by the graph's one date answerer.
export function parseJournalTitle(name: string): Date | null {
  const parts = journalParts(name);
  return parts ? localCalendarDate(parts.y, parts.m - 1, parts.d) : null;
}
