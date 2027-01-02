// What links to a page, under it (chapter 04): the core says which blocks, the column shows each as a section to write in,
// and here is what stands between them: the head with its number, the names of the pages, the way down to a block.
import { type Accessor, createSignal, type JSX, type Setter, Show as When } from "solid-js";
import { isPublished } from "../channel";
import type { Core, Filters, PageName, Settings } from "../channel";
import { say, sayCount, sayNumber } from "../speech";
import type { Column, Part } from "../surface";
import { boxed, Lacks, sectionsOf } from "./entries";
import { keepFilters, type Narrowing, narrowedBy, openFilters } from "./filters";
import type { Frame } from "./frame";
import { answerTo, type Live } from "./leading";
import { Listed } from "./listed";
import { isSamePage } from "./names";
import { openTake } from "./take";
import type { Giver, Under } from "./under";
import "./references.css";

/** So many are shown at first, and so many more each time one asks for more. */
const FIRST = 20;
const MORE = 50;
const NONE: Filters = { with: [], without: [] };

/** The list under one page. */
export class References implements Giver {
  readonly page: PageName;
  private readonly given: Under;
  private readonly frame: Frame;
  private readonly column: Column;
  private readonly under: number;
  private readonly core: Core;
  private readonly changed: () => void;
  private most = FIRST;
  /** So many it has asked for: none while it is folded, only how many there are. */
  private wanted = FIRST;
  /** By which filters it has asked. */
  private asked = "";
  /** Words the list is narrowed by; `filters::` has no place for them, so they go with the list. */
  private words = "";
  private readonly answer: Live;
  private readonly list: Listed;
  private readonly allOpen: Accessor<boolean>;
  private readonly setAllOpen: Setter<boolean>;

  constructor(given: Under) {
    this.given = given;
    const { frame, core, column, section, page, changed } = given;
    [this.frame, this.core, this.column, this.under, this.page, this.changed] = [frame, core, column, section, page, changed];
    this.answer = answerTo(core, { changed: () => this.draw() });
    [this.allOpen, this.setAllOpen] = createSignal(true);
    const more = (): void => this.answer.most((this.wanted = this.most += MORE));
    this.list = new Listed({ frame, answer: this.answer, isFolded: (name) => this.isGroupFolded(name), fold: (name) => this.foldGroup(name), more, changed: () => this.draw() });
    this.ask();
  }

  end(): void {
    this.answer.end();
  }

  kept(): void {
    if (JSON.stringify(this.filters()) === this.asked) this.draw();
    else this.ask();
  }

  /** null: as the page says */
  private filters(): Filters | null {
    return this.frame.listOf(this.page)?.filters ?? null;
  }

  private ask(): void {
    const filters = this.filters();
    this.asked = JSON.stringify(filters);
    this.answer.replace({ LinksTo: { page: this.page, words: this.words, filters } }, (this.wanted = this.wants()));
  }

  private get settings(): Settings {
    return this.frame.settings;
  }

  /** How many there are; null: that is not known yet. */
  private count(): number | null {
    const answer = this.answer();
    if (!answer || answer.whole === "StillLooking") return null;
    return sectionsOf(answer).reduce((n, page) => n + page.blocks.length, answer.more);
  }

  private isNarrowed(): boolean {
    const filters = this.answer()?.filters;
    return this.words !== "" || (filters !== undefined && filters.with.length + filters.without.length > 0);
  }

  private narrowing(): Narrowing {
    return {
      page: this.page,
      words: this.words,
      filters: this.answer()?.filters ?? NONE,
      given: this.filters(),
      narrow: (words, filters) => {
        this.words = words;
        keepFilters(this.given, filters);
        this.ask();
        return { ...this.narrowing(), filters, given: filters };
      },
    };
  }
  private isFolded(): boolean {
    return this.frame.listOf(this.page)?.folded ?? (this.count() ?? 0) >= this.settings.references_fold_from;
  }
  private isGroupFolded(page: PageName): boolean {
    return this.frame.listOf(this.page)?.pages.some((p) => isSamePage(p, page)) ?? false;
  }

  private wants(): number {
    return this.isFolded() ? 0 : this.most;
  }
  private draw(): void {
    if (this.wanted !== this.wants()) this.answer.most((this.wanted = this.wants()));
    this.changed();
  }

  parts(): Part[] {
    const answer = this.answer();
    const isEmpty = answer !== null && !this.isNarrowed() && !sectionsOf(answer).length && !answer.more && answer.whole === "Yes" && !answer.not_read.length;
    if (!this.answer.failed() && (isEmpty || !answer)) return [];
    const head: Part = { key: "head", box: boxed(112, () => this.head()), shows: null, levels: null };
    return this.isFolded() ? [head] : [head, ...this.list.parts()];
  }

  // --- what is drawn between the blocks

  private head(): JSX.Element {
    const words = (): string => {
      const count = this.count();
      return count === null ? say("references.title") : sayCount("references.count", count);
    };
    return (
      <header class="references">
        <button class="list-name folds" title={words()} aria-expanded={!this.isFolded()} onClick={() => this.fold()}>
          {say("references.title")}
          <When when={this.count() !== null}>
            <span class="chip" aria-hidden="true">
              {sayNumber(this.count() ?? 0)}
            </span>
          </When>
        </button>
        <When when={!this.isFolded() && this.count()}>
          <button class="quiet open-all" onClick={() => this.foldEntries()}>
            {this.allOpen() ? say("references.foldAll") : say("references.unfoldAll")}
          </button>
        </When>
        <When when={!this.isFolded()}>
          <button class="quiet narrow" classList={{ drawn: !this.isNarrowed() }} title={say("references.narrow")} aria-pressed={this.isNarrowed()} onClick={() => openFilters(this.core, this.narrowing())}>
            <span>{this.isNarrowed() ? narrowedBy(this.words, this.answer()?.filters ?? NONE) : say("references.narrow")}</span>
          </button>
          <When when={!isPublished && this.count()}>
            <button class="quiet drawn take" title={say("take.export")} onClick={() => openTake(this.frame, { LinksTo: { page: this.page, words: this.words, filters: this.filters() } })}>
              <span>{say("take.export")}</span>
            </button>
          </When>
        </When>
        <Lacks answer={this.answer()} failed={this.answer.failed()} again={this.answer.retry} />
      </header>
    );
  }

  // --- what is pressed

  private fold(): void {
    const folded = !this.isFolded();
    this.frame.keepList(this.page, (list) => void (list.folded = folded));
  }

  private foldGroup(page: PageName): void {
    this.frame.keepList(this.page, (list) => void (list.pages = this.isGroupFolded(page) ? list.pages.filter((p) => !isSamePage(p, page)) : [...list.pages, page]));
  }

  private foldEntries(): void {
    this.setAllOpen(!this.allOpen());
    this.column.unfoldFeet(this.under, this.allOpen() ? Number.MAX_SAFE_INTEGER : 0);
  }
}
