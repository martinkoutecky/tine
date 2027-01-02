// Lines in which words are read from the left and from the right (chapter 18).
import { CharCategory, EditorSelection, type EditorState, findClusterBreak, type SelectionRange } from "@codemirror/state";
import { Direction, EditorView } from "@codemirror/view";

/** Home and End mean the first and the last place of a line on the screen in the order of the file, where one goes on writing. The
 *  editor's own go to its left and right edge: in a line read both ways another word may stand there, or the same one from its
 *  other end. */
export class BothWays extends EditorView {
  override moveToLineBoundary(start: SelectionRange, forward: boolean, includeWrap = true): SelectionRange {
    const line = this.state.doc.lineAt(start.head);
    const inIt = start.assoc < 0 && start.head > line.from ? start.head - 1 : start.head;
    const here = includeWrap && !this.isOneWay(line.from) ? this.coordsAtPos(inIt) : null;
    if (!here) return super.moveToLineBoundary(start, forward, includeWrap);
    const isHere = (at: number): boolean => {
      const there = this.coordsAtPos(at, forward ? -1 : 1);
      if (!there) return false;
      const middle = (there.top + there.bottom) / 2; // letters of two lines may overlap, and a picture is higher than its line
      return forward ? middle < here.bottom || there.top <= here.top : middle > here.top || there.bottom >= here.bottom;
    };
    // the screen breaks a text in the order of the file, so what is further on never stands higher
    let [inside, outside] = [inIt, forward ? line.to + 1 : line.from - 1];
    while (Math.abs(outside - inside) > 1) {
      const between = (inside + outside) >> 1;
      if (isHere(between)) inside = between;
      else outside = between;
    }
    return EditorSelection.cursor(inside, forward ? -1 : 1);
  }

  /** By words one goes in the order of the file, too. The editor's own step takes the next ones on the screen, and passes two at once. */
  override moveByGroup(start: SelectionRange, forward: boolean): SelectionRange {
    const line = this.state.doc.lineAt(start.head);
    if (start.head === (forward ? line.to : line.from) || this.isOneWay(line.from)) return super.moveByGroup(start, forward);
    return EditorSelection.cursor(pastWord(this.state, start.head, forward, line.from, line.to), forward ? -1 : 1);
  }

  private isOneWay(lineAt: number): boolean {
    const spans = this.bidiSpans(this.state.doc.lineAt(lineAt));
    return spans.length === 1 && spans[0]!.level === (this.textDirectionAt(lineAt) === Direction.RTL ? 1 : 0);
  }
}

/**
 * Behind the next word, or before the one before, in the order of the file: in a row written both ways what is next to it on the
 * screen is another word, or the same one from its other end.
 */
export function pastWord(state: EditorState, pos: number, forward: boolean, start: number, end: number): number {
  const kind = state.charCategorizer(pos);
  const text = state.doc.sliceString(start, end);
  let passed = CharCategory.Space;
  for (let at = pos - start; ; ) {
    const next = findClusterBreak(text, at, forward);
    const now = next === at ? null : kind(text.slice(Math.min(at, next), Math.max(at, next)));
    if (now === null || (passed !== CharCategory.Space && now !== passed)) return start + at;
    [at, passed] = [next, now];
  }
}
