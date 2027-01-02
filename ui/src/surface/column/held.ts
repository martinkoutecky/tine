// Which sections of a column have rows that are not drawn yet: days below one that is still being read, and all that changed while nobody
// saw the column. What is drawn of such a section next brings it whole, so nothing is ever put into old rows.
import type { Rows } from "../../channel";
import type { Window } from "../window";
import type { Stand } from "./stand";

/** So long, in ms, the days below wait for today. */
const FIRST_PAGE = 2000;

export class Held {
  private readonly window: Window;
  private readonly stand: Stand;
  private readonly draws: () => void;
  /** Days that have come and have no rows on the screen: these come above what one reads. */
  private readonly fresh = new Set<number>();
  /** Until when those wait for the page above them that was asked for first: null, nothing has had to wait yet. */
  private firstBy: number | null = null;
  private readonly behind = new Set<number>();

  /** `draws`: what waited no longer does, and `take` is to be asked. */
  constructor(window: Window, stand: Stand, draws: () => void) {
    this.window = window;
    this.stand = stand;
    this.draws = draws;
  }

  /** Something else is shown: no day waits for another. */
  forgets(): void {
    this.fresh.clear();
    this.firstBy = null;
  }
  /** These days are new. */
  comes(sections: readonly number[]): void {
    for (const section of sections) this.fresh.add(section);
  }
  get hasFresh(): boolean {
    return this.fresh.size > 0;
  }
  isFresh(rows: readonly Rows[]): boolean {
    return rows.some((r) => this.fresh.has(r.section));
  }
  drawn(rows: readonly Rows[]): void {
    for (const { section } of rows) this.fresh.delete(section);
  }

  /** What is on the screen of this one is not what it has by now. */
  has(section: number): boolean {
    return this.behind.has(section);
  }
  get isEmpty(): boolean {
    return !this.behind.size;
  }
  /** These are to be drawn whole when they are drawn next. */
  holds(sections: readonly number[]): void {
    for (const section of sections) this.behind.add(section);
  }
  /** What of these changes can be drawn now, and which sections whole. */
  take(rows: readonly Rows[]): { readonly whole: readonly number[]; readonly changed: readonly Rows[] } {
    const mine = new Set(this.stand.all);
    for (const { section } of rows) if (mine.has(section) && this.waits(section)) this.behind.add(section);
    const ready = [...this.behind].filter((section) => !this.waits(section));
    const changed = rows.filter((r) => mine.has(r.section) && !this.behind.has(r.section));
    for (const section of ready) this.behind.delete(section);
    return { whole: ready.filter((section) => mine.has(section)), changed };
  }

  /**
   * A day that is read before today waits for it, or the journal would open at some day of the past and jump. But not for
   * long: a file may not answer.
   */
  private waits(section: number): boolean {
    const [first] = this.stand.roots;
    if (!first || first.section === section || !this.fresh.has(section) || this.window.pageOf(first.section)?.waiting === false) return false;
    if (this.firstBy === null) {
      const by = (this.firstBy = performance.now() + FIRST_PAGE);
      setTimeout(() => this.firstBy === by && this.draws(), FIRST_PAGE + 1);
    }
    return performance.now() < this.firstBy;
  }
}
