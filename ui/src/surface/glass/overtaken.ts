// With ibus and fcitx5 a key that the input method refuses can reach the page late: under GTK 3 it is put back behind whatever
// has come meanwhile. A letter pressed after it has then begun a word already, and WebKit would write the key over that. So it
// is kept until the word stands in the row, and goes before it (W6).
// Which was first? A key that the input method refuses comes with the time of its press, but one that it takes with that of
// the answer, which may be much later. So a refused key with a later time than the word's first letter was pressed later. One
// with an earlier time was pressed before the word only if that is still being composed: else it has ended the word itself.
import type { ChangeSet } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { readPending } from "./input";
import { withItsRow } from "./layout";

/** A word, and what was pressed before it was begun. */
export interface Late {
  readonly keys: readonly KeyboardEvent[];
  /** Where the word was begun, in the document. */
  readonly place: number;
  /** The composition that it is of. */
  readonly number: number | null;
}

export class Overtaken {
  private keys: KeyboardEvent[] = [];
  private place = 0;
  private number: number | null = null;
  /** When the input method answered to the last key that began a word, or perhaps does. */
  private answered = 0;
  private began = 0;
  private readonly isOver: () => boolean;
  private readonly play: (late: Late) => void;

  /** `isOver`: no word is being composed, or is still to come. */
  constructor(view: EditorView, number: () => number | null, isOver: () => boolean, play: (late: Late) => void) {
    this.isOver = isOver;
    this.play = play;
    view.contentDOM.addEventListener("compositionstart", () => {
      readPending(view); // the word before may stand in the page only
      this.place = view.state.selection.main.from;
      this.number = number();
      this.began = this.answered;
    });
    for (const type of ["compositionend", "input"]) view.contentDOM.addEventListener(type, () => this.look());
  }

  /** True: it was overtaken, and is kept. */
  takes(e: KeyboardEvent): boolean {
    if (e.keyCode === 229) {
      if (!e.isComposing) this.answered = e.timeStamp;
      return false;
    }
    if (e.timeStamp > this.began || (this.isOver() && !this.keys.length)) return false;
    this.keys.push(e);
    this.look();
    return true;
  }

  look(): void {
    if (!this.keys.length || !this.isOver()) return;
    this.play({ keys: this.keys.splice(0), place: this.place, number: this.number });
  }

  moves(changes: ChangeSet): void {
    this.place = withItsRow(changes, this.place);
  }
}
