import { graphConfig } from "../graphSession";
import { msg, t } from "../i18n";
import { formatForBlock, setRaw, setCellProperty, setSchedule, blockPageReadOnly, withUndoUnit, node as docNode, holdsPageProperties } from "../document";
import { hasTagMember, tagMemberKey } from "../names";
import { facetsFromDto, facetsOf, parseBody, type Facets, nextMarker, setMarker, cycleMarkerSmart, toggleMarkerLabel, setPriority, propertiesByIdentity, propertyKeyCanCreate, hides, FORM_MANAGED } from "../text";
import { blockRegions, renderPlanningOf, visibleTagsOf } from "../text/parse";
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

/** Where the line a block shows as its title starts (UTF-16): the first line that is no property, date or
 * drawer row (text after a date on its line is a title; an empty first line is an empty title). Null when the
 * block has rows only. */
function titleStart(raw: string): number | null {
  const { property_regions, planning, drawers } = blockRegions(raw);
  const texts = renderPlanningOf(parseBody(raw, "md")).filter((date) => date.has_trailing_body).map((date) => date.line_start);
  const rows = [...property_regions, ...planning.map((date) => date.line).filter(([from]) => !texts.includes(from)), ...drawers.map((drawer) => drawer.range)];
  let byte = 0, start = 0;
  for (const line of raw.split("\n")) {
    const at = byte;
    if (!rows.some(([from, to]) => from <= at && at < to) && (start === 0 || line.trim())) {
      return start;
    }
    byte += utf8ByteLength(line) + 1;
    start += line.length + 1;
  }
  return null;
}

/** The end of the line that starts at `start`, without its line end. */
const lineEndFrom = (raw: string, start: number): number => start + raw.slice(start).split("\n", 1)[0].replace(/\r$/, "").length;

/** The first `tag` on the title line, which starts at `title`. */
function titleTagRange(raw: string, tag: string, title: number): [number, number] | null {
  const key = tagMemberKey(tag), titleEnd = lineEndFrom(raw, title);
  for (const [name, range] of visibleTagsOf(parseBody(raw, "md"))) {
    if (!range || range[0] >= range[1] || tagMemberKey(name) !== key) continue;
    const start = utf8ByteToUtf16Offset(raw, range[0]), end = utf8ByteToUtf16Offset(raw, range[1]);
    if (start >= title && end <= titleEnd) return [start, end];
  }
  return null;
}

/** How a body reads, apart from the words of its plain text and where they stand. */
const readingOf = (raw: string) => JSON.stringify(parseBody(raw, "md"), (key, value) => key === "text" || key === "span" ? undefined : value);

function normalizeFirstLineCut(raw: string, cutAt: number): string {
  const lineEnd = lineEndFrom(raw, 0);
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

/** `raw` without `tag` on its title line, which may carry it more than once. */
function cutTag(raw: string, tag: string, title: number): string {
  for (let at = titleTagRange(raw, tag, title); at; at = titleTagRange(raw, tag, title)) {
    raw = raw.slice(0, title) + normalizeFirstLineCut(raw.slice(title, at[0]) + raw.slice(at[1]), at[0] - title);
  }
  return raw;
}

/** What a block says beside its text. A cut may turn the text after the tag into more of it (`#a TODO b`);
 * what was there before a tag move stays. */
function factsOf(raw: string): string[] {
  const { marker, priority, headingLevel, scheduled, deadline, properties } = facetsOf(raw, "md");
  return [...Object.entries({ marker, priority, headingLevel, scheduled, deadline }).filter(([, value]) => value !== null),
    ...propertiesByIdentity(properties), ...blockRegions(raw).drawers.map((_, at) => ["drawer", at])].map((fact) => JSON.stringify(fact));
}
const keepsFacts = (next: string, facts: readonly string[]): boolean => {
  const now = factsOf(next);
  return facts.every((fact) => now.includes(fact));
};

/** `raw` with the tag at the end of the line `title`, if that is its title still, else in the place of the removed
 * tag (`replaced`), else as a title of its own above a block that has none (rows only, or a code block), else on the
 * line below an empty first one (a task stays one). Null when none shows the tag on the title and keeps `facts`. */
function addTagToRaw(raw: string, tag: string, title: number | null, facts = factsOf(raw), replaced?: string): string | null {
  const ref = tagRef(tag), places: string[] = [];
  if (title !== null && title === titleStart(raw)) {
    const end = lineEndFrom(raw, title), text = raw.slice(title, end).replace(/[ \t]+$/, "");
    places.push(`${raw.slice(0, title)}${text}${text ? " " : ""}${ref}${raw.slice(end)}`);
  }
  if (replaced !== undefined) places.push(replaced);
  places.push(`${ref}${raw.includes("\r\n") ? "\r\n" : "\n"}${raw}`);
  const place = places.find((next) => {
    const at = titleStart(next);
    return at !== null && titleTagRange(next, tag, at) && keepsFacts(next, facts);
  });
  const below = raw.replace(/^\r?\n/, "");
  return place ?? (below === raw ? null : addTagToRaw(below, tag, titleStart(below), facts));
}

/** Drops the empty first line `addTagToRaw` made for the removed tag: adding the tag again would put it back. */
function withoutEmptyTitle(raw: string, removed: string): string {
  const rest = raw.replace(/^\r?\n/, "");
  return rest !== raw && addTagToRaw(rest, removed, titleStart(rest)) === tagRef(removed) + raw ? rest : raw;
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
  // A tag move never makes a block its page's properties, nor the other way round.
  if (holdsPageProperties(id)) return false;

  const title = titleStart(n.raw), facts = factsOf(n.raw);
  const old = remove && title !== null ? titleTagRange(n.raw, remove, title) : null;
  if (remove && !old) return false;
  const cut = old ? cutTag(n.raw, remove!, title!) : n.raw;
  let places = [cut];
  if (add && !tagSetHas(facetsOf(cut, "md"), add)) {
    const replaced = old ? cutTag(n.raw.slice(0, old[0]) + tagRef(add) + n.raw.slice(old[1]), remove!, title!) : undefined;
    const tagged = addTagToRaw(cut, add, title, facts, replaced);
    places = tagged === null ? [] : [tagged];
  } else if (old) {
    // `TODO` alone above another line is a task only with a space after it.
    const end = lineEndFrom(cut, title!);
    places = [withoutEmptyTitle(cut, remove!), cut];
    if (end > title!) places.push(`${cut.slice(0, end)} ${cut.slice(end)}`);
  }
  // Never a card that no tag column would take back.
  const raw = places.find((next) => keepsFacts(next, facts) && !holdsPageProperties(id, next) &&
    (add || addTagToRaw(next, remove!, titleStart(next)) !== null));
  if (raw === undefined) return false;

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
