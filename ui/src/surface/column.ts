// A column of pages: what `glass` says the hand did becomes a wish, and what `near` says is shown is drawn. Here stands what touches all of
// it: the course of a visit (`show`, `arrived`, `leaves`, `close`), whose turn it is, what is typed, and the drawing with its repair. Each
// other question has its owner in `column/`:
//   what stands in a row  in-row    | which sections stand here   stand  | which rows are not drawn yet  held
//   what stands over them heads     | what the shell was told     told   | what is typed for a menu      begun
//   where the keys were   where     | what is on its way          visit  | what keys wait for            waits
//   what a command means  aims      | folding                     folds  | what a press does             mouse
//   clipboard and files   transfer  | the words beside a text     says
//   into a box and out    edges
import type { Begun, BlockId, Caret, Chosen, Day, Done, Expects, Holding, InItsPlace, Incoming, LookChange, PageId, PageName, QueryRow, Rows, Shown, Stamped, What, Where } from "../channel";
import { alone } from "../channel";
import { say } from "../speech";
import type { Act, Aim } from "./act";
import { InRow } from "./column/in-row";
import { Aims } from "./column/aims";
import { Beginning } from "./column/begun";
import type { Doing } from "./column/doing";
import { Edges } from "./column/edges";
import { Folds } from "./column/folds";
import { type Head, Heads } from "./column/heads";
import { Held } from "./column/held";
import { Mouse } from "./column/mouse";
import { SAYS } from "./column/says";
import { type GivenDay, keyOf, type Part, Stand, type StandsThere, type Under } from "./column/stand";
import { type Goal, type Names, type OnItsWay, type Showing, Visit } from "./column/visit";
import { Told, type ToldThere } from "./column/told";
import { Transfer } from "./column/transfer";
import { Waits } from "./column/waits";
import { type Screen, Whereabouts } from "./column/where";
import { type Ground, landed } from "./dragging";
import { Fallen, type Fault, type Left } from "./fallen";
import { type Later, pageIn, pageOf, type Reference } from "./later";
import { afterPaint, type Bar, difference, fallenTurn, Glass, isAsideKey, type DrawBox, type DrawSlot, type Drawing, type FoundPart, type Habits, type Hands, type InBlock, type Kin, type Landing, type Point, pressedAt, type RowOf, type Says, type Section, type Sees, type StandsFor, type Turn, type WaitingKey, type AtRest, wordsOf } from "./glass";
import { inOne, NOTHING, now, type Window } from "./window";

/** Something has gone wrong in drawing the column that stands in this element (W17). */
const FAULT = "fault";
/** `isRepaired`: it was drawn again, and stands on the screen. */
const tellFailure = (isRepaired: boolean): void => void document.dispatchEvent(new CustomEvent("drawing-failed", { detail: { isRepaired } }));

export class Column implements Hands, Ground {
  private readonly window: Window;
  readonly inRow: InRow;
  private readonly stand: Stand;
  /** The same, for who only asks. */
  readonly stands: StandsThere;
  private readonly held: Held;
  private readonly where: Whereabouts;
  private visit = new Visit(null);
  readonly aims: Aims;
  readonly folds: Folds;
  readonly mouse: Mouse;
  readonly transfer: Transfer;
  readonly edges: Edges;
  readonly says: Says = SAYS;
  private glass: Glass;
  private readonly parent: HTMLElement;
  private readonly heads: Heads;
  /** What the shell was told of it. */
  readonly told: ToldThere;
  private readonly tells: Told;
  private readonly begins: Beginning;
  private boxesDue = false;
  /** Something that was sought is marked in it. */
  private hasFound = false;
  private readonly waits: Waits;
  /** Only what was typed for its pages is still to be written there; then it goes (`Window.aside`). */
  readonly isAside: boolean;
  /** It shows one block in a cell of a table or a grid, which takes these keys: true, if one is for it. */
  readonly ofCell: ((name: string) => boolean) | null;
  private life = new AbortController();
  /** A split reuses its column across tabs. Work belongs to the visit that began it. */
  get signal(): AbortSignal {
    return this.life.signal;
  }
  /** Another has the window for itself: nobody sees this one. */
  private isAway = false;
  /** The keys are to go here: a cursor may be put into the pages when they come. */
  private takes = true;
  /** The row that was written in when `near` had fallen, as it was before and as it is now. */
  private unsent: { readonly row: Caret; readonly had: string; readonly now: string; readonly turn: Turn } | null = null;
  private isDrawing = false;
  /** It is to be drawn anew in a moment. */
  private hasFailed = false;
  /** It was, and has not been on the screen since. */
  private isNew = false;
  /** That failed too: this stands in its place. */
  private undrawn: HTMLElement | null = null;

  constructor(parent: HTMLElement, window: Window, isAside = false, ofCell: Column["ofCell"] = null, head: Head | null = null) {
    this.window = window;
    this.inRow = new InRow(window);
    this.stands = this.stand = new Stand(window);
    const screen: Screen = {
      glass: () => this.glass,
      draw: (drawing, sees) => this.draw(drawing, sees),
      did: (done, sees) => this.draw(this.part(this.window.did(done, this)), sees),
      caret: (to, anchor) => this.caret(to, anchor),
    };
    this.waits = new Waits({
      arriving: () => this.visit.onItsWay,
      answer: () => this.window.waits,
      isAny: () => this.glass.hasWaiting,
      turn: () => this.glass.turn(),
      changed: () => this.keysWait(),
      comes: (what, turn) => this.glass.comes(what, turn),
      homeless: (words) => this.homeless(words),
      tell: (on) => window.around.waitsFor(this, on, () => on && this.endsWait()),
    });
    this.held = new Held(window, this.stand, () => this.signal.aborted || this.window.isGone || this.seesBehind());
    this.isAside = isAside;
    this.where = new Whereabouts(window, this.stand, this.held, screen);
    this.ofCell = ofCell;
    const glass = (): Glass => this.glass;
    const does: Doing = {
      wish: (what, section, row) => this.wish(what, section, row),
      wishes: (what, section, sees) => this.wishes(what, section, sees),
      act: (act, aim) => this.act(act, aim),
      inItsTurn: (one) => this.inItsTurn(one),
    };
    this.aims = new Aims(window, this.stand, this.inRow, this.where, glass, () => this.pageSeen());
    this.folds = new Folds(window, this.stand, this.aims, glass, does);
    this.mouse = new Mouse(window, this.inRow, this.aims, this.folds, this, glass, does);
    this.transfer = new Transfer(window, this.stand, this.inRow, this.aims, this.waits, this, isAside, glass, does);
    this.heads = new Heads(window, this.stand, this.held, this, ofCell !== null, head, () => this.visit, (heads, isNew) => this.showHeads(heads, isNew));
    this.told = this.tells = new Told(window, this.stand, this, glass);
    this.edges = new Edges(window, this.stand, this.where, glass, () => this.takesKeys());
    this.begins = new Beginning(window, this, glass);
    this.parent = parent;
    this.glass = new Glass(parent, this);
    const goes = (e: Event): void => {
      if (!this.visit.arriving && !(e instanceof KeyboardEvent && isAsideKey(e))) this.visit.going = null;
    };
    for (const type of ["wheel", "pointerdown", "keydown"]) parent.addEventListener(type, goes, { capture: true, passive: true });
    parent.addEventListener(FAULT, () => void this.repairs());
    parent.addEventListener("focusin", () => this.glass.hasFocus && this.takesKeys());
  }

  /**
   * Shows these pages one under the other instead of what was there. Keys wait from now on, also for names that are still
   * asked for.
   */
  async show(names: Names, showing: Showing = {}): Promise<void> {
    const { zoomed = null, focus = true } = showing;
    if (this.signal.aborted) return;
    this.life.abort();
    this.life = new AbortController();
    const { signal } = this;
    this.undrawn?.remove();
    this.undrawn = null;
    const word = this.glass.rest();
    if (word) await word; // else keys that come in this very task wait already
    if (signal.aborted) return; // something else is to be shown by now
    this.leaves();
    this.visit = new Visit({ names, showing });
    this.keysWait();
    this.window.givesBack();
    this.takes = focus || this.isAside;
    this.where.forgets();
    if (focus) this.takesKeys();
    if (focus) this.glass.focus(); // now, not when the pages are there: the user may be in a box by then
    if (this.glass.target.section !== null) { // else it is in another column, and stays there
      this.caret(null, null);
      this.draws(() => this.glass.leaves());
    }
    this.stand.release();
    this.window.waitsNow();
    this.held.forgets();
    this.tells.forgets();
    this.window.follow();
    const asked = await names;
    const pages = await Promise.all(asked.map((name) => this.window.page(name, this.window.signal)));
    if (signal.aborted) return;
    this.stand.shows(pages.map((page, i) => ({ page, asked: asked[i]! })), zoomed);
    this.held.forgets();
    this.visit.isNamed = true;
    this.drawHeads();
    this.present();
    this.seeWhetherLost();
    if (!pages.length) {
      // a view stands here, and nothing will come for which a key could wait
      this.visit.arriving = null;
      this.tells.isEarly = false;
      this.keysWait();
    }
    this.window.follow();
  }

  /** How a section looks at rest; nothing of it stands here. */
  atRest(into: HTMLElement, section: number): AtRest {
    return this.glass.atRest(into, section);
  }

  /**
   * This block in a cell: its words and nothing else, or with all that is under it. At once, if the page is there. `isMeant`: he goes there,
   * and the cursor stands behind its words.
   */
  showCell(name: PageName, page: PageId, block: BlockId, { isWords, isMeant }: { readonly isWords: boolean; readonly isMeant: boolean }): void {
    this.isWords = isWords;
    this.visit = new Visit({ names: [name], showing: {} });
    this.keysWait();
    if (isMeant) this.takesKeys(), this.glass.focus();
    else this.keysGoElsewhere();
    this.stand.showsOne(name, page, block, isWords);
    this.visit.isNamed = true;
    this.drawHeads();
    this.present();
    this.window.follow();
  }
  /** Only the words of its block are there: nothing comes before or behind them. */
  isWords = false;
  /** What is typed next stands instead of what there is. */
  replaces(text: string): void {
    this.presses([{ overAll: true }, text]);
  }
  /** Keys that wait here and are for another place. */
  waiting(): readonly WaitingKey[] {
    return this.glass.takeWaiting().map(({ what }) => what);
  }

  /**
   * The column shows these days now, all of them, instead of those before. A day that stays is as it was, with its foot; one
   * that goes stays while the cursor or a selection is in it (W5). What is on the screen stands still, also at the very top.
   */
  async days(days: readonly GivenDay[]): Promise<void> {
    const { signal } = this;
    const known = this.stand.wantsDays(days);
    const pages = await Promise.all(days.map(({ name }, i) => known[i] ?? this.window.page(name, this.window.signal)));
    if (signal.aborted || this.window.isGone) return;
    const fresh = this.stand.days(days, pages, this.glass.target.section);
    if (!fresh) return;
    this.held.comes(fresh);
    this.drawHeads();
    const rows = this.drawable(this.whole(fresh));
    if (rows.length) this.fromElsewhere(this.glass.asItIs(rows));
    this.tidies();
    this.window.follow();
  }

  /** What stood only for the cursor goes when that is elsewhere. */
  private tidies(): void {
    if (this.window.isGone) return;
    this.stand.tidy(this.glass.target, (under) => this.isThere(under));
    this.drawFeet();
    const days = this.stand.daysAgain(this.glass.target.section);
    if (days) void this.days(days);
  }

  /** What stands on the screen does not move; at the very top only while the pages that were asked for first come in. */
  private fromElsewhere(drawing: Drawing, seesTop = false): void {
    const { rows, caret, selected } = drawing;
    // most of what is heard concerns other columns, and CodeMirror measures anew whenever it is asked for letters
    if (rows.length || caret || selected || this.glass.target.section !== null) this.draw(drawing, "cursorIfMoved", this.held.isFresh(rows), seesTop);
    this.drawHeads(); // a new page's title comes with its rows, and is as new as they are
    this.held.drawn(rows);
  }

  /**
   * What stands under a section or a row, all of it; to be told anew whenever it changes. The rows on the screen stand still
   * meanwhile, and a part with the cursor or a selection in it stays, and where it is, until that has gone elsewhere. What stands under a row
   * goes when that is no more, or lies in a fold. `instead`: for that of the row's text the first box stands, as long as
   * nobody writes there.
   */
  foot(under: Under, wanted: readonly Part[], instead: StandsFor = null): void {
    if (this.window.isGone || this.visit.isBefore || !this.isThere(under)) return;
    this.stand.puts(under, wanted, instead, this.glass.target);
    if (!this.window.isTogether) this.drawFeet();
  }

  /** What `foot` has put there and is not drawn yet. */
  drawFeet(): void {
    const due = this.window.isGone ? null : this.stand.takeDue();
    if (!due) return;
    this.drawHeads();
    if (due.changed.length) this.look(due.changed.reduce(inOne));
    const rows = this.whole(due.fresh.filter((section) => this.stand.has(section)));
    if (rows.length) this.draw(this.glass.asItIs(rows), "stays");
    this.where.seek(this.visit, this.takes);
    this.window.follow();
  }
  private isThere(under: Under): boolean {
    return typeof under === "number" ? this.stand.roots.some((s) => s.section === under) : this.stand.has(under.section) && this.glass.has(under.section, under.block);
  }

  /** Brings the box of this part to the eye. Null: it is not there. */
  toPart(under: Under, key: string): Promise<HTMLElement | null> {
    return this.glass.toBox(`${keyOf(under)} ${key}`);
  }

  /** Opens so many levels of everything in this foot, or of `only` these parts, whatever was folded there; null: as the pages have it. */
  unfoldFeet(under: Under, levels: number | null, only: (key: string) => boolean = () => true): void {
    for (const { section, part } of this.stand.foot(under)) if (section !== null && only(part.key)) this.look(this.window.near.open_levels(section, levels));
  }

  // --- find on the page

  /** From where on is sought: what is selected, the cursor, or the first row on the screen. */
  beginning(): Caret | null {
    const { caret, part, section, blocks } = this.glass.target;
    const [block] = blocks;
    const top = this.glass.top();
    return part?.from ?? caret ?? (section !== null && block !== undefined ? { section, block, at: 0 } : top && { section: top.section, block: top.block, at: 0 });
  }
  get isSeen(): boolean {
    return this.glass.isSeen;
  }
  /** Rows of other pages stand under one of its pages. */
  get hasLists(): boolean {
    return [...this.stand.allFeet].some(({ under, parts }) => typeof under === "number" && parts.some((p) => p.section !== null));
  }
  /** Only those that stand in this column; `match`: the one of now is brought to the eye. */
  markFound(parts: readonly FoundPart[], sees: "match" | "stays"): void {
    const all = new Set(this.stand.all);
    const mine = parts.filter((p) => all.has(this.window.within(p.section)));
    if (mine.length || this.hasFound) this.glass.mark(mine);
    this.hasFound = mine.length > 0;
    const now = sees === "match" && mine.find((p) => p.now);
    if (now) this.glass.bringPartToEye(now);
  }
  /** He goes on at the cursor, wherever its text is by now (S166). */
  backFromFinding(): void {
    this.glass.bringCursorToEye();
  }

  private look(shown: Shown): void {
    this.draw(this.part(this.window.did({ submit: [], shown }, this)), "stays");
  }

  /** All rows of these that are not on the screen yet; of one without any nothing. */
  private whole(sections: readonly number[]): Rows[] {
    return sections.map((section) => ({ section, at: 0, gone: 0, rows: this.window.rows(section) })).filter((r) => r.rows.length);
  }
  /** What of these changes is drawn now; the rest waits. */
  private drawable(rows: readonly Rows[]): Rows[] {
    if (this.visit.isBefore && !this.visit.isSeenBefore) { // he sees those there for a moment only
      this.held.holds(rows.map((r) => r.section));
      return [];
    }
    const { whole, changed } = this.held.take(rows);
    return [...whole.map((section) => ({ section, at: 0, gone: this.glass.countOf(section), rows: this.window.rows(section) })), ...changed];
  }

  /** A page that another column has too is there already: no news will bring its rows. */
  private present(): void {
    const rows = this.whole(this.stand.roots.map((s) => s.section));
    if (rows.length) this.shown({ ...NOTHING, rows });
  }

  /** Where the user is, to be given to `show` again. */
  place(): Where | null {
    if (this.window.isGone) return null;
    return this.visit.arriving || this.visit.going ? this.visit.going : this.where.seen;
  }
  /** Asked to show the same as this one: the cursor comes where it is there, and nowhere if it is nowhere. */
  asIn(other: Column): void {
    this.visit.writes = other.visit.writes && other.visit.arriving !== null;
    this.where.takes(other.where.now ?? other.where.kept);
  }

  /** The column is no more; what was written in it is sent, and the cursor leaves its block. */
  close(): void {
    this.life.abort();
    this.leaves();
    if (!this.glass.isPlaying) this.offersBack();
    this.waits.ends();
    alone(() => this.glass.tellAll());
    alone(() => this.glass.settle());
    if (this.glass.target.section !== null) this.caret(null, null); // leaving a block is a wish too (P4)
    this.stand.ends();
    alone(() => this.glass.destroy());
    this.window.without(this);
    this.window.givesBack();
  }

  private seesBehind(): void {
    const { caret, anchor } = this.glass.target;
    if (!this.held.isEmpty) this.fromElsewhere(this.part({ rows: [], caret, anchor, selected: null }));
  }

  /** Somebody else changed something, or this window in another column. */
  shown(shown: Shown): void {
    const { behind } = shown;
    const { kept } = this.where;
    // what was typed behind a wish goes where its answer leaves the cursor, though he himself is elsewhere by now
    if (behind && kept && this.isAside && pageOf(kept) === pageOf(behind) && (this.glass.next ?? 0) > this.window.waitsFrom) this.where.takes(behind);
    if (this.rests(shown)) return;
    const { section, caret } = this.glass.target;
    const drawing = this.part(shown);
    const before = shown.undone && !shown.undone.is_late && this.isSeen ? this.glass.inEye() : [];
    this.fromElsewhere(drawing, shown.told.some((t) => typeof t !== "string" && "Carried" in t));
    if (section !== null && this.glass.target.section === null) this.where.left(caret, this.owes);
    const { undone } = shown;
    this.where.seek(this.visit, this.takes);
    if (undone && !this.visit.arriving && this.stand.has(undone.section)) {
      // blocks may be selected here since he was here, and his keys go elsewhere
      if ((drawing.caret ?? drawing.selected) && (section === null || !this.takes) && !this.isAside) this.window.goesOn(this);
      this.showUndone(undone, before);
    }
    this.seeWhetherLost();
    const { visit } = this;
    if (!visit.arriving || !visit.isNamed) return;
    const of = (page: PageName | undefined): number | undefined => page && this.stand.rootOf(page)?.section;
    const first = of(visit.going?.top.page) ?? this.stand.roots[0]?.section;
    // the same page may have come for another column a moment before it is drawn here
    if (first === undefined || !this.glass.countOf(first)) return;
    // the cursor may have been on another page than the one at the top, which comes later; its row is found when that was read
    const left = visit.left?.place && this.stand.showing(pageOf(visit.left.place));
    const cursors = left ?? (this.takes ? of(visit.going?.cursor?.[0].page) : undefined);
    if (cursors === undefined || this.window.pageOf(cursors)?.waiting === false) return this.arrived(first);
    this.where.scrollBack(visit);
  }

  // --- a fault in drawing (W17)

  /** Whatever it is that draws here. A fault of ours in it costs this column a new drawing, and nobody else anything. Not caught here: what CodeMirror
   *  throws when it measures by itself between two frames, as that names no column. */
  draws(does: () => void): void {
    if (this.isDrawing) return does(); // whoever began hears of it
    this.isDrawing = true;
    try {
      does();
    } catch (why) {
      if (why instanceof Fallen) throw why;
      this.fails(why as Fault);
    } finally {
      this.isDrawing = false;
    }
  }
  /**
   * Not repaired at once: CodeMirror, or who draws here, is still at it. Told as an event, as it is no answer to what was being drawn: the repair hands
   * in nothing by itself (17, H3), and only the keys that have waited meanwhile go on after it.
   */
  fails(why: Fault): void {
    if (why instanceof Fallen || this.undrawn) return; // it says so already
    reportError(why);
    if (this.hasFailed) return;
    this.hasFailed = true;
    this.glass.waits(true); // the next of these keys would be told by rows that aren't right
    this.parent.dispatchEvent(new Event(FAULT));
  }
  /** A word that is being composed is never taken out of its row (W4), and only the old editor has it: it comes to its end there. */
  private async repairs(): Promise<void> {
    await this.glass.rest();
    this.hasFailed = false;
    if (!this.signal.aborted && !this.window.isGone) this.drawsAnew();
  }
  private draw(...given: Parameters<Glass["draw"]>): void {
    if (!this.undrawn) this.draws(() => this.glass.draw(...given));
  }
  private showHeads(heads: readonly Section[], atTop: boolean): void {
    if (!this.undrawn) this.draws(() => this.glass.show(heads, atTop));
  }

  /**
   * In a new editor, from what `near` and the column know: nothing of the old one is looked through or repaired. The letters are in `near` since they were
   * typed. What fails again before it has been on
   * the screen would do so for ever: the column says so in its place, until he wants it drawn again or something else is shown here.
   */
  private drawsAnew(): void {
    const old = this.glass;
    const again = this.isNew;
    const { section, blocks } = old.target;
    const top = alone(() => old.top());
    const hadFocus = old.hasFocus;
    const waiting = old.takeWaiting();
    alone(() => old.destroy());
    this.glass = new Glass(this.parent, this);
    this.glass.waits(true);
    this.glass.takesOver(waiting);
    this.heads.forgets();
    this.hasFound = false;
    this.held.holds(this.stand.all);
    this.undrawn?.remove();
    this.undrawn = null;
    if (again) return this.staysUndrawn();
    this.isNew = true;
    const { glass } = this;
    afterPaint(() => {
      if (this.glass !== glass || this.hasFailed) return;
      this.isNew = false;
      tellFailure(true);
    });
    const { caret, anchor } = this.window.cursor;
    const selected = !caret && section !== null && blocks.length ? { section, blocks: [...blocks] } : null;
    this.drawHeads();
    this.draw(this.part({ rows: [], caret, anchor, selected }), "stays");
    if (top) this.draws(() => this.glass.scrollTo(top.section, top.block, top.above));
    if (hadFocus) this.glass.focus();
    this.window.follow(); // what is sought is marked again
  }
  /** What waits for this column is given back to him, or the window could never be closed. */
  private staysUndrawn(): void {
    tellFailure(false);
    const [says, again] = [document.createElement("p"), document.createElement("button")];
    says.className = "drawing-failed";
    says.setAttribute("role", "alert");
    again.type = "button";
    again.textContent = say("trouble.again");
    again.addEventListener("click", () => {
      this.isNew = false;
      this.drawsAnew();
    });
    says.append(`${say("trouble.draw")} `, again);
    this.parent.prepend((this.undrawn = says));
    this.endsWait();
  }

  /** Out of sight nothing is drawn, unless something is to come of it here but other rows. */
  private rests({ rows, caret, selected, undone }: Shown): boolean {
    const isMeant = [caret, selected, undone].some((at) => at && this.stand.has(at.section));
    if (!this.isAway || isMeant || this.window.waits || this.visit.arriving || this.visit.going || this.owes || this.glass.target.section !== null) return false;
    this.held.holds(rows.map((r) => r.section));
    return true;
  }
  /** Nobody sees it, or one does again. */
  goesAway(is: boolean): void {
    if (this.isAway === is) return;
    this.isAway = is;
    if (is) return;
    this.draws(() => this.seesBehind());
    this.seen();
  }

  /**
   * One sees what Undo did, or is told where (chapter 02). Nothing moves if a part of it is on the screen. Else what comes to the eye is on
   * the page or day he sees, if that was changed: of others he is told, and never led away to one.
   */
  private showUndone({ section, block, is_late, rows, gone, pages }: NonNullable<Shown["undone"]>, before: ReturnType<Glass["inEye"]>): void {
    const own = this.pageOf(section);
    if (is_late || !this.isSeen) {
      if (own !== undefined && !(this.isSeen && this.glass.isInEye(section, block))) this.window.around.elsewhere([own]);
      return;
    }
    const seen = this.glass.inEye();
    const isSeen = (page: PageId | undefined): boolean => page !== undefined && pages.includes(page) && seen.some((row) => this.pageOf(row.section) === page);
    const among = (eye: typeof seen, all: typeof rows): typeof rows => all.filter(([s, b]) => eye.some((row) => row.isBegun && row.section === s && row.block === b));
    const there = [...among(seen, rows), ...among(before, gone)].map(([s]) => this.pageOf(s));
    const on = rows.map(([s, b]) => ({ section: s, block: b, page: this.pageOf(s) }));
    const nearest = pages.some(isSeen) ? on.find(({ page }) => isSeen(page)) : on[0];
    const goal = !rows.length ? { section, block, page: own } : there.length ? undefined : nearest;
    if (goal) this.glass.bringToEye(goal.section, goal.block);
    const unseen = pages.filter((page) => page !== goal?.page && !there.includes(page) && !this.window.isInEye(page, this));
    if (unseen.length) this.window.around.elsewhere(unseen, on.flatMap(({ page, block }) => (page === undefined ? [] : [[page, block] as const])));
  }
  /** Something of this page is on the screen. */
  isInEye(page: PageId): boolean {
    return this.isSeen && this.glass.inEye().some(({ section }) => this.pageOf(section) === page);
  }

  /** The page is there, and the block it is to be shown for is not on it. */
  private seeWhetherLost(): void {
    const [first] = this.stand.roots;
    if (!this.visit.arriving || !this.visit.isNamed || !first?.isZoomed || !this.window.pageOf(first.section)?.root_is_gone) return;
    this.visit.arriving = null;
    if (this.ofCell) this.offersBack();
    this.keysWait();
    this.window.around.lost(this);
  }

  /** Where the cursor is, to go on there when the same is shown in another way; with `within` only if it stands in that block. */
  cursor(within?: Holding): Goal | null {
    const { caret } = this.glass.target;
    if (!caret || (within && !this.window.near.way(caret.section, caret.block).some((s) => s.block === within.block))) return null;
    return { block: caret.block, place: this.stamped(caret) };
  }

  /** The block with the cursor, or the first that is selected, by its bullet. */
  here(): Holding | null {
    const on = this.aims.on(true);
    return on && { section: on.section, block: on.blocks[0]! };
  }

  stamped(at: Caret, anchor: number | null = null): Stamped | null {
    return this.window.near.stamped(at, anchor);
  }
  /** Where the cursor is, with what is selected at it. */
  get cursorNow(): Stamped | null {
    return this.where.cursor;
  }

  /** The cursor stands again where it was here. */
  returns(sees: Sees): void {
    this.where.returns(sees);
  }

  tellAll(): void {
    this.glass.tellAll();
  }

  /** Nothing can be written any more, but everything stays to be seen. */
  stop(): string {
    this.heads.stop();
    return this.text();
  }
  text(): string {
    return this.glass.text();
  }

  /** What the user wishes himself is not to wait for the word he has composed: his click has ended it. */
  settle(): void {
    this.glass.settle();
  }

  /** The keys go here from now on, and where the cursor was here, if there is none. What one sees stays: a menu may have been closed far from the cursor,
   *  and the first letter brings it into sight. */
  focus(): void {
    this.takesKeys();
    if (!this.visit.arriving && this.glass.target.section === null) this.returns("stays");
    this.glass.focus();
  }

  /** Of a cell: its block is there no more. */
  get isLost(): boolean {
    const [row] = this.stand.roots.flatMap(({ section }) => this.window.rows(section));
    return row === undefined || row.state === "Removed";
  }
  /** The element it is drawn in stands elsewhere now, and he writes on there. */
  moved(): void {
    this.takesKeys();
    this.glass.standsElsewhere();
  }

  /** The same, and he writes on: where no cursor was, there is one at the end of the first page. */
  writeOn(): void {
    this.focus();
    const first = this.stand.roots[0];
    if (first && !this.visit.arriving && this.glass.target.caret === null) this.writeAtEnd(first.section);
  }

  /** With the cursor or the selection, also in its foot or in an embed on it. */
  private rootHere(): number | null {
    const { section } = this.glass.target;
    return section === null ? null : this.stand.rootAround(section);
  }
  /** The page one is on: with the cursor or the selection (the one an embed or a foot stands in, not the one it comes from), or the only one. */
  pageHere(): { readonly page: PageId; readonly name: PageName } | null {
    if (this.visit.isBefore) return null; // those there are still the ones before
    const on = this.rootHere() ?? (this.stand.roots.length === 1 ? this.stand.roots[0]!.section : null);
    return on === null ? null : this.window.pageOf(on);
  }

  /** The day one is on: with the cursor, else the topmost on the screen; null: that is no day. */
  dayHere(): Day | null {
    return this.inView()?.day ?? null;
  }

  /** The page with the cursor, else the topmost on the screen. */
  pageSeen(): PageId | null {
    if (this.window.isGone) return null;
    return this.visit.isBefore ? null : (this.inView()?.page ?? null); // those there are still the ones before
  }
  private inView(): ReturnType<Window["pageOf"]> | null {
    const top = this.glass.top()?.section;
    const section = this.rootHere() ?? (top === undefined ? null : this.stand.rootAround(top));
    return section === null ? null : this.window.pageOf(section);
  }

  /** The blocks that are selected, or the one with the cursor. */
  get selected(): readonly BlockId[] {
    return this.glass.target.blocks;
  }

  /** All of this page. */
  shows(page: PageId): boolean {
    return this.stand.roots.some((s) => s.page === page && !s.isZoomed);
  }

  /** From a button or a menu, without a target in the text (else `section`): the cursor goes where the answer says, and is seen, unless this `row` is to stand still. */
  wish(what: What, section: number | null = null, row: RowOf | null = null): void {
    this.glass.settle();
    this.marksToggled(what);
    const sees = row ?? "cursorIfMoved";
    if (this.glass.keysWait && !this.glass.isPlaying) this.glass.inTurn({ wish: what, section: section ?? 0, sees }); // he pressed it behind them
    else this.draw(this.part(this.window.wish(what, "Nothing", this, section)), sees);
    if (!this.window.isLent) this.glass.focus();
  }

  private marksToggled(what: What): void {
    const blocks = "Tick" in what ? [what.Tick.block] : "Switch" in what ? [what.Switch.block] : "Cycle" in what ? what.Cycle.blocks : "SetState" in what ? what.SetState.blocks : [];
    if (blocks.length) this.glass.toggles(blocks);
  }

  /** Select all, step by step; false: there is nothing here. */
  selectMore(): boolean {
    return this.glass.selectMore();
  }

  /** The words that are selected in a row. */
  get selectedWords(): string | null {
    return this.glass.selectedText?.text ?? null;
  }

  /**
   * Does what the command says; false: it means nothing here. It changes the text, so wherever it was pressed it comes after the
   * keys that wait (W6).
   */
  act(act: Act, aim?: Aim): boolean {
    if (this.glass.keysWait && !(aim && this.visit.arriving)) {
      this.glass.inTurn({ act, aim: aim ?? null, isOfNow: !!aim && JSON.stringify(this.aims.aimed(aim.on, aim.whole)) === JSON.stringify(aim) });
      return true;
    }
    if (aim) this.glass.settle();
    const on = this.aims.onFor(act, aim);
    const what = act.what(on, this.aims.seeing(aim));
    const expects = !act.goesByWords || !on ? "Nothing" : (aim?.words ?? this.aims.wordsOf(on));
    const wish = what && aim?.instead ? { Instead: { letters: aim.instead, then: what } } : what;
    // from a menu he may be far from the cursor; and what is folded stands still
    const sees = !aim ? "cursor" : on && what && "Fold" in what ? { section: on.section, block: on.blocks[0]! } : "cursorIfMoved";
    if (what) this.marksToggled(what);
    if (wish) this.draw(this.part(this.wished(wish, expects, on?.section ?? null)), sees);
    if (what && "Complete" in what) this.begins.byOfCommand();
    return what !== null || on !== null;
  }

  /**
   * For what is pressed on what he sees, and changes the text: behind the keys that wait. While other pages are on their way he
   * sees those before them, and the keys are not for these.
   */
  private inItsTurn(one: Later): void {
    if (this.visit.arriving) this.plays(one);
    else this.glass.inTurn(one);
  }

  /** Its turn has come. */
  plays(one: Later): void {
    const { near, around } = this.window;
    if ("goes" in one) {
      if (this.where.goTo(one.goes, one.into === undefined ? "cursorIfMoved" : "stays", one.into, true) || one.into !== undefined) return;
      this.draw(this.caret(null, null), "stays");
      this.offers(this.glass.takeWaiting(0, this.glass.nextPlace()));
    } else if ("underAll" in one) this.underAll(one.underAll);
    else if ("menuAt" in one) around.menuInText(this, one.menuAt);
    else if ("files" in one) this.transfer.attachTo(one.files, one.to ?? this.transfer.placeForFiles(), one.after);
    else if ("paste" in one) this.transfer.paste(one.paste);
    else if ("puts" in one) this.transfer.put(one);
    else if ("cuts" in one) {
      if (near.stands(one.section, one.cuts)) this.wishes({ Erase: { letters: one.cuts } }, one.section, "cursorIfMoved");
      else around.notCut();
    } else if ("cutsBlocks" in one) this.transfer.cut(one.cutsBlocks, [...one.seen]);
    else if ("wish" in one) this.draw(this.part(this.wished(one.wish, one.expects ?? "Nothing", one.section || this.glass.target.section)), one.sees);
    else if ("writes" in one) this.glass.writesAgain(one.writes, one.before, one.instead);
    else if ("stood" in one) {
      if (!this.where.goToNumber(one.stood, one.page, one.anchor)) this.draw(this.caret(null, null), "stays"); // gone: no other row gets its letters
    } else if ("act" in one) this.act(one.act, one.aim && one.isOfNow ? this.aims.aimed(one.aim.on, one.aim.whole) : (one.aim ?? undefined));
    else if ("lands" in one) {
      const { section, under, after, beside } = one.lands;
      if (this.hasPlace(section, under, after)) this.wish(landed(one.of.page, one.of.blocks, { page: one.to, under, after }, one.isReference), one.of.section, beside);
      else around.told([], [{ PageChangedSince: one.to }], null);
    } else if ("turns" in one) this.turnsNow(one.turns, one.to);
    else if ("names" in one) this.selectLabel(one.names);
    else this.selectMore();
  }
  /** The keys stay where they are. */
  private wishes(what: What, section: number, sees: Sees): void {
    this.draw(this.part(this.wished(what, "Nothing", section)), sees);
  }

  /** Where this part of a row stands on the screen; null: it can't be seen. */
  boxOf(from: Caret, to: number): ReturnType<Glass["boxOf"]> {
    return this.glass.boxOf(from, to);
  }

  /** What was begun becomes what was chosen; false: it is not there any more. */
  complete(sign: Begun["sign"], into: Chosen): boolean {
    const part = this.begins.with(sign);
    if (part) this.wish({ Complete: { ...part, into, with_blank: this.habits().blankBehindLink } });
    if (part && "Property" in into) this.begins.changed(true); // its value is written next
    return part !== null;
  }

  /** Does what the command says in place of what was begun, in one step; false: it means nothing here. */
  actInstead(sign: Begun["sign"], act: Act): boolean {
    const part = this.begins.with(sign);
    const on = this.aims.on(act.ofWhole);
    const what = part && act.what(on && { ...on, part: null }, this.aims.seeing());
    if (!what) return false;
    const expects = act.goesByWords && on ? this.aims.wordsOf(on) : "Nothing";
    if (on && this.folds.isForLooking(what, on.section)) {
      this.wish({ Erase: { letters: part.letters } });
      this.folds.folds(what, on.section);
    } else if ("OfCore" in what) { // `Instead` can't hold it
      this.wish({ Erase: { letters: part.letters } });
      this.wish(what, on?.section);
    } else this.draw(this.part(this.wished({ Instead: { letters: part.letters, then: what } }, expects, on?.section ?? null)), "cursor");
    this.glass.focus();
    this.begins.changed(true);
    return true;
  }

  /** For a small window that acts later in place of what was begun; null: it is not there any more. */
  aimInstead(sign: Begun["sign"]): Aim | null {
    const part = this.begins.with(sign);
    return part && { ...this.aims.now(), instead: part.letters };
  }

  /**
   * A page with nothing on it is written in at once, and so is today, at its end, whatever it holds. Into any other the user
   * puts the cursor himself. Who has put it somewhere meanwhile, or comes back to where he read, is left there.
   */
  private arrived(section: number): void {
    const { visit } = this;
    visit.arriving = null;
    const [row] = this.ofCell && this.takes ? this.window.rows(section) : [];
    if (row) {
      this.draw(this.caret({ section, block: row.block, at: row.text.length }, null), "cursor");
      return this.keysWait();
    }
    if (this.isAside) this.window.lends(this);
    const { left } = visit;
    visit.left = null;
    if (left) this.goesOnWhereItWas(left);
    // letters meant for the row he comes back to belong nowhere else, also if it isn't found
    const writes = visit.writes && !(visit.going?.cursor ?? null);
    this.where.arrives(visit, this.takes);
    if (visit.goal) this.where.bring(section, visit.goal, this.takes);
    visit.goal = null;
    const rows = this.window.rows(section);
    if (this.takes && writes && section === this.stand.roots[0]!.section && this.glass.target.section === null) this.writeAtEnd(section);
    else if (this.takes && rows.length === 1 && rows[0]!.state === "Empty" && !this.heads.isReadOnly) {
      this.draw(this.caret({ section, block: rows[0]!.block, at: 0 }, null), "cursor");
    }
    this.keysWait();
    this.feetAfterPaint();
  }

  /** What stands under the page and the answers in it are asked for once it is on the screen, whatever has ended the wait for it. */
  private feetAfterPaint(): void {
    if (!this.tells.isEarly) return;
    const { signal } = this;
    const open = (): void => {
      if (signal.aborted || this.window.isGone || !this.tells.isEarly) return;
      this.tells.isEarly = false;
      this.tells.tellsPages();
      this.tells.tellsBoxes();
    };
    if (document.hidden || this.isAway || this.isAside) queueMicrotask(open);
    else {
      afterPaint(open);
      window.setTimeout(open, 100);
    }
  }

  private part({ rows, caret, anchor, selected }: Pick<Shown, "rows" | "caret" | "anchor" | "selected">): Drawing {
    this.keysWait();
    this.begins.changed(false);
    if (this.stand.hasFeet || this.stand.areDays) queueMicrotask(() => this.tidies());
    const mine = <T extends { readonly section: number }>(at: T | null): T | null => (at && this.stand.has(at.section) ? at : null);
    return { rows: this.drawable(rows), caret: mine(caret), anchor, selected: mine(selected) };
  }

  /** Keys that have waited are played when what they waited for is drawn, never before: they are told by the rows on the screen. */
  private keysWait(): void {
    if (this.waits.on) {
      this.glass.waits(true);
      this.waits.begins();
    }
    this.window.plays(); // the others go on, unless all wait; and when all is drawn this keeps its place
  }
  /** The turn of what is to be done here next; null: nothing, or it still waits. Also for the end of a word that is composed: WebKit
   *  gives it up if anything else is written into its row. */
  get next(): number | null {
    return this.signal.aborted || this.hasFailed || this.waits.on || this.glass.composes ? null : this.glass.next;
  }
  playsNext(): void {
    if (!this.glass.isNextAside) this.visit.going = null; // he goes on by these; who goes back once more has still been where he was
    const homeless = this.glass.isNextAimed || this.takesCursor() ? [] : this.glass.takeWaiting(0, this.glass.nextPlace());
    if (homeless.length) return this.offers(homeless);
    this.glass.playsNext();
    if (this.signal.aborted) this.offersBack(); // by that one, while he was elsewhere already
  }
  /** What could be done has been. */
  rested(): void {
    if (this.signal.aborted || this.hasFailed) return;
    if (this.waits.on) return this.visit.arriving ? undefined : this.where.keepsNow(); // for what these keys have asked for
    this.waits.ends();
    if (this.glass.composes && this.glass.hasWaiting) return void this.glass.wordEnds().then(() => this.window.plays());
    this.glass.waits(false);
    if (this.isAside && this.visit.isNamed) this.close();
  }
  /** The keys go here, and to no other: what still comes there puts no cursor there. */
  private takesKeys(): void {
    if (!this.isAside) this.window.keysGoTo(this);
    this.takes = true;
  }
  /** What it is to show has not come yet. */
  get isArriving(): boolean {
    return this.visit.arriving !== null;
  }
  get hasKeys(): boolean {
    return this.takes && !this.isAside;
  }
  /** What waits here from between these two turns goes elsewhere. */
  yields(after: number, before: number): readonly Turn[] {
    return this.glass.takeWaiting(after, before);
  }
  nextPlace(after: number): number {
    return this.glass.nextPlace(after);
  }
  keysGoElsewhere(): void {
    if (!this.isAside) this.takes = false;
  }
  /** What has waited is for where the cursor was here, also if it is in another column by now. False: that is gone. */
  private takesCursor(): boolean {
    if (this.glass.target.section !== null) return true;
    const { kept } = this.where;
    if (!kept && this.takes) return !this.isAside;
    this.window.lends(this);
    if (kept) return this.where.goTo(kept, "stays");
    this.returns("stays");
    return this.glass.target.section !== null;
  }
  /** It was here only for what had waited. */
  leavesCursor(): void {
    if (this.signal.aborted || this.glass.target.section === null) return;
    this.where.leaves();
    this.draw(this.caret(null, null), "stays");
  }
  keyWaits(): void {
    this.waits.tells();
  }
  endsBy(time: number): boolean {
    if (!this.waits.wasToldBy(time)) return false;
    this.endsWait();
    return true;
  }

  /** He doesn't want to wait any longer. What still comes changes nothing at the cursor, and what he has typed for it he has back. */
  private endsWait(): void {
    this.offersBack();
    this.waits.givesUp();
    if (this.visit.isBefore) this.staysForNow();
    else this.visit.stops();
    if (this.window.waits) this.draw(this.part(this.window.looked(this.window.near.waits_no_longer(), this)), "stays");
    if (this.isAside) return this.close();
    this.window.givesBack();
    this.waits.ends();
    if (!this.visit.isBefore) this.feetAfterPaint();
    this.keysWait();
  }
  /** What he was leaving is drawn again, as it is by now: the next pages come when they come. He doesn't write there, as the tab has their name
   *  already: what he types now waits for them again. */
  private staysForNow(): void {
    this.visit.isSeenBefore = true;
    this.seesBehind();
    this.draws(() => this.glass.anew());
  }
  leads(keys: readonly Turn[]): void {
    this.window.leads(keys);
  }
  private offersBack(): void {
    this.offers(this.glass.takeWaiting());
  }
  private offers(waiting: readonly Turn[]): void {
    for (const { what } of waiting) if (typeof what === "object" && "files" in what) this.window.leave(what.files);
    const words = wordsOf(waiting.map((w) => w.what));
    if (words) this.homeless(words);
  }

  /**
   * Something else is to be shown here. What was typed or brought for what is there now goes there all the same, out of sight:
   * for pages on their way, or for where the cursor is. What leads there itself takes the keys behind it along.
   */
  private leaves(): void {
    if (this.ofCell) this.offersBack();
    const { arriving, left } = this.visit;
    this.visit.stops();
    const isLed = this.glass.isPlaying || this.waits.isLed;
    if (this.isAside || isLed || !this.owes) return;
    const place = this.where.givesAway();
    const kept = arriving ? null : place;
    const waiting = this.glass.takeWaiting();
    const pages = [kept && pageOf(kept), ...waiting.map(({ what }) => (typeof what === "object" && !(what instanceof KeyboardEvent) ? pageIn(what) : null))];
    const shown = [...new Set(pages)].flatMap((page) => this.stand.roots.find((s) => this.window.pageOf(s.section)?.page === page) ?? []);
    const named = shown.map((s) => this.nameAt(s.section) ?? s.asked);
    const names = arriving ? arriving.names : named.length ? named : null;
    const aside = names && this.window.aside(names, arriving?.showing ?? {});
    aside?.where.takes(kept);
    if (aside) aside.visit.left = left;
    this.waits.goTo(aside ? aside.waits : null);
    if (aside) aside.glass.takesOver(waiting);
    else this.offers(waiting);
  }

  clickWaits(): boolean {
    if (!this.visit.arriving) return true;
    if (this.visit.isNamed) {
      this.leaves(); // he has chosen another place on them himself
      this.feetAfterPaint();
    }
    this.keysWait();
    return false;
  }

  /** Something the user has typed or brought is still to come into the text. */
  get owes(): boolean {
    return this.waits.isBusy || this.glass.hasWaiting;
  }

  /** What comes of it is done before the keys that have waited for it, and where they go. `isOver`: he waits for it no longer, so it
   *  is to change nothing. */
  keysWaitFor(on: OnItsWay, does: (isOver: () => boolean) => Promise<Later | null | void>): Promise<void> {
    return this.waits.until(on, does);
  }

  /** He has asked for a box that opens when something has come: what he types until then is for it. He has it back if he goes elsewhere
   *  first: then none comes, and in the text it would be what he never wrote there. */
  opensLater(opens: (isOver: () => boolean) => Promise<void>): Promise<void> {
    const turn = this.glass.turn();
    const { signal } = this;
    const goesOn = (): void => this.offers(this.glass.takeWaiting(turn));
    signal.addEventListener("abort", goesOn, { once: true });
    return this.keysWaitFor("answer", async (isOver) => {
      await opens(isOver).finally(() => signal.removeEventListener("abort", goesOn));
      if (!isOver() && !this.glass.hasFocus) this.window.leads(this.glass.takeWaiting(turn));
    });
  }

  /** This stands between the title of a page and its first row; null: nothing any more. What stood there stays, if something did. */
  overText(section: number, draw: DrawBox | null): void {
    if (this.heads.puts(section, draw)) this.drawHeads();
  }
  pressTitle(section: number): boolean {
    return this.heads.writes(section);
  }

  private drawHeads(): void {
    this.heads.draw();
    if (!this.ofCell) queueMicrotask(() => this.tells.tellsPages()); // who hears it may give a foot at once
  }

  /** Something has changed, perhaps a line that is no row's: how an answer looks, or that a block is a table or a grid. */
  seen(): void {
    if (this.boxesDue || this.isAway) return;
    this.boxesDue = true;
    queueMicrotask(() => {
      this.boxesDue = false;
      this.tells.tellsBoxes();
    });
  }
  /** Of the page to which the rows of this section belong. */
  nameAt(section: number): PageName | null {
    return this.window.pageOf(section)?.name ?? null;
  }

  /** Keys that were pressed before the focus came here, and are meant for this (W6). */
  presses(keys: readonly WaitingKey[]): void {
    this.glass.presses(keys);
  }

  /** These have waited in another column. */
  takesOver(keys: readonly Turn[]): void {
    this.glass.takesOver(keys);
    this.keysWait();
  }

  // --- what the hand does

  letters(at: Caret, to: number, text: string, composition: number | null): Drawing {
    this.begins.changed(true);
    if (composition === null && text.endsWith(" ")) queueMicrotask(() => this.beginsNumbers());
    if (composition === null && this.habits().arrows === "Turned" && /[^-=<>]$/.test(text)) queueMicrotask(() => this.turnsArrow());
    const done = this.window.tries(() => this.window.near.typed(at, to, text, composition, pressedAt(), now()));
    return done ? this.drawn(done) : this.isUnsent(at, to, text);
  }
  private drawn(done: Done): Drawing {
    const shown = this.window.did(done, this);
    return this.window.tries(() => this.part(shown)) ?? { rows: [], caret: shown.caret, anchor: shown.anchor, selected: null };
  }
  /** `near` has fallen over these letters, or before. They stand in the text all the same, and a word that is being composed goes on. */
  private isUnsent(at: Caret, to: number, text: string): Drawing {
    const before = this.unsent ?? { row: at, had: this.glass.textOf(at), now: this.glass.textOf(at), turn: fallenTurn(text) };
    if (before.row.section !== at.section || before.row.block !== at.block) this.window.keeps(text);
    else this.unsent = { ...before, now: before.now.slice(0, at.at) + text + before.now.slice(to) };
    this.window.hasKept();
    return { rows: [], caret: { ...at, at: at.at + text.length }, anchor: null, selected: null };
  }

  caret(to: Caret | null, anchor: number | null): Drawing {
    const { near } = this.window;
    const done = this.window.tries(() => (to && anchor !== null ? near.select(to, anchor, now()) : near.go(to, now())));
    if (done) return this.drawn(done);
    const page = this.stand.roots.find((s) => s.section === to?.section)?.page;
    if (to && page !== undefined && !this.unsent) this.window.keeps({ stood: { block: to.block, at: to.at }, page, anchor });
    return { ...this.glass.asItIs(), caret: to, anchor };
  }

  leftFrom(at: Caret): void {
    this.where.escapes(at);
  }
  /** For who goes on by the keys after Escape: the cursor stands again where he left it. */
  cursorAgain(): void {
    if (!this.visit.arriving && this.glass.target.section === null) this.where.returnsFromEscape();
  }

  composing(row: Caret): void {
    this.window.tries(() => this.window.near.hold(row.section, row.block));
  }

  reads(row: Caret, text: string, composition: number | null): Drawing {
    this.begins.changed(true);
    if (composition === null && text === "1. ") queueMicrotask(() => this.beginsNumbers());
    const done = this.window.tries(() => this.window.near.reads(row, text, composition, pressedAt(), now()));
    return done ? this.drawn(done) : this.glass.asItIs(); // all that changed in the text has been told as letters
  }

  composed(): Drawing {
    return this.window.tries(() => this.part(this.window.release(this))) ?? this.glass.asItIs();
  }
  comesOf(does: () => void): boolean {
    return this.window.comesOf(does);
  }

  /** `near` has fallen: nothing is done here any more, and all that comes is for the page that is loaded again. */
  falls(): void {
    this.glass.falls();
  }
  wordEnds(): Promise<void> {
    return this.glass.wordEnds();
  }
  /** What is still to come into the text here, and where; null: nothing is. */
  left(place: Stamped | null, caret: Caret | null): Left | null {
    alone(() => this.glass.tellAll()); // of a word that is being composed
    const isFront = this.hasKeys && !this.ofCell;
    const { section, blocks, caret: here } = this.glass.target;
    const on = this.stand.roots.find((s) => s.section === section)?.page;
    const stands = here ? place : section !== null && on !== undefined ? { section, page: on, blocks } : this.where.kept;
    const waiting = [...this.glass.takeWaiting()];
    if (this.unsent) {
      const { row, had, now, turn } = this.unsent;
      const change = difference(had, now);
      const isHere = caret?.section === row.section && caret.block === row.block;
      if (change) waiting.push({ ...turn, what: isHere ? { writes: change.text, before: caret.at - change.from, instead: had.slice(change.from, change.to) } : change.text });
      waiting.sort((a, b) => a.n - b.n);
    }
    if (!waiting.length && !(isFront && stands)) return null;
    return { place: stands, page: stands ? pageOf(stands) : (this.stand.roots[0]?.page ?? null), stood: here && caret && { block: caret.block, at: caret.at }, isFront, waiting };
  }
  /** That is for here, or for its page, if that is not among those that come. */
  takesUp(left: Left): void {
    this.visit.left = left;
    this.where.takes(left.place);
    this.takesOver(left.waiting);
  }
  /** The pages have come. */
  private goesOnWhereItWas(left: Left): void {
    if (!left.place || this.where.goTo(left.place, "cursor")) return;
    if (left.stood && left.page !== null && this.where.goToNumber(left.stood, left.page, null)) return;
    this.where.forgets();
    this.window.takesUpAside({ ...left, waiting: this.glass.takeWaiting() });
  }

  /** Whoever has typed `1. ` in an empty block means a numbered one (chapter 02). A step of its own: one Undo brings the signs back. */
  private beginsNumbers(): void {
    if (this.window.isGone) return;
    const signs = this.window.near.list_signs(true);
    if (!signs) return;
    const { page, block } = signs.letters;
    this.wish({ Instead: { letters: signs.letters, then: { Number: { page, blocks: [block], on: true } } } }, this.glass.target.section);
  }

  /** The arrow or dash before the letter that was typed last becomes the real sign. A step of its own, as above. */
  private turnsArrow(): void {
    if (this.window.isGone) return;
    const arrow = this.window.near.arrow();
    if (!arrow) return;
    const { part, from, sign } = arrow;
    this.wish({ Type: { spot: part.at, text: sign, instead_of: part.letters } }, from.section);
    this.draw(this.caret({ ...from, at: from.at + 2 }, null), "cursor");
  }

  habits(): Habits {
    return this.window.around.habits();
  }

  /** How it is to look has changed. */
  anew(): void {
    this.glass.anew();
  }
  /** See `Window.keepsInSight`. */
  keepsInSight(): () => void {
    return this.isSeen ? this.glass.keepsInSight() : () => undefined;
  }

  /** What is offered beside the titles has changed. */
  offersAnew(): void {
    this.drawHeads();
  }

  eraseSigns(): boolean {
    const signs = this.window.near.list_signs(false);
    if (signs) this.wish({ Erase: { letters: signs.letters } }, this.glass.target.section);
    return signs !== null;
  }

  /** False: there is no cursor to go from. */
  goTo(kin: Kin): boolean {
    return this.glass.goTo(kin);
  }
  /** The same. */
  goInBlock(to: InBlock): boolean {
    return this.glass.goInBlock(to);
  }
  eraseTo(to: InBlock | "all"): boolean {
    return this.glass.eraseTo(to);
  }

  get pins(): number {
    return this.habits().pinsParents ? this.window.around.pins() : 0;
  }
  called({ section, block }: Holding): string {
    const query = this.told.queries.find((q) => q.is_all && q.section === section && q.block === block)?.query;
    if (query) return query.title ?? say("query.title"); // as its head has it, which stands there instead of the words
    return this.window.tries(() => this.window.near.way(section, block))?.at(-1)?.words || say("block.empty");
  }

  get drawSlot(): DrawSlot {
    return this.window.around.drawSlot(this);
  }

  menuKey(name: string, time: number): boolean | "waits" {
    this.begins.tells(); // letters taken back in the same task (W6)
    return this.window.around.menuKey(name, time, this) || (this.ofCell?.(name) ?? false);
  }

  // --- the clipboard

  key(name: string): boolean {
    if (this.isWords && (name === "backspace" || name === "delete")) return true; // at its ends: there is no other row
    return this.window.around.key(name, this);
  }
  /** The key that is being done now has waited here. */
  get isPlaying(): boolean {
    return this.glass.isPlaying;
  }

  /** Something else comes in its place; if somebody has changed it meanwhile, he is told so. */
  turn(turns: Reference, to: InItsPlace): void {
    this.inItsTurn({ turns, to });
  }
  private turnsNow({ section, letters }: Reference, into: InItsPlace): void {
    this.wish({ TurnReference: { letters, into } }, section, { section, block: letters.block });
    if (into === "Label") void this.keysWaitFor("answer", () => this.window.answered().then(() => ({ names: letters.block })));
  }
  /** The words it has now are those of the block: selected, they are replaced by what he types. */
  private selectLabel(block: BlockId): void {
    const { caret } = this.glass.target;
    if (caret?.block !== block || !this.inRow.referenceAt(caret)?.isNamed) return;
    const before = this.window.near.marks(caret.section, block).filter(({ kind, to }) => kind === "Sign" && to <= caret.at);
    this.draw(this.caret(caret, Math.max(...before.map(({ to }) => to))), "cursorIfMoved");
  }

  homeless(text: string): void {
    this.window.homeless(text);
  }

  /** The cursor goes into the last block if that is empty, else into an empty row under all blocks, which becomes one with
   *  its first letter (W7). The rows have to be there. */
  writeAtEnd(section: number): void {
    this.draw(this.endOf(section), "cursor");
    this.glass.fromTheTop();
  }
  private underAll(page: PageId): void {
    const section = this.stand.showing(page);
    if (section !== undefined) this.draw(this.endOf(section), "cursor");
  }
  private endOf(section: number): Drawing {
    return this.part(this.window.did(this.window.near.write_at_end(section, now()), this));
  }

  /** The words of a row show in whose place something else stands, and the cursor goes there. */
  showText(section: number, block: BlockId): void {
    this.glass.showText(section, block);
  }

  /** The query in this row gets another title; the cursor stays where it is. */
  entitle({ section, block }: QueryRow, title: string): void {
    const page = this.pageOf(section);
    if (page !== undefined) this.draw(this.part(this.wished({ SetQueryTitle: { page, block, title } }, "Nothing", section)), "stays");
  }

  /** One thing about how the answer of this query looks; the cursor stays where it is. */
  arrange({ section, block }: QueryRow, of_pages: boolean, change: LookChange): Promise<boolean> {
    const page = this.pageOf(section);
    if (page === undefined) return Promise.reject(new Error());
    return this.window.accept({ SetAnswerLook: { page, block, of_pages, change } }, undefined, section);
  }

  open(section: number, block: BlockId): Drawing {
    return this.part(this.window.did(this.window.near.open_embed(section, block, now()), this));
  }

  /** The block of a foot itself is copied or moved on its own page, beside blocks that the foot does not show (02): not kept within it (C15). */
  private isBeside(what: What, section: number): boolean {
    if ("Instead" in what) return this.isBeside(what.Instead.then, section);
    const root = this.stand.under(section) === null ? undefined : this.window.near.way(section).at(-1)?.block;
    if ("Nest" in what) return what.Nest.spot.block === root;
    const act = "Duplicate" in what ? what.Duplicate : "Shift" in what ? what.Shift : "Indent" in what ? what.Indent : "Outdent" in what ? what.Outdent : null;
    return root !== undefined && act !== null && act.blocks.includes(root);
  }
  private wished(what: What, expects: Expects, section: number | null): Shown {
    if (section !== null && "MoveToEnd" in what) void this.keysWaitFor("answer", (isOver) => this.goesUp(section, isOver));
    if (section !== null && this.isBeside(what, section)) return this.window.wish(what, expects, this, null);
    if (section === null || !("Fold" in what) || !this.folds.isForLooking(what, section)) return this.window.wish(what, expects, this, section);
    return this.window.did(this.window.near.fold_here(section, what.Fold.shut, what.Fold.open, now()), this);
  }

  /**
   * Blocks go from the foot of a page onto the page: once the core has answered, a cursor or selection that was in them goes
   * on there, in this column, and not in the entry, which would stay for it (W5). The view stays: he may go on through the list.
   */
  private async goesUp(section: number, isOver: () => boolean): Promise<Later | null> {
    const foot = this.stand.under(section);
    const { section: was, blocks } = this.glass.target;
    const goes = this.where.now;
    await Promise.resolve(); // the wish is made in this task
    await this.window.answered();
    if (isOver() || this.window.isGone || typeof foot !== "number" || was !== section) return null;
    const now = this.glass.target.section;
    const isElsewhere = now !== null && now !== section; // where he has clicked meanwhile, or there already
    return goes && !isElsewhere && blocks.some((block) => this.window.near.way(foot, block).length) ? { goes, into: foot } : null;
  }

  /** The place that was shown is still there. */
  private hasPlace(section: number, under: BlockId | null, after: BlockId | null): boolean {
    const known = after ?? under;
    if (known === null) return true;
    const way = this.window.near.way(section, known);
    return way.length > 0 && (after === null || (way.at(-2)?.block ?? null) === under);
  }
  holds(element: Element | null): boolean {
    return this.glass.holds(element);
  }
  /** `Glass.drops` */
  drops(files: readonly Incoming[], at: Point): boolean {
    return this.glass.drops(files, at);
  }
  signOfDrop(at: Point): Bar | null {
    return this.glass.signOfDrop(at, this.rootOf);
  }
  private readonly rootOf = (section: number): BlockId | null => this.window.near.way(section, undefined).at(-1)?.block ?? null;

  landingAt(at: Point, dragged: ReadonlySet<BlockId>): Landing | null {
    const { near } = this.window;
    const to = this.glass.landingAt(at, dragged, this.rootOf);
    const isUnderItself = to !== null && to.under !== null && near.way(to.section, to.under).some(({ block }) => dragged.has(block));
    return isUnderItself ? null : to;
  }
  scrollAt(at: Point): boolean {
    return this.glass.scrollAt(at);
  }

  pageOf(section: number): PageId | undefined {
    return this.window.pageOf(section)?.page;
  }
}
