// Which lines of the editor's document are which row. The document is all rows of the column, one line-group for each.
import { type ChangeSet, MapMode, StateEffect, StateField, type EditorState, type Text, type Transaction } from "@codemirror/state";
import type { Holding, Row } from "../../channel";
import { howMany, withoutCuts } from "./cut";

/** A row as the editor holds it: its text stands in the document and nowhere else. */
export interface Group extends Omit<Row, "text"> {
  /** The section that the column was given: this row's own, or the one in which its embed stands (W14). */
  readonly within: number;
  /** Of the document. */
  readonly lines: number;
  readonly cuts: readonly number[];
}

/** Whose bullet a row has: its own, or in an embed's first row that of the block that holds it. */
export const whole = (g: Group): Holding => g.holder ?? g;

/** A place in the column: the number of a row, and a position in its text. */
export interface Place {
  readonly row: number;
  readonly at: number;
}

/** Where a block can stand to another in the outline: above it in the tree, or beside it under the same parent. */
export type Kin = "parent" | "previous" | "next";

export class Layout {
  readonly groups: readonly Group[];
  /** For each row the number of its first line. */
  private readonly firstLines: Int32Array;
  /** A section begins at its first row, which may itself stand in an embed. */
  private readonly starts = new Map<number, number>();

  constructor(groups: readonly Group[]) {
    this.groups = groups;
    this.firstLines = new Int32Array(groups.length);
    let line = 1;
    this.groups.forEach((g, i) => {
      this.firstLines[i] = line;
      if (!this.starts.has(g.within)) this.starts.set(g.within, i);
      if (!this.starts.has(g.section)) this.starts.set(g.section, i);
      line += g.lines;
    });
  }

  firstRow(section: number): number | undefined {
    return this.starts.get(section);
  }

  firstLine(row: number): number {
    return this.firstLines[row]!;
  }

  /** The row a line belongs to; undefined only while the column has no rows. */
  rowOfLine(line: number): number | undefined {
    const first = this.firstLines;
    let [low, high] = [0, first.length - 1];
    while (low < high) {
      const middle = (low + high + 1) >> 1;
      if (first[middle]! <= line) low = middle;
      else high = middle - 1;
    }
    return first.length ? low : undefined;
  }

  start(doc: Text, row: number): number {
    return doc.line(this.firstLine(row)).from;
  }
  end(doc: Text, row: number): number {
    return doc.line(this.firstLine(row) + this.groups[row]!.lines - 1).to;
  }
  text(doc: Text, row: number): string {
    return withoutCuts(doc.sliceString(this.start(doc, row), this.end(doc, row)), this.groups[row]!.cuts);
  }

  /** At a cut: the start of the later line; `isEnd`: the end of the earlier one. */
  position(doc: Text, { row, at }: Place, isEnd = false): number {
    const cuts = this.groups[row]!.cuts;
    return Math.min(this.start(doc, row) + at + howMany(cuts, (c) => c < at || (c === at && !isEnd)), this.end(doc, row));
  }
  place(doc: Text, position: number): Place | null {
    const row = this.rowOfLine(doc.lineAt(position).number);
    if (row === undefined) return null;
    const drawn = position - this.start(doc, row);
    return { row, at: drawn - howMany(this.groups[row]!.cuts, (cut, before) => cut + before < drawn) };
  }

  find(section: number, block: Row["block"]): number | undefined {
    const row = this.groups.findIndex((g) => g.block === block && g.section === section);
    return row < 0 ? undefined : row;
  }
  /** The row with the bullet of this block. */
  findWhole(section: number, block: Row["block"]): number | undefined {
    const row = this.groups.findIndex((g) => whole(g).block === block && whole(g).section === section);
    return row < 0 ? undefined : row;
  }

  /** The first or the last row of the section around this one: no key goes to the end of the column, which is of another page. */
  edge(row: number, isLast: boolean): number {
    const { within } = this.groups[row]!;
    const first = this.groups.findIndex((g) => g.within === within);
    return isLast ? first + this.groups.filter((g) => g.within === within).length - 1 : first;
  }

  /** The rows under which this one stands, the nearest first. */
  *over(row: number): Generator<number> {
    let { depth, within } = this.groups[row]!;
    for (let r = row - 1; r >= 0 && depth > 0 && this.groups[r]!.within === within; r--) {
      const g = this.groups[r]!;
      if (g.depth < depth && g.state !== "Head") yield r;
      depth = Math.min(depth, g.depth);
    }
  }
  /** The nearest row that `is` so: this one, or one of those over it. */
  rowOver(row: number, is: (g: Group) => boolean): number | undefined {
    if (is(this.groups[row]!)) return row;
    for (const r of this.over(row)) if (is(this.groups[r]!)) return r;
    return undefined;
  }

  /**
   * The row of the block that stands so to the one in `row`, in the same section; past the rows of embeds, whose first stands
   * for the block that holds it. What stands before the first bullet has no kin and is none.
   */
  kin(row: number, kin: Kin): number | undefined {
    const from = this.groups[row]!;
    const { section } = whole(from);
    if (from.state === "Head") return undefined;
    const step = kin === "next" ? 1 : -1;
    for (let at = row + step; ; at += step) {
      const other = this.groups[at];
      if (!other || other.within !== from.within || other.state === "Head") return undefined;
      // an embed's first row stands for the block that holds it; only for the other rows of the embed it is one of theirs
      if (whole(other).section !== section && (from.holder || other.section !== from.section)) continue;
      if (other.depth < from.depth) return kin === "parent" ? at : undefined;
      if (other.depth === from.depth && kin !== "parent") return at;
    }
  }
}

/** With a change of ours: which rows there are after it. Changes without it come from the keyboard, the mouse or the clipboard. */
export const drawn: ReturnType<typeof StateEffect.define<Layout>> = StateEffect.define<Layout>();

export const layoutOf = (state: EditorState): Layout => state.field(layoutField);

const breaksIn = (doc: Text, from: number, to: number): number => doc.lineAt(to).number - doc.lineAt(from).number;

/**
 * Where a place in a row's text is after this. Rows that come in right before or right behind its row are not of it: a place at
 * the row's begin doesn't stay before them, nor one at its end go behind them. `side`: where it is if letters come right
 * there. null: with `mode`, what stood round it is gone.
 */
export function withItsRow(changes: ChangeSet, at: number, mode?: null, side?: -1 | 1): number;
export function withItsRow(changes: ChangeSet, at: number, mode: MapMode): number | null;
export function withItsRow(changes: ChangeSet, at: number, mode: MapMode | null = null, side: -1 | 1 = -1): number | null {
  changes.iterChanges((from, to, _, __, inserted) => {
    if (from === at && to === at && inserted.lines > 1) side = inserted.line(inserted.lines).length ? -1 : 1;
  }, true);
  return mode === null ? changes.mapPos(at, side) : changes.mapPos(at, side, mode);
}

/** What the user's hand has changed lies within rows (`withinRows`), so only their lines and cuts can be others. */
function afterHand(before: Layout, tr: Transaction): Layout {
  let groups: Group[] | undefined;
  tr.changes.iterChanges((from, to, _, __, inserted) => {
    const place = before.place(tr.startState.doc, from);
    if (!place) return;
    const old = (groups ?? before.groups)[place.row]!;
    const lines = old.lines + inserted.lines - 1 - breaksIn(tr.startState.doc, from, to);
    if (lines === old.lines && !old.cuts.length) return;
    const start = before.start(tr.startState.doc, place.row);
    const newStart = tr.changes.mapPos(start, -1);
    const cuts = before.groups[place.row]!.cuts
      .map((cut, i) => tr.changes.mapPos(start + cut + i, 1, MapMode.TrackAfter))
      .filter((at) => at !== null)
      .map((at, i) => at - newStart - i);
    groups ??= before.groups.slice();
    groups[place.row] = { ...old, lines, cuts };
  });
  return groups ? new Layout(groups) : before;
}

export const layoutField: StateField<Layout> = StateField.define<Layout>({
  create: () => new Layout([]),
  update(before, tr) {
    for (const e of tr.effects) if (e.is(drawn)) return e.value;
    return tr.docChanged ? afterHand(before, tr) : before;
  },
});

/** Does every change lie within one row? (W3) */
export function withinRows(state: EditorState, changes: ChangeSet): boolean {
  const [layout, doc] = [layoutOf(state), state.doc];
  let within = true;
  changes.iterChangedRanges((from, to) => {
    if (layout.place(doc, from)?.row !== layout.place(doc, to)?.row) within = false;
  });
  return within;
}
