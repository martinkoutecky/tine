import { doc, formatForBlock, loadedPage } from "../model";
import { hideKeys, splitProps } from "../../text";
import type { Format } from "../../text/ast";
import { type ClipboardPayloadData, type ClipboardSourcePage, type ClipboardBlock, CLIPBOARD_PAYLOAD_MAX_BLOCKS, CLIPBOARD_PAYLOAD_MAX_RAW_BYTES } from "../clipboardSlot";
import { pageInstanceGeneration } from "../instance";
import { stampCutSource } from "../host/wiring";
import { threadRootsOf } from "../commentThreads";

export interface ExportNode {
  id?: string;
  hasParent?: boolean;
  /** A checked reference beneath another checked reference. */
  checked?: true;
  comment?: { author: string | null; date: string | null };
  raw: string;
  format?: Format; // md when absent
  children: ExportNode[];
}

/** Spell one Logseq Markdown block at a zero-based level, from raw text or prepared lines. */
export function* dashedOutlineBlockLines(block: string | readonly string[], level: number): IterableIterator<string> {
  const lines = typeof block === "string" ? block.split("\n") : block;
  const tabs = "\t".repeat(level);
  yield `${tabs}- ${lines[0] ?? ""}`.replace(/\s+$/, "");
  for (let i = 1; i < lines.length; i++) yield lines[i] === "" ? "" : `${tabs}  ${lines[i]}`;
}

/** Serialize a block (and, normally, its subtree) to Logseq markdown.
 *  - `stripId`: drop the internal `id::` property line (fence-aware) — OG does this
 *    when copying to the clipboard (`copy-to-clipboard-without-id-property!`) so a
 *    referenced block doesn't leak `id:: <uuid>` into pasted text. (Quick-capture
 *    writing to a journal FILE passes false to keep `id::`.)
 *  - `stripCollapsed`: also drop `collapsed::` (OG keeps it; opt-in cleaner copy).
 */
export function blockSubtreeMarkdown(
  id: string,
  level = 0,
  stripId = false,
  stripCollapsed = false
): string {
  const n = doc.byId[id];
  if (!n) return "";
  const format = formatForBlock(id);
  const strip = stripId || stripCollapsed;
  const raw = strip
    ? splitProps(
        n.raw,
        hideKeys([...(stripId ? ["id"] : []), ...(stripCollapsed ? ["collapsed"] : [])]),
        format,
      ).visible
    : n.raw;
  const out = [...dashedOutlineBlockLines(raw, level)];
  for (const c of n.children) {
    out.push(blockSubtreeMarkdown(c, level + 1, stripId, stripCollapsed));
  }
  return out.join("\n");
}

/**
 * Build the private clipboard forest from selection roots, with complete
 * subtrees and exact raw strings,
 * including id::/collapsed:: and hidden properties. Returns null (without
 * affecting the public copy) when the bounded in-memory payload is too large.
 */
export function buildClipboardPayload(ids: string[]): ClipboardPayloadData | null {
  const selected = new Set(ids.filter((id) => !!doc.byId[id]));
  const roots = selectionRoots([...selected], selected);
  if (roots.length === 0) return null;

  let blockCount = 0;
  let rawBytes = 0;
  const encoder = new TextEncoder();
  const pages = new Map<string, ClipboardSourcePage>();

  const build = (id: string): ClipboardBlock | null => {
    const node = doc.byId[id];
    if (!node) return null;
    blockCount++;
    rawBytes += encoder.encode(node.raw).byteLength;
    if (blockCount > CLIPBOARD_PAYLOAD_MAX_BLOCKS || rawBytes > CLIPBOARD_PAYLOAD_MAX_RAW_BYTES) return null;

    const page = loadedPage(node.page);
    const generation = pageInstanceGeneration(node.page);
    if (!page || generation === null) return null;
    if (!pages.has(page.name)) {
      pages.set(page.name, stampCutSource({
        name: page.name,
        kind: page.kind,
        ...(page.id ? { path: page.id } : {}),
        generation,
      }));
    }

    const children: ClipboardBlock[] = [];
    for (const child of node.children) {
      const built = build(child);
      if (!built) return null;
      children.push(built);
    }
    return { key: id, raw: node.raw, children, sourceFormat: page.format, marks: { givenAt: node.givenAt, underAt: node.underAt } };
  };

  const blocks: ClipboardBlock[] = [];
  for (const id of roots) {
    const built = build(id);
    if (!built) return null;
    blocks.push(built);
  }
  return { blocks, sourcePages: [...pages.values()] };
}

/** Build an ExportNode forest (raw + children) for the given block ids and their
 *  subtrees — input to the configurable text exporter (Copy / Export modal).
 *  Reference export retains checked descendants for depth-based promotion.
 *  O(ids + exported blocks + distinct source ancestors), no I/O. */
export function exportNodesFor(ids: string[], retainCheckedDescendants = false): ExportNode[] {
  const set = new Set(ids);
  // A multi-selection (selectedIds) includes complete subtrees, so it can
  // contain BOTH a parent and its descendants. Export only the selection's roots
  // — a kept node's subtree already carries its children, so emitting a selected
  // child again as a top-level node would duplicate it (the "1 2 3 1 2 3" bug).
  const roots = selectionRoots(ids, set);
  const threads = threadRootsOf(retainCheckedDescendants ? ids : roots);
  const toNode = (id: string, detachedRoot: boolean): ExportNode | null => {
    const n = doc.byId[id];
    if (!n) return null;
    const checked = retainCheckedDescendants && !detachedRoot && set.has(id);
    return {
      raw: n.raw,
      format: loadedPage(n.page)?.format ?? "md",
      hasParent: n.parent !== null,
      ...(checked && { checked: true }),
      ...((checked || detachedRoot) && threads.get(id) && { comment: { author: null, date: null } }),
      children: n.children.map(child => toNode(child, false)).filter((x): x is ExportNode => x != null),
    };
  };
  return roots
    .map(id => toNode(id, true))
    .filter((x): x is ExportNode => x != null);
}

function selectionRoots(ids: string[], selected: ReadonlySet<string>, parent = (id: string) => doc.byId[id]?.parent ?? null): string[] {
  const covered = new Map<string, boolean>();
  const hasSelectedAtOrAbove = (id: string | null): boolean => {
    if (id === null) return false;
    if (selected.has(id)) return true;
    const known = covered.get(id);
    if (known !== undefined) return known;
    const result = hasSelectedAtOrAbove(parent(id));
    covered.set(id, result);
    return result;
  };
  return ids.filter(id => !hasSelectedAtOrAbove(parent(id)));
}

/** The rows of `rows` outside every other row's subtree, each id once, in order:
 *  `selectionRoots` for rows not in the working set, whose own `children` give the
 *  parents. O(distinct row objects), no I/O. */
exportNodesFor.roots = <T extends { id: string; children: T[] }>(rows: T[]): T[] => {
  const parents = new Map<string, string>();
  const visited = new Set<T>();
  const visit = (row: T) => {
    if (visited.has(row)) return;
    visited.add(row);
    for (const child of row.children) {
      parents.set(child.id, row.id);
      visit(child);
    }
  };
  rows.forEach(visit);
  const ids = [...new Set(rows.map(row => row.id))];
  const kept = new Set(selectionRoots(ids, new Set(ids), id => parents.get(id) ?? null));
  return rows.filter(row => kept.delete(row.id));
};
