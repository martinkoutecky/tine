// Frontend preview for `between` date tokens via `tine_query::resolve_date_token`
// (`lsdoc-wasm`), so the date token grammar and calendar arithmetic of
// `previewDate` and template expansion are Rust's.
import { journalFormats, journalTitle, journalClock, localCalendarDate } from "../journal";
import { resolve_date_token } from "../interface/wasm/lsdoc_wasm.js";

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
