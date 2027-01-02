// Where blocks come to stand that are let go with the mouse here: between which rows by its height, how deep by how far to the
// right it is. So one gap serves for before, after and under (chapter 02).
import type { EditorView } from "@codemirror/view";
import type { BlockId } from "../../channel";
import { answerWith } from "./answers";
import { acrossAt, beyond, stepsOf, textAt } from "./guides";
import { type Group, type Layout, layoutOf, whole } from "./layout";

export interface Landing {
  readonly section: number;
  readonly under: BlockId | null;
  readonly after: BlockId | null;
  /** What is dragged stands there already. */
  readonly isThere: boolean;
  /** A row at the line that stays where it is. */
  readonly beside: RowOf | null;
  /** The line that shows it, on the screen. */
  readonly line: { readonly left: number; readonly right: number; readonly y: number };
}

export interface RowOf {
  readonly section: number;
  readonly block: BlockId;
}

/** A row that counts for a section: one of its own, or that of an embed in the block that holds it (W14). */
interface Member {
  readonly row: number;
  readonly block: BlockId;
  readonly depth: number;
  readonly state: Group["state"];
  /** It is dragged, or stands under what is. */
  readonly goes: boolean;
}

function membersOf(layout: Layout, section: number, dragged: ReadonlySet<BlockId>): readonly Member[] {
  const members: Member[] = [];
  let goesUnder = Infinity;
  layout.groups.forEach((g, row) => {
    const is = whole(g).section === section ? whole(g) : g;
    if (is.section !== section || g.state === "Removed") return;
    if (g.depth <= goesUnder) goesUnder = dragged.has(is.block) ? g.depth : Infinity;
    members.push({ row, block: is.block, depth: g.depth, state: g.state, goes: goesUnder < Infinity });
  });
  return members;
}

interface Gap extends Omit<Landing, "line"> {
  readonly depth: number;
  /** The row before which it is; null: the section ends there. */
  readonly before: number | null;
  /** The last row of the section. */
  readonly last: number;
}

/**
 * The place in the gap in front of or behind a row, as if what is dragged were gone already; `wanted`: how deep. Whether that is
 * under what is dragged, by a way that isn't shown here, it can't know.
 */
function landing(layout: Layout, row: number, isBehind: boolean, wanted: number, dragged: ReadonlySet<BlockId>, root: BlockId | null): Gap | null {
  const { section } = whole(layout.groups[row]!);
  const members = membersOf(layout, section, dragged);
  const isAbove = ({ row: r }: Member): boolean => (isBehind ? r <= row : r < row);
  const blocks = members.filter((m) => m.state === "Block");
  const above = blocks.filter((m) => !m.goes && isAbove(m));
  const below = blocks.find((m) => !m.goes && !isAbove(m));
  const last = above.at(-1);
  if (!last && root !== null) return null; // above the root of the section
  const top = Math.min(...(blocks.length ? blocks : members).map((m) => m.depth)) + (root === null ? 0 : 1);
  const deepest = last ? last.depth + 1 : top;
  const depth = Math.max(below ? Math.max(below.depth, top) : top, Math.min(deepest, wanted));
  if (depth > deepest) return null; // what is behind it stands under a row that is going
  const upwards = [...above].reverse();
  const after = last && depth <= last.depth ? upwards.find((m) => m.depth === depth)! : null;
  const under = depth === top ? root : (upwards.find((m) => m.depth === depth - 1)?.block ?? null);

  const between = blocks.filter((m) => m.goes && m.row > (last?.row ?? -1) && m.row < (below?.row ?? Infinity));
  const isThere = dragged.size > 0 && between.filter((m) => dragged.has(m.block) && m.depth === depth).length === dragged.size;
  const beside = last ?? below;
  return { section, under, after: after?.block ?? null, isThere, beside: beside ? layout.groups[beside.row]! : null, depth, before: below?.row ?? null, last: members.at(-1)!.row };
}

/** The last row of an embed that ends with this one, or this one. */
function endOf({ groups }: Layout, row: number): number {
  let end = row;
  while (groups[end + 1]?.within === groups[row]!.within && groups[end + 1]!.depth > groups[row]!.depth) end++;
  return end;
}

export function landingAt(view: EditorView, x: number, y: number, dragged: ReadonlySet<BlockId>, rootOf: (section: number) => BlockId | null): Landing | null {
  const layout = layoutOf(view.state);
  const { doc } = view.state;
  const place = layout.place(doc, view.posAtCoords({ x, y }, false));
  if (!place) return null;
  const { row } = place;
  const upper = (r: number): number | undefined => view.coordsAtPos(layout.start(doc, r), 1)?.top;
  const lower = (r: number): number | undefined => view.coordsAtPos(layout.end(doc, r), -1)?.bottom;
  const seen = view.scrollDOM.getBoundingClientRect();
  const middle = ((upper(row) ?? seen.top) + (lower(row) ?? seen.bottom)) / 2;
  const steps = stepsOf(view.contentDOM);
  const { step, bullet } = steps;
  const box = view.contentDOM.getBoundingClientRect();
  const answer = answerWith(view.state, layout.groups[row]!);
  const outermost = answer?.depth ?? 0;
  const wanted = outermost + Math.round((acrossAt(steps, box, x) - textAt(steps, outermost, answer) + bullet) / step);
  const found = landing(layout, row, y > middle, wanted, dragged, rootOf(whole(layout.groups[row]!).section));
  if (!found) return null;
  const { depth, before, last, ...to } = found;
  const at = (before === null ? lower(endOf(layout, last)) : upper(before)) ?? seen.bottom;
  return { ...to, line: { ...beyond(steps, box, textAt(steps, depth, answer) - 1.5 * bullet), y: Math.min(Math.max(at, seen.top), seen.bottom) } };
}

/** Something on the screen, in pixels. */
export interface Bar {
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
}

/** The line under the last row of a section, for a block that comes after all others there. */
export function lineUnder(view: EditorView, row: number, isUnderRoot: boolean): Bar {
  const layout = layoutOf(view.state);
  const steps = stepsOf(view.contentDOM);
  const { left, right } = beyond(steps, view.contentDOM.getBoundingClientRect(), textAt(steps, isUnderRoot ? 1 : 0, null) - 1.5 * steps.bullet);
  const under = view.coordsAtPos(layout.end(view.state.doc, row), -1)?.bottom ?? view.scrollDOM.getBoundingClientRect().bottom;
  return { left, top: under - 1, width: right - left, height: 2 };
}

/** So near an edge it scrolls, in pixels, and the faster the nearer. */
const EDGE = 48;

export function scrollsAt({ scrollDOM }: EditorView, y: number): boolean {
  const { top, bottom } = scrollDOM.getBoundingClientRect();
  const by = y < top + EDGE ? y - top - EDGE : y > bottom - EDGE ? y - bottom + EDGE : 0;
  const before = scrollDOM.scrollTop;
  if (by) scrollDOM.scrollTop += Math.sign(by) * Math.ceil(Math.min(Math.abs(by), EDGE) / 3);
  return scrollDOM.scrollTop !== before;
}
