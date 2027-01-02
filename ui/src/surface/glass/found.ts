// What was sought and found in the rows is marked where it stands (chapter 07). The row that is being composed in keeps what
// it has until the word is over: another element in it, and WebKit ends the word (W4).
import { type EditorState, type Extension, Prec, type Range, StateEffect, StateField } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView } from "@codemirror/view";
import type { BlockId } from "../../channel";
import { type Group, type Layout, layoutField, layoutOf } from "./layout";
import { asks } from "./still";

/** Letters of a row, in places of its text. `now`: the one where the user stands with his search. */
export interface FoundPart {
  readonly section: number;
  readonly block: BlockId;
  readonly at: number;
  readonly to: number;
  readonly now: boolean;
}
interface Marked {
  readonly byRow: ReadonlyMap<string, readonly FoundPart[]>;
  readonly all: DecorationSet;
}

const [one, theOne] = ["found", "found now"].map((name) => Decoration.mark({ class: name }));
const nameOf = ({ section, block }: Pick<FoundPart, "section" | "block">): string => `${section} ${block}`;

/** `alone`: the row in which nothing changes. */
export const setFound: ReturnType<typeof StateEffect.define<{ readonly parts: readonly FoundPart[]; readonly alone: Group | null }>> = StateEffect.define();

function mark(state: EditorState, layout: Layout, parts: readonly FoundPart[], alone: Group | null, before: DecorationSet): Marked {
  const byRow = new Map<string, FoundPart[]>();
  for (const part of parts) byRow.set(nameOf(part), [...(byRow.get(nameOf(part)) ?? []), part]);
  const made: Range<Decoration>[] = [];
  const kept = alone && layout.find(alone.section, alone.block);
  if (byRow.size) {
    layout.groups.forEach((g, row) => {
      if (row === kept) return;
      for (const { at, to, now } of byRow.get(nameOf(g)) ?? []) {
        const [from, end] = [layout.position(state.doc, { row, at }), layout.position(state.doc, { row, at: to })];
        if (from < end) made.push((now ? theOne! : one!).range(from, end));
      }
    });
  }
  if (typeof kept === "number") before.between(layout.start(state.doc, kept), layout.end(state.doc, kept), (from, to, value) => void made.push(value.range(from, to)));
  return { byRow, all: Decoration.set(made, true) };
}

const field = StateField.define<Marked>({
  create: () => ({ byRow: new Map(), all: Decoration.none }),
  update(before, tr) {
    const all = tr.docChanged ? before.all.map(tr.changes) : before.all;
    for (const e of tr.effects) if (e.is(setFound)) return mark(tr.state, tr.state.field(layoutField), e.value.parts, e.value.alone, all);
    return all === before.all ? before : { ...before, all };
  },
  provide: (f) => EditorView.decorations.from(f, (marked) => marked.all),
});

/** Inside of all other marks, or the ground of code would cover it. */
export const found: Extension = Prec.highest(field);

/** How a sign looks that stands in the place of these letters: marks don't go round it. */
export function lookOfFound(state: EditorState, from: number, to: number): string {
  let [isFound, isNow] = [false, false];
  state.field(field).all.between(from, to, (a, b, mark) => {
    if (a >= to || b <= from) return;
    isFound = true;
    isNow ||= mark === theOne;
  });
  return `${isFound ? "found" : ""}${isNow ? " now" : ""}`;
}
/** For what stands in the place of a row's text, and marks it there itself. */
export const foundIn = (state: EditorState, row: Group): readonly FoundPart[] => state.field(field, false)?.byRow.get(nameOf(row)) ?? [];
export const placeOf = (state: EditorState, { section, block, at }: FoundPart): number | undefined => {
  const layout = layoutOf(state);
  const row = layout.find(section, block);
  return row === undefined ? undefined : layout.position(state.doc, { row, at });
};

/** Letters in the upper or lower part of the column are hard to see for who looks for them: so many pixels of it. */
const EDGE = 60;
/** The heights of rows are estimates until they are drawn: so often it is looked again. */
const ROUNDS = 5;

/** Brings a place to the middle, if it doesn't stand well on the screen already. `place` is asked anew each time. */
export function bringToEye(view: EditorView, place: () => number | undefined): void {
  let rounds = ROUNDS;
  const isOver = asks(view);
  const look = (): void =>
    view.requestMeasure({
      read: () => {
        const at = isOver() ? undefined : place();
        const box = at === undefined ? null : view.coordsAtPos(at, 1);
        const { top, bottom } = view.scrollDOM.getBoundingClientRect();
        return { at, stands: !!box && box.top >= top + EDGE && box.bottom <= bottom - EDGE, off: box ? (box.top + box.bottom - top - bottom) / 2 : null };
      },
      write: ({ at, stands, off }) => {
        if (stands || at === undefined || isOver()) return;
        const { scrollTop } = view.scrollDOM;
        if (off !== null) view.scrollDOM.scrollTop += off;
        else requestAnimationFrame(() => (at = place()) !== undefined && view.dispatch({ effects: EditorView.scrollIntoView(at, { y: "center" }) }));
        if (--rounds && (off === null || view.scrollDOM.scrollTop !== scrollTop)) requestAnimationFrame(() => requestAnimationFrame(look));
      },
    });
  look();
}
