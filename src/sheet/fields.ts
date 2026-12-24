import { graphConfig } from "../graphSession";
import { msg, t } from "../i18n";
import { formatForBlock, setRaw, setCellProperty, setSchedule, blockPageReadOnly, withUndoUnit, node as docNode } from "../document";
import { hasTagMember, tagMemberKey } from "../names";
import { facetsFromDto, facetsOf, parseBody, type Facets, nextMarker, setMarker, cycleMarkerSmart, toggleMarkerLabel, setPriority, propertiesByIdentity, propertyKeyCanCreate, hides, FORM_MANAGED } from "../text";
import { blockRegions, visibleTagsOf } from "../text/parse";
import { isRenderHiddenPropertyIdentity } from "../render/block";
import { leadingMarker } from "../markers";
import { MARKERS } from "../markers";
import { workflow } from "../ui";
import { utf8ByteLength } from "../text/utf16Cursor";
import { utf8ByteToUtf16Offset } from "../render/spans";
import { tagRef } from "../tags";
import { literalBlockOfLine } from "../text";
import { parseIsoDateLike } from "./typed";
import { evaluateFormulaForRow, formulaValueText, liveFormulaRowNode, type FormulaEvalRow } from "./formulaEval";
import type { FormulaClock } from "./formula";
import { fieldIdentity } from "./config";

import { journalClock } from "../journal";
import { pushToast } from "../toasts";
import type { FieldId } from "../text";
export type { FieldId };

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
  const n = typeof input === "string" ? docNode(id) : liveFormulaRowNode(input);
  if (n) return facetsOf(n.raw, formatForBlock(id));
  return typeof input === "string" || !input.dto ? null : facetsFromDto(input.dto);
}

function tagSetHas(f: Facets, tag: string): boolean {
  return hasTagMember(f.tags, tag);
}

function firstLineTagRange(raw: string, tag: string): [number, number] | null {
  const key = tagMemberKey(tag);
  const newline = raw.indexOf("\n");
  const lineEnd = utf8ByteLength(newline < 0 ? raw : raw.slice(0, newline));
  for (const [name, range] of visibleTagsOf(parseBody(raw, "md"))) {
    if (range && range[0] < range[1] && range[1] <= lineEnd && tagMemberKey(name) === key) {
      return range;
    }
  }
  return null;
}

/** How a body reads, apart from the words of its plain text and where they stand. */
const readingOf = (raw: string) => JSON.stringify(parseBody(raw, "md"), (key, value) => key === "text" || key === "span" ? undefined : value);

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
    // Punctuation that followed the tag closes up to the word before it, unless that is a marker,
    // a heading sign or a web address, which needs the space.
    const joined = `${before}${after}${rest}`;
    if (before && !rightWs && /^[,.;:!?]/.test(after) && !/:\/\/\S*$/.test(before) && readingOf(joined) === readingOf(`${before} ${after}${rest}`)) return joined;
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
  const lineEnd = raw.search(/\r?\n|$/);
  const first = raw.slice(0, lineEnd).replace(/[ \t]+$/, "");
  const rest = raw.slice(lineEnd);
  return `${first}${first ? " " : ""}${tagRef(tag)}${rest}`;
}

const EMPTY_FIRST_LINE = /^[ \t\r]*(\n|$)/;

/** Whether the block's first line is a title: not empty, and no property, drawer or line of dates alone. */
function startsWithTitle(raw: string): boolean {
  const { property_regions, planning, drawers } = blockRegions(raw);
  if (EMPTY_FIRST_LINE.test(raw) || property_regions.some(([from]) => from === 0) || drawers.some(({ range }) => range[0] === 0)) return false;
  if (!planning.some(({ line }) => line[0] === 0)) return true;
  // The regions list only a date that starts a line; the tree has every date on it.
  for (const item of (parseBody(raw, "md")[0] as { inline: any[] }).inline) {
    if (item.k === "break" || item.k === "hardbreak") break;
    if (item.k !== "timestamp" && !(item.k === "plain" && !item.text.trim())) return true;
  }
  return false;
}

/** The parser's reading of the text apart from the tags `moved` (member keys), blank space and where each
 * thing stands in the source. */
function treeBeside(raw: string, moved: readonly string[]): string {
  const gone = (item: any): boolean => item?.k === "plain" ? !item.text.trim()
    : item?.k === "tag" ? moved.includes(tagMemberKey(item.children.map((c: any) => c.text ?? c.url?.v).join("")))
    : item?.kind === "paragraph" && item.inline.every(gone);
  return JSON.stringify(parseBody(raw, "md"), (key, value) => {
    if (key === "span" || key === "span_map") return undefined;
    if (key === "text" && typeof value === "string") return value.replace(/\s/g, "");
    if (!Array.isArray(value)) return value;
    return value.filter((item) => !gone(item)).reduce((out: any[], item) => {
      const last = out[out.length - 1];
      if (item?.k === "plain" && last?.k === "plain") out[out.length - 1] = { k: "plain", text: last.text + item.text };
      else if (item?.k !== "break" || out.length) out.push(item);
      return out;
    }, []);
  });
}

/** May `next` be written for a tag move from `raw`? Only when the first line is a title, the added tag reads
 * as a tag, and nothing else becomes another thing: not a word, property, date or drawer. Both texts are read
 * by the same parse, never from a loaded block's stored facets, which spell the same answer differently. */
function keepsText(raw: string, next: string, add?: string, remove?: string): boolean {
  if (!startsWithTitle(raw)) return false;
  const before = facetsOf(raw, "md", true), after = facetsOf(next, "md", true);
  if (add && !tagSetHas(after, add)) return false;
  const facts = (read: Facets) => JSON.stringify({ ...read, tags: undefined });
  const moved = [add, remove].flatMap((tag) => tag ? [tagMemberKey(tag)] : []);
  // A title that was only the tag leaves an empty first line; the lines below keep their bytes.
  return facts(before) === facts(after) && (EMPTY_FIRST_LINE.test(next) || treeBeside(raw, moved) === treeBeside(next, moved));
}

export function fieldIdsForBlocks(ids: readonly string[], opts: { includePage?: boolean } = {}): FieldId[] {
  return mergeObservedFields(ids.map((id) => observedFieldsInBlock(facetsForBlock(id))), !!opts.includePage);
}

const BUILTIN_ORDER: readonly FieldId[] = ["state", "priority", "scheduled", "deadline", "tags"];
const hiddenByIdentity: Record<string, boolean | undefined> = Object.create(null);
const isHidden = (identity: string): boolean => hiddenByIdentity[identity] ??= isRenderHiddenPropertyIdentity(identity);

export function observedFieldsInBlock(f: Facets | null): ReadonlyMap<FieldId, FieldId> {
  const fields = new Map<FieldId, FieldId>();
  if (!f) return fields;
  if (f.marker) fields.set("state", "state");
  if (f.priority) fields.set("priority", "priority");
  if (f.scheduled) fields.set("scheduled", "scheduled");
  if (f.deadline) fields.set("deadline", "deadline");
  if (f.tags.length) fields.set("tags", "tags");
  for (const [identity, [key]] of propertiesByIdentity(f.properties)) {
    if (!isHidden(identity)) fields.set(`prop:${identity}`, `prop:${key}`);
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

const managed: Record<string, boolean | undefined> = Object.create(null);
/** A property Tine keeps for itself (`id`, `collapsed`, `logseq.order-list-type`, `tine.*`): the properties form
 * leaves it to its own control, and a cell shows it and never writes it. All of them are also hidden in the outline. */
export function isManagedField(field: FieldId): boolean {
  return field.startsWith("prop:")
    && (managed[field] ??= isHidden(fieldIdentity(field).slice(5)) && hides(FORM_MANAGED, field.slice(5), []));
}

export function writeField(id: string, field: FieldId, value: string, refuse = (): false => false): boolean {
  if (isFormulaField(field) || isManagedField(field)) return refuse();
  const n = docNode(id);
  if (!n || blockPageReadOnly(id)) return refuse();
  const trimmed = value.trim();

  if (field === "state") {
    const target = trimmed && MARKERS.all.includes(trimmed as (typeof MARKERS.all)[number]) ? trimmed : null;
    const cur = leadingMarker(n.raw);
    let raw: string;
    if (target && target === nextMarker(cur, workflow())) {
      raw = cycleMarkerSmart(n.raw, workflow(), formatForBlock(id), {
        format: formatForBlock(id),
        enabled: graphConfig().enable_timetracking,
        withSeconds: graphConfig().logbook_with_second_support,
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
    if (trimmed && !date) return refuse();
    setSchedule(id, field, date);
    return true;
  }

  if (field.startsWith("prop:")) {
    const key = field.slice(5);
    const format = formatForBlock(id);
    const fallback = !propertyKeyCanCreate(key, format) && !readField(id, field);
    if (fallback && (!trimmed || !propertyKeyCanCreate(key, format, true))) return refuse();
    return setCellProperty(id, key, trimmed || null, fallback ? refuse : undefined);
  }

  return refuse();
}

/** The user-facing door for a cell edit: `writeField`, and a refusal (read-only
 * page, vanished row, a value this column cannot take) is SHOWN with the
 * rejected text, never a silently closed input (I-9). Same cost as writeField. */
export function writeFieldVisibly(id: string, field: FieldId, value: string): boolean {
  return writeField(id, field, value, () => {
    const shown = value.trim().slice(0, 60);
    pushToast(msg("sheet-cell-refused", { value: shown, hasValue: shown ? 1 : 0 }), "error");
    return false;
  });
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
  if (!keepsText(n.raw, raw, add, remove)) return false;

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
    enabled: graphConfig().enable_timetracking,
    withSeconds: graphConfig().logbook_with_second_support,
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
      enabled: graphConfig().enable_timetracking,
      withSeconds: graphConfig().logbook_with_second_support,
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
      typeof input === "string" ? { id, page, stamp: undefined } : input,
      field.slice("formula:".length),
      formulas,
      opts.now ?? journalClock.now()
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
  if (typeof input === "string" ? docNode(id) : liveFormulaRowNode(input)) return [groupKeyForBlock(id, field, identity)];

  if (typeof input === "string" || !input.dto) return [null];
  const facets = facetsFromDto(input.dto);
  if (field === "state") return [facets.marker];
  if (field === "priority" || field === "scheduled" || field === "deadline") return [facets[field]];
  if (field === "page") return [input.page ?? null];
  return [fieldValueFromFacets(facets, field, "", identity)?.raw ?? null];
}

function setPriorityRaw(raw: string, level: "A" | "B" | "C" | null): string {
  // A block whose first line opens a code/src block has no title to carry a
  // priority; prefixing it would stop the fence opening (C3 L16).
  return literalBlockOfLine(raw)[0] !== -1 ? raw : setPriority(raw, level);
}
