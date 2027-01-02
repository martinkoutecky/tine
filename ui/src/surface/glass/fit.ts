// A long paragraph stands on the screen as several lines (W10), and none of them is to end before the paragraph does. So a
// cut is moved back to where the browser breaks the line anyway: what stood behind that goes to the next piece. Only of what
// is drawn, and not in the row that is written in: there it would be measured at every key.
import { EditorSelection } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { cutsOf } from "./cut";
import { drawn, Layout, layoutOf } from "./layout";
import { ours } from "./focus";
import { heldStill } from "./still";

/** More cuts than this are never on a screen. */
const MOST = 40;
/** Where no blank stands at the cut, so many letters would have to fit: a browser takes some to the next line for the sake of a sign behind them. */
const LETTERS = 4;

/** What would stand next to the end of the piece if the paragraph were one line. */
const nextOf = (line: string, isAtBlank: boolean): number => {
  const word = isAtBlank ? line.search(/\s/) : LETTERS;
  return word < 0 ? line.length : Math.min(word, line.length);
};

/** Where the last line on the screen of this piece begins, if it ends early; else null. */
function endsEarly(view: EditorView, piece: { from: number; to: number; text: string }, next: { from: number; text: string }): number | null {
  const last = view.coordsAtPos(piece.to, -1);
  const [begins, ends] = [view.coordsAtPos(next.from, 1), view.coordsAtPos(next.from + nextOf(next.text, piece.text.endsWith(" ")), -1)];
  const { node } = view.domAtPos(next.from);
  const line = (node instanceof Element ? node : node.parentElement)?.closest<HTMLElement>(".cm-line");
  if (!last || !begins || !ends || !line || ends.top >= begins.bottom) return null;
  const style = getComputedStyle(line);
  const box = line.getBoundingClientRect();
  const room = style.direction === "rtl" ? last.left - box.left : box.right - last.right;
  if (Math.abs(ends.right - begins.left) > room - parseFloat(style.paddingInlineEnd) - 1) return null;
  const { head } = view.moveToLineBoundary(EditorSelection.cursor(piece.to, -1), false);
  return head > piece.from ? head : null;
}

export class Fit {
  private readonly view: EditorView;
  /** The row that is written in, and whether anything may be moved now. */
  private readonly writtenIn: () => number | undefined;
  private readonly mayMove: () => boolean;
  private width = 0;
  private waits = false;
  private readonly moved = new Set<string>();

  constructor(view: EditorView, writtenIn: () => number | undefined, mayMove: () => boolean) {
    this.view = view;
    this.writtenIn = writtenIn;
    this.mayMove = mayMove;
  }

  /** Something is drawn otherwise. Done before it is on the screen. */
  look(): void {
    if (this.waits || !this.rows().length) return;
    this.waits = true;
    queueMicrotask(() => {
      this.waits = false;
      if (this.view.dom.isConnected) this.fit();
    });
  }

  /** The long rows of which something is drawn. */
  private rows(): number[] {
    const { state, viewport } = this.view;
    const layout = layoutOf(state);
    const rows: number[] = [];
    if (!layout.groups.length) return rows;
    const last = layout.rowOfLine(state.doc.lineAt(viewport.to).number)!;
    for (let row = layout.rowOfLine(state.doc.lineAt(viewport.from).number)!; row <= last; row++) if (layout.groups[row]!.cuts.length) rows.push(row);
    return rows;
  }

  private fit(): void {
    if (!this.mayMove()) return;
    const { clientWidth } = this.view.contentDOM;
    if (clientWidth !== this.width) this.asFromTheStart();
    this.width = clientWidth;
    for (let round = 0; round < MOST; round++) if (!this.rows().some((row) => row !== this.writtenIn() && this.fitOne(row))) return;
  }

  /** With another width each piece would lose a line to the next one again and again. */
  private asFromTheStart(): void {
    const { groups } = layoutOf(this.view.state);
    const rows = groups.flatMap((g, row) => (this.moved.has(`${g.section} ${g.block}`) ? [row] : []));
    this.moved.clear();
    for (const row of rows) {
      const { doc } = this.view.state;
      if (row !== this.writtenIn()) this.cut(row, cutsOf(layoutOf(this.view.state).text(doc, row)));
    }
  }

  private fitOne(row: number): boolean {
    const { state, viewport } = this.view;
    const layout = layoutOf(state);
    const group = layout.groups[row]!;
    for (const [i, at] of group.cuts.entries()) {
      const next = state.doc.lineAt(layout.position(state.doc, { row, at }));
      const piece = state.doc.line(next.number - 1);
      if (piece.to < viewport.from || next.from > viewport.to) continue;
      const to = endsEarly(this.view, piece, next);
      if (to === null) continue;
      this.moved.add(`${group.section} ${group.block}`);
      this.cut(row, group.cuts.map((c, j) => (i === j ? at - (piece.to - to) : c)));
      return true;
    }
    return false;
  }

  private cut(row: number, cuts: readonly number[]): void {
    const { state } = this.view;
    const layout = layoutOf(state);
    const old = layout.groups[row]!;
    const start = layout.start(state.doc, row);
    const changes = [
      ...old.cuts.flatMap((at, i) => (cuts.includes(at) ? [] : [{ from: start + at + i, to: start + at + i + 1 }])),
      ...cuts.filter((at) => !old.cuts.includes(at)).map((at) => ({ from: start + at + old.cuts.filter((c) => c <= at).length, insert: "\n" })),
    ];
    if (!changes.length) return;
    const groups = layout.groups.slice();
    groups[row] = { ...old, cuts, lines: old.lines - old.cuts.length + cuts.length };
    const next = new Layout(groups);
    heldStill(this.view, [this.writtenIn()], row, false, null, () => this.view.dispatch({ changes, effects: drawn.of(next), annotations: ours.of(true) }));
  }
}
