// What keys wait for in a column: what was asked of the core or the clipboard, the pages that are on their way, and a wish that has to be
// answered (W6). And whether he was told so. What has waited, and when its turn is, `Glass` and `Window` know.
import { afterPaint } from "../glass";
import { type Later, wordsIn } from "../later";
import { SOON } from "../window";
import type { OnItsWay } from "./visit";

/** The column whose keys these are. */
export interface Keys {
  /** The pages it is to show, if they are on their way. */
  arriving(): OnItsWay | null;
  /** Does a wish have to be answered before one sees where the cursor is? */
  answer(): boolean;
  /** Is there any that waits? */
  isAny(): boolean;
  /** The turn of what is done now. */
  turn(): number;
  /** Something has come or is asked for: they may go, or must not. */
  changed(): void;
  comes(what: Later, turn: number): void;
  /** These words have no place any more. */
  homeless(words: string): void;
  /** To be told to him; null: no longer. */
  tell(on: OnItsWay | null): void;
}

/** Something is under way; what comes of it is done in the column that has its place by then. null: it has none any more. */
interface Busy {
  readonly on: OnItsWay;
  at: Waits | null;
}

export class Waits {
  private readonly keys: Keys;
  /** What is under way that goes to the cursor or takes from it. */
  private readonly busy = new Set<Busy>();
  /** Since when keys have waited without a break. */
  private since: number | null = null;
  private timer = 0;
  /** He was told that they do, and for what. */
  private isTold = false;
  /** Since when that stands on the screen. */
  private toldAt = Infinity;

  constructor(keys: Keys) {
    this.keys = keys;
  }

  /** What they wait for; the first of it. */
  get on(): OnItsWay | null {
    const [busy] = this.busy;
    return busy?.on ?? this.keys.arriving() ?? (this.keys.answer() ? "answer" : null);
  }
  get isBusy(): boolean {
    return this.busy.size > 0;
  }
  /** A block that is asked for leads elsewhere itself, and takes the keys behind it along. */
  get isLed(): boolean {
    return [...this.busy].some((b) => b.on === "block");
  }

  /** What comes of it is done before the keys that have waited for it, and where they go. `isOver`: he waits for it no longer, so it
   *  is to change nothing. */
  async until(on: OnItsWay, does: (isOver: () => boolean) => Promise<Later | null | void>): Promise<void> {
    const mine: Busy = { on, at: this };
    const turn = this.keys.turn();
    const isOver = (): boolean => mine.at !== null && !mine.at.busy.has(mine);
    this.busy.add(mine);
    this.keys.changed();
    try {
      const come = await does(isOver);
      if (!come || isOver()) return;
      if (mine.at) mine.at.keys.comes(come, turn);
      else if (wordsIn(come)) this.keys.homeless(wordsIn(come));
    } finally {
      mine.at?.busy.delete(mine);
      mine.at?.keys.changed();
    }
  }
  /** What is under way is for that column now; null: for none. */
  goTo(other: Waits | null): void {
    for (const one of this.busy) {
      one.at = other;
      other?.busy.add(one);
    }
    this.busy.clear();
  }
  /** Nobody waits for what is under way any longer, and it changes nothing when it comes. */
  givesUp(): void {
    this.busy.clear();
  }

  // --- told to him

  begins(): void {
    if (this.since !== null) return;
    this.since = performance.now();
    this.timer = window.setTimeout(() => this.tells(), SOON);
  }
  /** Only if something waits: a page that takes long is no news by itself. */
  tells(): void {
    const { on } = this;
    if (this.isTold || !on || !this.keys.isAny() || this.since === null || performance.now() < this.since + SOON - 1) return;
    this.isTold = true;
    this.keys.tell(on);
    afterPaint(() => this.isTold && (this.toldAt = Math.min(this.toldAt, performance.now())));
  }
  /** At this time he could read it. */
  wasToldBy(time: number): boolean {
    return time >= this.toldAt;
  }
  ends(): void {
    clearTimeout(this.timer);
    this.since = null;
    if (this.isTold) this.keys.tell(null);
    [this.isTold, this.toldAt] = [false, Infinity];
  }
}
