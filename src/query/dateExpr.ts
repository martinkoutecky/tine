import { msg, render } from "../i18n/index";
// Frontend resolver for the `between` date tokens the Rust engine understands
// (query.rs::resolve_date_token / parse_relative). Used by the query builder to
// preview a typed bound as a concrete date and to offer one-click relative
// presets. Kept dependency-free and on the frontend so the date picker never
// blocks on IPC. Absolute literals use the same Rust format reader via Wasm.
// The grammar is the engine's, not a second one: dateExpr.test.ts reads the same
// golden file as the Rust resolver (tests/fixtures/i12-date-token-golden.json).

import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import { journalTitle, journalClock, localCalendarDate, parseJournalWith } from "../journal";

// Deferred catalog messages; property getters resolve in the consuming computation.
const UI_MESSAGES = {
  "editor-today": msg("editor-today"),
  "editor-last-7-days": msg("editor-last-7-days"),
  "editor-last-30-days": msg("editor-last-30-days"),
  "editor-next-7-days": msg("editor-next-7-days"),
  "editor-this-week": msg("editor-this-week"),
};

function addDays(d: Date, n: number): Date {
  const r = new Date(d);
  r.setDate(r.getDate() + n);
  return r;
}
function daysInMonth(year: number, month0: number): number {
  const leap = (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
  return month0 === 1 ? (leap ? 29 : 28) : [3, 5, 8, 10].includes(month0) ? 30 : 31;
}
/** Mirrors `JournalDate::add_months`: carry into years, clamp the day to the
 *  target month. Pure arithmetic then one `setFullYear(y, m, d)`, so years 0-99
 *  stay literal (a `new Date(y, ...)` constructor would remap them to 19xx). */
function addMonths(d: Date, n: number): Date {
  const total = d.getMonth() + n;
  const year = d.getFullYear() + Math.floor(total / 12);
  const month = ((total % 12) + 12) % 12;
  const r = new Date(d);
  r.setFullYear(year, month, Math.min(d.getDate(), daysInMonth(year, month)));
  return r;
}

/** The largest relative offset, in years (the same span in days, weeks and
 *  months): `MAX_DATE_OFFSET_YEARS` in date_token.rs. */
const MAX_OFFSET_YEARS = 10_000;
const UNITS_PER_YEAR = { d: 366, w: 53, m: 12, y: 1 } as const;

/** Resolve a bound token to a concrete date, or null if it needs the graph
 *  (a journal page title) or is malformed. `today` defaults to the real today. */
export function resolveDateToken(tok: string, today = journalClock.now()): Date | null {
  const t = tok.trim();
  switch (t.toLowerCase()) {
    case "":
      return null;
    case "today":
    case "now":
      return today;
    case "yesterday":
      return addDays(today, -1);
    case "tomorrow":
      return addDays(today, 1);
  }
  // Signed relative duration: [+-]N[dwmy], ASCII digits and a LOWERCASE unit
  // (`-7D` is not one), bounded like the engine's `DateToken::relative`.
  const rel = /^([+-]?)(\d+)([dwmy])$/.exec(t);
  if (rel) {
    const unit = rel[3] as keyof typeof UNITS_PER_YEAR;
    const magnitude = Number(rel[2]);
    if (!(magnitude <= MAX_OFFSET_YEARS * UNITS_PER_YEAR[unit])) return null;
    const n = (rel[1] === "-" ? -1 : 1) * magnitude;
    switch (unit) {
      case "d":
        return addDays(today, n);
      case "w":
        return addDays(today, n * 7);
      case "m":
        return addMonths(today, n);
      case "y":
        return addMonths(today, n * 12);
    }
  }
  // Query tokens allow extra zero padding on the month and day.
  const parts = t.split(t.includes("_") ? "_" : "-");
  let date = null;
  if (parts.length === 3 && parts.every((part) => /^\d+$/.test(part))) {
    const [year, month, day] = parts;
    date = parseJournalWith(`${year}-${Number(month)}-${Number(day)}`, "yyyy-MM-dd");
  } else if (/^[a-z]{3} /i.test(t)) {
    date = parseJournalWith(t, GRAPH_CONFIG_DEFAULTS.journal_page_title_format);
  }
  return date ? localCalendarDate(date.y, date.m - 1, date.d) : null;
}

/** Short, human preview of a resolved token ("→ Jun 16th, 2026"), or "" if the
 *  token can't be resolved on the frontend. */
export function previewDate(tok: string, today = journalClock.now()): string {
  const d = resolveDateToken(tok, today);
  return d ? journalTitle(d) : "";
}

/** Relative-range presets for the builder: each yields [startToken, endToken]
 *  using the same DSL tokens the engine resolves. */
export interface DatePreset {
  label: string;
  start: string;
  end: string;
}
export const DATE_PRESETS: DatePreset[] = [
  { get label() { return render(UI_MESSAGES["editor-today"]); }, start: "today", end: "today" },
  { get label() { return render(UI_MESSAGES["editor-last-7-days"]); }, start: "-7d", end: "today" },
  { get label() { return render(UI_MESSAGES["editor-last-30-days"]); }, start: "-30d", end: "today" },
  { get label() { return render(UI_MESSAGES["editor-next-7-days"]); }, start: "today", end: "+7d" },
  { get label() { return render(UI_MESSAGES["editor-this-week"]); }, start: "-1w", end: "+1w" },
];
