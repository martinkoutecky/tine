import { EditorSelection, type SelectionRange } from "@codemirror/state";
import { Direction, type EditorView } from "@codemirror/view";

/** Whether two drawn lines begin at one place on the screen; where two directions meet that is not the line's first character.
 * At a line's end only the character before the caret tells which line it is on. */
function onOneLine(view: EditorView, a: SelectionRange, b: SelectionRange): boolean {
  const [one, other] = [a, b].map(at => view.moveToLineBoundary(at.head === view.lineBlockAt(at.head).to ? EditorSelection.cursor(at.head, -1) : at, false));
  return one.eq(other, true);
}

/** Whether the selection's head stands on the first drawn line of the text, or on the one that ends at `last`. */
export const onEdgeLine = (view: EditorView, forward: boolean, last = view.state.doc.length): boolean =>
  onOneLine(view, view.state.selection.main, forward ? EditorSelection.cursor(last, -1) : EditorSelection.cursor(0));

/** The first and last place in the text of the drawn line `at` stands on; halving finds where a long line was broken. */
export function drawnLine(view: EditorView, at: SelectionRange): { from: number; to: number } {
  const reach = (out: number, side?: -1) => {
    const on = (pos: number) => onOneLine(view, EditorSelection.cursor(pos, side), at);
    let near = on(out) ? out : at.head;
    while (Math.abs(near - out) > 1) { const mid = (near + out) >> 1; if (on(mid)) near = mid; else out = mid; }
    return near;
  }, { from, to } = view.lineBlockAt(at.head);
  return { from: reach(from), to: reach(to, -1) };
}

/** Match @codemirror/commands cursorCharLeft/Right: moveByChar takes a direction
 * relative to the line's base direction, and retains assoc/bidiLevel. In view
 * 6.43.15 moveVisually represents outer edges at doc 0/length with an outward
 * association; moveByChar returns the unchanged range only when no move remains.
 * This also respects hard lines and atomic ranges. Interior keys do no layout
 * work here, and the editor handles them normally. */
export function cm6ArrowLeave(key: string, view: EditorView): "backward" | "forward" | null {
  const cursor = view.state.selection.main;
  if (!cursor.empty || (key !== "ArrowLeft" && key !== "ArrowRight")) return null;
  if (cursor.head !== 0 && cursor.head !== view.state.doc.length) return null;
  const ltr = view.textDirectionAt(cursor.head) === Direction.LTR;
  const forward = key === "ArrowRight" ? ltr : !ltr;
  const next = view.moveByChar(cursor, forward);
  return next.eq(cursor, true) ? forward ? "forward" : "backward" : null;
}
