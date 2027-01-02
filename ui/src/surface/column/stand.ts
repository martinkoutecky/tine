// Which sections stand in a column, and under what: the pages or the one block it was asked for, the days of a journal, and what `shell`
// puts into the foot of a page or under a row. A section is a number that `near` gave for what it is to show; how much of a page that
// holds, nobody asks here. What is changed here is hidden and shown in `near` at once; it is drawn by the column, which gets told what.
import type { BlockId, Caret, Day, Holding, PageId, PageName, Shown, Zoomed } from "../../channel";
import type { Between, DrawBox, StandsFor } from "../glass";
import { nameKey } from "../near/near.js";
import type { Window } from "../window";

/** Where parts stand: under a page's section, or under a row of one. */
export type Under = number | Holding;
export const keyOf = (under: Under): string => (typeof under === "number" ? `${under}` : `${under.section}.${under.block}`);

/** One of those that the column was asked to show, one under the other. */
export interface Root {
  readonly section: number;
  readonly page: PageId;
  readonly asked: PageName;
  /** Of the page only one block with what is under it. */
  readonly isZoomed: boolean;
}

/** A day of the journal; `page`: null, as nothing is there yet. */
export interface GivenDay {
  readonly name: PageName;
  readonly page: PageId | null;
}

/** Something in the foot of a section, or under a row: a block with what is under it, a box above that, or either alone. */
export interface Part {
  /** In a foot no two have the same. What had this key before stays: its box, its folds, its place on the screen. */
  readonly key: string;
  readonly box: DrawBox | null;
  /** Of a page's head: that alone. Another block than before, one above it: more is seen of what is around. */
  readonly shows: { readonly page: PageId; readonly block: BlockId } | null;
  /** So many levels are open at first; null: as the page has them folded, but the block itself open, if it isn't "asThere". */
  readonly levels: number | "asThere" | null;
  /** The queries in it are answered there. In a list of results or of links they are not: two that find each other would never end. */
  readonly asks?: true;
  /** Of what it shows these are left out, with all that is under them. */
  readonly without?: readonly BlockId[];
  /** Those with one name here that follow each other stand in one box, as the answer of a query. */
  readonly boxed?: string;
  /** That box has no line round it. */
  readonly isPlain?: boolean;
  /** It stands under each new day in its turn, and is as it was left under the one before. */
  readonly isOfEachDay?: true;
  /** The key of the one that says to what this belongs, as a page's name over its blocks. */
  readonly head?: string;
}
export interface Standing {
  readonly part: Part;
  readonly section: number | null;
}
export interface Foot {
  readonly under: Under;
  /** Under a row: what of its text the first box stands for. */
  readonly instead: StandsFor;
  readonly wanted: readonly Part[];
  /** Those, and one that is no longer wanted while the cursor is in it (W5). */
  readonly parts: readonly Standing[];
  /** The section of that one, or of one that is wanted elsewhere among them. */
  readonly kept: number | null;
}
/** Where the cursor or the selection is. */
type Here = { readonly section: number | null; readonly caret: Caret | null };
/** What is not drawn yet: new sections in the feet of pages, with no rows so far, and what has changed in others. */
interface Due {
  readonly fresh: readonly number[];
  readonly changed: readonly Shown[];
}

/** His is wanted no more and stays all the same, as the cursor is in it: with its head, behind the nearest of those that stood before
 *  it and still do. A place counted among all would by now be in another list, or under another page. */
function staysThere(before: readonly Standing[], parts: Standing[], his: Standing): void {
  const at = (all: readonly Standing[], key: string | undefined): number => all.findIndex((s) => s.part.key === key);
  const head = before[at(before, his.part.head)];
  for (const one of head && at(parts, head.part.key) < 0 ? [head, his] : [his]) {
    const last = before.slice(0, before.indexOf(one)).filter((s) => at(parts, s.part.key) >= 0).at(-1);
    parts.splice(at(parts, last?.part.key) + 1, 0, one);
  }
}
/** The part with this section, where the cursor is, comes elsewhere among the others: until it has left it stays where it was. False:
 *  it is where it was. */
function keepsPlace(before: readonly Standing[], parts: Standing[], his: number): boolean {
  const is = ({ section }: Standing): boolean => section === his;
  const beside = (all: readonly Standing[], others: ReadonlySet<string>, step: 1 | -1): string | undefined => {
    for (let i = all.findIndex(is) + step; all[i]; i += step) if (others.has(all[i]!.part.key)) return all[i]!.part.key;
    return undefined;
  };
  const [old, now] = [before, parts].map((all) => new Set(all.map((s) => s.part.key))) as [Set<string>, Set<string>];
  const stayed = new Set([...old].filter((key) => now.has(key)));
  const last = beside(before, stayed, -1);
  // if only one neighbour is another, that one has gone or come
  if (last === beside(parts, stayed, -1) || beside(before, stayed, 1) === beside(parts, stayed, 1)) return false;
  const [part] = parts.splice(parts.findIndex(is), 1);
  parts.splice(parts.findIndex((s) => s.part.key === last) + 1, 0, part!);
  return true;
}

/** What one may ask who changes nothing here. */
export interface StandsThere extends Between {
  /** The root in which this section stands; for one in a foot the page above it. */
  rootAround(section: number): number;
  /** The day in whose journal it stands, also in the foot of it; null: that page is no day. */
  dayAt(section: number): Day | null;
  /** The queries there are answered (`Part.asks`). */
  isAsked(row: { readonly section: number }): boolean;
  /** This block, or the one that is shown with what is under it, said so that it can be shown and found again; null: it is not there. */
  zoomed(at?: Holding): Zoomed | null;
  /** The block over the one that is shown; null: that stands at the top of its page, or none is shown. */
  overZoomed(): Zoomed | null;
}

export class Stand implements StandsThere {
  private readonly window: Window;
  roots: readonly Root[] = [];
  /** All that `days` was given last; null: the column shows no days. */
  private daysWanted: readonly GivenDay[] | null = null;
  /** What stands under each of them, and under rows; by `keyOf`. */
  private readonly feet = new Map<string, Foot>();
  private due: Due | null = null;

  constructor(window: Window) {
    this.window = window;
  }

  // --- what stands where

  /** All with rows of their own, embeds not among them. */
  get all(): readonly number[] {
    return this.roots.flatMap(({ section }) => [section, ...this.inFoot(section)]);
  }
  /** It stands in this column, by itself or in another. */
  has(section: number): boolean {
    return this.all.includes(this.window.within(section));
  }
  inFoot(under: Under): readonly number[] {
    return this.foot(under).flatMap((s) => s.section ?? []);
  }
  foot(under: Under): readonly Standing[] {
    return this.footOf(under)?.parts ?? [];
  }
  footOf(under: Under): Foot | undefined {
    return this.feet.get(keyOf(under));
  }
  get allFeet(): Iterable<Foot> {
    return this.feet.values();
  }
  get hasFeet(): boolean {
    return this.feet.size > 0;
  }
  get areDays(): boolean {
    return this.daysWanted !== null;
  }
  /** The part of a foot, or under a row, in which this section stands: itself, or for an embed another. */
  private partAround(section: number): number {
    return this.window.embeds.find((e) => e.section === section)?.told ?? this.window.within(section);
  }
  private standingAround(section: number): { readonly under: Under; readonly part: Part } | null {
    const around = this.partAround(section);
    for (const { under, parts } of this.feet.values()) for (const { section, part } of parts) if (section === around) return { under, part };
    return null;
  }
  /** Under what the part of a foot stands that this section is in; null: it is in none. */
  under(section: number): Under | null {
    return this.standingAround(section)?.under ?? null;
  }
  rootAround(section: number): number {
    const under = this.under(section);
    if (typeof under === "number") return under;
    const around = this.window.within(section);
    return around === section ? section : this.rootAround(around);
  }
  isAsked({ section }: { readonly section: number }): boolean {
    return this.standingAround(section)?.part.asks ?? this.under(section) === null;
  }
  isUnderAll(section: number, next: number | null): boolean {
    const { within } = this.window;
    const foot = this.under(section);
    return next === null || (within(next) !== within(section) && (foot === null || this.under(next) !== foot));
  }
  pageUnder(section: number, next: number | null): PageId | null {
    const foot = this.under(section);
    return this.isUnderAll(section, next) ? (this.window.pageOf(typeof foot === "number" ? foot : this.window.within(section))?.page ?? null) : null;
  }
  /** By what the row stands in, up to the page: the sections get other numbers each time a page is shown. */
  placeOf({ section, block }: Holding): string {
    const embed = this.window.embeds.find((e) => e.section === section);
    if (embed && embed.nth !== null) return `${block} in ${embed.nth} of ${this.placeOf(embed.holder)}`;
    const standing = this.standingAround(section);
    if (!standing) return `${block} on ${this.window.pageOf(section)?.page}`;
    const { under, part } = standing;
    if (typeof under !== "number") return `${block} in ${part.key} of ${this.placeOf(under)}`;
    return `${block} in ${part.key}${part.isOfEachDay ? "" : ` of ${this.window.pageOf(under)?.page}`}`;
  }
  dayAt(section: number): Day | null {
    return this.window.pageOf(this.rootAround(section))?.day ?? null;
  }
  /** By this key is called what the section shows, or was to show as long as the page hasn't said its name. */
  zoomed(at?: Holding): Zoomed | null {
    const section = at?.section ?? this.roots.find((s) => s.isZoomed)?.section;
    const page = section === undefined ? undefined : this.window.pageOf(section)?.name;
    const step = section === undefined ? undefined : this.window.near.way(section, at?.block).at(-1);
    return page !== undefined && step ? { page, ...step } : null;
  }
  overZoomed(): Zoomed | null {
    const section = this.roots.find((s) => s.isZoomed)?.section;
    const step = section === undefined ? undefined : this.window.near.way(section).at(-2);
    return section !== undefined && step ? this.zoomed({ section, block: step.block }) : null;
  }

  private pageKey({ section, asked }: Root): string {
    const own = this.window.pageOf(section)?.name;
    return (own && nameKey(own)) || nameKey(asked);
  }
  rootOf(page: PageName): Root | undefined {
    const key = nameKey(page);
    return this.roots.find((s) => this.pageKey(s) === key);
  }
  /** In each column the same page is another section. */
  showing(page: PageId): number | undefined {
    return this.roots.find((s) => this.window.pageOf(s.section)?.page === page)?.section;
  }
  /** The day that is shown above or below this one; null: it is no day, or none is drawn there yet. */
  dayBeside(section: number, isBelow: boolean): PageId | null {
    const at = this.daysWanted ? this.roots.findIndex((s) => s.section === section) : -1;
    return at < 0 ? null : (this.roots[isBelow ? at + 1 : at - 1]?.page ?? null);
  }

  // --- what comes and goes

  /** These stand there instead of all that did. */
  shows(pages: readonly { readonly page: PageId; readonly asked: PageName }[], zoomed: Zoomed | null): void {
    const { near } = this.window;
    const section = (page: PageId): number => {
      if (!zoomed) return near.show(page);
      return zoomed.block === null ? near.show_sought(page, zoomed.nth, zoomed.print, zoomed.id) : near.show_block(page, zoomed.block);
    };
    const old = this.forgets();
    this.roots = pages.map(({ page, asked }) => ({ page, asked, section: section(page), isZoomed: zoomed !== null }));
    this.hides(old);
    this.window.embeds = near.embeds();
  }
  /** Only the words of this block. */
  /** One block, its words alone or with all that is under it. */
  showsOne(asked: PageName, page: PageId, block: BlockId, isWords: boolean): void {
    const { near } = this.window;
    this.roots = [{ page, asked, section: isWords ? near.show_words(page, block) : near.show_block(page, block), isZoomed: true }];
  }
  /** Nothing stands here any more. */
  ends(): void {
    this.hides(this.forgets());
  }
  private forgets(): number[] {
    const old = new Set(this.all);
    for (const { parts } of this.feet.values()) for (const { section } of parts) if (section !== null) old.add(section);
    this.roots = [];
    this.feet.clear();
    this.daysWanted = null;
    return [...old];
  }
  private hides(sections: readonly number[]): void {
    if (!sections.length) return;
    this.window.near.hide_all([...sections]);
    this.window.embeds = this.window.near.embeds();
  }

  /** He goes elsewhere: what is still to come for these is not waited for, so that it is not read. The rest is seen until the next are there. */
  release(): void {
    const isWaiting = (section: number): boolean => this.window.pageOf(section)?.waiting !== false;
    const drop: number[] = [];
    for (const [key, foot] of this.feet) {
      const parts = foot.parts.map((s) => {
        if (s.section === null || !isWaiting(s.section)) return s;
        drop.push(s.section);
        return { ...s, section: null };
      });
      this.feet.set(key, { ...foot, parts });
    }
    for (const { section } of this.roots) if (isWaiting(section)) drop.push(section);
    this.roots = this.roots.filter((s) => !drop.includes(s.section));
    this.due = null;
    this.daysWanted = null;
    this.hides(drop);
  }

  /** The column is to show these days; `pages`: theirs, as far as they are known here, else null. */
  wantsDays(days: readonly GivenDay[]): readonly (PageId | null)[] {
    this.daysWanted = days;
    const there = new Map(this.roots.map((s) => [this.pageKey(s), s.page]));
    return days.map(({ name, page }) => page ?? there.get(nameKey(name)) ?? null);
  }
  /**
   * They stand there now instead of those before. A day that stays is as it was, with its foot; one that goes stays while the cursor or a
   * selection is in it (W5). Answers with the new ones; null: others are wanted by now.
   */
  days(days: readonly GivenDay[], pages: readonly PageId[], here: number | null): readonly number[] | null {
    if (this.daysWanted !== days) return null;
    const { near } = this.window;
    const before = this.roots;
    const fresh: number[] = [];
    const roots = [...new Set(pages)].map((page) => {
      const old = before.find((s) => s.page === page);
      if (old) return old;
      const section = near.show(page);
      fresh.push(section);
      return { page, section, asked: days[pages.indexOf(page)]!.name, isZoomed: false };
    });
    const at = here === null ? -1 : before.findIndex((s) => s.section === this.rootAround(here));
    if (at >= 0 && !roots.includes(before[at]!)) {
      const above = before.slice(0, at).filter((s) => roots.includes(s)).pop();
      roots.splice(above ? roots.indexOf(above) + 1 : 0, 0, before[at]!);
    }
    const gone = before.filter((s) => !roots.includes(s)).flatMap(({ section }) => [section, ...this.inFoot(section)]);
    this.roots = roots;
    for (const section of gone) this.feet.delete(keyOf(section));
    this.hides(gone);
    this.window.embeds = near.embeds();
    return fresh;
  }
  /** The days that are wanted, if one more stands there that had stayed for the cursor, which is elsewhere now. */
  daysAgain(here: number | null): readonly GivenDay[] | null {
    const wanted = this.daysWanted;
    if (!wanted || this.roots.length <= wanted.length) return null;
    const [pages, keys] = [new Set(wanted.map((d) => d.page)), new Set(wanted.map((d) => nameKey(d.name)))];
    const left = this.roots.find((s) => !pages.has(s.page) && !keys.has(this.pageKey(s)));
    return left && (here === null || left.section !== this.rootAround(here)) ? wanted : null;
  }

  /**
   * All that is to stand there now under a page or a row; what goes stays as long as he is in it, and where it is. What is to be drawn of
   * it: `takeDue`.
   */
  puts(under: Under, wanted: readonly Part[], instead: StandsFor, { section: here, caret }: Here): void {
    const { near } = this.window;
    const key = keyOf(under);
    const before = this.foot(under);
    if (!wanted.length && !before.length) return; // drawn while a page is still coming, it would lose the place he comes back to
    const byKey = new Map(before.map((s) => [s.part.key, s]));
    const at = before.findIndex((s) => here !== null && s.section === this.partAround(here));
    // the block he is in, wanted under another key (in another group, looking otherwise), is this one and no second
    const his = before[at];
    const heir = his?.part.shows && !wanted.some((w) => w.key === his.part.key) ? wanted.find((w) => w.shows?.block === his.part.shows!.block && !byKey.has(w.key)) : undefined;
    if (his && heir) byKey.set(heir.key, his);
    const [fresh, changed]: [number[], Shown[]] = [[], []];
    const leavesOut = (old: Part | null, { without = [] }: Part): boolean => `${old?.without ?? ""}` !== `${without}`;
    const parts = wanted.map((part): Standing => {
      const { part: old, section } = byKey.get(part.key) ?? { part: null, section: null };
      if (!part.shows) return { part, section: null };
      const { page, block } = part.shows;
      if (section !== null) {
        if (leavesOut(old, part)) changed.push(near.leave_out(section, part.without ?? []));
        if (old!.shows!.block !== block) changed.push(near.widen(section, block));
        // not over his head
        if (part === heir && old!.levels !== part.levels && (!caret || caret.block === block)) changed.push(near.open_levels(section, typeof part.levels === "number" ? part.levels : null));
        return { part, section };
      }
      const number = part.levels === "asThere" ? near.show_as_there(page, block) : near.show_block(page, block);
      if (typeof part.levels === "number") near.open_levels(number, part.levels);
      if (leavesOut(null, part)) {
        const shown = near.leave_out(number, part.without ?? []);
        changed.push({ ...shown, rows: shown.rows.filter((r) => r.section !== number) }); // its rows are all drawn at once
      }
      fresh.push(number);
      return { part, section: number };
    });
    let kept: number | null = null;
    if (his) {
      const isWanted = parts.some((s) => s.section === his.section);
      if (!isWanted) staysThere(before, parts, his);
      if (!isWanted || keepsPlace(before, parts, his.section!)) kept = his.section;
    }
    if (parts.length) this.feet.set(key, { under, instead, wanted, parts, kept });
    else this.feet.delete(key);
    const stay = new Set(parts.map((s) => s.section));
    this.hides(before.flatMap((s) => (s.section !== null && !stay.has(s.section) ? [s.section] : [])));
    if (typeof under !== "number") {
      // in another foot a row has only a box of its own, and nothing that an arrow would fold
      const isBare = !this.isAsked(under);
      changed.push(near.put_under(under.section, under.block, parts.length && !isBare ? parts.flatMap((s) => s.section ?? []) : undefined));
    }
    this.window.embeds = near.embeds();
    this.isDue({ fresh: typeof under === "number" ? fresh : [], changed });
  }
  private isDue({ fresh, changed }: Due): void {
    this.due = { fresh: [...(this.due?.fresh ?? []), ...fresh], changed: [...(this.due?.changed ?? []), ...changed] };
  }
  /** What is to be drawn of that; null: nothing. */
  takeDue(): Due | null {
    const { due } = this;
    this.due = null;
    return due;
  }

  /**
   * A part that stood only for the cursor goes when that is elsewhere, and all under a row that is not there (`isThere`).
   */
  tidy(here: Here, isThere: (under: Under) => boolean): void {
    const own = here.section === null ? null : this.partAround(here.section);
    for (const [key, { under, instead, wanted, parts, kept }] of this.feet) {
      if (!isThere(under) && !parts.some((s) => own !== null && s.section === own)) {
        this.hides(parts.flatMap((s) => s.section ?? []));
        this.feet.delete(key);
        this.isDue({ fresh: [], changed: typeof under === "number" ? [] : [this.window.near.put_under(under.section, under.block, undefined)] });
        this.window.embeds = this.window.near.embeds();
      } else if (kept !== null && kept !== own) this.puts(under, wanted, instead, here);
    }
  }
}
