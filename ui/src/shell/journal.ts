// The journal in one column (chapter 06): today, and the days before it, for as far as one scrolls. Which days there are the
// core answers, and says anew; what stands on the screen stays there whatever comes.
import { createEffect, createRoot } from "solid-js";
import type { Answer, Asking, Core, Day, Name, PageName, Where } from "../channel";
import { say } from "../speech";
import type { Column } from "../surface";
import { onNewDay, said, today } from "./days";
import { isSamePage } from "./names";
import "./journal.css";

/** So many days are shown at first, and so many more each time the end comes near. */
const FIRST = 7;
const MORE = 10;
/** More than so many go again when he is back at today, all but the first ones. */
const MANY = 30;
/** The end is near when less than so many heights of the column are left below. */
const NEAR = 2;
/** Reading that takes longer, in ms, is said where the template of the day may still come. */
const LONG = 1000;

export class Journal {
  /** The days to begin with: as many as it takes to where he was. */
  readonly first: Promise<readonly PageName[]>;
  private readonly core: Core;
  private readonly column: Column;
  private readonly element: HTMLElement;
  private asking: Asking;
  private most = FIRST;
  private isDown = false;
  private days: readonly Name[] = [];
  /** There are older ones than those shown. */
  private more = false;
  private begun = false;
  private come!: (names: readonly PageName[]) => void;
  private hasCome = false;
  private isOver = false;
  private readonly place: Where | null;
  private readonly hasTemplate: boolean;
  private readonly undo: () => void;
  private notice: HTMLElement | null = null;
  private stopNotice: (() => void) | null = null;
  /** Since the notice stands, he has seen what is below today. */
  private wasBelow = false;
  /** The next list has a new day that he is to see. */
  private isToShow = false;
  /** All is still being read, and today, on which nothing stands yet, may get its template then. */
  private mayBegin = 0;

  /** `goToday`: he wants to see today. `hasTemplate`: days begin with one. */
  constructor(core: Core, column: Column, element: HTMLElement, place: Where | null, goToday: () => void, hasTemplate: boolean) {
    [this.core, this.column, this.element] = [core, column, element];
    this.first = new Promise((resolve) => (this.come = resolve));
    [this.place, this.hasTemplate] = [place, hasTemplate];
    this.asking = this.ask(today());
    const newDay = onNewDay((day) => this.turns(day, goToday));
    const heard = new AbortController();
    element.addEventListener("scroll", () => this.scrolled(), { capture: true, signal: heard.signal });
    this.undo = () => (newDay(), heard.abort());
  }

  /** The column shows the first ones; from now on it is told of all others. */
  begin(): void {
    this.begun = true;
    this.tell();
  }

  /** What was typed for its days before they came is written there all the same, so these are asked for until they come. */
  end(): void {
    this.isOver = true;
    if (this.hasCome) this.asking.end();
    this.undo();
    this.isRead();
    this.hideNotice();
  }

  private scrolled(): void {
    if (!this.isAtToday()) this.wasBelow = true;
    else if (this.wasBelow && !this.mayBegin) this.hideNotice();
    const isBack = this.isDown && this.isAtToday();
    this.isDown = !this.isAtToday();
    if (isBack && this.begun && this.most > MANY) this.asking.most((this.most = FIRST + MORE)); // they come again as he scrolls
    else this.look();
  }

  /** Has the end come near? Only when all days shown are there, as before they have no height. */
  look(): void {
    if (this.isToShow && this.isFirst(this.column.told.given[0]?.name)) this.showFirst(); // its rows are drawn by now
    const box = this.scroller();
    if (!this.begun || !this.more || !box || this.column.told.given.length < this.days.length) return;
    if (box.scrollHeight - box.scrollTop - box.clientHeight > NEAR * box.clientHeight) return;
    this.more = false; // until the answer says it again
    this.asking.most((this.most += MORE));
  }

  private isFirst(day: PageName | undefined): boolean {
    const [first] = this.days;
    return day !== undefined && first !== undefined && isSamePage(day, first.name);
  }

  /** Today stands first on the screen. */
  isAtToday(): boolean {
    return (this.scroller()?.scrollTop ?? 0) <= 0;
  }

  private scroller(): Element | null {
    return this.element.querySelector(".cm-scroller");
  }

  private ask(day: Day): Asking {
    return this.core.ask({ Days: { today: day, ahead: false } }, this.most, (answer) => {
      // it broke down over the question: what is shown stays, and nobody waits for the first ones
      if (!answer || !("Names" in answer.rows)) return this.comes([]);
      this.days = answer.rows.Names;
      this.more = answer.more > 0;
      if (this.mayBegin && answer.whole !== "StillReading") this.isRead();
      if (this.begun) this.tell();
      else if (!this.hasCome) this.begins(answer);
    });
  }
  /** Not before the day is there on which he was. */
  private begins({ whole }: Answer): void {
    if (this.hasTemplate && !this.isOver && !this.mayBegin && whole === "StillReading" && this.days[0]?.page === null) this.mayBegin = window.setTimeout(() => this.puts(() => say("journal.templateMayCome")), LONG);
    const { place } = this;
    const isThere = !place || this.days.some((d) => isSamePage(d.name, place.top.page));
    if (isThere || (!this.more && whole !== "StillLooking")) this.comes(this.days);
    else if (this.more) this.asking.most((this.most *= 2));
  }
  private comes(days: readonly Name[]): void {
    this.hasCome = true;
    this.come(days.map((d) => d.name));
    if (this.isOver) this.asking.end();
  }

  private tell(): void {
    void this.column.days(this.days).then(() => this.look());
  }

  /** The first day comes into sight, if the row with the cursor stays in it. */
  private showFirst(): void {
    this.isToShow = false;
    const box = this.scroller();
    const row = document.getSelection()?.anchorNode?.parentElement?.closest(".cm-line");
    if (!box || !row || !box.contains(row)) return;
    const end = row.getBoundingClientRect().bottom + box.scrollTop;
    if (end <= box.getBoundingClientRect().bottom) box.scrollTop = 0;
  }

  /**
   * Midnight, waking from sleep, or a clock that was set. Who writes or reads stays where he is, nothing on the screen moves,
   * and it is said. Who had left the journal at today for another window, and comes back to it in the morning, finds the new
   * day; but a cursor left in the old one stays there, in sight (S190).
   */
  private turns(day: Day, goToday: () => void): void {
    const isLeft = document.hidden || !document.hasFocus();
    const cursorOn = this.column.selected.length ? this.column.pageHere() : null;
    const wasAtToday = this.isAtToday() || this.isFirst(cursorOn?.name);
    this.asking.end();
    this.most++;
    this.asking = this.ask(day);
    this.isRead();
    this.hideNotice();
    if (isLeft && wasAtToday && cursorOn === null) return goToday();
    this.isToShow = isLeft && wasAtToday;
    this.wasBelow = !this.isAtToday();
    this.puts(() => say("journal.newDay", { day: said(day, { dateStyle: "full" }) }), goToday);
  }

  /** Over the days, where it moves nothing; one at a time. */
  private puts(words: () => string, does?: () => void): void {
    this.hideNotice();
    const notice = document.createElement(does ? "button" : "div");
    notice.className = "journal-says";
    notice.role = does ? null : "status";
    this.stopNotice = createRoot((end) => {
      createEffect(() => void (notice.textContent = words()));
      return end;
    });
    if (does) notice.addEventListener("click", does);
    this.element.prepend(notice);
    this.notice = notice;
  }
  private isRead(): void {
    if (!this.mayBegin) return;
    clearTimeout(this.mayBegin);
    this.mayBegin = 0;
    this.hideNotice();
  }
  private hideNotice(): void {
    this.stopNotice?.();
    this.stopNotice = null;
    this.notice?.remove();
    this.notice = null;
  }
}

