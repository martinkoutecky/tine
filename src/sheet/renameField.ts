import { decodeAggregateSegment, isAnyTotal } from "./aggregate";
import { fieldIdentity, isSheetBuiltinField, parseAuthoredFields, sheetConfig, visitFieldSchema, type FieldSpec } from "./config";
import { astToExpr, decodeFormulaExpr, encodeFormulaExpr, formulaNameValid, parseFormula, type Ast } from "./formula";
import { blockRegions } from "../text/parse";
import type { Format } from "../text/ast";
import { propertiesByIdentity } from "../text";
import { isManagedField } from "./fields";

const PROPERTY_NAME = /^[A-Za-z_][A-Za-z0-9_-]*$/;
const FORMULA_LITERAL_NAMES = new Set(["true", "false", "null"]);
const PARTICIPATING_KEYS = new Set(["tine.fields", "tine.filter", "tine.group-by", "tine.col-aggregates"]);
const PLACES_NAMED = 3;
const FORMULA_PREFIX = "tine.formula.";

export interface RenameSource {
  id: string;
  page: string;
  raw: string;
  format: Format;
  /** The exact lsdoc-backed facet projection for this raw source. */
  recognizedProperties: readonly (readonly [string, string])[];
}

export interface PlanSheetFieldRenameInput {
  rowSource: "children" | "query";
  ownerWritable: boolean;
  schemaHome: "block" | "page" | null;
  owner: RenameSource;
  rows: readonly RenameSource[];
  pageProperties?: readonly (readonly [string, string])[];
  recognizeProperties?: (raw: string, format: Format) => readonly (readonly [string, string])[];
  oldField: string;
  newName: string;
}

export interface RenameRawCandidate {
  id: string;
  raw: string;
}

export interface SheetFieldRenamePlan {
  ownerId: string;
  page: string;
  oldField: string;
  newField: string;
  ownerRaw: string;
  rows: readonly RenameRawCandidate[];
}

export type SheetFieldRenamePlanResult =
  | { ok: true; plan: SheetFieldRenamePlan }
  | { ok: false; error: string };



interface PropertyOccurrence {
  line: number;
  key: string;
  value: string;
  keyStart: number;
  keyEnd: number;
  valueStart: number;
  valueEnd: number;
}

interface Replacement {
  start: number;
  end: number;
  value: string;
}

function fail(error: string): SheetFieldRenamePlanResult {
  return { ok: false, error };
}

/** Key/value spans of the lines a block's properties are read from; UTF-8 transport coordinates are mapped
 * to the editor's UTF-16 without recognizing source grammar. Cost O(raw). */
export function propertyOccurrences(raw: string, format: Format): readonly PropertyOccurrence[] {
  const bytes = new TextEncoder().encode(raw);
  const decoder = new TextDecoder();
  let byte = 0, offset = 0, line = 0;
  const at = (next: number) => {
    const segment = decoder.decode(bytes.subarray(byte, next));
    offset += segment.length;
    line += segment.split("\n").length - 1;
    byte = next;
    return offset;
  };
  return blockRegions(raw, format).properties.filter((p) => p.sheet_field !== false).map((p) => {
    at(p.line[0]);
    const index = line;
    const keyStart = at(p.key_range[0]), keyEnd = at(p.key_range[1]);
    const valueStart = at(p.value_range[0]), valueEnd = at(p.value_range[1]);
    return { line: index, key: raw.slice(keyStart, keyEnd), value: p.value,
      keyStart, keyEnd, valueStart, valueEnd };
  });
}

/** The core's one spelling of a property name, as everywhere else. */
const identityOf = (name: string): string => fieldIdentity(`prop:${name}`).slice("prop:".length);
const sameField = (a: string, b: string): boolean => identityOf(a) === identityOf(b);

/** The located lines, reduced as the core projects them, are the block's properties. */
function agreesWithFacets(located: readonly PropertyOccurrence[], pairs: RenameSource["recognizedProperties"]): boolean {
  // Which of several ids a block shows is the core's answer, not the last line.
  const named = (rows: readonly (readonly [string, string])[]) => propertiesByIdentity(rows.filter(([key]) => !sameField(key, "id")));
  const lines = named(located.map(({ key, value }) => [key, value] as const));
  const fields = named(pairs);
  return lines.size === fields.size && [...lines].every(([field, [, value]]) => fields.get(field)?.[1].trim() === value.trim());
}

function recognizedOccurrences(source: RenameSource): readonly PropertyOccurrence[] | string {
  const occurrences = propertyOccurrences(source.raw, source.format);
  if (!agreesWithFacets(occurrences, source.recognizedProperties)) {
    return `Cannot safely locate the canonical properties in ${source.id}; no changes were made.`;
  }
  return occurrences;
}

function replaceAll(raw: string, replacements: readonly Replacement[]): string {
  let out = "", at = 0;
  for (const { start, end, value } of [...replacements].sort((a, b) => a.start - b.start)) {
    out += raw.slice(at, start) + value;
    at = end;
  }
  return out + raw.slice(at);
}

/** `raw` with every line of the field renamed: a field written twice stays one field. */
export function renameCanonicalPropertyKey(raw: string, format: Format, oldName: string, newName: string): string {
  const lines = propertyOccurrences(raw, format).filter(({ key }) => key === oldName);
  return replaceAll(raw, lines.map(({ keyStart, keyEnd }) => ({ start: keyStart, end: keyEnd, value: newName })));
}

function sameSpecsExceptRename(before: readonly FieldSpec[], after: readonly FieldSpec[], oldField: string, newField: string): boolean {
  if (before.length !== after.length) return false;
  return before.every((spec, index) => {
    const expected = spec.field === oldField ? newField : spec.field;
    return after[index].field === expected && JSON.stringify(after[index].type) === JSON.stringify(spec.type);
  });
}

export function rewriteSchemaValueLosslessly(
  value: string,
  oldName: string,
  newName: string,
): { ok: true; value: string } | { ok: false; error: string } {
  const segments = value.split(";");
  const found: { index: number; start: number }[] = [];
  visitFieldSchema(segments, (_segment, index, name, start) => { if (name === oldName) found.push({ index, start }); });
  if (found.length !== 1) return { ok: false, error: `The table's columns must name ${oldName} once. No fields were renamed.` };
  const [{ index, start }] = found;
  segments[index] = segments[index].slice(0, start) + newName + segments[index].slice(start + oldName.length);
  const candidate = segments.join(";");
  if (!sameSpecsExceptRename(parseAuthoredFields(value), parseAuthoredFields(candidate), `prop:${oldName}`, `prop:${newName}`)) {
    return { ok: false, error: "The field schema could not be renamed losslessly." };
  }
  return { ok: true, value: candidate };
}

export function rewriteFieldAst(ast: Ast, oldName: string, newName: string): { ast: Ast; changed: boolean } {
  switch (ast.kind) {
    case "field":
      return sameField(ast.name, oldName) ? { ast: { ...ast, name: newName }, changed: true } : { ast, changed: false };
    case "literal":
    case "formulaRef":
      return { ast, changed: false };
    case "unary": {
      const expr = rewriteFieldAst(ast.expr, oldName, newName);
      return expr.changed ? { ast: { ...ast, expr: expr.ast }, changed: true } : { ast, changed: false };
    }
    case "binary": {
      const left = rewriteFieldAst(ast.left, oldName, newName);
      const right = rewriteFieldAst(ast.right, oldName, newName);
      return left.changed || right.changed
        ? { ast: { ...ast, left: left.ast, right: right.ast }, changed: true }
        : { ast, changed: false };
    }
    case "call": {
      const args = ast.args.map((arg) => rewriteFieldAst(arg, oldName, newName));
      return args.some((arg) => arg.changed)
        ? { ast: { ...ast, args: args.map((arg) => arg.ast) }, changed: true }
        : { ast, changed: false };
    }
    case "member": {
      const object = rewriteFieldAst(ast.object, oldName, newName);
      const args = ast.args?.map((arg) => rewriteFieldAst(arg, oldName, newName)) ?? null;
      const changed = object.changed || !!args?.some((arg) => arg.changed);
      return changed
        ? { ast: { ...ast, object: object.ast, args: args?.map((arg) => arg.ast) ?? null }, changed: true }
        : { ast, changed: false };
    }
  }
}

function rewriteExpression(value: string, oldName: string, newName: string):
  | { ok: true; value: string; changed: boolean }
  | { ok: false; error: string } {
  const decoded = decodeFormulaExpr(value.trim());
  const parsed = parseFormula(decoded);
  if (!parsed.ok) return { ok: false, error: `${parsed.error.message} at ${parsed.error.offset}` };
  // I-22: both the rewriting visitor and deparser recurse. Admission here
  // bounds their stack before either walks an imported left-deep expression.
  const pending: { ast: Ast; depth: number }[] = [{ ast: parsed.ast, depth: 0 }];
  while (pending.length) {
    const { ast, depth } = pending.pop()!;
    if (depth >= 128) return { ok: false, error: "Formula depth exceeds 128 for field rename." };
    const children = ast.kind === "binary" ? [ast.left, ast.right]
      : ast.kind === "unary" ? [ast.expr]
      : ast.kind === "call" ? ast.args
      : ast.kind === "member" ? [ast.object, ...(ast.args ?? [])] : [];
    for (const child of children) pending.push({ ast: child, depth: depth + 1 });
  }
  const rewritten = rewriteFieldAst(parsed.ast, oldName, newName);
  const candidate = rewritten.changed ? replaceTrimmedValue(value, encodeFormulaExpr(astToExpr(rewritten.ast))) : value;
  const reparsed = parseFormula(decodeFormulaExpr(candidate.trim()));
  if (!reparsed.ok) return { ok: false, error: `Rewritten expression is invalid: ${reparsed.error.message}` };
  return {
    ok: true,
    changed: rewritten.changed,
    value: candidate,
  };
}

function rewriteGroupBy(value: string, oldName: string, newName: string): string | null {
  const parsed = sheetConfig([["tine.group-by", value]]).groupBy;
  if (parsed == null && value.trim()) return null;
  return parsed?.startsWith("prop:") && sameField(parsed.slice(5), oldName) ? replaceTrimmedValue(value, `prop:${newName}`) : value;
}

function replaceTrimmedValue(original: string, value: string): string {
  const start = original.search(/\S/);
  if (start < 0) return value;
  const end = original.search(/\s*$/);
  return original.slice(0, start) + value + original.slice(end);
}

/** Whether an UNRECOGNIZED segment is nevertheless about the field being
 *  renamed. Preserving such a segment verbatim would leave a dangling reference
 *  to a name that no longer exists, and this helper cannot tell where the key
 *  ends inside it — so the rename refuses instead of guessing. */
function mentionsRenamedField(segment: string, oldName: string): boolean {
  return identityOf(segment).includes(fieldIdentity(`prop:${oldName}`));
}

/** Rename exact prop:<oldName> keys in the stored aggregate union, O(value
 * bytes), without dropping repeated keys, bare count or unsupported segments.
 * Refuse another spelling of it or unreadable segments mentioning the renamed field;
 * all other bytes and segment order survive unchanged. */
export function rewriteAggregateValue(
  value: string,
  oldName: string,
  newName: string,
): { ok: true; value: string } | { ok: false; error: string } {
  const segments = value.split(";");
  const oldKey = `prop:${oldName}`;
  const newKey = `prop:${newName}`;
  for (const [i, segment] of segments.entries()) {
    if (!segment.trim()) continue;
    const shape = decodeAggregateSegment(segment, "rename");
    if (!shape || !isAnyTotal(shape.fn)) {
      if (mentionsRenamedField(segment, oldName)) {
        return { ok: false, error: "The column aggregate configuration is malformed or ambiguous." };
      }
      continue;
    }
    const key = segment.slice(shape.keyStart, shape.keyEnd);
    if (key === oldKey) {
      segments[i] = segment.slice(0, shape.keyStart) + newKey + segment.slice(shape.keyEnd);
    } else if (sameField(key, oldKey)) {
      return { ok: false, error: `The table's column totals spell ${oldName} another way. No fields were renamed.` };
    }
  }
  return { ok: true, value: segments.join(";") };
}

type FormulaEntry<T> = { name: string; entry: T };

/** The formulas among `fields`, keyed by the identity of their property. */
function formulaEntries<T>(fields: Iterable<readonly [identity: string, key: string, entry: T]>): Map<string, FormulaEntry<T>> {
  const entries = new Map<string, FormulaEntry<T>>();
  for (const [identity, key, entry] of fields) {
    const name = key.trim().slice(FORMULA_PREFIX.length).trim();
    if (identity.startsWith(FORMULA_PREFIX) && formulaNameValid(name)) entries.set(identity, { name, entry });
  }
  return entries;
}

function uniqueConfigOccurrences(occurrences: readonly PropertyOccurrence[]):
  | { ok: true; byKey: Map<string, PropertyOccurrence> }
  | { ok: false; error: string } {
  const byKey = new Map<string, PropertyOccurrence>();
  for (const occurrence of occurrences) {
    const key = identityOf(occurrence.key);
    if (!PARTICIPATING_KEYS.has(key) && !key.startsWith(FORMULA_PREFIX)) continue;
    if (byKey.has(key)) return { ok: false, error: `The owner has duplicate ${occurrence.key} properties.` };
    byKey.set(key, occurrence);
  }
  return { ok: true, byKey };
}

/** Why the rename would make two fields one, naming where; null when it would not. A place is in the way
 *  when it has the new name, or another spelling of the old one: the column shows it too, and would lose it. */
function nameTaken(oldName: string, newName: string, schema: string, rows: ReadonlyMap<RenameSource, readonly PropertyOccurrence[]>): string | null {
  const taken = (key: string) => key !== oldName && (sameField(key, newName) || sameField(key, oldName));
  const places: { key: string; where: string }[] = [];
  visitFieldSchema(schema, (_segment, _index, key) => { if (taken(key)) places.push({ key, where: "the table's columns" }); });
  for (const [row, lines] of rows) {
    const line = lines.find(({ key }) => taken(key));
    if (line) places.push({ key: line.key, where: `"${row.raw.split("\n", 1)[0].slice(0, 40)}"` });
  }
  if (!places.length) return null;
  const more = places.length - PLACES_NAMED;
  return `${places[0].key} is already used in ${places.slice(0, PLACES_NAMED).map(({ where }) => where).join(", ")}`
    + `${more > 0 ? ` and ${more} more` : ""}. No fields were renamed.`;
}

function exactPropertyDelta(
  before: readonly PropertyOccurrence[],
  after: readonly PropertyOccurrence[],
  oldName: string,
  newName: string,
): boolean {
  if (before.length !== after.length) return false;
  return before.every((item, index) => {
    const expectedKey = item.key === oldName ? newName : item.key;
    return after[index].key === expectedKey && after[index].value === item.value;
  });
}

export function planSheetFieldRename(input: PlanSheetFieldRenameInput): SheetFieldRenamePlanResult {
  if (input.rowSource !== "children") return fail("Rename is available only for children-backed tables.");
  if (!input.ownerWritable) return fail("This table is read-only.");
  if (input.schemaHome !== "block") return fail("Rename requires a block-local field schema.");
  if (!input.oldField.startsWith("prop:")) return fail("Only declared property fields can be renamed.");
  const oldName = input.oldField.slice("prop:".length);
  const newName = input.newName.trim();
  if (!PROPERTY_NAME.test(newName)) {
    return fail("Field names must start with a letter or underscore and contain only letters, numbers, _ or -.");
  }
  if (FORMULA_LITERAL_NAMES.has(newName)) return fail(`${newName} is reserved by the formula language.`);
  if (newName === oldName) return fail("Enter a different field name.");
  const kept = [oldName, newName].find((name) => isManagedField(`prop:${name}`));
  if (kept) return fail(`Tine keeps ${kept} for itself.`);
  if (isSheetBuiltinField(identityOf(newName))) return fail(`${newName} is a built-in field name.`);
  if (input.rows.some((row) => row.page !== input.owner.page)) {
    return fail("All direct rows must belong to the table owner's page.");
  }

  const ownerOccurrencesResult = recognizedOccurrences(input.owner);
  if (typeof ownerOccurrencesResult === "string") return fail(ownerOccurrencesResult);
  const ownerOccurrences = ownerOccurrencesResult;
  const uniqueConfig = uniqueConfigOccurrences(ownerOccurrences);
  if (!uniqueConfig.ok) return fail(uniqueConfig.error);
  const fieldsOccurrence = uniqueConfig.byKey.get("tine.fields");
  if (!fieldsOccurrence) return fail("The table does not have a block-local tine.fields schema.");

  const declared = parseAuthoredFields(fieldsOccurrence.value);
  if (!declared.some((spec) => spec.field === input.oldField && spec.type !== "builtin")) {
    return fail(`${oldName} is not a declared property field.`);
  }

  const rowOccurrences = new Map<RenameSource, readonly PropertyOccurrence[]>();
  for (const row of input.rows) {
    const result = recognizedOccurrences(row);
    if (typeof result === "string") return fail(result);
    rowOccurrences.set(row, result);
  }
  const taken = nameTaken(oldName, newName, fieldsOccurrence.value, rowOccurrences);
  if (taken) return fail(taken);

  const schema = rewriteSchemaValueLosslessly(fieldsOccurrence.value, oldName, newName);
  if (!schema.ok) return fail(schema.error);
  const replacements: Replacement[] = [{
    start: fieldsOccurrence.valueStart,
    end: fieldsOccurrence.valueEnd,
    value: schema.value,
  }];

  const localFormulas = formulaEntries([...uniqueConfig.byKey].map(([identity, line]) => [identity, line.key, line] as const));
  const pageFormulas = formulaEntries([...propertiesByIdentity(input.pageProperties ?? [])]
    .map(([identity, [key, value]]) => [identity, key, value] as const));
  for (const [identity, { name, entry: value }] of pageFormulas) {
    if (localFormulas.has(identity)) continue;
    const rewritten = rewriteExpression(value, oldName, newName);
    if (!rewritten.ok) return fail(`Page formula ${name} cannot be parsed: ${rewritten.error}`);
    if (rewritten.changed) return fail(`Formula ${name} is page-owned; graph-wide field rename is not available yet.`);
  }
  for (const { name, entry: occurrence } of localFormulas.values()) {
    const rewritten = rewriteExpression(occurrence.value, oldName, newName);
    if (!rewritten.ok) return fail(`Formula ${name} cannot be parsed: ${rewritten.error}`);
    if (rewritten.changed) replacements.push({ start: occurrence.valueStart, end: occurrence.valueEnd, value: rewritten.value });
  }

  const filter = uniqueConfig.byKey.get("tine.filter");
  if (filter) {
    const rewritten = rewriteExpression(filter.value, oldName, newName);
    if (!rewritten.ok) return fail(`The table filter cannot be parsed: ${rewritten.error}`);
    if (rewritten.changed) replacements.push({ start: filter.valueStart, end: filter.valueEnd, value: rewritten.value });
  }

  const groupBy = uniqueConfig.byKey.get("tine.group-by");
  if (groupBy) {
    const value = rewriteGroupBy(groupBy.value, oldName, newName);
    if (value == null) return fail("The group-by configuration is malformed.");
    if (value !== groupBy.value) replacements.push({ start: groupBy.valueStart, end: groupBy.valueEnd, value });
  }

  const aggregates = uniqueConfig.byKey.get("tine.col-aggregates");
  if (aggregates) {
    const rewritten = rewriteAggregateValue(aggregates.value, oldName, newName);
    if (!rewritten.ok) return fail(rewritten.error);
    if (rewritten.value !== aggregates.value) {
      replacements.push({ start: aggregates.valueStart, end: aggregates.valueEnd, value: rewritten.value });
    }
  }

  const ownerRaw = replaceAll(input.owner.raw, replacements);
  const ownerAfter = propertyOccurrences(ownerRaw, input.owner.format);
  if (ownerAfter.length !== ownerOccurrences.length) return fail("The owner rewrite did not preserve its property region.");
  if (input.recognizeProperties && !agreesWithFacets(ownerAfter, input.recognizeProperties(ownerRaw, input.owner.format))) {
    return fail("The renamed owner does not round-trip through the canonical property parser.");
  }
  const fieldsAfter = ownerAfter.find((item) => sameField(item.key, "tine.fields"));
  if (!fieldsAfter || !sameSpecsExceptRename(declared, parseAuthoredFields(fieldsAfter.value), input.oldField, `prop:${newName}`)) {
    return fail("The owner rewrite changed more than the requested field identity.");
  }

  const rows: RenameRawCandidate[] = [];
  for (const [row, before] of rowOccurrences) {
    const renamed = renameCanonicalPropertyKey(row.raw, row.format, oldName, newName);
    if (renamed === row.raw) continue;
    const after = propertyOccurrences(renamed, row.format);
    if (!exactPropertyDelta(before, after, oldName, newName)) {
      return fail(`The row ${row.id} rewrite changed more than its property key.`);
    }
    if (input.recognizeProperties && !agreesWithFacets(after, input.recognizeProperties(renamed, row.format))) {
      return fail(`The renamed row ${row.id} does not round-trip through the canonical property parser.`);
    }
    rows.push({ id: row.id, raw: renamed });
  }

  return {
    ok: true,
    plan: {
      ownerId: input.owner.id,
      page: input.owner.page,
      oldField: input.oldField,
      newField: `prop:${newName}`,
      ownerRaw,
      rows,
    },
  };
}
