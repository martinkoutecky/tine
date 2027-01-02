// The keyboard composes a word: the row belongs to it, from the first sign of it until something else happens after the last
// (W4). What waits for the row is drawn then, not when the keyboard says that it is over: it may still go on.
import type { EditorView } from "@codemirror/view";
import { hearsOwn } from "./input";
import type { Group } from "./layout";

/** So long after the keyboard has said that it is over, what waits is drawn, if nothing else happens before. Never for a pause alone: who looks
 *  through the candidates is still composing. */
const PAUSE = 1_000;

export class Composing {
  /** The row that is left alone. */
  row: Group | null = null;
  /** Of the composition; letters with one number are one step for Undo (T10). */
  number: number | null = null;
  /** What was composed last; empty if it was given up. */
  word = "";
  /** A full-width bracket has come since the row is left alone, by itself or in a word: two of them are to become plain ones. */
  hasWide = false;
  /** The word was begun where no cursor is, and has not come yet: some keyboards bring it only with a second end. */
  isHomeless = false;
  private count = 0;
  private timer = 0;
  private readonly waiting: (() => void)[] = [];
  private readonly enders: (() => void)[] = [];
  private readonly begins: (isRowKnown: boolean) => Group | null;
  private readonly settle: () => void;
  private readonly homeless: (word: string) => void;

  /**
   * `begins`: a composition begins; answers with the row, unless one is left alone already. `settle`: it is over, and what waits is to be drawn. `homeless`:
   * this word was composed where no cursor is.
   */
  constructor(view: EditorView, begins: (isRowKnown: boolean) => Group | null, settle: () => void, homeless: (word: string) => void) {
    this.begins = begins;
    this.settle = settle;
    this.homeless = homeless;
    // Android tells it to another object than the page's element
    const { editContext } = view.contentDOM as HTMLElement & { editContext?: EventTarget | null };
    hearsOwn(view, "compositionstart", () => this.start());
    hearsOwn(view, "compositionend", (e) => this.end(e.data));
    editContext?.addEventListener("compositionstart", () => this.start());
    editContext?.addEventListener("compositionend", (e) => this.end((e as CompositionEvent).data));
  }

  get isOn(): boolean {
    return this.number !== null;
  }

  /** For letters that come all at once, and so are one step too. */
  another(): number {
    return ++this.count;
  }

  private start(): void {
    clearTimeout(this.timer);
    this.number = this.another();
    this.word = "";
    const row = this.begins(this.row !== null);
    this.row ??= row;
    this.isHomeless = !this.row;
  }

  /** The word itself: with the end, or behind it. */
  private comes(word: string): void {
    if (this.isHomeless && word) {
      this.isHomeless = false;
      this.homeless(word);
    }
    if (/[【（]/.test(word)) this.hasWide = true;
    this.word ||= word; // some keyboards end it twice
  }

  /** Where no cursor is, WebKitGTK 2.54 tells no end, only the word. */
  end(word: string): void {
    this.comes(word);
    if (!this.isOn) return;
    this.number = null;
    for (const come of this.enders.splice(0)) come();
    this.timer = window.setTimeout(this.settle, PAUSE);
  }

  /** Comes when the keyboard has said that it is over. */
  ended(): Promise<void> {
    return this.isOn ? new Promise((come) => this.enders.push(come)) : Promise.resolve();
  }
  /** Comes when no row is left alone. */
  released(): Promise<void> {
    return this.row || this.isOn ? new Promise((come) => this.waiting.push(come)) : Promise.resolve();
  }

  /** The row is the page's again. */
  release(): void {
    clearTimeout(this.timer);
    this.number = this.row = null;
    this.hasWide = false;
    for (const come of this.enders.splice(0)) come();
    for (const come of this.waiting.splice(0)) come();
  }
}
