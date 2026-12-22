import type { FieldValue } from "./fields";
import { t } from "../i18n";
import { isoDatePrefix, sheetNumber } from "./typed";
import type { AggFn } from "../interface/ipc.gen";
import { AGGREGATE_FNS, decodeAggregateSegment, isAggregateFn, type AggregateFn, type AggregateSegment } from "../text";

export { AGGREGATE_FNS, decodeAggregateSegment, isAggregateFn, type AggregateFn, type AggregateSegment };

// The generated type names every total a query has; a new one does not compile until it is listed.
const QUERY_TOTALS: Record<AggFn, true> = { count: true, sum: true, avg: true };
export const QUERY_AGGREGATE_FNS = Object.keys(QUERY_TOTALS) as readonly AggFn[];
export const isQueryAggregateFn = (value: string): value is AggFn => Object.hasOwn(QUERY_TOTALS, value);
/** Whether a sheet or a query has this total, in any case. */
export const isAnyTotal = (fn: string): boolean => isAggregateFn(fn.toLowerCase()) || isQueryAggregateFn(fn.toLowerCase());

// Consumers may retain the table; each read resolves in the active locale.
export const AGGREGATE_LABELS = Object.defineProperties({}, Object.fromEntries(
  AGGREGATE_FNS.map(fn => [fn, { enumerable: true, get: () => t("sheet-aggregate-name", { fn }) }]),
)) as Record<AggregateFn, string>;

/** Query aggregate spelling; ordered entries are never reduced to a map. */
export function encodeQueryAggregate([field, fn]: readonly [string, AggFn]): string {
  return field ? `${field}=${fn}` : fn;
}

/** One stored segment as its query total, or null when it is none. */
export function decodeQueryAggregate(segment: string): [string, AggFn] | null {
  const decoded = decodeAggregateSegment(segment, "query"), fn = decoded?.fn.toLowerCase() ?? "";
  return decoded && isQueryAggregateFn(fn) ? [segment.slice(decoded.keyStart, decoded.keyEnd), fn] : null;
}

function textOf(value: FieldValue | string | null | undefined): string {
  if (value == null) return "";
  return typeof value === "string" ? value : value.raw ?? value.text;
}

function formatNumber(n: number): string {
  if (!Number.isFinite(n)) return "0";
  const rounded = Math.round(n * 1000) / 1000;
  return `${Object.is(rounded, -0) ? 0 : rounded}`;
}

function withSkipped(text: string, skipped: number): string {
  if (skipped <= 0) return text;
  return text ? `${text} (${skipped} skipped)` : `(${skipped} skipped)`;
}

function numericValues(values: readonly (FieldValue | string | null | undefined)[]): { nums: number[]; skipped: number } {
  const nums: number[] = [];
  let skipped = 0;
  for (const value of values) {
    const text = textOf(value).trim();
    const n = sheetNumber(text, "aggregate-prefix");
    if (n !== null) nums.push(n);
    else skipped++;
  }
  return { nums, skipped };
}

function dateValues(values: readonly (FieldValue | string | null | undefined)[]): { dates: string[]; skipped: number; numericNonDates: number } {
  const dates: string[] = [];
  let skipped = 0;
  let numericNonDates = 0;
  for (const value of values) {
    const text = textOf(value).trim();
    const iso = isoDatePrefix(text);
    if (iso) {
      dates.push(iso);
    } else {
      if (sheetNumber(text, "aggregate-prefix") !== null) numericNonDates++;
      skipped++;
    }
  }
  dates.sort();
  return { dates, skipped, numericNonDates };
}

function isCheckedText(text: string): boolean {
  const lower = text.trim().toLowerCase();
  return lower === "done" || lower === "true" || lower === "yes" || lower === "checked" || lower === "x" || lower === "[x]";
}

function aggregateNumbers(fn: AggregateFn, values: readonly (FieldValue | string | null | undefined)[]): string {
  const { nums, skipped } = numericValues(values);
  if (!nums.length) return withSkipped("0", skipped);
  nums.sort((a, b) => a - b);
  switch (fn) {
    case "sum":
      return withSkipped(formatNumber(nums.reduce((a, b) => a + b, 0)), skipped);
    case "average":
      return withSkipped(formatNumber(nums.reduce((a, b) => a + b, 0) / nums.length), skipped);
    case "median": {
      const mid = Math.floor(nums.length / 2);
      const val = nums.length % 2 ? nums[mid] : (nums[mid - 1] + nums[mid]) / 2;
      return withSkipped(formatNumber(val), skipped);
    }
    case "min":
      return withSkipped(formatNumber(nums[0]), skipped);
    case "max":
      return withSkipped(formatNumber(nums[nums.length - 1]), skipped);
    case "range":
      return withSkipped(formatNumber(nums[nums.length - 1] - nums[0]), skipped);
    case "stddev": {
      const mean = nums.reduce((a, b) => a + b, 0) / nums.length;
      const variance = nums.reduce((sum, n) => sum + (n - mean) ** 2, 0) / nums.length;
      return withSkipped(formatNumber(Math.sqrt(variance)), skipped);
    }
    default:
      return withSkipped("0", skipped);
  }
}

function aggregateDates(fn: AggregateFn, values: readonly (FieldValue | string | null | undefined)[]): string {
  const { dates, skipped } = dateValues(values);
  if (!dates.length) return withSkipped("", skipped);
  if (fn === "earliest") return withSkipped(dates[0], skipped);
  if (fn === "latest") return withSkipped(dates[dates.length - 1], skipped);
  return withSkipped(`${dates[0]} - ${dates[dates.length - 1]}`, skipped);
}

export function aggregate(fn: AggregateFn, values: readonly (FieldValue | string | null | undefined)[]): string {
  if (fn === "empty") return `${values.filter((v) => textOf(v).trim() === "").length}`;
  if (fn === "filled" || fn === "count") return `${values.filter((v) => textOf(v).trim() !== "").length}`;
  if (fn === "unique") return `${new Set(values.map((v) => textOf(v).trim()).filter(Boolean)).size}`;
  if (fn === "checked") return `${values.filter((v) => isCheckedText(textOf(v))).length}`;
  if (fn === "unchecked") return `${values.filter((v) => !isCheckedText(textOf(v))).length}`;
  if (fn === "earliest" || fn === "latest") return aggregateDates(fn, values);
  if (fn === "range") {
    const dates = dateValues(values);
    if (dates.dates.length > 0 && dates.numericNonDates === 0) return aggregateDates(fn, values);
  }
  return aggregateNumbers(fn, values);
}

export function collectAggregateColumns(
  rows: Iterable<{ cellIds: readonly string[] }>,
  columns: readonly number[],
  valueOf: (id: string | null) => string,
): ReadonlyMap<number, readonly string[]> {
  const result = new Map<number, string[]>();
  for (const column of columns) result.set(column, []);
  for (const row of rows) {
    for (const column of columns) {
      result.get(column)!.push(valueOf(row.cellIds[column] ?? null));
    }
  }
  return result;
}
