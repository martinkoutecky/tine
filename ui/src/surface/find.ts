// Find on the page, and replace (chapter 07): in all that is open in this window. `near` finds, also what is folded or far
// off the screen; here is which match the user stands at, and what of it each column marks. design/16-surface.md
import type { BlockId, Caret, Holding, Letters, Match, Matches, PageId, ReadOnly, Sought } from "../channel";
import type { Column } from "./column";
import type { Window } from "./window";

/** So long, in ms, after the last change of a text it is looked at again: no letter waits for it. */
const PAUSE = 80;

/** What is to be seen of a search. */
export interface Finding {
  readonly count: number;
  /** The match the user stands at, from 0; null: there is none. */
  readonly at: number | null;
  /** So many matches stand in the text of the page on which it began, and can be replaced. */
  readonly here: number;
  /** The one he stands at can be. */
  readonly canReplace: boolean;
  /** It stands in another page's text, which one sees here in an embed, an answer or another split: that isn't changed from here. */
  readonly isElsewhere: boolean;
  /** It can't, as its page can only be read, and why. */
  readonly readOnly: ReadOnly | null;
  /** Embeds and answers of queries that nobody has seen yet, and in which nothing was sought. */
  readonly embeds: number;
  readonly answers: number;
  /** Lists stand under a page, in which nothing is sought. */
  readonly lists: boolean;
}

const NOWHERE: Matches = { places: [], embeds: [], answers: [], first: 0 };
const isSame = (a: Match, b: Match): boolean => a.section === b.section && a.block === b.block && a.at === b.at;

export class Find {
  private readonly window: Window;
  private readonly columns: () => readonly Column[];
  private readonly tell: (now: Finding) => void;
  /** Where it began, and from where on the first match is taken. */
  private readonly from: Column | null;
  private readonly page: PageId | null;
  private origin: Caret | null;
  private sought: Sought = { text: "", exactly: false };
  private matches: Matches = NOWHERE;
  private at = 0;
  /** The match he stands at, whatever becomes of the text before it. */
  private own: { readonly section: number; readonly letters: Letters } | null = null;
  private timer = 0;
  private isOver = false;

  constructor(window: Window, columns: () => readonly Column[], from: Column | null, tell: (now: Finding) => void) {
    this.window = window;
    this.columns = columns;
    this.from = from;
    this.tell = tell;
    this.origin = from?.beginning() ?? null;
    this.page = this.origin ? (window.pageOf(from!.stands.rootAround(this.origin.section))?.page ?? null) : null;
  }

  private get sections(): readonly number[] {
    return this.columns().filter((c) => c.isSeen).flatMap((c) => c.told.given.map((g) => g.section));
  }

  /** The words are others; the user is taken to the first match from where he was. */
  seek(sought: Sought): void {
    this.sought = sought;
    this.look(this.origin);
    const now = this.matches.places[this.at];
    this.show(now ? [now] : [], true);
    this.draw("match");
  }

  step(by: 1 | -1): void {
    const { length } = this.matches.places;
    if (!length) return;
    this.at = (this.at + by + length) % length;
    this.comes();
  }

  private comes(): void {
    const now = this.matches.places[this.at];
    if (now) this.origin = { section: now.section, block: now.block, at: now.at };
    this.show(now ? [now] : [], false);
    this.draw("match");
  }

  /** Other words in the place of the match he stands at; then he is taken to the next. */
  replace(text: string): void {
    this.settle();
    const now = this.matches.places[this.at];
    if (!now || !this.here.includes(now) || !this.put([now], text)) return;
    const behind = now.at + text.length;
    this.look({ section: now.section, block: now.block, at: behind });
    // one that begins in the new words and ends behind them is none of those he came for
    const { places } = this.matches;
    while (places[this.at]?.section === now.section && places[this.at]?.block === now.block && places[this.at]!.at < behind && places[this.at]!.at >= now.at) {
      this.at += 1;
      if (this.at === places.length) {
        this.at = 0;
        break;
      }
    }
    this.comes();
  }

  /** The same for all in the text of the page on which it began, in one step for Undo. Answers
   *  with how many were left as they are, since something lies in them that isn't shown. */
  replaceAll(text: string): number {
    this.settle();
    const [all, there] = [this.here, this.onPage];
    if (all.length && this.put(all, text)) {
      this.look(this.origin);
      this.draw("stays");
    }
    return there.length - all.length;
  }

  private put(places: readonly Match[], text: string): boolean {
    const what = this.window.near.replacing([...places], text);
    if (what) this.window.wish(what, "Nothing", null, null);
    return what !== null;
  }

  /** What stands in a fold or under a row and was never shown is shown, and so sought in as well. */
  openAll(): void {
    this.window.looked(this.window.near.show_for_find([...this.matches.embeds, ...this.matches.answers], true, false), null);
    this.window.follow(); // what is embedded there has to be asked for
  }

  /** Something may read otherwise. */
  changed(): void {
    if (this.isOver) return;
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      if (this.window.isGone) return;
      this.look(null);
      this.draw("stays");
    }, PAUSE);
  }

  /** It is over: what was folded is so again, but for where he stopped or went; the keys go to where he was writing. */
  end(): void {
    this.isOver = true;
    clearTimeout(this.timer);
    if (this.window.isGone) return;
    const now = this.matches.places[this.at];
    const stopped: Holding | null = now ? { section: now.section, block: now.block } : null;
    this.window.looked(this.window.near.end_find(stopped), null);
    this.window.each((column) => column.markFound([], "stays"));
    if (this.from && this.columns().includes(this.from)) this.from.backFromFinding();
  }

  private get here(): readonly Match[] {
    return this.onPage.filter((p) => p.whole);
  }
  /** Those in the text of the page on which it began. */
  private get onPage(): readonly Match[] {
    const own = new Set(this.from?.told.given.filter((g) => g.page === this.page).map((g) => g.section));
    return this.matches.places.filter((p) => own.has(p.section));
  }

  private settle(): void {
    this.window.each((column) => column.settle());
    this.look(null);
  }

  /** `from`: the first match from there on is the one; null: the one it was. */
  private look(from: Caret | null): void {
    const { near } = this.window;
    const old = this.matches.places[this.at];
    const stands = !from && this.own ? near.stands(this.own.section, this.own.letters) : null;
    this.matches = this.sought.text ? near.find([...this.sections], this.sought, from) : NOWHERE;
    const { places, first } = this.matches;
    if (from) this.at = first < places.length ? first : 0;
    else {
      const now = stands ? { ...old!, ...stands[0] } : old;
      const same = now ? places.findIndex((p) => isSame(p, now)) : -1;
      this.at = same >= 0 ? same : Math.max(0, Math.min(this.at, places.length - 1));
    }
  }

  private show(matches: readonly Match[], instead: boolean): void {
    const rows = matches.map(({ section, block }: { section: number; block: BlockId }) => ({ section, block }));
    if (!rows.length && !instead) return;
    const shown = this.window.near.show_for_find(rows, false, instead);
    if (!shown.rows.length && !shown.embeds) return; // it is on the screen: nothing reads otherwise, and nothing is sought again
    this.window.looked(shown, null);
    this.window.follow();
  }

  private draw(sees: "match" | "stays"): void {
    const { places, embeds, answers } = this.matches;
    const now = places[this.at];
    this.own = null;
    if (now) {
      const part = this.window.near.part({ section: now.section, block: now.block, at: now.at }, now.to);
      if (part) this.own = { section: now.section, letters: part.letters };
    }
    this.window.each((column) => column.markFound(places.map((p) => ({ ...p, now: p === now })), sees));
    const readOnly = now ? (this.window.pageOf(now.section)?.read_only ?? null) : null;
    this.tell({
      count: places.length,
      at: now ? this.at : null,
      here: this.here.length,
      canReplace: now !== undefined && this.here.includes(now) && !readOnly,
      isElsewhere: now !== undefined && !this.onPage.includes(now),
      readOnly,
      embeds: embeds.length,
      answers: answers.length,
      lists: this.columns().some((c) => c.isSeen && c.hasLists),
    });
  }
}
