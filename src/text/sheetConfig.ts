import { propertyKeyIdentities } from "./propertyKey";
import { queryMacroExtents } from "./queryMacro";

export type FieldId =
  | "state"
  | "priority"
  | "scheduled"
  | "deadline"
  | "tags"
  | "page"
  | `prop:${string}`
  | `formula:${string}`;

export type AggregateFn =
  | "sum"
  | "average"
  | "median"
  | "min"
  | "max"
  | "range"
  | "stddev"
  | "earliest"
  | "latest"
  | "empty"
  | "filled"
  | "unique"
  | "checked"
  | "unchecked"
  | "count";

export const AGGREGATE_FNS: readonly AggregateFn[] = [
  "sum",
  "average",
  "median",
  "min",
  "max",
  "range",
  "stddev",
  "earliest",
  "latest",
  "empty",
  "filled",
  "unique",
  "checked",
  "unchecked",
  "count",
];

const AGGREGATE_SET = new Set<string>(AGGREGATE_FNS);

export function isAggregateFn(value: string): value is AggregateFn {
  return AGGREGATE_SET.has(value);
}

export interface AggregateSegment { readonly keyStart: number; readonly keyEnd: number; readonly fn: string }
const BARE_QUERY_COUNT: AggregateSegment = { keyStart: 0, keyEnd: 0, fn: "count" };
const SPACE = /\s/;

/** Decode one stored aggregate segment, O(segment bytes), retaining spelling
 * and key spans for lossless rename. Sheet maps accept lowercase sheet functions.
 * A query list (bare count, duplicates) and a rename get any function: the sheet
 * codecs know a query's. Unreadable segments are left to the caller.
 * These are codecs for property VALUES, never readers of Logseq structure. */
export function decodeAggregateSegment(segment: string, policy: "sheet" | "query" | "rename"): AggregateSegment | null {
  if (policy === "query" && segment.trim().toLowerCase() === "count")
    return BARE_QUERY_COUNT;
  const eq = segment.indexOf("=");
  if (eq < 0 || segment.indexOf("=", eq + 1) >= 0 || segment.includes(";")) return null;
  let keyStart = 0, keyEnd = eq, fnStart = eq + 1, fnEnd = segment.length;
  while (keyStart < keyEnd && SPACE.test(segment[keyStart])) keyStart++;
  while (keyEnd > keyStart && SPACE.test(segment[keyEnd - 1])) keyEnd--;
  while (fnStart < fnEnd && SPACE.test(segment[fnStart])) fnStart++;
  while (fnEnd > fnStart && SPACE.test(segment[fnEnd - 1])) fnEnd--;
  // Rust `parse_col_aggregate_segment` trims both sides of '='; the shared
  // golden tests/fixtures/i12-col-aggregates-golden.json pins this policy.
  const fn = segment.slice(fnStart, fnEnd);
  if ((policy !== "query" && keyStart === keyEnd) || (policy === "sheet" && !isAggregateFn(fn))) return null;
  return { keyStart, keyEnd, fn };
}

function decodeParenArmor(src: string): string {
  let out = "";
  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i];
    out += ch;
    if (ch !== "(" || src[i + 1] !== " ") continue;
    let j = i + 1;
    while (src[j] === " ") j += 1;
    if (src[j] === "(") {
      out += " ".repeat(j - i - 2);
      i = j - 1;
    }
  }
  return out;
}

function decodeHashArmor(src: string): string {
  let out = "";
  let quote: "'" | "\"" | null = null;
  let escaped = false;

  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i];
    if (!quote) {
      out += ch;
      if (ch === "'" || ch === "\"") quote = ch;
      continue;
    }

    if (ch === "#" && out.endsWith("\\")) out = out.slice(0, -1);
    out += ch;

    if (escaped) escaped = false;
    else if (ch === "\\") escaped = true;
    else if (ch === quote) quote = null;
  }

  return out;
}

export function decodeFormulaExpr(line: string): string {
  return decodeParenArmor(decodeHashArmor(line));
}

export type SheetView = "table" | "grid" | "board";
export type FieldType =
  | "text"
  | "number"
  | "date"
  | "datetime"
  | "checkbox"
  | "list"
  | "ref"
  | { enum: readonly string[] }
  | "builtin";
export interface FieldSpec {
  field: FieldId;
  type: FieldType;
}

/** Prepare a property field for lookup while keeping its authored label. */
export function fieldIdentity(field: FieldId): FieldId {
  return field.startsWith("prop:") ? `prop:${propertyKeyIdentities([field.slice(5)])[0]}` : field;
}

export interface SheetConfig {
  /** What `tine.view` says, not what the block draws: ask {@link childrenSheetConfig} for that. */
  viewProperty: SheetView | null;
  groupBy: string | null;
  header: boolean;
  colWidths: ReadonlyMap<number, number>;
  colAggregates: ReadonlyMap<string, AggregateFn>;
  fields: readonly FieldSpec[];
  filter: string | null;
}

const VIEWS = new Set<SheetView>(["table", "grid", "board"]);
export const SHEET_BUILTIN_FIELDS = ["state", "priority", "scheduled", "deadline", "tags", "page"] as const;
export const SCHEMA_PROP_TYPES = ["text", "number", "date", "datetime", "checkbox", "list", "ref"] as const;
function isSchemaPropType(value: string): value is typeof SCHEMA_PROP_TYPES[number] {
  return (SCHEMA_PROP_TYPES as readonly string[]).includes(value);
}

export function isSheetBuiltinField(name: string): boolean {
  return (SHEET_BUILTIN_FIELDS as readonly string[]).includes(name);
}

/** Visit stored schema entries, including unsupported types, O(value bytes).
 * An already split value avoids resplitting for lossless writers.
 * Key offsets are UTF-16 within each segment; callbacks can preserve every byte
 * during rename. No entry objects are allocated. Type admission is parseFields'
 * policy; malformed/unknown entries remain available to a lossless writer. */
export function visitFieldSchema(value: string | readonly string[], visit: (segment: string, index: number, name: string, keyStart: number, valueStart: number) => void): void {
  const segments = typeof value === "string" ? value.split(";") : value;
  for (let index = 0; index < segments.length; index++) {
    const segment = segments[index];
    const eq = segment.indexOf("=");
    if (eq < 0) continue;
    const left = segment.slice(0, eq);
    const name = left.trim();
    visit(segment, index, name, left.indexOf(name), eq + 1);
  }
}

export function schemaScalar(value: string): boolean {
  return value.trim() !== "" && !/(\[\[|\(\(|\{\{|#|`|[=;\n\r])/.test(value);
}

function parseColWidths(value: string): ReadonlyMap<number, number> {
  const out = new Map<number, number>();
  for (const part of value.split(";")) {
    const m = /^\s*(\d+)\s*=\s*(\d+)\s*$/.exec(part);
    if (!m) continue;
    out.set(Number(m[1]), Number(m[2]));
  }
  return out;
}

function parseColAggregates(value: string): ReadonlyMap<string, AggregateFn> {
  const out = new Map<string, AggregateFn>();
  for (const part of value.split(";")) {
    const segment = decodeAggregateSegment(part, "sheet");
    if (segment) out.set(part.slice(segment.keyStart, segment.keyEnd), segment.fn as AggregateFn);
  }
  return out;
}

/** Read the individually authored declarations for schema edits and Rename.
 * The schema keeps its columns even when a spelling cannot start a new property line. */
export function parseAuthoredFields(value: string): readonly FieldSpec[] {
  const out: FieldSpec[] = [];
  const seen = new Set<string>();
  visitFieldSchema(value, (segment, _index, name, _keyStart, valueStart) => {
    if (seen.has(name) || !schemaScalar(name)) return;
    const token = segment.slice(valueStart).trim();

    if (isSheetBuiltinField(name)) {
      if (token !== name) return;
      seen.add(name);
      out.push({ field: name as FieldId, type: "builtin" });
      return;
    }

    let type: FieldType | null = null;
    if (isSchemaPropType(token)) {
      type = token as FieldType;
    } else if (token.startsWith("enum:")) {
      const values = token
        .slice("enum:".length)
        .split(",")
        .map((v) => v.trim())
        .filter(Boolean);
      if (values.length > 0 && values.every(schemaScalar)) type = { enum: values };
    }
    if (!type) return;
    seen.add(name);
    out.push({ field: `prop:${name}`, type });
  });
  return out;
}

export const schemaByIdentity = (fields: readonly FieldSpec[]) => firstFieldsByIdentity(fields, (spec) => spec.field);

export function firstFieldsByIdentity<T>(items: readonly T[], fieldOf: (item: T) => FieldId): ReadonlyMap<FieldId, T> {
  const fields = new Map<FieldId, T>();
  for (const item of items) {
    const identity = fieldIdentity(fieldOf(item));
    if (!fields.has(identity)) fields.set(identity, item);
  }
  return fields;
}

export function parseFields(value: string): readonly FieldSpec[] {
  return [...schemaByIdentity(parseAuthoredFields(value)).values()];
}

export function sheetConfig(props: readonly [string, string][]): SheetConfig {
  let view: SheetView | null = null;
  let groupBy: string | null = null;
  let header = false;
  let colWidths: ReadonlyMap<number, number> = new Map();
  let colAggregates: ReadonlyMap<string, AggregateFn> = new Map();
  let fields: readonly FieldSpec[] = [];
  let filter: string | null = null;

  for (const [rawKey, rawValue] of props) {
    const key = propertyKeyIdentities([rawKey])[0];
    const value = rawValue.trim();
    if (key === "tine.view") {
      const lower = value.toLowerCase();
      view = VIEWS.has(lower as SheetView) ? (lower as SheetView) : null;
    } else if (key === "tine.group-by") {
      groupBy = value || null;
    } else if (key === "tine.header") {
      header = value.toLowerCase() === "true";
    } else if (key === "tine.col-widths") {
      colWidths = parseColWidths(value);
    } else if (key === "tine.col-aggregates") {
      colAggregates = parseColAggregates(value);
    } else if (key === "tine.fields") {
      fields = parseFields(value);
    } else if (key === "tine.filter") {
      filter = value ? decodeFormulaExpr(value) : null;
    }
  }

  return { viewProperty: view, groupBy, header, colWidths, colAggregates, fields, filter };
}

/** The children-source sheet a block owns, or `view: null`. A table/board view on a
 * block whose body CONTAINS a {{query}} macro belongs to the query results (the macro
 * path renders it, rowSource: query) — the children-source face would render a SECOND,
 * empty sheet below it. The macro need not be the whole body: the §4 demo block is a
 * heading + {{query}} + tine.view:: board in ONE block. Grid stays children-source even
 * on a query block. ONE answer, shared by the live Block, the outline's visible order,
 * Find and the static export (I-12). */
export function childrenSheetConfig(properties: readonly [string, string][], raw: string): SheetConfig & { view: SheetView | null } {
  const cfg = sheetConfig(properties);
  const view = cfg.viewProperty;
  return { ...cfg, view: (view === "table" || view === "board") && queryMacroExtents(raw).length > 0 ? null : view };
}
