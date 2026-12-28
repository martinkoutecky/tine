// Repeating tasks. A SCHEDULED/DEADLINE timestamp may carry a repeater, e.g.
// `<2026-06-16 Tue +1w>` (cumulative), `.+1w` (from completion), `++1w`. When a
// repeating task is cycled to DONE, OG instead advances the date(s) to the next
// occurrence and resets the marker to the workflow's open state. The dates are
// advanced here; the marker is the title's (document/edits/title.ts).

import { blockRegions, parseBlock, renderPlanningOf } from "./parse";
import { utf8ToUtf16Cursor } from "./utf16Cursor";
import type { TimestampPoint } from "./ast";
import type { Format } from "../types";

import { journalClock, localCalendarDate } from "../journal";
const WD = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
export type RepMode = "+" | "++" | ".+";
type Repeater = {mode: RepMode; num: number; unit: string};

/** Decode lsdoc's accepted repetition tuple. UI/completion share this policy:
 * day/week/month/year are supported; zero cookies retain their existing no-advance policy; hourly cookies are unsupported. */
const repetitionCache = new WeakMap<TimestampPoint, Repeater | null>();
function repetition(point: TimestampPoint): Repeater | null {
  if (repetitionCache.has(point)) return repetitionCache.get(point)!;
  const r = point.repetition as [[string], [string], number] | undefined;
  if (!Array.isArray(r) || !Array.isArray(r[0]) || !Array.isArray(r[1])) return null;
  const mode = ({Plus:"+", DoublePlus:"++", Dotted:".+"} as Record<string,RepMode>)[r[0][0]];
  const unit = ({Day:"d", Week:"w", Month:"m", Year:"y"} as Record<string,string>)[r[1][0]];
  const result = mode && unit && r[2] >= 0 ? {mode, unit, num:r[2]} : null;
  repetitionCache.set(point, result);
  return result;
}
const cookie = (r: Repeater | null): string | null => r ? `${r.mode}${r.num}${r.unit}` : null;

/** Project a parser-accepted planning point into calendar UI state. O(1), no parse. */
export function scheduleParts(value: unknown): {y:number; m:number; d:number; time:string|null; repeater:string|null} | null {
  const point = value as TimestampPoint;
  if (!point?.date) return null;
  const {year:y, month, day:d} = point.date;
  if (!localCalendarDate(y, month - 1, d)) return null;
  const time = point.time ? `${String(point.time.hour).padStart(2,"0")}:${String(point.time.min).padStart(2,"0")}` : null;
  return {y, m:month - 1, d, time, repeater:cookie(repetition(point))};
}

/** Read a date-picker cookie using the same parser grammar as task planning.
 * Bounded synthetic timestamp, no regex/fallback grammar, no graph or I/O. */
export function parseRepeater(raw: string | null): Repeater {
  const p = raw ? blockRegions(`\nSCHEDULED: <2000-01-01 Sat ${raw}>`, "md").planning[0] : null;
  return p && repetition(p.date as TimestampPoint) || {mode:"+", num:1, unit:""};
}

/** One planning writer, using explicit parts. Month is zero-based. O(1). */
export function planningTimestamp(parts: {y:number; m:number; d:number; time?:string|null; repeater?:string|null}): string {
  const date = localCalendarDate(parts.y, parts.m, parts.d);
  if (!date) throw new Error("Invalid planning date");
  return `<${String(parts.y).padStart(4,"0")}-${String(parts.m+1).padStart(2,"0")}-${String(parts.d).padStart(2,"0")} ${WD[date.getDay()]}${parts.time ? ` ${parts.time}` : ""}${parts.repeater ? ` ${parts.repeater}` : ""}>`;
}

/** Advance the dates of a repeating task; null when none of its dates holds a
 * supported repeater. Its dates are the ones its chips show (`renderPlanningOf`),
 * several on a line too; each changes in its place. Completion-time `.+` and
 * catch-up `++` policies retain the existing calendar rollover semantics.
 * One cached parse; O(dates + catch-up steps). */
export function advanceRepeat(raw: string, format: Format): string | null {
  const at = utf8ToUtf16Cursor(raw);
  let next = "", copied = 0, rolled = false;
  for (const p of renderPlanningOf(parseBlock(raw, format === "org"))) {
    const point = p.date as TimestampPoint;
    const r = repetition(point), parts = scheduleParts(point);
    if (!r || !parts) continue;
    if (r.num === 0) { rolled = true; continue; }
    const date = r.mode === ".+" ? journalClock.now() : localCalendarDate(parts.y, parts.m, parts.d)!;
    const step = () => {
      if (r.unit === "d") date.setDate(date.getDate() + r.num);
      else if (r.unit === "w") date.setDate(date.getDate() + r.num*7);
      else if (r.unit === "m") date.setMonth(date.getMonth() + r.num);
      else date.setFullYear(date.getFullYear() + r.num);
    };
    const today = journalClock.now(); today.setHours(0,0,0,0);
    if (r.mode === "++" && date <= today && (r.unit === "d" || r.unit === "w")) {
      // Days and weeks are a fixed calendar length, so a date of any age lands
      // past today in one step (Math.round absorbs a DST hour in the difference).
      const days = r.num * (r.unit === "w" ? 7 : 1);
      const behind = Math.round((today.getTime() - date.getTime()) / 86_400_000);
      date.setDate(date.getDate() + (Math.floor(behind / days) + 1) * days);
    } else {
      // Months and years step on the calendar (a month end overflows into the next month); there are few.
      do { step(); } while (r.mode === "++" && date <= today);
    }
    const from = at(p.span_start), to = at(p.span_end);
    next += `${raw.slice(copied, from)}${p.kind.toUpperCase()}: ${planningTimestamp({
      y:date.getFullYear(), m:date.getMonth(), d:date.getDate(), time:parts.time, repeater:parts.repeater,
    })}`;
    copied = to;
    rolled = true;
  }
  return rolled ? next + raw.slice(copied) : null;
}
