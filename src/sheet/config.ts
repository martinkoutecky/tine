import type { Format } from "../types";
import { SCHEMA_PROP_TYPES, SHEET_BUILTIN_FIELDS, childrenSheetConfig, facetsOf, fieldIdentity, firstFieldsByIdentity, isAggregateFn, isSheetBuiltinField, parseAuthoredFields, parseFields, schemaByIdentity, schemaScalar, sheetConfig, visitFieldSchema, type AggregateFn, type FieldId, type FieldSpec, type FieldType, type SheetConfig, type SheetView } from "../text";
export { SCHEMA_PROP_TYPES, SHEET_BUILTIN_FIELDS, childrenSheetConfig, fieldIdentity, firstFieldsByIdentity, isSheetBuiltinField, parseAuthoredFields, parseFields, schemaByIdentity, sheetConfig, visitFieldSchema, type FieldSpec, type FieldType, type SheetConfig, type SheetView };

/** Sheet config straight from a block's raw text, through the ONE block-property
 *  recognizer (`facetsOf`, lsdoc-backed + memoized) — never a second `key::` /
 *  drawer line scanner here (a duplicate recognizer drifts: fence-awareness,
 *  org drawer edge cases). */
export function sheetConfigFromRaw(raw: string, format: Format): SheetConfig {
  return sheetConfig(facetsOf(raw, format).properties);
}

export const TABLE_COLUMN_MAX_WIDTH = 1600;
const TABLE_COLUMN_MIN_WIDTH = 64;
const TABLE_COLUMN_WIDTH_LIMIT = 256;
const TABLE_COLUMN_KEY_LIMIT = 512;
const tableColumnKeyValid = (key: string) => key.length > 0 && key.length <= TABLE_COLUMN_KEY_LIMIT && !/[\0-\x1f\x7f]/.test(key);

/** Parse identity-keyed table widths from `tine.table-widths`; invalid entries
 * are ignored and work is bounded to 256 accepted columns. */
export function parseTableColumnWidths(value: string): ReadonlyMap<string, number> {
  const out = new Map<string, number>();
  for (const part of value.split(";")) {
    const eq = part.indexOf("=");
    if (eq <= 0 || part.indexOf("=", eq + 1) >= 0) continue;
    const token = part.slice(eq + 1).trim();
    if (!/^\d+$/.test(token)) continue;
    const width = Number(token);
    if (!Number.isSafeInteger(width) || width < TABLE_COLUMN_MIN_WIDTH || width > TABLE_COLUMN_MAX_WIDTH) continue;
    try {
      const key = decodeURIComponent(part.slice(0, eq).trim());
      if (!tableColumnKeyValid(key)) continue;
      out.set(key, width);
      if (out.size >= TABLE_COLUMN_WIDTH_LIMIT) break;
    } catch { /* malformed URI escapes are isolated to one entry */ }
  }
  return out;
}

/** Serialize valid identity-keyed table widths deterministically. Work is
 * bounded to 256 columns; callers publish through the document edit door. */
export function serializeTableColumnWidths(widths: ReadonlyMap<string, number>): string {
  return [...widths.entries()]
    .filter(([key, width]) => tableColumnKeyValid(key) && Number.isFinite(width))
    .map(([key, width]) => [encodeURIComponent(key), Math.min(TABLE_COLUMN_MAX_WIDTH, Math.max(TABLE_COLUMN_MIN_WIDTH, Math.round(width)))] as const)
    .sort(([left], [right]) => left < right ? -1 : left > right ? 1 : 0)
    .slice(0, TABLE_COLUMN_WIDTH_LIMIT)
    .map(([key, width]) => `${key}=${width}`).join(";");
}

function isSchemaPropType(value: string): value is typeof SCHEMA_PROP_TYPES[number] {
  return (SCHEMA_PROP_TYPES as readonly string[]).includes(value);
}

export function serializeColWidths(widths: ReadonlyMap<number, number>): string {
  return [...widths.entries()]
    .filter(([col, px]) => Number.isInteger(col) && col >= 0 && Number.isFinite(px) && px >= 0)
    .sort(([a], [b]) => a - b)
    .map(([col, px]) => `${col}=${Math.round(px)}`)
    .join(";");
}

export function serializeColAggregates(aggregates: ReadonlyMap<string, AggregateFn>): string {
  return [...aggregates.entries()]
    .filter(([key, fn]) => key.trim() && !/[=;\n\r]/.test(key) && isAggregateFn(fn))
    .sort(([a], [b]) => {
      const ai = /^\d+$/.test(a) ? Number(a) : null;
      const bi = /^\d+$/.test(b) ? Number(b) : null;
      if (ai != null && bi != null) return ai - bi;
      if (ai != null) return -1;
      if (bi != null) return 1;
      return a.localeCompare(b);
    })
    .map(([key, fn]) => `${key}=${fn}`)
    .join(";");
}

/** The type of one declaration as `tine.fields` spells it, or null when it cannot be written. */
function fieldToken({ field, type }: FieldSpec): string | null {
  if (isSheetBuiltinField(field)) return type === "builtin" ? field : null;
  if (typeof type === "string") return type !== "builtin" && isSchemaPropType(type) ? type : null;
  const values = type.enum.map((v) => v.trim()).filter(Boolean);
  return values.length > 0 && values.every(schemaScalar) ? `enum:${values.join(",")}` : null;
}

/** `tine.fields` declaring `fields`, as an edit of the `stored` value: a declaration whose type did not
 * change keeps its bytes, and a part Tine cannot read stays behind the kept declaration it followed. A repeated
 * name reads as its first declaration, so a repeat is dropped. */
export function serializeFields(fields: readonly FieldSpec[], stored = ""): string {
  const authored = new Map<FieldId, { segment: string; token: string | null }>();
  const unread = new Map<FieldId | null, string[]>([[null, []]]);
  const kept = new Set(fields.map((spec) => spec.field));
  let last: FieldId | null = null;
  for (const segment of stored.split(";")) {
    if (!segment.trim()) continue;
    const spec = parseAuthoredFields(segment)[0];
    if (!spec) unread.get(last)!.push(segment);
    else if (!authored.has(spec.field)) {
      authored.set(spec.field, { segment, token: fieldToken(spec) });
      if (kept.has(spec.field)) unread.set(last = spec.field, []);
    }
  }
  const out = [...unread.get(null)!];
  const seen = new Set<FieldId>(), occupied = new Set<FieldId>();
  for (const spec of fields) {
    const name = spec.field.replace(/^prop:/, "").trim();
    const field: FieldId = isSheetBuiltinField(spec.field) ? spec.field : `prop:${name}`;
    const token = fieldToken(spec);
    if (!token || seen.has(field) || (field !== spec.field && !spec.field.startsWith("prop:")) || !schemaScalar(name)) continue;
    const identity = fieldIdentity(field), before = authored.get(field);
    if (occupied.has(identity) && !before) continue;
    seen.add(field);
    occupied.add(identity);
    out.push(before?.token === token ? before.segment : `${name}=${token}`, ...unread.get(field) ?? []);
  }
  return out.join(";");
}
