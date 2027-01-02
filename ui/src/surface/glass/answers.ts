// The answer of a query stands in a box of its own: under a page as wide as the column, under a block from where the text of
// that begins. The style sheet draws it, a piece with each line, and says how far in what stands in it is.
import type { EditorState } from "@codemirror/state";
import { type Section, sectionsOf } from "./focus";
import { type Group, type Layout, layoutOf } from "./layout";

export interface Answer {
  /** It has no line round it. */
  readonly isPlain: boolean;
  /** How deep the block stands under which it is; null: it is under a page. */
  readonly under: number | null;
  /** The guide lines left of it. */
  readonly lines: number;
  /** How deep its outermost blocks are. */
  readonly depth: number;
}

/** Has it blocks of its own under it, and not only what is put there? Then its guide line goes along the box, too. */
function hasOwn({ groups }: Layout, row: number): boolean {
  const { depth, section } = groups[row]!;
  for (let next = row + 1; groups[next] && groups[next]!.depth > depth; next++) if (groups[next]!.section === section) return true;
  return false;
}
export function answerOf(state: EditorState, { answer, under, isPlain = false }: Section): Answer | null {
  if (answer === null) return null;
  if (!under) return { isPlain, under: null, lines: 0, depth: 0 };
  const layout = layoutOf(state);
  const row = layout.find(under.section, under.block);
  if (row === undefined) return null;
  const { depth } = layout.groups[row]!;
  return { isPlain, under: depth, lines: depth + (hasOwn(layout, row) ? 1 : 0), depth: depth + 1 };
}
/** The one in which this row is: under a row its blocks stand among those of the page, and other things may be embedded in them. */
export function answerWith(state: EditorState, { section, within, block }: Pick<Group, "section" | "within" | "block">): Answer | null {
  const answers = sectionsOf(state).filter((s) => s.answer !== null);
  const of = (number: number): Section | undefined => answers.find((s) => s.section === number);
  let found = of(section) ?? of(within);
  if (!found && answers.length && section !== within) {
    const layout = layoutOf(state);
    const { groups } = layout;
    let row = layout.find(section, block) ?? 0;
    for (let { depth } = groups[row]!; !found && row > 0 && groups[row]!.section !== within; row--)
      if (groups[row]!.depth < depth) [depth, found] = [groups[row]!.depth, of(groups[row]!.section)];
  }
  return found ? answerOf(state, found) : null;
}
