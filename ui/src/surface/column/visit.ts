// What is on its way for what a column is to show, and what is still to be done when it comes. Each `show` makes a new one, and nothing of
// the one before is left. What outlives the coming, as questions asked from the view, hangs on `Column.signal`.
import type { BlockId, Letters, PageName, Stamped, Where, Zoomed } from "../../channel";
import type { Left } from "../fallen";

/** A place to go to on what is shown. */
export interface Goal {
  readonly block: BlockId;
  /** Where in it; null: at its beginning. */
  readonly place: Stamped | null;
  /** These letters in it are selected, if they still stand there. */
  readonly letters?: Letters;
}
/** What a column is to show besides the names of its pages. */
export interface Showing {
  /** Where he was on them before; a row that is not found any more is none. */
  readonly place?: Where | null;
  /** To go there instead. */
  readonly goal?: Goal | null;
  /** Of the page only this block with what is under it. */
  readonly zoomed?: Zoomed | null;
  /** Without it the cursor stays in the column it is in. */
  readonly focus?: boolean;
  /** If nothing else puts the cursor anywhere, it goes to the end of the first page, today. */
  readonly writes?: boolean;
}
export type Names = readonly PageName[] | Promise<readonly PageName[]>;
/** What is on its way when keys wait: a page, by its name, what is copied or pasted, or the answer of the core. */
export type OnItsWay = { readonly page: PageName } | "block" | "clipboard" | "answer";

interface Arriving {
  readonly names: Names;
  readonly showing: Showing;
}

export class Visit {
  /** The pages that are on their way: keys wait for them (W6). null: they are there, or nobody waits for them any more. */
  arriving: Arriving | null;
  /** Their names are known, and the sections that stand in the column are theirs. */
  isNamed = false;
  /** He waits for them no longer: until they come what was there before is drawn as it changes. */
  isSeenBefore = false;
  /** Where to go on them; once they are there, as long as a row of it is to come, with a foot or the answer of a query, and he has done
   *  nothing here. */
  going: Where | null;
  /** The row that was topmost is there already, and stands where he left it. */
  isScrolled = false;
  /** The block to go to there, and where in its text. */
  goal: Goal | null;
  /** On the first of the pages on their way one goes on writing. */
  writes: boolean;
  /** The page of the window before this one has left that to be done here. */
  left: Left | null = null;

  /** null: nothing was asked for yet. */
  constructor(arriving: Arriving | null) {
    this.arriving = arriving;
    const { place = null, goal = null, writes = false } = arriving?.showing ?? {};
    this.going = goal === null ? place : null;
    this.goal = goal;
    this.writes = writes;
  }

  /** What stands in the column is still what was there before. */
  get isBefore(): boolean {
    return this.arriving !== null && !this.isNamed;
  }
  get onItsWay(): OnItsWay | null {
    if (!this.arriving) return null;
    const { names, showing } = this.arriving;
    const page = showing.zoomed?.page ?? (names instanceof Promise ? undefined : names[0]);
    return page === undefined ? "answer" : { page };
  }
  /** What still comes puts no cursor anywhere and moves nothing. */
  stops(): void {
    [this.arriving, this.going, this.goal] = [null, null, null];
  }
}
