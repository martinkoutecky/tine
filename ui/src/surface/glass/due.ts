// WebKit takes a composed word out of the row when it is accepted, and brings it back as an input of its own some milliseconds
// later. A click can come between the two: the word belongs where it was composed all the same (W6). Or it comes before both,
// for the click is what ends the word: WebKit then puts the cursor back behind the word, though it was clicked elsewhere.
// That input is an `insertFromComposition` before the end of the composition (WebKitGTK 2.50), or, behind an end without the word,
// an `insertText` like that of a key, but after a key that the input method has taken (2.54, `didDispatchInputMethodKeydown`).
import { type ChangeSet, MapMode } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { readPending } from "./input";
import { withItsRow } from "./layout";

/** A word that is still to come. */
export interface Due {
  /** In the document; null: what stood round it is gone. */
  readonly place: number | null;
  /** The composition that it is of. */
  readonly number: number | null;
}

export class DueWord {
  private due: Due | null = null;
  /** Where a click has put the cursor while the word was composed. */
  private clicked: { readonly anchor: number; readonly head: number } | null = null;
  /** The composition whose word the browser is writing now: that is still part of it, though its end was told (T10). */
  arrives: number | null = null;

  /** The last key was the input method's, so what is written now is its text. */
  private isItsKey = false;
  /** What WebKit has written itself of a composition, as a click ended it; until another begins. */
  private ended: string | null = null;
  /** The browser is writing its text now. */
  private isWritten = false;

  /**
   * `waits`: this word was begun behind keys that wait, and goes with them. `put`: the word has come. False: the cursor is still
   * there, so the browser may write it. `comes`: the input method writes this, and no end of a composition will name it.
   */
  constructor(
    view: EditorView,
    number: () => number | null,
    waits: (word: string, isDue: boolean) => boolean,
    put: (due: Due, word: string) => boolean,
    comes: (word: string) => void,
  ) {
    const { contentDOM } = view;
    contentDOM.addEventListener("keydown", (e) => void (this.isItsKey = e.keyCode === 229), true);
    contentDOM.addEventListener("compositionstart", () => (this.due = this.clicked = this.ended = null)); // the one before was given up
    contentDOM.addEventListener("input", (e) => {
      const { inputType } = e as InputEvent;
      if (inputType !== "deleteCompositionText" && !this.isWritten) return;
      this.isWritten = false;
      readPending(view);
      this.arrives = null;
      if (inputType === "deleteCompositionText") this.due = { place: view.state.selection.main.head, number: number() };
      else if (this.clicked) this.goesBack(view, this.clicked);
    });
    contentDOM.addEventListener("beforeinput", (e) => {
      const isBehindTheEnd = e.inputType === "insertText" && this.isItsKey;
      this.isWritten = isBehindTheEnd || e.inputType === "insertFromComposition";
      if (!this.isWritten) return;
      const { due } = this;
      const word = e.data ?? "";
      const isCopy = isBehindTheEnd && word === this.ended && !view.hasFocus;
      this.ended = isBehindTheEnd ? null : word;
      if (isCopy) {
        // The row was left while the word was composed. WebKit has written it then, and this is the input method's own.
        this.isWritten = false;
        return e.preventDefault();
      }
      this.due = null;
      if (waits(word, due !== null) || (due && put(due, word))) {
        this.isWritten = false;
        e.preventDefault();
      } else if (due) this.arrives = due.number;
      if (isBehindTheEnd) comes(word);
    }, true);
  }

  get isDue(): boolean {
    return this.due !== null;
  }

  /** While a word is composed: the cursor is to be here also when the word has come. */
  isClicked(view: EditorView): void {
    const { anchor, head } = view.state.selection.main;
    this.clicked = { anchor, head };
  }
  private goesBack(view: EditorView, selection: { readonly anchor: number; readonly head: number }): void {
    this.clicked = null;
    view.dispatch({ selection, userEvent: "select.pointer" });
  }

  moves(changes: ChangeSet): void {
    // the word may come right where he clicked: he is behind it then
    this.clicked &&= { anchor: withItsRow(changes, this.clicked.anchor, null, 1), head: withItsRow(changes, this.clicked.head, null, 1) };
    if (this.due && this.due.place !== null) this.due = { ...this.due, place: withItsRow(changes, this.due.place, MapMode.TrackDel) };
  }
}
