// The Favorites arrangement: nesting and order, stored as an ordinary page named
// by `:tine/favorites-page` (port of master 7cefc9a7c/7b162cb8d). A page, not a
// blob, so it merges and resolves conflicts like any page, and `[[links]]`
// follow renames. While it exists it decides the favorites; `config.edn
// :favorites` (the flat, Logseq-readable list) is the list only without it.
//
//     tine.favorites:: true      (stable wrote tine/favorites::, still read)
//
//     - [[Alpha]]            <- a favorite: the bullet is exactly one link
//     - Work                 <- a label: any other text (not a page)
//     	- [[Beta]]            <- both nest, to any depth
//
// One node type. Every bullet round-trips verbatim; a blank bullet is dropped
// but its children are kept.
import type { Format, PageKind } from "./types";
import type { favoritesArrangementBlocks } from "./document";
import { exactAuthoredId, fromRow, resolveForPlacement } from "./names";
import { pageIdentityKey } from "./pageIdentity";
import { favorite_row } from "./interface/wasm/lsdoc_wasm.js";

export const DEFAULT_FAVORITES_PAGE = "Favorites";

export interface FavNode {
  /** The page a link-only bullet points at; `null` for a label. */
  target: string | null;
  /** A block-reference row in the ordinary Favorites page; never config.edn. */
  blockId?: string;
  raw: string;
  /** Where the words of its title line stand in `raw`: from, to. */
  title: [number, number];
  collapsed?: boolean;
  /** Which row of the shown list this is (`keepRows`); never written. */
  row?: number;
  children: FavNode[];
}
export type FavLayout = FavNode[];
export interface FavItem { name: string; kind: PageKind }
/** A drawn row: its node, its path (child indices from the root), its depth. */
export interface FavRow { path: number[]; node: FavNode; depth: number }

/** What a bullet stands for: a page, a block, or (neither) a label. The core
 *  decides (`links::favorite_row`), as it does for a published site. */
function rowOf(raw: string, format: Format): { page: string | null; block: string | null } {
  const row = favorite_row(raw, format === "org");
  return { page: row.startsWith("[[") ? row.slice(2) : null, block: row.startsWith("((") ? row.slice(2) : null };
}
const newNode = (raw: string, target: string | null): FavNode => ({ target, raw, title: [0, raw.length], children: [] });
export const blockFavoriteNode = (id: string): FavNode => ({ ...newNode(`((${id}))`, null), blockId: id });
/** The page a favourite named `name` opens, as a written link does. */
export const favoriteDestination = (name: string) => resolveForPlacement(fromRow({ name, pageKind: "page", written: true }));
export const itemKind = (name: string): PageKind => favoriteDestination(name).pageKind;
export const favoriteNode = (name: string): FavNode => newNode(`[[${name}]]`, name);
export const labelNode = (name: string): FavNode => newNode(name, null);

/** THE name of a group: the words of its bullet's title line. The bullet may
 *  hold more (properties, a drawer, further lines), which is not its name;
 *  a bullet of properties only has the empty name. */
export const groupName = (node: FavNode): string => node.raw.slice(...node.title);
/** The group named `name`: only its name changes, every other byte stays. A
 *  bullet without a title line gets one, above what it holds. */
export function withGroupName(node: FavNode, name: string): FavNode {
  const [from, to] = node.title;
  const below = groupName(node) || !node.raw.split("\n", 1)[0].trim() ? "" : "\n";
  return { ...node, raw: node.raw.slice(0, from) + name + below + node.raw.slice(to), title: [from, from + name.length] };
}

export function layoutFromBlocks(roots: ReturnType<typeof favoritesArrangementBlocks>, format: Format = "md"): FavLayout {
  return roots.flatMap((block): FavNode[] => {
    const children = layoutFromBlocks(block.children, format);
    if (!block.raw.trim()) return children;
    // raw stays verbatim: it is written back byte for byte.
    const row = rowOf(block.raw, format);
    return [{ target: row.page, ...(row.block ? { blockId: exactAuthoredId(row.block) } : {}), raw: block.raw, title: block.title, collapsed: block.collapsed || undefined, children }];
  });
}

/** Tab-indented bullets, as Tine writes every page. Also the structural
 *  identity used to tell an echo of our own write from a real edit. */
export function layoutToMarkdown(layout: FavLayout, depth = 0): string {
  const indent = "\t".repeat(depth);
  return layout.map((node) => `${indent}- ${node.raw}\n${node.collapsed ? `${indent}  collapsed:: true\n` : ""}${layoutToMarkdown(node.children, depth + 1)}`).join("");
}

/** The arrangement carries something `:favorites` cannot express: labels or
 *  nesting only; collapse alone does not count. */
export const carriesArrangement = (layout: FavLayout) =>
  layout.some((node) => node.target === null || node.children.length > 0);

/** Flat membership in pre-order: what `:favorites` receives. */
export function layoutMembers(layout: FavLayout): FavItem[] {
  return layout.flatMap((node) => [
    ...(node.target ? [{ name: node.target, kind: itemKind(node.target) }] : []),
    ...layoutMembers(node.children),
  ]);
}

/** A label name no other label already uses ("Work", "Work 2", …). */
export function uniqueGroupName(layout: FavLayout, desired: string): string {
  const taken = new Set<string>();
  const walk = (nodes: FavNode[]): void => nodes.forEach((node) => {
    if (node.target === null) taken.add(pageIdentityKey(groupName(node)));
    walk(node.children);
  });
  walk(layout);
  let candidate = desired;
  for (let n = 2; taken.has(pageIdentityKey(candidate)); n += 1) candidate = `${desired} ${n}`;
  return candidate;
}

export function nodeAt(layout: FavLayout, path: number[]): FavNode | null {
  let found: FavNode | null = null;
  for (const index of path) {
    found = (found ? found.children : layout)[index] ?? null;
    if (!found) return null;
  }
  return found;
}

/** Replace the node at `path` with zero or more nodes, rebuilding only its
 *  ancestors. Every structural mutation goes through here. */
export function updateAt(layout: FavLayout, path: number[], update: (node: FavNode) => FavNode[]): FavLayout {
  const [head, ...rest] = path;
  return layout.flatMap((node, i) => i !== head ? [node]
    : rest.length ? [{ ...node, children: updateAt(node.children, rest, update) }] : update(node));
}

/** Insert as the `index`th child of `parent` (`[]` = top level). Dropping
 *  into a collapsed row expands it, or the moved row would vanish. */
function insertAt(layout: FavLayout, parent: number[], index: number, node: FavNode): FavLayout {
  if (!parent.length) {
    const next = [...layout];
    next.splice(Math.max(0, Math.min(index, next.length)), 0, node);
    return next;
  }
  return updateAt(layout, parent, (target) => [
    { ...target, collapsed: undefined, children: insertAt(target.children, [], index, node) },
  ]);
}

/** Every row in pre-order, but for what a row that `hides` holds. */
function rowsOf(layout: FavLayout, hides: (node: FavNode) => boolean = () => false, prefix: number[] = [], depth = 0): FavRow[] {
  return layout.flatMap((node, i) => {
    const path = [...prefix, i];
    return [{ path, node, depth }, ...(hides(node) ? [] : rowsOf(node.children, hides, path, depth + 1))];
  });
}
/** Where `row` stands, shown or not. O(rows). */
export const placeOf = (layout: FavLayout, row: number): FavRow | undefined => rowsOf(layout).find((at) => at.node.row === row);

/** Drawn rows in pre-order, skipping what a collapsed row hides, but for the
 *  row `open`, which is being edited. The row's index is its `data-row-index`. */
export const visibleRows = (layout: FavLayout, open?: number): FavRow[] =>
  rowsOf(layout, (node) => !!node.collapsed && (open === undefined || !placeOf(node.children, open)));

let lastRow = 0;
/** THE rule for which row is which when the list changes: `next`, every node
 *  with its `row`. A node that has one (the user's own edit of the shown tree)
 *  keeps it. One read anew is the shown row of the same page, block or group
 *  name; among several of one name, the only one with the same bullet, else the
 *  one it shares the most children with, then the one beside the same row, then
 *  the first left. A group whose name
 *  nobody shows is a renamed one if it holds exactly what that one held. Any
 *  other node is a new row, and a row nobody took is gone. O(rows), plus a sort
 *  of the groups' children. */
export function keepRows(shown: FavLayout, next: FavLayout): FavLayout {
  const now = placed(next);
  if (now.every((at) => at.node.row)) return next;
  const old = placed(shown);
  const byRow = new Map(old.map((at, j) => [at.node.row, j]));
  // now[i] is old[from[i]]; NaN: not known (yet).
  const from = now.map((at) => (at.node.row && byRow.get(at.node.row)) ?? NaN);
  const free = new Set(old.keys());
  from.forEach((j) => free.delete(j));
  const claim = (i: number, j: number, renamed = false): void => {
    if (!now[i] || now[i].node.row || !Number.isNaN(from[i]) || !free.has(j) || (!renamed && now[i].what !== old[j].what)) return;
    from[i] = j;
    free.delete(j);
  };
  const left = now.flatMap((at, i) => at.node.row ? [] : [i]);
  const named = (list: Placed[], among: Iterable<number>, key = (at: Placed) => at.what) => {
    const by = new Map<string, number[]>();
    for (const i of among) {
      const what = key(list[i]), same = by.get(what);
      if (same) same.push(i);
      else by.set(what, [i]);
    }
    return by;
  };
  for (const key of [(at: Placed) => at.node.raw, undefined]) {
    const oldNamed = named(old, free, key);
    for (const [what, here] of named(now, left.filter((i) => Number.isNaN(from[i])), key)) if (here.length === 1 && oldNamed.get(what)?.length === 1) claim(here[0], oldNamed.get(what)![0]);
  }
  const shared = new Map<string, { i: number; j: number; count: number }>();
  now.forEach((at, k) => {
    const i = at.parent, j = old[from[k]]?.parent ?? -1;
    if (i < 0 || j < 0) return;
    const pair = shared.get(`${i} ${j}`) ?? { i, j, count: 0 };
    pair.count += 1;
    shared.set(`${i} ${j}`, pair);
  });
  const apart = ({ i, j }: { i: number; j: number }) => Math.abs(now[i].nth - old[j].nth);
  for (const { i, j } of [...shared.values()].sort((a, b) => b.count - a.count || apart(a) - apart(b))) claim(i, j);
  for (const i of left) claim(i, from[i - 1] + 1);
  for (const i of [...left].reverse()) claim(i, from[i + 1] - 1);
  const rest = named(old, free);
  for (const i of left) if (Number.isNaN(from[i])) claim(i, rest.get(now[i].what)?.shift() ?? NaN);
  for (const i of left) {
    const j = old[from[i + 1]]?.parent ?? -1; // of its first child
    if (isLabel(now[i].node) && old[j] && isLabel(old[j].node) && holds(now[i].node) && holds(now[i].node) === holds(old[j].node)) claim(i, j, true);
  }
  let i = 0;
  const keep = (nodes: FavNode[]): FavNode[] => nodes.map((node) => {
    const row = node.row ?? old[from[i]]?.node.row ?? ++lastRow;
    i += 1;
    return { ...node, row, children: keep(node.children) };
  });
  return keep(next);
}
/** A node in pre-order: what it stands for, how many before it stand for the
 *  same, and its parent's index (-1: top level). */
interface Placed { node: FavNode; what: string; nth: number; parent: number }
export const isLabel = (node: FavNode) => node.target === null && !node.blockId;
const whatOf = (node: FavNode) => node.target !== null ? `[[${node.target}` : node.blockId ? `((${node.blockId}` : `-${groupName(node) || node.raw}`;
const holds = (node: FavNode) => node.children.map(whatOf).join("\n");
function placed(layout: FavLayout): Placed[] {
  const list: Placed[] = [], seen = new Map<string, number>();
  const walk = (nodes: FavNode[], parent: number): void => nodes.forEach((node) => {
    const what = whatOf(node), nth = seen.get(what) ?? 0;
    seen.set(what, nth + 1);
    walk(node.children, list.push({ node, what, nth, parent }) - 1);
  });
  walk(layout, -1);
  return list;
}

/** `path` is `root` or inside it. */
const isWithin = (path: number[], root: number[]) =>
  path.length >= root.length && root.every((value, i) => path[i] === value);

/** Resolve a drop at `slot` (between visible rows) asking for `desiredDepth`
 *  into (parent, index). The outliner rule clamps the depth: at most one level
 *  under the row above, at least the depth of the row below. */
export function resolveDrop(rows: FavRow[], slot: number, desiredDepth: number): { parent: number[]; index: number; depth: number } {
  const above = rows[slot - 1];
  const below = rows[slot];
  const max = above ? above.depth + 1 : 0;
  const min = below ? Math.min(below.depth, max) : 0;
  const depth = Math.max(min, Math.min(desiredDepth, max));
  for (let i = slot - 1; depth > 0 && i >= 0; i -= 1) {
    if (rows[i].depth !== depth - 1) continue;
    const parent = rows[i].path;
    const index = rows.slice(i + 1, slot).filter((row) => row.path.length === parent.length + 1 && isWithin(row.path, parent)).length;
    return { parent, index, depth };
  }
  return { parent: [], index: rows.slice(0, slot).filter((row) => row.depth === 0).length, depth: 0 };
}

/** Where `row` lands when it is dropped before or after the row `over` of the
 *  drawn `rows`, asking for `depth`: a place for `moveNode`.
 *  Null when either row is gone. O(rows). */
export function dropPlace(layout: FavLayout, rows: FavRow[], row: number, over: number, before: boolean, depth: number) {
  const origin = placeOf(layout, row);
  const at = rows.findIndex(({ node }) => node.row === over);
  if (!origin || at < 0) return null;
  const outside = ({ path }: FavRow) => !isWithin(path, origin.path);
  return resolveDrop(rows.filter(outside), rows.slice(0, before ? at : at + 1).filter(outside).length, depth);
}

/** Move the node at `from` under `parent` at `index`. `from` and `parent` are
 *  paths before the move; `index` counts `parent`'s children after the node is
 *  lifted out (what `resolveDrop` over the remaining rows produces). */
export function moveNode(layout: FavLayout, from: number[], parent: number[], index: number): FavLayout {
  const node = nodeAt(layout, from);
  if (!node || !from.length || isWithin(parent, from)) return layout;
  const at = from.length - 1;
  const shifted = parent.length > at && isWithin(parent, from.slice(0, at)) && parent[at] > from[at];
  const adjusted = shifted ? parent.map((value, i) => (i === at ? value - 1 : value)) : parent;
  return insertAt(updateAt(layout, from, () => []), adjusted, index, node);
}
