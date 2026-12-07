import { msg, t } from "../i18n";
import { formatForBlock, setRaw, setCellProperty, setSchedule, blockPageReadOnly, withUndoUnit, node as docNode } from "../document";
import { facetsFromDto, facetsOf, parseBody, tagIdentityKey, type Facets } from "../render/facets";
import { inlineLabel } from "../render/inlineLabel";
import { isRenderHiddenPropertyIdentity } from "../render/block";
import { nextMarker, setMarker, cycleMarkerSmart, toggleMarkerLabel, setPriority, propertiesByIdentity } from "../text";
import { leadingMarker } from "../markers";
import { MARKERS } from "../markers";
import { workflow, timetrackingEnabled, logbookWithSecondSupport } from "../ui";
import type { Inline } from "../render/ast";
import { utf8ByteLength, utf8ByteToUtf16Offset } from "../render/spans";
import { tagRef } from "../tags";
import { literalBlockOfLine } from "../editor/literalLines";
import { parseIsoDateLike } from "./typed";
import { evaluateFormulaForRow, formulaValueText, liveFormulaRowNode, type FormulaEvalRow } from "./formulaEval";
import type { FormulaClock } from "./formula";
import { fieldIdentity } from "./config";

import { appNow } from "../journal";
import { pushToast } from "../toasts";
export type FieldId =
  | "state"
  | "priority"
  | "scheduled"
  | "deadline"
  | "tags"
  | "page"
  | `prop:${string}`
  | `formula:${string}`;

export interface FieldValue {
  text: string;
  raw?: string;
  /** The members of a list-valued field (tags), exactly as the parser split
   *  them; `raw` is their space-joined spelling and cannot be split back when a
   *  member holds a space. */
  items?: string[];
}

export function isFieldId(value: string): value is FieldId {
  return (
    value === "state" ||
    value === "priority" ||
    value === "scheduled" ||
    value === "deadline" ||
    value === "tags" ||
    value === "page" ||
    value.startsWith("prop:") ||
    value.startsWith("formula:")
  );
}

export function isFormulaField(field: FieldId): field is `formula:${string}` {
  return field.startsWith("formula:");
}

function facetsForBlock(id: string): Facets | null {
  const n = docNode(id);
  return n ? facetsOf(n.raw, formatForBlock(id)) : null;
}

type GroupKeyInput = string | FormulaEvalRow;
interface GroupKeysOptions {
  formulas?: ReadonlyMap<string, string>;
  now?: FormulaClock;
}

function facetsForInput(input: GroupKeyInput): Facets | null {
  const id = typeof input === "string" ? input : input.id;
  const n = typeof input === "string" ? docNode(id) : liveFormulaRowNode(input, "mount");
  if (n) return facetsOf(n.raw, formatForBlock(id));
  return typeof input === "string" || !input.dto ? null : facetsFromDto(input.dto);
}

function tagSetHas(f: Facets, tag: string): boolean {
  const key = tagIdentityKey(tag);
  return f.tags.some((t) => tagIdentityKey(t) === key);
}

function visitTagInlines(inlines: readonly Inline[], fn: (tag: Extract<Inline, { k: "tag" }>) => boolean): boolean {
  for (const i of inlines) {
    if (i.k === "tag") {
      if (fn(i)) return true;
      if (visitTagInlines(i.children, fn)) return true;
    } else if (i.k === "emphasis" || i.k === "subscript" || i.k === "superscript") {
      if (visitTagInlines(i.children, fn)) return true;
    } else if (i.k === "link" && i.label) {
      if (visitTagInlines(i.label, fn)) return true;
    }
  }
  return false;
}

function firstLineByteLength(raw: string): number {
  const nl = raw.indexOf("\n");
  return utf8ByteLength(nl === -1 ? raw : raw.slice(0, nl));
}

function firstLineTagRange(raw: string, tag: string): [number, number] | null {
  const key = tagIdentityKey(tag);
  const firstLineEnd = firstLineByteLength(raw);
  let found: [number, number] | null = null;
  for (const b of parseBody(raw, "md")) {
    if (!("inline" in b) || !Array.isArray(b.inline)) continue;
    if (visitTagInlines(b.inline, (i) => {
      if (!i.span || tagIdentityKey(inlineLabel(i.children, "bare")) !== key) return false;
      const [start, end] = i.span;
      if (start < end && end <= firstLineEnd) {
        found = [start, end];
        return true;
      }
      return false;
    })) break;
  }
  return found;
}

function normalizeFirstLineCut(raw: string, cutAt: number): string {
  const nl = raw.indexOf("\n");
  const lineEnd = nl === -1 ? raw.length : nl;
  let line = raw.slice(0, lineEnd);
  const rest = raw.slice(lineEnd);
  const pos = Math.min(cutAt, line.length);
  const left = line.slice(0, pos);
  const right = line.slice(pos);
  const leftWs = /[ \t]*$/.exec(left)?.[0] ?? "";
  const rightWs = /^[ \t]*/.exec(right)?.[0] ?? "";
  if (leftWs || rightWs) {
    const before = left.slice(0, left.length - leftWs.length);
    const after = right.slice(rightWs.length);
    if (before && after) line = `${before} ${after}`;
    else if (!before && left.length > 0 && after) line = `${left}${after}`;
    else line = `${before}${after}`;
  }
  line = line.replace(/[ \t]+$/, "");
  return `${line}${rest}`;
}

function removeTagFromRaw(raw: string, tag: string): string | null {
  const range = firstLineTagRange(raw, tag);
  if (!range) return null;
  const [startByte, endByte] = range;
  const start = utf8ByteToUtf16Offset(raw, startByte);
  const end = utf8ByteToUtf16Offset(raw, endByte);
  return normalizeFirstLineCut(raw.slice(0, start) + raw.slice(end), start);
}

function addTagToRaw(raw: string, tag: string): string {
  const nl = raw.indexOf("\n");
  const lineEnd = nl === -1 ? raw.length : nl;
  const first = raw.slice(0, lineEnd).replace(/[ \t]+$/, "");
  const rest = raw.slice(lineEnd);
  return `${first}${first ? " " : ""}${tagRef(tag)}${rest}`;
}

export function fieldIdsForBlocks(ids: readonly string[], opts: { includePage?: boolean } = {}): FieldId[] {
  return mergeObservedFields(ids.map((id) => observedFieldsInBlock(facetsForBlock(id))), !!opts.includePage);
}

const BUILTIN_ORDER: readonly FieldId[] = ["state", "priority", "scheduled", "deadline", "tags"];

export function observedFieldsInBlock(f: Facets | null): ReadonlyMap<FieldId, FieldId> {
  const fields = new Map<FieldId, FieldId>();
  if (!f) return fields;
  if (f.marker) fields.set("state", "state");
  if (f.priority) fields.set("priority", "priority");
  if (f.scheduled) fields.set("scheduled", "scheduled");
  if (f.deadline) fields.set("deadline", "deadline");
  if (f.tags.length) fields.set("tags", "tags");
  for (const [identity, [key]] of propertiesByIdentity(f.properties)) {
    if (!isRenderHiddenPropertyIdentity(identity)) fields.set(`prop:${identity}`, `prop:${key}`);
  }
  return fields;
}

export function mergeObservedFields(rows: readonly ReadonlyMap<FieldId, FieldId>[], includePage: boolean): FieldId[] {
  const fields = new Map<FieldId, FieldId>();
  for (const row of rows) for (const [identity, field] of row) {
    if (!fields.has(identity)) fields.set(identity, field);
  }
  return [...BUILTIN_ORDER.filter((field) => fields.has(field)),
    ...[...fields.values()].filter((field) => field.startsWith("prop:")), ...(includePage ? ["page" as const] : [])];
}

export function fieldLabel(field: FieldId): string {
  if (field.startsWith("prop:")) return field.slice(5);
  if (isFormulaField(field)) return field.slice("formula:".length);
  if (field === "state") return t("sheet-prose-state");
  if (field === "priority") return t("sheet-prose-priority");
  if (field === "scheduled") return t("sheet-prose-scheduled");
  if (field === "deadline") return t("sheet-prose-deadline");
  if (field === "tags") return t("sheet-prose-tags");
  return t("sheet-prose-page");
}

/** One field's value from a block's facets. With a prepared field this costs
 *  one lookup after the snapshot's first access. */
export function fieldValueFromFacets(f: Facets, field: FieldId, page: string, identity = fieldIdentity(field)): FieldValue | null {
  switch (field) {
    case "state":
      return f.marker ? { text: f.marker, raw: f.marker } : null;
    case "priority":
      return f.priority ? { text: `[#${f.priority}]`, raw: f.priority } : null;
    case "scheduled":
      return f.scheduled ? { text: f.scheduled, raw: f.scheduled } : null;
    case "deadline":
      return f.deadline ? { text: f.deadline, raw: f.deadline } : null;
    case "tags":
      return f.tags.length ? { text: f.tags.map((t) => `#${t}`).join(" "), raw: f.tags.join(" "), items: [...f.tags] } : null;
    case "page":
      return { text: page, raw: page };
    default:
      return propertyFieldValue(f.properties, identity);
  }
}

export function propertyFieldValue(properties: Facets["properties"] | undefined, identity: FieldId): FieldValue | null {
  const found = properties && propertiesByIdentity(properties).get(identity.slice(5));
  return found ? { text: found[1], raw: found[1] } : null;
}

export function readField(id: string, field: FieldId, identity = fieldIdentity(field)): FieldValue | null {
  if (isFormulaField(field)) return null;
  const n = docNode(id);
  return n ? fieldValueFromFacets(facetsOf(n.raw, formatForBlock(id)), field, n.page, identity) : null;
}


export function writeField(id: string, field: FieldId, value: string): boolean {
  if (isFormulaField(field)) return false;
  const n = docNode(id);
  if (!n || blockPageReadOnly(id)) return false;
  const trimmed = value.trim();

  if (field === "state") {
    const target = trimmed && MARKERS.includes(trimmed as (typeof MARKERS)[number]) ? trimmed : null;
    const cur = leadingMarker(n.raw);
    let raw: string;
    if (target && target === nextMarker(cur, workflow())) {
      raw = cycleMarkerSmart(n.raw, workflow(), formatForBlock(id), {
        format: formatForBlock(id),
        enabled: timetrackingEnabled(),
        withSeconds: logbookWithSecondSupport(),
      }).raw;
      // cycleMarkerSmart already baked the LOGBOOK/timetracking transition in --
      // letting setRaw apply it AGAIN wrote a duplicate (never-closed) CLOCK
      // entry on every kanban card move (review finding, validated).
      if (raw !== n.raw) setRaw(id, raw, { timetracking: false });
    } else {
      // Direct set (non-adjacent state): setRaw's own applyMarkerTransition is
      // the ONE place the clock transition applies.
      raw = setMarker(n.raw, target);
      if (raw !== n.raw) setRaw(id, raw);
    }
    return true;
  }

  if (field === "priority") {
    setRaw(id, setPriorityRaw(n.raw, trimmed === "A" || trimmed === "B" || trimmed === "C" ? trimmed : null), {
      timetracking: false,
    });
    return true;
  }

  if (field === "scheduled" || field === "deadline") {
    const date = trimmed ? parseIsoDateLike(trimmed) : null;
    if (trimmed && !date) return false;
    setSchedule(id, field, date);
    return true;
  }

  if (field.startsWith("prop:")) {
    setCellProperty(id, field.slice(5), trimmed || null);
    return true;
  }

  return false;
}

/** The user-facing door for a cell edit: `writeField`, and a refusal (read-only
 * page, vanished row, a value this column cannot take) is SHOWN with the
 * rejected text, never a silently closed input (I-9). Same cost as writeField. */
export function writeFieldVisibly(id: string, field: FieldId, value: string): boolean {
  if (writeField(id, field, value)) return true;
  const shown = value.trim().slice(0, 60);
  pushToast(msg("sheet-cell-refused", { value: shown, hasValue: shown ? 1 : 0 }), "error");
  return false;
}

export function writeTagDelta(id: string, delta: { add?: string; remove?: string }): boolean {
  const n = docNode(id);
  if (!n) return false;
  if (blockPageReadOnly(id)) return false;
  if (formatForBlock(id) !== "md") return false;

  const remove = delta.remove?.trim() || undefined;
  const add = delta.add?.trim() || undefined;
  if (!remove && !add) return false;

  let raw = n.raw;
  if (remove) {
    // The first line may carry the same tag more than once — cut until gone
    // (a single cut would return true while the block still carries the tag;
    // Phase-6 review finding, validated).
    let next = removeTagFromRaw(raw, remove);
    if (next == null) return false;
    while (next != null) {
      raw = next;
      next = removeTagFromRaw(raw, remove);
    }
  }

  if (add && !tagSetHas(facetsOf(raw, "md"), add)) raw = addTagToRaw(raw, add);

  if (raw !== n.raw) {
    withUndoUnit("sheet:tag-move", [n.page], () => {
      setRaw(id, raw, { timetracking: false });
    });
  }
  return true;
}

/** A state-cell label click: OG's two-state toggle, never the keyboard cycle. */
export function toggleStateMarkerLabel(id: string): boolean {
  if (blockPageReadOnly(id)) return false;
  const n = docNode(id);
  if (!n) return false;
  const raw = toggleMarkerLabel(n.raw, {
    format: formatForBlock(id),
    enabled: timetrackingEnabled(),
    withSeconds: logbookWithSecondSupport(),
  });
  if (raw === null) return false;
  setRaw(id, raw, { timetracking: false });
  return true;
}

export function cycleField(id: string, field: "state" | "priority"): boolean {
  if (blockPageReadOnly(id)) return false; // org round-trip gate
  const n = docNode(id);
  if (!n) return false;
  if (field === "state") {
    const raw = cycleMarkerSmart(n.raw, workflow(), formatForBlock(id), {
      format: formatForBlock(id),
      enabled: timetrackingEnabled(),
      withSeconds: logbookWithSecondSupport(),
    }).raw;
    setRaw(id, raw, { timetracking: false });
    return true;
  }
  const cur = facetsForBlock(id)?.priority ?? null;
  const next = cur === "A" ? "B" : cur === "B" ? "C" : cur === "C" ? null : "A";
  return writeField(id, "priority", next ?? "");
}

export function groupKeyForBlock(id: string, field: FieldId, identity?: FieldId): string | null {
  if (isFormulaField(field)) return null;
  const v = readField(id, field, identity);
  if (!v) return null;
  if (field === "priority" || field === "state" || field.startsWith("prop:")) return v.raw ?? v.text;
  return v.text || null;
}

export function groupKeysForBlock(input: GroupKeyInput, field: FieldId, opts: GroupKeysOptions = {}, identity?: FieldId): (string | null)[] {
  if (isFormulaField(field)) {
    const formulas = opts.formulas;
    if (!formulas) return [null];
    const id = typeof input === "string" ? input : input.id;
    const page = typeof input === "string" ? docNode(id)?.page ?? "" : input.page;
    const value = evaluateFormulaForRow(
      { id, page, kind: typeof input === "string" ? undefined : input.kind, dto: typeof input === "string" ? undefined : input.dto },
      field.slice("formula:".length),
      formulas,
      opts.now ?? appNow()
    );
    if (value.kind === "error") return ["(error)"];
    if (value.kind === "null") return [null];
    return [formulaValueText(value) || null];
  }
  if (field === "tags") {
    const f = facetsForInput(input);
    return f && f.tags.length > 0 ? f.tags : [null];
  }

  const id = typeof input === "string" ? input : input.id;
  if (typeof input === "string" ? docNode(id) : liveFormulaRowNode(input, "mount")) return [groupKeyForBlock(id, field, identity)];

  const f = facetsForInput(input);
  if (!f) return [null];
  if (field === "state") return [f.marker];
  if (field === "priority") return [f.priority];
  if (field === "scheduled") return [f.scheduled];
  if (field === "deadline") return [f.deadline];
  if (field === "page") return [typeof input === "string" ? null : input.page ?? null];
  return [fieldValueFromFacets(f, field, "", identity)?.raw ?? null];
}

function setPriorityRaw(raw: string, level: "A" | "B" | "C" | null): string {
  // A block whose first line opens a code/src block has no title to carry a
  // priority; prefixing it would stop the fence opening (C3 L16).
  return literalBlockOfLine(raw)[0] !== -1 ? raw : setPriority(raw, level);
}
