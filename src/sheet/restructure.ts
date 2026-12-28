import { deleteBlock, formatForBlock, insertEmptyChildBlock, replaceChildOrders, setRaw, titleMarks, withUndoUnit, blockPageReadOnly, node as docNode } from "../document";
import { authoredBlockLine } from "../render/block";
import { MARKERS } from "../markers";
import { fieldIdsForBlocks, groupKeyForBlock, isFieldId, readField, writeFieldVisibly, type FieldId } from "./fields";
import { fieldIdentity, firstFieldsByIdentity, sheetConfigFromRaw } from "./config";

const NONE_LABEL = "(none)";

type WritableGroupField = "state" | "priority" | `prop:${string}`;

interface GroupBucket {
  key: string | null;
  label: string;
  rows: string[];
}

interface FlattenGroup {
  id: string;
  label: string;
  rows: string[];
  retain: boolean;
}

function groupLabel(field: FieldId, key: string | null, sampleId: string): string {
  if (key === null) return NONE_LABEL;
  if (field === "priority") return `[#${key}]`;
  return readField(sampleId, field)?.text ?? key;
}

function writable(field: FieldId): field is WritableGroupField {
  return field === "state" || field === "priority" || field.startsWith("prop:");
}

/** What a row holds for the grouping `field`; its state and priority are its title's, as the command that writes them reads. */
function rowKey(id: string, field: FieldId, identity: FieldId): string | null {
  if (field === "state") return titleMarks(id).marker;
  return field === "priority" ? titleMarks(id).priority : groupKeyForBlock(id, field, identity);
}

function firstVisibleLine(id: string): string {
  const raw = docNode(id)?.raw ?? "";
  // Marker/priority-only labels have no visible body. Read their existing
  // parsed field rather than interpreting their source syntax again.
  const state = readField(id, "state")?.text;
  if (raw === state) return state;
  const priority = readField(id, "priority")?.text;
  if (priority && raw === `[#${priority}]`) return raw;
  return authoredBlockLine(raw, formatForBlock(id)).trim();
}

function parseLabel(field: WritableGroupField, label: string): string | null | undefined {
  const text = label.trim();
  if (text === NONE_LABEL) return null;
  if (field === "state") return MARKERS.all.includes(text as (typeof MARKERS.all)[number]) ? text : undefined;
  if (field === "priority") {
    const m = /^\[#([ABC])\]$/.exec(text) ?? /^([ABC])$/.exec(text);
    return m ? m[1] : undefined;
  }
  return text;
}

function inferFlattenField(parentId: string, groups: readonly FlattenGroup[], childless: readonly string[]): WritableGroupField | null {
  const parent = docNode(parentId);
  const configured = parent && sheetConfigFromRaw(parent.raw, formatForBlock(parentId)).groupBy;
  const configuredId = configured && isFieldId(configured) ? fieldIdentity(configured) : null;
  const candidates = [configured, ...fieldIdsForBlocks([...childless, ...groups.flatMap((g) => g.rows)]), "state", "priority"];
  const fields = candidates.filter((field): field is WritableGroupField => !!field && isFieldId(field) && writable(field));
  for (const [identity, field] of firstFieldsByIdentity(fields, (field) => field)) {
    let sawExisting = false;
    let sawValueLabel = false;
    let valid = true;
    for (const group of groups) {
      const parsed = parseLabel(field, group.label);
      if (parsed === undefined) {
        valid = false;
        break;
      }
      if (parsed !== null) sawValueLabel = true;
      for (const row of group.rows) {
        const existing = rowKey(row, field, identity);
        if (existing !== null) {
          sawExisting = true;
          if (existing !== parsed) {
            valid = false;
            break;
          }
        }
      }
      if (!valid) break;
    }
    if (valid && (sawExisting || identity === configuredId || ((field === "state" || field === "priority") && sawValueLabel))) return field;
  }
  return null;
}

export function canFlatten(parentId: string): boolean {
  return (docNode(parentId)?.children ?? []).some((id) => (docNode(id)?.children.length ?? 0) > 0);
}

export function hierarchify(parentId: string, field: FieldId): boolean {
  if (blockPageReadOnly(parentId)) return false; // org round-trip gate (review finding)
  const parent = docNode(parentId);
  if (!parent || !parent.children.length) return false;
  const buckets: GroupBucket[] = [];
  const byKey = new Map<string, GroupBucket>();
  const identity = fieldIdentity(field);
  for (const row of parent.children) {
    if (!docNode(row) || docNode(row).page !== parent.page) return false;
    const key = rowKey(row, field, identity);
    const mapKey = key ?? "\0";
    let bucket = byKey.get(mapKey);
    if (!bucket) {
      bucket = { key, label: groupLabel(field, key, row), rows: [] };
      byKey.set(mapKey, bucket);
      buckets.push(bucket);
    }
    bucket.rows.push(row);
  }
  if (!buckets.length) return false;

  return withUndoUnit("sheet:hierarchify", [parent.page], () => {
    const groupIds: string[] = [];
    const nextOrders: Record<string, readonly string[]> = {};
    for (const bucket of buckets) {
      const groupId = insertEmptyChildBlock(parentId, docNode(parentId)?.children.length ?? 0);
      if (!groupId) throw new Error("failed to create group block");
      setRaw(groupId, bucket.label);
      groupIds.push(groupId);
      nextOrders[groupId] = bucket.rows;
    }
    nextOrders[parentId] = groupIds;
    if (!replaceChildOrders(nextOrders)) throw new Error("failed to reparent grouped rows");
    return true;
  }) ?? false;
}

export function flatten(parentId: string): boolean {
  if (blockPageReadOnly(parentId)) return false; // org round-trip gate (review finding)
  const parent = docNode(parentId);
  if (!parent || !parent.children.length) return false;

  const groups: FlattenGroup[] = [];
  const childless: string[] = [];
  for (const childId of parent.children) {
    const child = docNode(childId);
    if (!child || child.page !== parent.page) return false;
    if (!child.children.length) {
      childless.push(childId);
      continue;
    }
    const rows = [...child.children];
    const label = firstVisibleLine(childId);
    // Only a bare grouping label is disposable. Notes, properties, wrappers
    // and authored whitespace remain as a row with the exact original raw.
    const retain = child.raw !== label;
    groups.push({ id: childId, label, rows, retain });
  }
  if (!groups.length) return false;

  const field = inferFlattenField(parentId, groups, childless);
  // A label that cannot become a row field is authored content too.
  for (const group of groups) group.retain ||= field === null;
  const byId = new Map(groups.map((group) => [group.id, group]));
  const order = parent.children.flatMap((id) => {
    const group = byId.get(id);
    // A disposable group stays in place, emptied, until it is deleted below:
    // a verb sees only blocks reachable from the page's roots.
    return group ? [id, ...group.rows] : [id];
  });

  return withUndoUnit("sheet:flatten", [parent.page], () => {
    if (field) {
      const identity = fieldIdentity(field);
      for (const group of groups) {
        const value = parseLabel(field, group.label);
        if (value == null) continue;
        for (const row of group.rows) {
          if (rowKey(row, field, identity) === null && !writeFieldVisibly(row, field, value)) return false;
        }
      }
    }
    const orders: Record<string, readonly string[]> = { [parentId]: order };
    for (const group of groups) orders[group.id] = [];
    if (!replaceChildOrders(orders)) throw new Error("failed to flatten rows");
    for (const group of groups) {
      if (!group.retain) deleteBlock(group.id);
      if (!group.retain && docNode(group.id)) return false;
    }
    return true;
  }) ?? false;
}
