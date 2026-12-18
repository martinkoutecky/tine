import { msg, render } from "../i18n/index";
// Frontend preview for `between` date tokens via `tine_query::resolve_date_token`
// (`lsdoc-wasm`), so the date token grammar and calendar arithmetic of
// `previewDate` and template expansion are Rust's.

import { journalFormats, journalTitle, journalClock, localCalendarDate } from "../journal";
import { resolve_date_token } from "../render/wasm/lsdoc_wasm.js";

// Deferred catalog messages; property getters resolve in the consuming computation.
const UI_MESSAGES = {
  "editor-today": msg("editor-today"),
  "editor-last-7-days": msg("editor-last-7-days"),
  "editor-last-30-days": msg("editor-last-30-days"),
  "editor-next-7-days": msg("editor-next-7-days"),
  "editor-this-week": msg("editor-this-week"),
};

/** Resolve a date token to its native `yyyymmdd` ordinal via `lsdoc-wasm`. */
export function resolveDateOrdinal(tok: string, today = journalClock.now()): number | undefined {
  const { file, title } = journalFormats();
  return resolve_date_token(tok, today.getFullYear(), today.getMonth() + 1, today.getDate(), file, title);
}

/** Short, human preview of a resolved token ("→ Jun 16th, 2026"), or "" if the
 *  token can't be resolved by the engine. */
export function previewDate(tok: string, today = journalClock.now()): string {
  const ord = resolveDateOrdinal(tok, today);
  if (ord === undefined) return "";
  const md = ((ord % 10000) + 10000) % 10000;
  const year = (ord - md) / 10000;
  const d = localCalendarDate(year, Math.floor(md / 100) - 1, md % 100);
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
