// The path from the row with the cursor up to the outermost row over it, along the guide lines (chapter 17): of each line between a
// row and the next one over it, one piece of that one's guide; at the lower of the two it turns to its bullet. How it looks is in
// glass.css. A thread along every branch needs nothing of this: there each row has its turn.
import type { EditorState, Extension } from "@codemirror/state";
import { Decoration, type DecorationSet, type EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { focusOf } from "./focus";
import { layoutOf } from "./layout";

const along = new Map<string, Decoration>();
/** On the guide of this depth; or the line on which the path leaves it for a bullet. */
function piece(depth: number, turns: boolean, guide: string): Decoration {
  const name = `${depth} ${turns}`;
  let found = along.get(name);
  if (!found) along.set(name, (found = Decoration.line({ class: turns ? "path turns" : "path", attributes: { style: `--path:${depth};--branch:${guide}` } })));
  return found;
}

/** On these lines, between these two places. */
interface Piece {
  readonly at: number;
  readonly depth: number;
  readonly turns: boolean;
}
function pathIn(state: EditorState, from: number, to: number): Piece[] {
  const [{ doc }, layout] = [state, layoutOf(state)];
  const row = focusOf(state) === "nothing" ? undefined : layout.rowOfLine(doc.lineAt(state.selection.main.head).number);
  const pieces: Piece[] = [];
  if (row === undefined) return pieces;
  const lineOfRow = (r: number): number => doc.lineAt(layout.start(doc, r)).number;
  const [upper, lower] = [doc.lineAt(from).number, doc.lineAt(to).number];
  let end = lineOfRow(row);
  for (const over of layout.over(row)) {
    if (end < upper) break;
    const { depth } = layout.groups[over]!;
    const begin = lineOfRow(over);
    for (let n = Math.min(end, lower); n > begin && n >= upper; n--) pieces.push({ at: doc.line(n).from, depth, turns: n === end });
    end = begin;
  }
  return pieces;
}

/** What stands between lines or instead of them, as the edge of an answer or a table, takes no decoration of a line: it wears its
 *  piece itself. Answers with what takes it off. */
function onBoxes(view: EditorView, pieces: readonly Piece[]): () => void {
  const [along, undo] = [new Map(pieces.map((piece) => [piece.at, piece])), [] as (() => void)[]];
  for (const box of along.size ? view.contentDOM.children : []) {
    if (!(box instanceof HTMLElement) || box.matches(".cm-line")) continue;
    const piece = along.get(view.state.doc.lineAt(view.posAtDOM(box)).from);
    if (!piece) continue;
    const its = box.style.getPropertyValue("--branch");
    box.classList.add("path", ...(piece.turns && box.matches(".row:not(.further)") ? ["turns"] : []));
    box.style.setProperty("--path", `${piece.depth}`);
    box.style.setProperty("--branch", guideOf(piece.depth));
    undo.push(() => {
      box.classList.remove("path", "turns");
      box.style.removeProperty("--path");
      if (its) box.style.setProperty("--branch", its);
      else box.style.removeProperty("--branch");
    });
  }
  return () => undo.forEach((one) => one());
}

/** So many colours of guide lines there are; then the first comes again. */
export const GUIDES = 6;
/** The colour of the guide line under a row of this depth. */
export const guideOf = (depth: number): string => `var(--guide-${(depth % GUIDES) + 1})`;

/** `isOn`: asked anew whenever something is drawn. */
export const thread = (isOn: () => boolean): Extension =>
  ViewPlugin.define(
    (view) => {
      const now = (v: EditorView): Piece[] => (isOn() ? pathIn(v.state, v.viewport.from, v.viewport.to) : []);
      const drawn = (pieces: readonly Piece[]): DecorationSet => Decoration.set(pieces.map(({ at, depth, turns }) => piece(depth, turns, guideOf(depth)).range(at)), true);
      let [pieces, takesOff] = [now(view), (): void => {}];
      const wears = (v: EditorView): void =>
        v.requestMeasure({
          key: pathIn,
          read: () => undefined,
          write: () => {
            takesOff();
            takesOff = onBoxes(v, pieces);
          },
        });
      wears(view);
      return {
        pieces: drawn(pieces),
        update(u: ViewUpdate) {
          if (!u.docChanged && !u.selectionSet && !u.viewportChanged && !u.transactions.some((tr) => tr.effects.length)) return;
          const had = pieces.length;
          pieces = now(u.view);
          this.pieces = drawn(pieces);
          if (had || pieces.length) wears(u.view);
        },
      };
    },
    { decorations: (plugin) => plugin.pieces },
  );
