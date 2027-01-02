// Where the keys go in a column, and where one looks: kept while the cursor is elsewhere, said so that it can be found again when other
// rows stand there, and found. Whether the keys are to come here at all (`takesKeys`) is the column's to say.
import type { BlockId, Caret, Done, Line, PageId, Seen, Stamped, Where } from "../../channel";
import type { Drawing, Glass, Sees } from "../glass";
import { type KeptPlace, pageOf } from "../later";
import { nameKey } from "../near/near.js";
import { now, type Window } from "../window";
import type { Held } from "./held";
import type { Stand } from "./stand";
import type { Goal, Visit } from "./visit";

/** So many pixels of what stands above a block are seen when one goes to it. */
const ABOVE_GOAL = 60;

/** What is done on the screen of a column. */
export interface Screen {
  /** It is another after a fault in drawing. */
  glass(): Glass;
  draw(drawing: Drawing, sees: Sees): void;
  /** What `near` has done is told to all, and drawn here. */
  did(done: Done, sees: Sees): void;
  /** `near` has the cursor there. */
  caret(to: Caret | null, anchor: number | null): Drawing;
}

type Cursor = Where["cursor"];
type Found = { readonly section: number; readonly block: BlockId };

export class Whereabouts {
  private readonly window: Window;
  private readonly stand: Stand;
  private readonly held: Held;
  private readonly screen: Screen;
  /**
   * Where the cursor was here when it went to another column, or would have stood if the keys had come here, as `near` knows it: whatever
   * is written there meanwhile, there goes the next key. For a column that begins as another was, where it was there.
   */
  private there: KeptPlace | null = null;
  /** The same by its words, for when `near` has it no more, or has not had it yet. */
  private line: Cursor = null;
  /** From there he went by Escape, which leaves no cursor: only one who goes into a split by a key is to have it again. */
  private escaped: Stamped | null = null;

  constructor(window: Window, stand: Stand, held: Held, screen: Screen) {
    this.window = window;
    this.stand = stand;
    this.held = held;
    this.screen = screen;
  }

  // --- the place that is kept

  get kept(): KeptPlace | null {
    return this.there;
  }
  private keep(there: KeptPlace | null, line: Cursor = null): void {
    [this.there, this.line, this.escaped] = [there, line, null];
  }
  forgets(): void {
    this.keep(null);
  }
  /** The cursor or the selection is there. */
  get now(): KeptPlace | null {
    const { section, blocks } = this.screen.glass().target;
    const page = section === null ? undefined : this.window.pageOf(section)?.page;
    return this.cursor ?? (page === undefined ? null : { section: section!, page, blocks });
  }
  /** Where the cursor is, with what is selected at it. */
  get cursor(): Stamped | null {
    const { caret, anchor } = this.screen.glass().target;
    return caret && this.window.near.stamped(caret, anchor);
  }
  /** What waits here is for where he is now, if he is anywhere. */
  keepsNow(): void {
    if (this.now) this.there = this.now;
  }
  /** The cursor is about to leave. */
  leaves(): void {
    this.keep(this.now, this.lineAt(this.screen.glass().target.caret));
  }
  /** It has gone from here already; null: no cursor was here, but blocks were selected. `owes`: something waits for the place that was kept. */
  left(caret: Caret | null, owes: boolean): void {
    this.keep(caret ? this.window.near.stamped(caret, null) : owes ? this.there : null, this.lineAt(caret));
  }
  escapes(at: Caret): void {
    this.forgets();
    this.escaped = this.window.near.stamped(at, null);
  }
  /** Something waits for this place, or is to go on there. */
  takes(place: KeptPlace | null): void {
    this.keep(place);
  }
  /** What waits for it goes elsewhere with it. */
  givesAway(): KeptPlace | null {
    const place = this.now ?? this.there;
    this.there = null;
    return place;
  }

  /** The cursor stands there again. */
  returns(sees: Sees): void {
    this.putBack(this.line, sees);
  }
  /** For who goes on by the keys after Escape. */
  returnsFromEscape(): void {
    if (this.escaped) this.goTo(this.escaped, "cursorIfMoved");
  }
  private putBack(line: Cursor, sees: Sees): void {
    if (this.there && this.goTo(this.there, sees)) return;
    const found = line && (this.find(line[0]) ?? this.inFold(line[0]));
    if (found) this.screen.draw(this.screen.caret({ section: found.section, block: found.block, at: line[1] }, null), sees);
  }

  /** The cursor or the selection goes there, wherever that is by now. False: it is nowhere any more. `inTurn`: he named it while
   *  what he had done before still waited. */
  goTo(to: KeptPlace, sees: Sees, into?: number, inTurn = false): boolean {
    const glass = this.screen.glass();
    const section = into ?? (this.stand.has(to.section) ? to.section : (this.stand.showing(pageOf(to)) ?? this.stand.roots[0]?.section));
    if (section === undefined) return false;
    if ("blocks" in to) {
      this.screen.draw({ ...this.screen.caret(null, null), selected: { section, blocks: to.blocks } }, sees);
      return glass.target.section !== null;
    }
    const done = this.window.near.go_to(section, to, inTurn, now());
    if (done) this.screen.did(done, sees);
    return done !== null;
  }
  /** The same by a number, for when nobody could say which letter it is. */
  goToNumber({ block, at }: Omit<Caret, "section">, page: PageId, anchor: number | null): boolean {
    const glass = this.screen.glass();
    const section = this.stand.showing(page);
    const length = section === undefined ? 0 : glass.textOf({ section, block, at }).length;
    if (section === undefined || !glass.has(section, block)) return false;
    this.screen.draw(this.screen.caret({ section, block, at: Math.min(at, length) }, anchor && Math.min(anchor, length)), "cursorIfMoved");
    return true;
  }

  // --- said by its words, and found again

  /** What one sees here, to be given to `show` again. */
  get seen(): Where | null {
    const glass = this.screen.glass();
    const first = glass.top();
    const top = first && this.lineOf(first.section, first.block);
    if (!top) return null;
    const kept = this.there && "spot" in this.there ? this.window.near.place_of(this.there) : null;
    return { top, above: first.above, cursor: glass.target.section === null ? (this.lineAt(kept) ?? this.line) : this.lineAt(glass.target.caret) };
  }
  private lineAt(caret: Caret | null): Cursor {
    const line = caret && this.lineOf(caret.section, caret.block);
    return line && [line, caret.at];
  }
  private lineOf(section: number, block: BlockId): Line | null {
    const within = this.window.within(section);
    const given = this.stand.rootAround(section);
    const [page, from] = [given, within].map((s) => this.window.pageOf(s)?.name);
    const row = this.held.has(within)
      ? this.window.rows(within).findIndex((r) => r.block === block && r.section === section)
      : this.screen.glass().rowInSection(section, block);
    const seen = this.window.near.seen(section, [block]).find((s) => s.block === block);
    return page !== undefined && from !== undefined && seen ? { page, from: within === given ? null : from, row, print: seen.print } : null;
  }

  /** The row with these words: where it was, or the only one that has them now. */
  private find(line: Line): Found | null {
    const section = this.stand.rootOf(line.page)?.section;
    if (section === undefined) return null;
    if (line.from === null) return this.findIn(section, line);
    const key = nameKey(line.from);
    const parts = this.stand.inFoot(section).filter((s) => nameKey(this.window.pageOf(s)?.name ?? line.page) === key);
    return parts.reduce<Found | null>((found, s) => found ?? this.findIn(s, line), null);
  }
  private findIn(section: number, line: Line): Found | null {
    const rows = this.window.rows(section);
    const seen = [...new Set(rows.map((r) => r.section))].map((s): [number, Seen[]] => [s, this.window.near.seen(s, rows.filter((r) => r.section === s).map((r) => r.block))]);
    const prints = new Map(seen.flatMap(([s, all]) => all.map(({ block, print }) => [`${s} ${block}`, print])));
    const fits = rows.filter((r) => prints.get(`${r.section} ${r.block}`) === line.print);
    const there = rows[line.row];
    return there && fits.includes(there) ? there : fits.length === 1 ? fits[0]! : null;
  }
  /** The only block with these words that a closed fold hides: the cursor goes into it, which opens the folds over it here. */
  private inFold(line: Line): Found | null {
    const section = this.stand.rootOf(line.page)?.section;
    if (section === undefined) return null;
    const drawn = this.window.rows(section).filter((r) => r.section === section).map((r) => r.block);
    const fit = this.window.near.seen(section, drawn).filter((s) => s.print === line.print);
    if (fit.length !== 1) return null;
    const { block } = fit[0]!;
    this.screen.did(this.window.near.enter(section, block, now()), "cursor");
    return { section, block };
  }

  // --- to where a visit leads

  /** The pages are there. What of it comes later: `seek`. */
  arrives(visit: Visit, takesKeys: boolean): void {
    const { going } = visit;
    if (!going) return;
    if (!takesKeys) this.line = going.cursor;
    else if (going.cursor) this.putBack(going.cursor, "cursorIfMoved");
    this.scrollBack(visit);
    this.isOver(visit, takesKeys);
  }
  /** More has come: is what he looked at or wrote in there now? */
  seek(visit: Visit, takesKeys: boolean): void {
    const { going } = visit;
    if (visit.arriving || !going) return;
    if (this.isCursorToCome(going, takesKeys)) this.putBack(going.cursor, "cursorIfMoved");
    const row = visit.isScrolled ? null : this.find(going.top);
    if (row) this.screen.glass().scrollTo(row.section, row.block, going.above);
    visit.isScrolled ||= row !== null;
    this.isOver(visit, takesKeys);
  }
  /** To the row that was topmost; as long as that is not to be found, to what stands where it stood on its page. */
  scrollBack(visit: Visit): void {
    if (!visit.going || visit.isScrolled) return;
    const { top, above } = visit.going;
    const glass = this.screen.glass();
    const row = this.find(top);
    const rows = this.window.rows(this.stand.rootOf(top.page)?.section ?? -1);
    const instead = rows[top.from === null ? Math.min(top.row, rows.length - 1) : rows.length - 1];
    if (row) glass.scrollTo(row.section, row.block, above);
    else if (instead) glass.scrollTo(instead.section, instead.block, 0);
    visit.isScrolled = row !== null;
  }
  private isOver(visit: Visit, takesKeys: boolean): void {
    if (visit.going && visit.isScrolled && !this.isCursorToCome(visit.going, takesKeys)) visit.going = null;
  }
  private isCursorToCome({ cursor }: Where, takesKeys: boolean): boolean {
    return takesKeys && cursor !== null && this.screen.glass().target.section === null;
  }

  /**
   * The block is brought to the eye. If the keys are to go to this column, the cursor goes there, which opens the folds over
   * it here (`enter`), and a query is selected; else one sees the fold it is in.
   */
  bring(section: number, { block, place, letters }: Goal, takesKeys: boolean): void {
    const { near } = this.window;
    const { screen } = this;
    if (takesKeys) screen.did((place && near.go_to(section, place, false, now())) ?? near.enter(section, block, now()), "cursor");
    const stands = takesKeys && letters ? near.stands(section, letters) : null;
    if (stands) screen.draw(screen.caret({ ...stands[0], at: stands[1] }, stands[0].at), "cursor");
    const row = near.row_for(section, block);
    // in the place of the words of a query stands its answer, as long as nobody writes in them
    const isAnswer = near.queries(section).some((q) => q.is_all && q.section === section && q.block === row);
    const selects = takesKeys && place === null && isAnswer;
    if (selects) screen.draw({ ...screen.caret(null, null), selected: { section, blocks: [block] } }, "cursor");
    if (row !== null) screen.glass().scrollTo(section, row, -ABOVE_GOAL, selects ? "selected" : "shines");
  }
}
