import { createMemo, getOwner, mapArray, runWithOwner, type Accessor } from "solid-js";
import { changedAny, pageChangeKey } from "../changeKeys";
import { formatForBlock, type Node as StoreNode } from "../document";
import { facetsFromDto, facetsOf } from "../render/facets";
import { evaluate, parseFormula, type Ast, type FormulaClock, type FormulaValue, type ParseResult } from "./formula";
import {
  errorValue,
  nullValue,
  numberValue,
  textValue,
  booleanValue,
  parseDateValue,
} from "./formula/value";
import { isPlainDecimalNumber, isoDatePrefix } from "./typed";
import { fieldValueFromFacets, propertyFieldValue, readField, type FieldId, type FieldValue } from "./fields";
import { fieldIdentity } from "./config";
import type { BlockDto, Format, PageKind } from "../types";

import { appNow, currentDayKey } from "../journal";
import { resolveResultRow } from "../components/queryResultIdentity";
export interface FormulaEvalRow {
  id: string;
  page: string;
  kind?: PageKind;
  path?: string;
  format?: Format;
  dto?: BlockDto;
  /** Evaluate from `dto` only, never the live document store: the static export
   *  computes a page it may not have loaded, and must not read a different one. */
  detached?: boolean;
}

export function formulaRowKey(row: Pick<FormulaEvalRow, "id" | "page" | "kind">): string {
  return row.kind ? `${row.kind}\0${row.page}\0${row.id}` : row.id;
}

export function liveFormulaRowNode(row: FormulaEvalRow, mode: "action" | "mount" = "action"): StoreNode | null {
  const source = resolveResultRow(row, mode);
  // Sheet field writers use row.id; a moved authored identity remains read-only
  // here until the requery supplies its current locator.
  return source?.id === row.id ? source as StoreNode : null;
}

interface FormulaResultsOptions {
  rows: Accessor<readonly FormulaEvalRow[]>;
  formulas: Accessor<ReadonlyMap<string, string>>;
  /** Replaces the app clock (tests); omitted, the sheet follows `liveFormulaClock`. */
  now?: Accessor<Date>;
  ownerId?: string;
  warnThreshold?: number;
  onEvaluate?: () => void;
}

interface FormulaFilterOptions<T extends FormulaEvalRow> {
  rows: Accessor<readonly T[]>;
  formulas: Accessor<ReadonlyMap<string, string>>;
  filter: Accessor<string | null>;
  now?: Accessor<Date>;
  ownerId?: string;
}

export interface FormulaFilterState<T extends FormulaEvalRow = FormulaEvalRow> {
  rows: readonly T[];
  error: string | null;
}

const BUILTIN_FIELD_NAMES = new Set(["state", "priority", "scheduled", "deadline", "tags", "page"]);
const DEFAULT_EVAL_WARN_THRESHOLD = 10_000;
const parseCache = new Map<string, ParseResult>();

function parseCached(expr: string): ParseResult {
  const cached = parseCache.get(expr);
  if (cached) return cached;
  if (parseCache.size > 500) parseCache.clear(); // editor iterations must not grow this unbounded
  const parsed = parseFormula(expr);
  parseCache.set(expr, parsed);
  return parsed;
}

function fieldIdForName(name: string): FieldId {
  return BUILTIN_FIELD_NAMES.has(name) ? (name as FieldId) : `prop:${name}`;
}

export function formulaResultKey(row: string | FormulaEvalRow, formulaName: string): string {
  return `${typeof row === "string" ? row : formulaRowKey(row)}\0${formulaName}`;
}

export function readFormulaRowField(row: FormulaEvalRow, field: FieldId, identity?: FieldId): FieldValue | null {
  if (field.startsWith("formula:")) return null;
  if (liveFormulaRowNode(row, "mount")) return readField(row.id, field, identity);
  if (field.startsWith("prop:")) return propertyFieldValue(row.dto?.properties, identity ?? fieldIdentity(field));
  const f = row.dto ? facetsFromDto(row.dto) : null;
  if (!f) return null;
  return fieldValueFromFacets(f, field, row.page, identity);
}

export function fieldValueToFormulaValue(field: FieldId, value: FieldValue | null): FormulaValue {
  if (!value) return nullValue();
  if (field === "tags") {
    return {
      kind: "list",
      values: (value.items ?? (value.raw ?? value.text).split(/\s+/))
        .map((tag) => tag.trim())
        .filter(Boolean)
        .map(textValue),
    };
  }

  const raw = (value.raw ?? value.text).trim();
  if (field === "scheduled" || field === "deadline") {
    // Planning facets carry OG's day-name (and sometimes repeater) tail —
    // "2026-07-08 Wed" — which the strict date parser rejects; without this
    // the flagship `deadline < today()` comparison degrades to text.
    const iso = isoDatePrefix(raw);
    const date = iso ? parseDateValue(iso) : null;
    if (date) return date;
    return raw ? textValue(raw) : nullValue();
  }
  if (isPlainDecimalNumber(raw)) return numberValue(Number(raw));
  const date = parseDateValue(raw);
  if (date) return date;
  const lower = raw.toLowerCase();
  if (lower === "true") return booleanValue(true);
  if (lower === "false") return booleanValue(false);
  return textValue(value.raw ?? value.text);
}

function formulaAstResolver(formulas: ReadonlyMap<string, string>): (name: string) => Ast | null {
  return (name) => {
    const expr = formulas.get(name);
    if (expr == null) return null;
    const parsed = parseCached(expr);
    if (!parsed.ok) throw new Error(`Parse error at ${parsed.error.offset}: ${parsed.error.message}`);
    return parsed.ast;
  };
}

const formulaFieldIdentities = new WeakMap<ReadonlyMap<string, string>, WeakMap<Ast, Map<FieldId, FieldId>>>();

function evaluateAstForRow(
  row: FormulaEvalRow,
  ast: Ast,
  formulas: ReadonlyMap<string, string>,
  now: FormulaClock
): FormulaValue {
  const astFor = formulaAstResolver(formulas);
  let version = formulaFieldIdentities.get(formulas);
  if (!version) formulaFieldIdentities.set(formulas, version = new WeakMap());
  let identities = version.get(ast);
  if (!identities) version.set(ast, identities = new Map());
  return evaluate(ast, {
    field: (name) => {
      const field = fieldIdForName(name);
      let identity = identities.get(field);
      if (identity === undefined) identities.set(field, identity = fieldIdentity(field));
      return fieldValueToFormulaValue(field, readFormulaRowField(row, field, identity));
    },
    formulaAst: astFor,
    now,
  });
}

export function evaluateFormulaForRow(
  row: FormulaEvalRow,
  formulaName: string,
  formulas: ReadonlyMap<string, string>,
  now: FormulaClock
): FormulaValue {
  const astFor = formulaAstResolver(formulas);
  let ast: Ast | null;
  try {
    ast = astFor(formulaName);
  } catch (err) {
    return errorValue(`Formula ${formulaName} failed: ${err instanceof Error ? err.message : String(err)}`);
  }
  if (!ast) return errorValue(`Unknown formula ${formulaName}`);

  return evaluateAstForRow(row, ast, formulas, now);
}

function observeFormulaRow(row: FormulaEvalRow): void {
  const node = liveFormulaRowNode(row, "mount");
  if (node) {
    // Track the same fine-grained raw dependency ordinary sheet cells read.
    void facetsOf(node.raw, formatForBlock(row.id));
  }
}

/** Every formula value for every row: O(rows x formulas). The ONE evaluator loop
 *  for the live tables/boards and the static export; `onEvaluate` counts cells. */
export function computeFormulaResults(
  rows: readonly FormulaEvalRow[],
  formulas: ReadonlyMap<string, string>,
  now: FormulaClock,
  onEvaluate?: () => void
): { results: Map<string, FormulaValue>; evaluations: number } {
  const names = [...formulas.keys()];
  const results = new Map<string, FormulaValue>();
  if (!names.length) return { results, evaluations: 0 };
  let evaluations = 0;
  for (const row of rows) {
    observeFormulaRow(row);
    for (const name of names) {
      evaluations += 1;
      onEvaluate?.();
      results.set(formulaResultKey(row, name), evaluateFormulaForRow(row, name, formulas, now));
    }
  }
  return { results, evaluations };
}

/** The clock a live sheet's formulas read (card CBEnA): the app clock, asked
 *  only when a formula reads the date (`today()`, `now()`, `.relative()`), and
 *  that read subscribes the running computation to `currentDayKey()`, the
 *  app's one date-change signal. A row whose evaluation never reads the date
 *  is not tracked, so a window left open past midnight recomputes exactly the
 *  cells that read it, O(those cells), with no graph walk. `now()` moves with
 *  the day, not by the minute. An injected clock (tests) owns its own signal. */
export function liveFormulaClock(override?: Accessor<Date>): () => Date {
  return override ?? (() => { currentDayKey(); return appNow(); });
}

export type FormulaResultsMemo = Accessor<ReadonlyMap<string, FormulaValue>> & {
  get: (key: string) => FormulaValue | undefined;
};

export function createFormulaResultsMemo(opts: FormulaResultsOptions): FormulaResultsMemo {
  let warned = false;
  const clock = liveFormulaClock(opts.now);
  const owner = getOwner();
  // mapArray owns one computation per current row and disposes removed rows.
  // The evaluator can read only this row, formula definitions and time (including
  // .relative()); formula references also resolve in this same row context.
  // Keep provenance/hydration dependencies inside each computation as well.
  const cells = createMemo(mapArray(() => opts.formulas().size ? opts.rows() : [], row => ({
    row,
    value: createMemo(() => {
      changedAny([`block:${row.id}`, pageChangeKey(row.page)]);
      return computeFormulaResults([row], opts.formulas(), clock, opts.onEvaluate);
    }),
  })));
  // Membership/definition changes rebuild this directory; a row edit does not.
  // Last occurrence wins for duplicate keys, as in the full-map merge below.
  const byKey = createMemo(() => {
    const current = cells();
    const names = [...opts.formulas().keys()];
    const index = new Map<string, Accessor<ReturnType<typeof computeFormulaResults>>>();
    for (const cell of current) {
      for (const name of names) index.set(formulaResultKey(cell.row, name), cell.value);
    }
    const threshold = opts.warnThreshold ?? DEFAULT_EVAL_WARN_THRESHOLD;
    if (current.length * names.length > threshold && !warned) {
      warned = true;
      console.warn("SheetTable evaluated many formula cells in one render pass");
    }
    return index;
  });
  // Preserve the snapshot API for whole-answer consumers, but only create its
  // merge computation when requested. Ordinary cells subscribe to their row.
  let aggregate: Accessor<ReadonlyMap<string, FormulaValue>> | undefined;
  const results = () => {
    aggregate ??= runWithOwner(owner, () => createMemo(() => {
      const merged = new Map<string, FormulaValue>();
      for (const cell of cells()) for (const [key, value] of cell.value().results) merged.set(key, value);
      return merged;
    }))!;
    return aggregate();
  };
  return Object.assign(results, { get: (key: string) => byKey().get(key)?.().results.get(key) });
}

/** The rows a `tine.filter` keeps, or the filter's error with every row kept.
 *  Cost O(rows x expression); the ONE filter answer for the live tables/boards
 *  and the static export. */
export function filterFormulaRows<T extends FormulaEvalRow>(
  rows: readonly T[],
  expr: string | null,
  formulas: ReadonlyMap<string, string>,
  now: FormulaClock,
  ownerId?: string
): FormulaFilterState<T> {
  const source = expr?.trim() ?? "";
  if (!source) return { rows, error: null };

  const parsed = parseCached(source);
  if (!parsed.ok) {
    return {
      rows,
      error: `Filter parse error at ${parsed.error.offset}: ${parsed.error.message}`,
    };
  }

  const kept: T[] = [];
  for (const row of rows) {
    observeFormulaRow(row);
    const value = evaluateAstForRow(row, parsed.ast, formulas, now);
    if (value.kind === "boolean") {
      if (value.value) kept.push(row);
      continue;
    }
    const detail = value.kind === "error" ? value.message : `returned ${value.kind}`;
    return {
      rows,
      error: `Filter disabled${ownerId ? ` for ${ownerId}` : ""}: ${detail}`,
    };
  }

  return { rows: kept, error: null };
}

export function createFormulaFilterMemo<T extends FormulaEvalRow>(
  opts: FormulaFilterOptions<T>
): Accessor<FormulaFilterState<T>> {
  const clock = liveFormulaClock(opts.now);
  const source = createMemo(() => opts.filter()?.trim() ?? "");
  const filtered = mapArray(() => source() ? opts.rows() : [], row => createMemo(() => {
    changedAny([`block:${row.id}`, pageChangeKey(row.page)]);
    return filterFormulaRows([row], source(), opts.formulas(), clock, opts.ownerId);
  }));
  return createMemo(() => {
    const rows = opts.rows();
    if (!source()) { filtered(); return { rows, error: null }; }
    const current = filtered();
    // Parse errors must still be reported when there are no rows.
    const empty = filterFormulaRows([], source(), opts.formulas(), clock, opts.ownerId);
    if (empty.error) return { rows, error: empty.error };
    const kept: T[] = [];
    for (const result of current) {
      const state = result();
      if (state.error) return { rows, error: state.error };
      kept.push(...state.rows);
    }
    return { rows: kept, error: null };
  });
}

export function formulaValueText(value: FormulaValue | null | undefined): string {
  if (!value || value.kind === "null") return "";
  switch (value.kind) {
    case "text":
      return value.value;
    case "number":
      return String(value.value);
    case "boolean":
      return value.value ? "true" : "false";
    case "date":
      return value.source;
    case "duration":
      return `${value.n}${value.unit}`;
    case "list":
      return value.values.map((item) => formulaValueText(item)).join(",");
    case "error":
      return value.message;
  }
}

export function formulaValueToFieldValue(value: FormulaValue | null | undefined): FieldValue | null {
  if (!value || value.kind === "null") return null;
  const text = formulaValueText(value);
  return { text, raw: text };
}
