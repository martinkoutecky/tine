// What stands over the rows of a section: a page's title with what is offered beside it, the way to a block that is shown by itself, why
// nothing can be written there, and what somebody else draws there. `Glass` draws it from a list of `Section`, made anew here each time.
import type { Waypoint } from "../../channel";
import type { Column } from "../column";
import { areSameOffers, type DrawBox, type Offer, type Section } from "../glass";
import { pageName, said } from "../near/near.js";
import { whyReadOnly } from "../read-only";
import { now, type Window } from "../window";
import type { Held } from "./held";
import { type Foot, keyOf, type Stand, type Standing } from "./stand";
import type { Visit } from "./visit";

/** What stands over a column and says what it shows, so that the column need not. */
export interface Head {
  /** It shows one page or block, and not the journal. */
  readonly isOfOne: () => boolean;
  /** What the block stands under on its page; of a page nothing. */
  readonly leads: (way: readonly Waypoint[], section: number) => void;
}

const BARE: Omit<Section, "section" | "readOnly"> = { isEmbed: false, title: null, isDay: false, isToday: false, answer: null, offers: [], box: null, over: null, under: null };

const isSame = (a: Section, b: Section | undefined): boolean =>
  a.section === b?.section && a.from === b.from && a.title === b.title && (a.isNamed ?? false) === (b.isNamed ?? false) && a.isDay === b.isDay && a.isToday === b.isToday && a.answer === b.answer && (a.isPlain ?? false) === (b.isPlain ?? false) &&
  areSameOffers(a.offers, b.offers) && a.readOnly === b.readOnly && a.box?.name === b.box?.name && a.over?.name === b.over?.name && a.under?.instead === b.under?.instead;
const areSame = (a: readonly Section[], b: readonly Section[]): boolean => a.length === b.length && a.every((h, i) => isSame(h, b[i]));

export class Heads {
  private readonly window: Window;
  private readonly stand: Stand;
  /** For whom `shell` draws; not asked anything here. */
  private readonly column: Column;
  /** null: nothing stands over the column. */
  private readonly head: Head | null;
  private readonly held: Held;
  private readonly visit: () => Visit;
  /** The column stands in a cell: nothing is said over it. */
  private readonly isBare: boolean;
  /** `isNew`: with pages that come in just now. */
  private readonly show: (heads: readonly Section[], isNew: boolean) => void;
  private drawn: readonly Section[] = [];
  /** What stands between a page's title and its first row, by its section. */
  private readonly overs = new Map<number, DrawBox>();
  /** The section whose title is a line one writes in. */
  private written: number | null = null;
  /** How the block reads that is shown by itself. */
  private calledSo: string | undefined;

  constructor(window: Window, stand: Stand, held: Held, column: Column, isBare: boolean, head: Head | null, visit: () => Visit, show: (heads: readonly Section[], isNew: boolean) => void) {
    this.window = window;
    this.stand = stand;
    this.column = column;
    this.isBare = isBare;
    this.head = head;
    this.held = held;
    this.visit = visit;
    this.show = show;
  }

  /** In the first section nothing can be written. */
  get isReadOnly(): boolean {
    return (this.drawn[0]?.readOnly ?? null) !== null;
  }
  /** Nothing is drawn any more, or not yet. */
  forgets(): void {
    this.drawn = [];
  }
  /** Nothing can be written any more. */
  stop(): void {
    this.drawn = this.drawn.map((h) => ({ ...h, readOnly: h.readOnly ?? "" }));
    this.show(this.drawn, false);
  }

  /** null: nothing any more. What stood there stays, if something did. False: nothing is another. */
  puts(section: number, draw: DrawBox | null): boolean {
    if (!draw) return this.overs.delete(section);
    if (this.overs.has(section)) return false;
    this.overs.set(section, draw);
    return true;
  }
  /** His hand goes to the title, to write it. */
  writes(section: number): boolean {
    const page = this.window.pageOf(section);
    if (!page || page.read_only || page.day || !this.stand.roots.some((s) => s.section === section)) return false;
    this.writeIn(section);
    return true;
  }
  private writeIn(section: number | null): void {
    this.written = section;
    this.draw();
  }

  // --- what it says

  draw(): void {
    if (this.window.isGone || this.visit().isBefore) return; // those there are still the ones before, and the way back has the next one already
    const { window, column, stand } = this;
    const under = (foot: Foot | undefined): Section[] => (foot ? foot.parts.map((s) => this.ofFoot(foot, s)) : []);
    const { all } = stand;
    const heads = [
      ...stand.roots.flatMap(({ section, isZoomed }) => [this.isBare ? this.bare(section) : isZoomed ? this.ofBlock(section) : this.ofPage(section), ...under(stand.footOf(section))]),
      ...[...stand.allFeet].filter((f) => typeof f.under !== "number").flatMap(under),
      ...window.embeds.filter((e) => all.includes(e.within) && e.told !== e.section).map((e) => ({ ...this.bare(e.section), isEmbed: true, from: window.near.way(e.section).length ? said(e.page.name) : undefined })),
    ];
    const zoomed = this.isBare ? null : stand.zoomed();
    const isOld = areSame(heads, this.drawn);
    if (isOld && zoomed?.words === this.calledSo) return;
    this.calledSo = zoomed?.words;
    this.drawn = heads;
    if (!isOld) this.show(heads, this.held.hasFresh);
    if (!this.isBare) window.around.titled(column, heads.flatMap((h) => (h.title ? [pageName(h.title)] : [])), zoomed);
  }

  private bare(section: number): Section {
    return { ...BARE, section, readOnly: this.whyNot(section) };
  }
  private whyNot(section: number): string | null {
    const why = this.window.pageOf(section)?.read_only;
    return why ? (why === "Published" ? "" : whyReadOnly(why)) : null; // in a published site nobody has to be told
  }
  private offers(section: number): readonly Offer[] {
    const page = this.window.pageOf(section);
    return page ? this.window.around.offers(page) : [];
  }

  private ofPage(section: number): Section {
    const title = said(this.window.pageOf(section)?.name ?? pageName(""));
    const over = this.overs.get(section);
    const isNamed = this.head?.isOfOne() === true;
    const day = this.window.pageOf(section)?.day, { year, month, day: date } = now().day;
    const isToday = day?.year === year && day.month === month && day.day === date;
    const head: Section = { ...this.bare(section), isNamed, isDay: !!day, isToday, over: over ? { name: `over ${section}`, draw: over } : null };
    if (section === this.written) return { ...head, box: { name: `title ${section}`, draw: this.window.around.title(this.column, section, pageName(title), () => this.writeIn(null)) } };
    const offers = this.offers(section);
    return { ...head, title, offers: isNamed ? offers.filter((one) => !one.picture) : offers }; // those with a picture stand small behind a title
  }
  private ofBlock(section: number): Section {
    const { name = pageName(""), root_is_gone: isGone = false } = this.window.pageOf(section) ?? {};
    const isAway = isGone && !this.visit().arriving && !this.window.rows(section).length; // the row with the cursor stays till that is elsewhere (W5)
    const way = isAway ? null : this.window.near.way(section).slice(0, -1);
    const isNamed = this.head !== null && way !== null && !this.offers(section).some((one) => one.isSign); // only such a sign stands in the path, too
    if (way) this.head?.leads(way, section);
    const box = isNamed ? null : { name: JSON.stringify([name, way?.map((s) => [s.block, s.words])]), draw: this.window.around.way(this.column, section, name, way) };
    return { ...this.bare(section), section: isAway ? null : section, box };
  }
  private ofFoot({ under, instead }: Foot, { part, section }: Standing): Section {
    const row = typeof under === "number" ? null : { ...under, instead };
    return {
      ...BARE,
      section,
      isEmbed: row !== null,
      answer: part.boxed === undefined ? null : `${keyOf(under)} ${part.boxed}`,
      isPlain: part.isPlain === true,
      readOnly: section === null ? null : this.whyNot(section),
      under: row,
      box: part.box && { name: `${keyOf(under)} ${part.key}`, draw: part.box },
    };
  }
}
