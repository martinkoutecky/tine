// What the user's hand has changed in the document, read as letters of one row.
import type { Extension, Transaction } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { writtenRow } from "./focus";
import { difference } from "./redraw";
import { layoutOf, type Place } from "./layout";

/** The part from `at` to `to` of a row's text was exchanged for `text`. */
export interface Exchange {
  readonly place: Place;
  readonly to: number;
  readonly text: string;
}

/** In the order in which they can be done one after the other: from the last to the first. */
export function exchanges(tr: Transaction): Exchange[] {
  const [layout, doc] = [layoutOf(tr.startState), tr.startState.doc];
  const found: Exchange[] = [];
  tr.changes.iterChanges((from, to, _, __, inserted) => {
    const [place, end] = [layout.place(doc, from), layout.place(doc, to)];
    if (place && end && (end.at > place.at || inserted.length)) found.unshift({ place, to: end.at, text: inserted.toString() });
  });
  return found;
}

/** A paste, a cut, a drop, or signs put round a selection: one act, and not typing (T10). */
export function isAtOnce(tr: Transaction): boolean {
  return ["input.paste", "input.drop", "input.wrap", "move.drop", "delete.cut"].some((event) => tr.isUserEvent(event));
}

/** What is written into this editor itself. In a box of it there may stand others, and fields: what they get comes by here too, and is theirs. */
export function hearsOwn<Type extends keyof HTMLElementEventMap>(view: EditorView, type: Type, does: (e: HTMLElementEventMap[Type]) => void, isFirst = false): void {
  const { contentDOM } = view;
  contentDOM.addEventListener(type, (e) => e.target === contentDOM && does(e), isFirst);
}

/** CodeMirror takes in at once what the browser has changed and not told yet: else our next change would wipe it out. */
export function readPending(view: EditorView): void {
  (view as EditorView & { observer: { forceFlush(): void } }).observer.forceFlush();
}

/** The line of the page that holds the browser's cursor: its text, and where the cursor stands in it. A box counts as the text
 *  in whose place it stands, and what is drawn in it does not count: else that text would be taken for erased. */
function lineWithCursor(view: EditorView): { text: string; at: number } | null {
  const { focusNode, focusOffset } = view.contentDOM.ownerDocument.getSelection() ?? {};
  let line: Node | null = focusNode ?? null;
  const isLine = (node: Node): boolean => node.parentNode === view.contentDOM || (node instanceof Element && node.matches(".cm-line")); // of code it may stand in a box
  while (line && !isLine(line)) line = line.parentNode;
  if (!line || !focusNode) return null;
  let text = "";
  let at: number | null = null;
  const read = (node: Node): void => {
    const source = node instanceof HTMLElement ? node.dataset["source"] : undefined;
    if (source !== undefined || node instanceof Text) {
      const letters = source ?? (node as Text).data;
      if (node.contains(focusNode)) at = text.length + (source === undefined ? focusOffset! : source.length);
      text += letters;
      return;
    }
    node.childNodes.forEach((child, i) => {
      if (node === focusNode && i === focusOffset) at = text.length;
      read(child);
    });
    if (node === focusNode) at ??= text.length;
  };
  read(line);
  return { text, at: at ?? text.length };
}

/** CodeMirror guesses what was exchanged, and guesses wrong where a word is composed behind text that ends like it (WebKit:
 *  the second 日本 of 日本日本 comes out as 日本本). The line in the page is right, so where the two differ, it counts.
 *  tests/glass: "composed right behind the same word". */
export const readRightly: Extension = EditorView.inputHandler.of((view, from, to, text) => {
  const { state, contentDOM } = view;
  if ((contentDOM as HTMLElement & { editContext?: EventTarget | null }).editContext) return false; // it is told what changes, nothing is guessed
  const line = state.doc.lineAt(from);
  if (layoutOf(state).place(state.doc, from)?.row !== writtenRow(state)) return false; // its signs are not in the page, and would be taken for erased
  if (to > line.to || text.includes("\n")) return false;
  const seen = lineWithCursor(view);
  if (!seen || seen.text === line.text.slice(0, from - line.from) + text + line.text.slice(to - line.from)) return false;
  const change = difference(line.text, seen.text);
  view.dispatch({
    changes: change ? { from: line.from + change.from, to: line.from + change.to, insert: change.text } : [],
    selection: { anchor: line.from + seen.at },
    userEvent: view.compositionStarted ? "input.type.compose" : "input.type",
    scrollIntoView: true,
  });
  return true;
});
