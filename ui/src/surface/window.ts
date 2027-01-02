// One for each window: holds `near`, sends the wishes, gives each column what is to be drawn in it (W1, T2).
import type { Woken, Workspaces, Outside, Attach, BlockId, Seen, BackupId, BackupList, Begun, Bringing, CaptureKey, Caret, Compared, Core, DateKind, Device, Done, Embed, Expects, FirstCopy, FromWindow, GitStatus, GivenId, Heard, Holding, InTrash, Incoming, KeptText, Lacks, Moment, NeverCame, News, NoTheme, OldText, OldTextSeen, OwnStyles, StylesHeld, StylesOf, StylesWent, PageId, PageName, PluginFailed, PluginShown, ReadOnly, Reason, RestoreCut, Row, SectionPage, Settings, Shelf, Show, Shown, Stamped, Step, Told, Tray, Unsaved, Waiting, Waypoint, What, WouldDelete, WouldRestore, Zoomed, WhyThere } from "../channel";
import { alone, each } from "../channel";
import type { Aim } from "./act";
import { Clipboard } from "./clipboard";
import { Fallen, type FieldLeft, type Left, found, guard, hearFalls, leave, standsAt, wordsLeft } from "./fallen";
import { hasCome, hearHand } from "./hand";
import { Column } from "./column";
import type { Head } from "./column/heads";
import type { OnItsWay, Showing } from "./column/visit";
import type { Reference } from "./later";
import { Find, type Finding } from "./find";
import { Picture } from "./picture";
import { hearDrops } from "./dropping";
import { say } from "../speech";
import { type DrawBox, type DrawSlot, type Habits, type Offer, type Point, fallenTurn, hasWaited, pressAgain, type Turn, turnNow, type WaitingKey, wordsOf, writeIn } from "./glass";
import { said, Window as Near } from "./near/near.js";

/** So long without a word from the core, what is unanswered is sent again; the shorter time when the window is at the back (N13). */
const PATIENCE = 2_000;
const PATIENCE_AT_THE_BACK = 100;
/** After so long, in ms, he is told what keys, or a question about a page, wait for, and can let it be. No time ends the wait by itself (W6). */
export const SOON = 300;
/** After so long, in ms, a window that is to be closed says that it is still taking in what was typed. */
const TAKES_IN = 500;

/** What was clicked and leads elsewhere. */
export type Link = { readonly page: PageName } | { readonly block: GivenId } | { readonly address: string };

/** A page as it was at that moment. */
export interface Standing {
  readonly page: PageId;
  readonly name: PageName;
  /** By its path in the graph. */
  readonly file: string | null;
  /** Of a day: it keeps its name. */
  readonly isDay: boolean;
  /** Of the blocks that were asked for and all under them; none of one that isn't there. */
  readonly seen: readonly Seen[];
}

/** What deleting this page would take away. */
export type Deleting = WouldDelete & { readonly page: PageId };

/** Who waits for something: a column, or one who asks for a page (`standing`). */
export type Waiter = Column | (() => void);

/** What a window's surface says to what is round it. */
export interface Around {
  /** `step`: what was told is of this step of Undo. */
  told(told: readonly Told[], refused: readonly Reason[], step: Step | null): void;
  /** What was told of these steps can't be taken back by them any more. */
  stepsGone(steps: readonly Step[]): void;
  /** Their titles are not another page's any more. */
  settled(pages: readonly PageId[]): void;
  /** An act of this window changed these pages, and it doesn't show them. */
  elsewhere(pages: readonly PageId[], changed?: readonly (readonly [PageId, BlockId | null])[]): void;
  /** All pages whose files lack something for a while already. */
  unsaved(pages: readonly Unsaved[]): void;
  /** All texts that found no place on a page, once the core was asked for them, and then whenever they change (D8, C12). */
  kept(texts: readonly KeptText[]): void;
  /** The list one has asked for. */
  backups(all: BackupList): void;
  /** Those of other graphs. */
  shelves(all: { Ok: Shelf[] } | { Err: string }): void;
  /** What restoring this one would do. */
  /** A restore that ended in the middle; null: that is over. */
  restoreCut(cut: RestoreCut | null): void;
  /** The copy before the first write; null: there is nothing to say of it any more. */
  firstCopy(stands: FirstCopy | null): void;
  wouldRestore(it: { backup: BackupId; would: { Ok: WouldRestore } | { Err: string } }): void;
  /** The texts a page had, and one of them, as they were asked for. */
  oldTexts(all: { page: PageId; texts: OldTextSeen[]; failed: string | null }): void;
  oldText(one: { page: PageId; from: OldText; beside: { Ok: Compared[] } | { Err: string } }): void;
  /** The older versions were emptied, or why not. */
  emptied(how: { page: PageId | null; failed: string | null }): void;
  /** The pages whose sign says that words of the user's went, whenever that changes. */
  went(pages: readonly PageName[]): void;
  /** The answers to `Trash` and `FromTrash`. */
  trash(listed: { Ok: InTrash[] } | { Err: string }): void;
  fromTrash(file: { name: string; back: { Ok: string } | { Err: string }; page: PageName | null; is_beside: boolean }): void;
  /** The pages visited last in this graph, whenever that changes. */
  recent(pages: readonly PageName[]): void;
  /** The arrangements with names, and which this window has. */
  workspaces(all: Workspaces): void;
  woken(one: Woken): void;
  notWoken(): void;
  /** Another start of the program wants this seen here. */
  /** `block`: there on it. */
  go(to: Show, block: BlockId | null): void;
  /** Of a `tine://` link that wasn't followed: why it can't be, or, with the link, what it would lead to. */
  ofLink(says: string, link: string | null): void;
  history(status: GitStatus): void;
  /** Of another graph, that has no window any more, these pages are not in their files yet. */
  stillUnsaved(of: { readonly graph: string; readonly pages: readonly string[] }): void;
  /** Of the plugin with this name: why nothing came of what he chose, or why it was ended. */
  pluginFailed(name: string, why: PluginFailed): void;
  /** All that plugins add, whenever it has changed. */
  plugins(all: readonly PluginShown[]): void;
  /** The window says its last words. */
  leaves(): void;
  /** How the user wants to write, now; when that changes, `Window.anew` is to be called. */
  habits(): Habits;
  asVideo?(text: string): string | null;
  /** The styles he has written for this graph, whenever they are otherwise, or are switched off or on. */
  styles(own: OwnStyles): void;
  /** What he opens to write of them; and what came of something typed. */
  stylesHeld(held: StylesHeld): void;
  stylesWent(of: StylesOf, went: StylesWent): void;
  /** The settings of this device, whenever one of them was set. */
  device(all: Device): void;
  /** One could not be set, for this reason. */
  deviceNotSet(why: string): void;
  /** The address of a link may start another program or open a file: he is to see it and be asked. */
  askFirst(address: string): void;
  /** Another program has this page's file before what was typed last is in it. */
  openedAsBefore(page: PageName): void;
  /** Nothing on this computer has opened the address of a link. */
  noTheme(why: NoTheme): void;
  notOpened(address: string): void;
  /** A drawing could not be opened in its editor (none set, or it failed to start). */
  drawingNotOpened(file: string, kind: import("../channel").DrawingKind, program: string | null): void;
  /** The graph's attachments lie in this folder outside of it: he is to be asked whether that is right. null: no more. */
  attachments(outside: Outside | null): void;
  /** What of this window's acts the core holds back, whenever that changes (T17). */
  waiting(acts: readonly Waiting[]): void;
  /** The graph's settings, whenever they change. */
  settings(settings: Settings): void;
  /** This was written for a place that has not come: offered back for copying (W6). */
  homeless(text: string): void;
  /** The input method keeps the keys that a click waits for; or no longer. */
  silent(is: boolean): void;
  /** This is waited for, and he has not to: `end`. null: no longer. `by`: of whom there is one such thing at a time. */
  waitsFor(by: Waiter, on: OnItsWay | null, end: () => void): void;
  /** What was undone has put the cursor into this column: he goes on there. */
  goesOn(column: Column): void;
  /** The core or this window has broken down and saves nothing any more. `text`: everything it shows. */
  /** This window is the box for captures, and is on the screen again. */
  boxShown(): void;
  /** What it is about: the name of the page to which it goes, and where it goes without one. */
  slip(slip: { readonly to: string; readonly goes_to: PageName }): void;
  /** Whether the key for it holds in the whole system. */
  captureKey(now: CaptureKey): void;
  tray(now: Tray): void;
  /** It is to go into the tray, unless something in it waits for him. */
  hide(): void;
  /** The window is to be closed, and is still taking in what was typed, or waits only for these files. */
  takesIn(files: readonly string[]): void;
  /** The window is to be closed: what is written beside the columns goes to the core now. Else some of it has no answer yet, or he
   *  has to read that it was refused; `isTakenIn` hears of the end. */
  closes(): "goes" | "waits" | "unread";
  gone(text: string): void;
  /** `by`: how it was pressed, with which button and which keys held. */
  follow(link: Link, by: MouseEvent): void;
  /** This file could not be put beside the notes, for this reason; there is no link to it. */
  notAdded(name: string, why: string): void;
  /** These were on their way when Tine was ended the last time. */
  neverCame(files: readonly NeverCame[]): void;
  /** The page of this window had died, or `near` in it, and is loaded again. `isWhole`: nothing is missing. */
  cameBack(isWhole: boolean): void;
  /** `near` has fallen once more before he has done anything, and he is asked what to do. This is not saved. */
  notSaved(text: string): void;
  /** The clipboard has not taken what was to be copied or cut; nothing was removed. */
  notCopied(): void;
  /** What was to be cut is another text by now: it was only copied. */
  notCut(): void;
  /** `NoPlace`: there is neither a cursor nor a selection. */
  notPasted(why: Lacks | "NoPlace" | "Elsewhere" | { readonly isReadOnly: ReadOnly }): void;
  /** What was pasted into code has a line that ends it, so the rest is none. */
  codeEnds(): void;
  /** The date of this block was clicked; it stands there on the screen. */
  date(column: Column, aim: Aim, which: DateKind, at: ReturnType<Column["boxOf"]>): void;
  /** The time spent on this block was clicked. */
  worked(column: Column, aim: Aim): void;
  /** How many places refer to this block was clicked; `at`: where the block begins on the screen. */
  referred(column: Column, of: Holding, id: GivenId, at: ReturnType<Column["boxOf"]>): void;
  /** The language of the code block of this aim was clicked, or something beside its first line. */
  code(column: Column, aim: Aim, by: MouseEvent): void;
  /** The priority of this block was clicked. */
  priority(column: Column, aim: Aim, by: MouseEvent): void;
  /** Somebody wants to see what can be done with these blocks. */
  menu(column: Column, aim: Aim, at: Point): void;
  /** … or with this page, of which a link or tag in a text is. */
  menuOfPage(name: PageName, by: MouseEvent): void;
  /** … or with this reference to a block. */
  menuOfReference(column: Column, reference: Reference, at: Point): void;
  /** … or with the picture of this aim. */
  menuOfPicture(column: Column, aim: Aim, at: Point): void;
  /** The picture of this aim was clicked. */
  large(column: Column, aim: Aim): void;
  /** A picture that was removed with its file has left that where it was; or an Undo didn't get it back as it was. */
  fileStays(file: string, why: WhyThere): void;
  /** … or with the text where the cursor stands, or its selected letters. */
  menuInText(column: Column, at: Point): void;
  /** So many parents of the topmost row stay at the upper edge. */
  pins(): number;
  /** The bullet of this block was clicked. */
  open(column: Column, block: Holding, by: MouseEvent): void;
  /** Draws above the one block that this section shows what it stands under, from the top of its page down. null: the block is gone. */
  way(column: Column, section: number, page: PageName, way: readonly Waypoint[] | null): DrawBox;
  /** What a button behind the title of this page does; null: there is none. */
  offers(page: SectionPage): readonly Offer[];
  /** Draws the title of this page as a line to write in; `end`: it is a title again. */
  title(column: Column, section: number, page: PageName, end: () => void): DrawBox;
  /** This page has no file yet, so there is none to be shown. */
  noFile(page: PageName): void;
  /** A column shows pages of these names now, or they are called so by now; or it shows this one block. */
  titled(column: Column, names: readonly PageName[], zoomed: Zoomed | null): void;
  /** The one block that the column was to show is not found on its page. */
  lost(column: Column): void;
  /** These pages, shown or not, were called so and have the second name now. */
  renamed(number: number, pages: readonly (readonly [PageName, PageName])[]): void;
  /** `column.told.given` has changed: its pages, their names, or days that came later. */
  given(column: Column): void;
  /** `column.told.queries` has changed: rows on the screen or near it that hold a query. */
  queries(column: Column): void;
  /** Other grids do, or one has other rows or cells. */
  grids(column: Column): void;
  /** Something is begun before the cursor that a menu can complete; told after each letter of it. null: nothing any more. */
  begun(column: Column, begun: Begun | null): void;
  /** These letters are selected in a row. null: none any more. */
  selected(column: Column, part: { readonly from: Caret; readonly to: number } | null): void;
  /** Every key where one writes, before it means anything else: true, if a menu under the cursor took it (W12). */
  menuKey(name: string, time: number, column: Column): boolean | "waits";
  /** A key that is no letter and no moving about in this column, by its name (`nameOf`). False: it means nothing; so does a letter that has waited and finds no cursor. */
  key(name: string, column: Column): boolean;
  /** Draws what stands in a row of this column and is no text (W9). */
  drawSlot(column: Column): DrawSlot;
}

export class Window {
  private readonly life = new AbortController();
  readonly signal: AbortSignal = this.life.signal;
  readonly near: Near;
  readonly around: Around;
  /** Nothing more can be done here: the core has broken down, or `near` has fallen. */
  isGone = false;
  /** … and the page is to be loaded again. */
  private isFallen = false;
  /** This page was loaded because it had, and has all that was left for it. */
  private isWhole = false;
  /** Where the cursor is, as `near` has said it last. */
  private place: Stamped | null = null;
  private caret: Caret | null = null;
  private anchor: number | null = null;
  /** What `near` fell over and is no letter. */
  private unsent: Turn[] = [];
  /** Counts what has come of what he does: wishes that went to the core, and what is kept for the next page. */
  private deeds = 0;
  private readonly awaited: (() => void)[] = [];
  /** Something that had waited has gone to the core: a page that falls now hands over less than it was given. */
  private isFurther = false;
  /** The window is to be closed: no word is waited for. */
  private hurry = (): void => undefined;
  private finding: Find | null = null;
  private left = "";
  readonly clipboard: Clipboard;
  private readonly core: Core;
  private readonly columns: Column[] = [];
  private playsSoon = false;
  /** The turn of what all wait for: an answer of the core. */
  waitsFrom = 0;
  private hasWaited = false;
  /** The column whose cursor another has for what had waited there. */
  private lent: Column | null = null;
  private readonly asked = new Map<string, ((page: PageId) => void)[]>();
  private readonly namesAsked = new Map<PageId, ((name: PageName) => void)[]>();
  private readonly changes = new Map<PageId, number>();
  private readonly changesTold = new Set<(all: ReadonlyMap<PageId, number>) => void>();
  /** Answers are being given out: what is put under pages is drawn when all have theirs. */
  isTogether = false;
  private answersAsked = 0;
  /** The sections that stand in others (W14). */
  embeds: readonly Embed[] = [];
  private followed: readonly PageId[] = [];
  /** Each looks whether what it waits for has come. */
  private readonly coming = new Set<() => void>();
  /** Some act of this window waits for something in the core. */
  private holdsBack = false;
  private deletes = new Map<PageId, ((would: Deleting | null) => void)[]>();
  private heardAt = 0;
  private timer = 0;
  private whenAnswered: { readonly number: number; readonly come: () => void }[] = [];
  /** Who hears of a refusal alone, by the number of the wish. */
  private readonly hearing = new Map<number, (why: Reason | null) => void>();
  /** The last sign that has come (app/src/sign.rs): all keys pressed before it have come too (N13). */
  private sign = 0;
  /** The files on their way beside the notes. */
  private readonly bringing = new Set<Bringing & { readonly name: string }>();
  /** Before the window closes, what is typed in a field that belongs to a page goes into its text. */
  readonly fields: Set<() => Promise<void>> = new Set();
  private areFieldsRead = true;
  /** What the core and the user know of what the closing waits for. */
  private closesBehind = "";
  private isClosingSaid = false;
  /** Nothing is being taken in any more: he has to read what was refused. */
  private isUnread = false;
  /** The core asks for the last number, or that the window closes, each time behind a sign (T3, N13). */
  private asks: readonly { readonly request: number | "close"; readonly sign: number }[] = [];
  /** Since then the core was told that something may be to come. */
  private isGiven = false;

  constructor(core: Core, around: Around) {
    this.core = core;
    this.around = around;
    this.near = new Near(core.opening.hello);
    const ends = guard(this.near, (at) => void this.falls(at));
    this.clipboard = new Clipboard(core);
    core.onMessage(
      (next) => this.takeIn(next),
      (does) => this.together(does),
    );
    document.addEventListener("visibilitychange", () => this.frontOrBack());
    hearHand(core.opening.signs, (sign) => this.takeSign(sign));
    window.addEventListener("silent", (e) => around.silent((e as CustomEvent<boolean>).detail));
    for (const type of ["compositionstart", "beforeinput", "drop"] as const) window.addEventListener(type, () => this.given(), true);
    hearDrops((at) => this.columnAt(at), () => say("notice.notPasted.Elsewhere"), (files, at) => this.dropped(files, at));
    hearFalls((at) => {
      ends();
      void this.falls(at);
    });
  }

  /** `head`: of what stands over it and says what it shows. */
  column(parent: HTMLElement, head: Head | null = null): Column {
    const column = new Column(parent, this, false, null, head);
    this.columns.push(column);
    return column;
  }

  /** Something of this page is on the screen, in another column than this. */
  isInEye(page: PageId, but: Column): boolean {
    let is = false;
    this.each((column) => void (is ||= column !== but && column.isInEye(page)));
    return is;
  }
  /** Whatever all columns do is done in this way: a fault of ours in one is a matter of that one (W17). */
  each(does: (column: Column) => void): void {
    for (const column of [...this.columns]) if (this.columns.includes(column)) this.in(column, does);
  }
  private in(column: Column, does: (column: Column) => void): void {
    column.draws(() => void does(column));
  }

  /** To write the words of one block, in a cell of a table; `keys` it is asked first. */
  cell(parent: HTMLElement, keys: (name: string) => boolean): Column {
    const column = new Column(parent, this, false, keys);
    this.columns.push(column);
    return column;
  }

  /**
   * This block with all under it, or its words alone, as a column would show it, for as long as nobody goes there: a column costs as much as
   * thirty of these, at rest too. Nothing in it reacts.
   */
  picture(parent: HTMLElement, page: PageId, block: BlockId, isWords = false): Picture {
    this.drawsAtRest ??= new Column(document.createElement("div"), this, true);
    const section = isWords ? this.near.show_words(page, block) : this.near.show_block(page, block);
    const picture = new Picture(this.drawsAtRest.atRest(parent, section), section, this, () => this.pictures.delete(picture));
    this.pictures.add(picture);
    this.follow();
    return picture;
  }
  private readonly pictures = new Set<Picture>();
  /** Of no page and never on the screen: only what it knows of looks is asked. */
  private drawsAtRest: Column | null = null;

  /** `Around.habits` has changed what is to be seen. */
  anew(): void {
    for (const picture of this.pictures) picture.draw();
    this.each((column) => column.anew());
  }

  /** Fonts, sizes or the width of the text are about to change. What is answered is called when they have: what he looks at is then where it was. */
  keepsInSight(): () => void {
    const back = this.columns.map((column) => column.keepsInSight());
    return () => back.forEach((brings) => brings());
  }

  /** These keys were pressed for pages that are not to be seen when they come: they are written there out of sight. */
  aside(names: readonly PageName[] | Promise<readonly PageName[]>, showing: Showing): Column {
    const column = new Column(document.createElement("div"), this, true);
    this.columns.push(column);
    void column.show(names, showing);
    return column;
  }

  /**
   * What was undone has put the cursor there. What he has typed since is for there, up to the next place that he has chosen, in
   * whichever column; and he goes on there himself, unless he has chosen one.
   */
  goesOn(column: Column): void {
    const [others, from] = [this.columns.filter((c) => c !== column), this.waitsFrom];
    const next = Math.min(...this.columns.map((c) => c.nextPlace(from)));
    const typed = others.flatMap((c) => c.yields(from, next));
    if (next === Infinity) this.around.goesOn(column);
    else this.lends(column);
    column.takesOver(typed);
  }

  /** What is typed goes there from now on. */
  keysGoTo(column: Column): void {
    this.each((other) => other !== column && other.keysGoElsewhere());
  }
  /**
   * These keys have waited, and are for what has the focus by now: another column, a box, a field. Each may lead elsewhere
   * again. What nobody takes is offered back.
   */
  leads(keys: readonly Turn[]): void {
    const left: string[] = [];
    const presses = (key: Turn): boolean => {
      const on = document.activeElement;
      const column = on instanceof HTMLElement && on.isContentEditable ? this.columns.find((c) => c.holds(on)) : undefined;
      column?.takesOver([key]);
      return column !== undefined;
    };
    for (const key of keys) {
      if (presses(key)) continue;
      const { what, n } = key;
      const words = what instanceof KeyboardEvent ? pressAgain(document.activeElement ?? document.body, what) : (what as string);
      if (words !== null && !presses({ n, what: words }) && !writeIn(document.activeElement ?? document.body, words)) left.push(words);
    }
    if (left.length) this.homeless(wordsOf(left));
  }
  /** Found no place: he has it back, in one piece what was played in one go. */
  homeless(words: string): void {
    if (!this.left) queueMicrotask(() => {
      const all = this.left.trim();
      this.left = "";
      if (all) this.around.homeless(all);
    });
    this.left += words;
  }

  /**
   * What has waited is done when all it waited for is drawn, one after the other in the order of the hand, whichever column it is
   * for. What waits for a page or the clipboard holds up its own column only.
   */
  plays(): void {
    if (this.playsSoon) return;
    this.playsSoon = true;
    queueMicrotask(() => {
      this.playsSoon = false;
      const first = (a: Column | null, b: Column): Column | null => (b.next !== null && (a === null || b.next < a.next!) ? b : a);
      for (let next: Column | null; !this.isGone && (next = this.columns.reduce(first, null)); ) this.in(next, (column) => column.playsNext());
      if (this.isGone) return;
      this.each((column) => column.rested());
      if (!this.waits) this.givesBack();
      this.isTakenIn();
    });
  }
  /** A window has only one cursor: this column takes it for what has waited, and he gets it back where he is. */
  lends(to: Column): void {
    this.lent ??= this.columns.find((c) => c !== to && c.hasKeys && c.cursorNow) ?? null;
  }
  get isLent(): boolean {
    return this.lent !== null;
  }
  /** Not if he has gone on elsewhere since. */
  givesBack(): void {
    const { lent } = this;
    this.lent = null;
    if (!lent?.hasKeys || !this.columns.includes(lent)) return;
    this.each((other) => other !== lent && other.leavesCursor());
    if (!lent.cursorNow) lent.returns("stays");
  }

  /** Seeks in all that is open; one search at a time. `from`: where the user is. */
  find(from: Column | null, tell: (now: Finding) => void): Find {
    this.finding?.end();
    return (this.finding = new Find(this, () => this.columns, from, tell));
  }

  /** The column at this point of the screen. */
  columnAt({ clientX, clientY }: Point): Column | null {
    const element = document.elementFromPoint(clientX, clientY);
    return this.columns.find((c) => c.holds(element)) ?? null;
  }

  /** The column is gone from the window. */
  without(column: Column): void {
    this.columns.splice(this.columns.indexOf(column), 1);
    this.follow();
  }

  /** `Around.offers` answers otherwise now. */
  offersAnew(): void {
    this.each((column) => column.offersAnew());
  }

  /** What he asks for in a place that is gone by then is never answered: whatever was to come after it doesn't. */
  private lookup<K, V>(all: Map<K, ((value: V) => void)[]>, key: K, place: AbortSignal, asks: FromWindow): Promise<V> {
    return new Promise((come) => {
      all.set(key, [...(all.get(key) ?? []), (value) => place.aborted || come(value)]);
      this.core.tell(asks);
    });
  }

  /** Every name leads to a page, also one that has no file yet (P6). */
  page(name: PageName, place: AbortSignal): Promise<PageId> {
    return this.lookup(this.asked, said(name), place, { PageOf: name });
  }

  /** What a page is called, also one that this window doesn't show (W7). */
  nameOf(page: PageId, place: AbortSignal): Promise<PageName> {
    return this.lookup(this.namesAsked, page, place, { NameOf: page });
  }

  /** What deleting it would take away, with all that was typed here until now. */
  async wouldDelete(name: PageName, place: AbortSignal): Promise<Deleting | null> {
    const page = (await this.standing(name, place))?.page;
    if (page === undefined) return null;
    return this.lookup(this.deletes, page, place, { WouldDelete: page });
  }

  /**
   * A page as it stands now, also one that no column shows: for a question about it, and then the act (C6).
   * `null`: the user has let it be, as its file did not answer.
   */
  async standing(name: PageName, place: AbortSignal, blocks: readonly BlockId[] = []): Promise<Standing | null> {
    this.each((column) => column.settle());
    const id = await this.page(name, place);
    const section = this.near.show(id);
    this.follow();
    return new Promise((come) => {
      const end = (standing: Standing | null): void => {
        if (!this.coming.delete(look)) return;
        clearTimeout(timer);
        this.around.waitsFor(look, null, () => {});
        this.near.hide(section);
        this.follow(); // else the page would not come again when it is asked for once more
        if (!place.aborted) come(standing);
      };
      const look = (): void => {
        const page = this.near.page(section);
        if (page && !page.waiting) end({ page: page.page, name: page.name, file: page.file, isDay: page.day !== null, seen: this.near.seen(section, [...blocks]) });
      };
      const timer = setTimeout(() => this.around.waitsFor(look, { page: name }, () => end(null)), SOON);
      place.addEventListener("abort", () => end(null), { once: true });
      this.coming.add(look);
      look();
    });
  }

  /**
   * Where a block stands and how it reads: `told` hears it now and at each change, also if no column shows it; null: it is
   * not on its page. Answers with what ends it.
   */
  whereIs({ page, nth, print, id, block }: Zoomed, told: (now: Zoomed | null) => void): () => void {
    let section: number | null = null;
    let isOver = false;
    const look = (): void => {
      const now = this.near.page(section!);
      if (!now || now.waiting) return;
      const step = now.root_is_gone ? undefined : this.near.way(section!).at(-1);
      told(step ? { page: now.name, ...step } : null);
    };
    void this.page(page, this.signal).then((its) => {
      if (isOver) return;
      section = block === null ? this.near.show_sought(its, nth, print, id) : this.near.show_block(its, block);
      this.follow();
      this.coming.add(look);
      look();
    });
    return () => {
      isOver = true;
      if (section === null) return;
      this.coming.delete(look);
      this.near.hide(section);
      this.follow();
    };
  }

  /** When each page with a file was last changed, in ms since 1970: `told` hears it when it is known and at each change. Answers with what ends it. */
  lastChanges(told: (all: ReadonlyMap<PageId, number>) => void): () => void {
    if (!this.changesTold.size) this.core.tell({ LastChanges: true });
    else if (this.changes.size) told(this.changes);
    this.changesTold.add(told);
    return () => {
      if (!this.changesTold.delete(told) || this.changesTold.size) return;
      this.core.tell({ LastChanges: false });
      this.changes.clear();
    };
  }

  /** Tells the core which pages this window follows, if they are others than before: those shown, and those with something unanswered. */
  follow(): void {
    this.finding?.changed();
    for (const source of this.near.sought()) this.core.tell("Page" in source ? { PageOf: source.Page } : { PageOfBlock: source.Block });
    const pages = this.near.follows();
    if (pages.length === this.followed.length && pages.every((p, i) => p === this.followed[i])) return;
    this.followed = pages;
    this.core.tell({ Listen: pages });
  }

  /** `section`: where its targets were seen. */
  wish(what: What, expects: Expects, from: Column | null, section: number | null): Shown {
    const done = this.tries(() => this.near.wish(what, expects, section, [...(from?.selected ?? [])], now()));
    if (done) return this.did(done, from);
    this.keeps({ wish: what, section: 0, sees: "cursorIfMoved", expects });
    return NOTHING;
  }

  /** True when it was accepted. A refusal is told as that of any wish is, unless `asks` has a question about it. */
  async accept(what: What, asks: (why: Reason) => Promise<boolean> | null = () => null, section?: number): Promise<boolean> {
    const why = await this.wishToHear(what, undefined, section);
    if (why === null) return true;
    const answer = asks(why);
    if (!answer) this.around.told([], [why], null);
    return answer ?? false;
  }

  /** What becomes of it, when the core has answered; null: it is done. A refusal is told to nobody else. `made` hears at once in which
   *  block the act leaves the cursor; null: that is not known here, or it is refused. */
  wishToHear(what: What, made: (block: BlockId | null) => void = () => {}, section?: number): Promise<Reason | null> {
    const done = this.tries(() => this.near.wish(what, "Nothing", section, [], now()));
    if (!done) {
      this.keeps({ wish: what, section: 0, sees: "stays" });
      return new Promise(() => undefined); // nobody will be there to hear it
    }
    const { submit, shown } = done;
    const [mine] = submit;
    this.did({ submit, shown: { ...shown, refused: [] } }, null);
    made(shown.made);
    if (!mine) return Promise.resolve(shown.refused[0] ?? null);
    return new Promise((come) => this.hearing.set(mine.number, come));
  }

  /** How many wishes were sent, or kept; and when the next one is. */
  get submitted(): number {
    return this.deeds;
  }
  submits(): Promise<void> {
    return new Promise((come) => this.awaited.push(come));
  }

  /** Sends what was wished, if anything, asks for what has come to light, and draws in the other columns; what `from` has to draw comes back.
   *  Sent first of all: whatever fails in drawing then costs no letter (W16, W17). */
  did(done: Done, from: Column | null): Shown {
    for (const submission of done.submit) this.core.tell({ Submit: submission });
    this.deeds += done.submit.length;
    if (done.submit.length) for (const come of this.awaited.splice(0)) come();
    this.isFurther ||= done.submit.length > 0 && hasWaited();
    this.knows(done.shown);
    this.tries(() => {
      if (done.submit.length) this.watch();
      this.follow();
      this.share(done.shown, from);
    });
    return done.shown;
  }

  rows = (section: number): Row[] => this.near.rows(section);
  /** The section in which this one stands: itself, or for an embed another. */
  within = (section: number): number => this.embeds.find((e) => e.section === section)?.within ?? section;
  pageOf = (section: number): SectionPage | null => this.near.page(section);

  /** The composition in a column is over. */
  release(from: Column): Shown {
    return this.did({ submit: [], shown: this.near.release() }, from);
  }

  /** What changed nothing but how it is looked at: no wish goes to the core. */
  looked(shown: Shown, from: Column | null): Shown {
    this.knows(shown);
    this.share(shown, from);
    return shown;
  }

  // --- what comes

  /** News for `near` that come one after the other are drawn in one go. */
  private takeIn(next: () => Heard | undefined): void {
    this.heardAt = performance.now();
    if (this.isFallen) {
      // the next page hears all of it anew
      for (let heard = next(); heard !== undefined; heard = next()) if (typeof heard === "object" && "Closing" in heard) this.hurry();
      return;
    }
    const heard: Shown[] = [];
    for (let message = next(); message; message = next()) {
      if (typeof message === "object" && "NearPage" in message) {
        // He has gone on: nothing here needs it, as `near.pages()` names also what has no answer yet. Followed again later, it comes whole again.
        if (this.followed.includes(message.NearPage.page)) heard.push(this.hear(message.NearPage.news));
        continue;
      }
      const news = this.forNear(message);
      if (news === null) {
        this.shareAll(heard.splice(0));
        this.take(message);
      } else heard.push(this.hear(news));
    }
    this.shareAll(heard);
  }

  /** While this runs, no column draws what is put under pages and rows; then each does once. */
  private together(does: () => void): void {
    this.isTogether = true;
    try {
      does();
    } finally {
      this.isTogether = false;
      this.each((column) => column.drawFeet());
    }
  }

  /** What `near` is to hear of this message, if nothing but that comes of it for what is on the screen. */
  private forNear(message: Heard): string | null {
    if (typeof message === "string") return null;
    if ("Near" in message) return message.Near;
    if (!("News" in message)) return null;
    const { News: news } = message;
    if ("Named" in news) this.named(news.Named);
    else if ("Waits" in news) this.holdsBack = true;
    else if (!("BlockIs" in news)) return null;
    return JSON.stringify(news);
  }

  private take(message: Heard): void {
    if (message === "Gone") this.gone();
    else if (message === "BoxShown") this.around.boxShown();
    else if (message === "Hide") this.around.hide();
    else if (message === "CameBack") this.around.cameBack(this.isWhole);
    else if (message === "NotWoken") this.around.notWoken();
    else if (message === "AllRead") document.documentElement.dataset.ready = "complete"; // for the timing (`perf/`)
    else if ("CloseWithoutFiles" in message) {
      const sign = message.CloseWithoutFiles;
      const others = this.asks.filter((a) => a.request !== "close");
      this.asks = [...others, { request: "close", sign }]; // he may have typed since he closed it first
      this.stopFiles(() => true);
      this.isTakenIn();
    }
    else if ("Closing" in message) this.close(message.Closing);
    else if ("CaptureKey" in message) this.around.captureKey(message.CaptureKey);
    else if ("Tray" in message) this.around.tray(message.Tray);
    else if ("YourLast" in message) this.isAsked(message.YourLast.request, message.YourLast.sign);
    else if ("LastChanges" in message) {
      for (const [page, time] of message.LastChanges) time === null ? this.changes.delete(page) : this.changes.set(page, time);
      each(this.changesTold, (told) => told(this.changes));
    }
    else if ("Device" in message) this.around.device(message.Device);
    else if ("OwnStyles" in message) this.around.styles(message.OwnStyles);
    else if ("DeviceNotSet" in message) this.around.deviceNotSet(message.DeviceNotSet);
    else if ("AskFirst" in message) this.around.askFirst(message.AskFirst);
    else if ("NoFile" in message) this.around.noFile(message.NoFile);
    else if ("OpenedAsBefore" in message) this.around.openedAsBefore(message.OpenedAsBefore);
    else if ("StylesHeld" in message) this.around.stylesHeld(message.StylesHeld);
    else if ("StylesWent" in message) this.around.stylesWent(...message.StylesWent);
    else if ("NoTheme" in message) this.around.noTheme(message.NoTheme);
    else if ("NotOpened" in message) this.around.notOpened(message.NotOpened);
    else if ("DrawingNotOpened" in message) this.around.drawingNotOpened(message.DrawingNotOpened.file, message.DrawingNotOpened.kind, message.DrawingNotOpened.program);
    else if ("Attachments" in message) this.around.attachments(message.Attachments);
    else if ("Dropped" in message) this.dropped(message.Dropped.files, { clientX: message.Dropped.x, clientY: message.Dropped.y });
    else if ("NotAdded" in message) this.around.notAdded(...message.NotAdded);
    else if ("WaitsFor" in message) this.around.takesIn(message.WaitsFor);
    else if ("NeverCame" in message) this.around.neverCame(message.NeverCame);
    else if ("Go" in message) this.around.go(...message.Go);
    else if ("OfLink" in message) this.around.ofLink(message.OfLink.says, message.OfLink.link);
    else if ("StillUnsaved" in message) this.around.stillUnsaved(message.StillUnsaved);
    else if ("PluginFailed" in message) this.around.pluginFailed(...message.PluginFailed);
    else if ("Plugins" in message) this.around.plugins(message.Plugins);
    else if ("Git" in message) this.around.history(message.Git);
    else if ("Recent" in message) this.around.recent(message.Recent);
    else if ("Workspaces" in message) this.around.workspaces(message.Workspaces);
    else if ("Woken" in message) this.around.woken(message.Woken);
    else if ("WordsWent" in message) this.around.went(message.WordsWent);
    else if ("News" in message) this.heard(message.News);
  }

  /** Comes when the core has answered what was wished last. */
  answered(): Promise<void> {
    return new Promise((come) => {
      this.whenAnswered.push({ number: this.near.last_number(), come });
      this.tellAnswered();
    });
  }

  private tellAnswered(): void {
    if (!this.whenAnswered.length && !this.hearing.size) return;
    const waiting = new Set(this.near.unanswered().map((s) => s.number));
    for (const [number, come] of this.hearing) if (!waiting.has(number)) this.hearing.delete(number), come(null);
    for (const { number, come } of this.whenAnswered) if (!waiting.has(number)) come();
    this.whenAnswered = this.whenAnswered.filter((w) => waiting.has(w.number));
  }

  /** Files that wait for an act which was called off are stopped with it. */
  private hear(news: string): Shown {
    const unanswered = this.bringing.size ? this.near.unanswered() : [];
    const shown = this.near.hear(news);
    this.knows(shown);
    for (const { number, wish } of unanswered) {
      if (!shown.called_off.includes(number) || !("Attach" in wish.what)) continue;
      const numbers = wish.what.Attach.files.map((f) => f.number);
      this.stopFiles((number) => numbers.includes(number));
    }
    const come = this.hearing.get(shown.refused_by ?? -1);
    if (!come) return shown;
    this.hearing.delete(shown.refused_by!);
    come(shown.refused.at(-1)!);
    return { ...shown, refused: [] };
  }

  /** Each on what the last has left. */
  private shareAll(heard: readonly Shown[]): void {
    if (!heard.length) return;
    this.draw(heard.reduce(inOne), null);
    for (const shown of heard) this.say(shown);
    this.tellAnswered();
    this.follow();
    each(this.coming, (look) => look());
    if (!this.holdsBack) return;
    const waiting = this.near.waiting();
    this.holdsBack = waiting.length > 0;
    this.around.waiting(waiting);
  }

  private heard(news: News): void {
    if ("Next" in news) this.again(news.Next.number);
    else if ("Unsaved" in news) this.around.unsaved(news.Unsaved);
    else if ("StepsGone" in news) this.around.stepsGone(news.StepsGone);
    else if ("Renamed" in news) this.around.renamed(news.Renamed.number, news.Renamed.pages);
    else if ("Settings" in news) {
      this.around.settings(news.Settings);
      this.shareAll([this.hear(JSON.stringify(news))]);
    } else if ("Kept" in news) this.around.kept(news.Kept);
    else if ("Backups" in news) this.around.backups(news.Backups);
    else if ("Slip" in news) this.around.slip(news.Slip);
    else if ("Shelves" in news) this.around.shelves(news.Shelves);
    else if ("RestoreCut" in news) this.around.restoreCut(news.RestoreCut);
    else if ("FirstCopy" in news) this.around.firstCopy(news.FirstCopy);
    else if ("WouldDelete" in news) this.wouldBeDeleted(news.WouldDelete);
    else if ("WouldRestore" in news) this.around.wouldRestore(news.WouldRestore);
    else if ("OldTexts" in news) this.around.oldTexts(news.OldTexts);
    else if ("OldText" in news) this.around.oldText(news.OldText);
    else if ("Emptied" in news) this.around.emptied(news.Emptied);
    else if ("Trash" in news) this.around.trash(news.Trash);
    else if ("FileStays" in news) this.around.fileStays(news.FileStays.file, news.FileStays.why);
    else if ("FromTrash" in news) this.around.fromTrash(news.FromTrash);
  }

  private wouldBeDeleted({ page, would }: { readonly page: PageId; readonly would: WouldDelete | null }): void {
    for (const come of this.deletes.get(page) ?? []) come(would && { page, ...would });
    this.deletes.delete(page);
  }

  private named({ name, page }: { readonly name: PageName; readonly page: PageId }): void {
    for (const come of this.asked.get(said(name)) ?? []) come(page);
    for (const come of this.namesAsked.get(page) ?? []) come(name);
    this.asked.delete(said(name));
    this.namesAsked.delete(page);
  }

  private share(shown: Shown, from: Column | null): void {
    this.draw(shown, from);
    this.say(shown);
  }

  private draw(shown: Shown, from: Column | null): void {
    this.finding?.changed();
    if (shown.embeds) this.embeds = this.near.embeds();
    for (const { section } of shown.rows) for (const picture of this.pictures) if (picture.section === section) picture.draw();
    this.each((column) => {
      if (column !== from) column.shown(shown);
      column.seen();
    });
  }

  /** What the user is told of it: of each step by itself, for each has its own Undo. */
  private say({ told, refused, step, settled, elsewhere, changed_there, asks_answers }: Shown): void {
    if (told.length || refused.length) this.around.told(told, refused, step);
    if (settled.length) this.around.settled(settled);
    if (elsewhere.length) this.around.elsewhere(elsewhere, changed_there);
    if (asks_answers) this.asksAnswers();
  }

  /** What Undo has brought back may stand in an answer: of several Undos the last one says when none is on its way. */
  private asksAnswers(): void {
    const mine = ++this.answersAsked;
    this.core.answersStand(() => {
      if (mine !== this.answersAsked) return;
      // behind all that came with it, and is drawn together
      queueMicrotask(() => {
        if (this.isGone) return;
        const shown = this.near.answers_stand();
        this.knows(shown);
        this.shareAll([shown]);
      });
    });
  }

  private gone(): void {
    if (this.isGone) return;
    this.isGone = true;
    this.life.abort();
    clearTimeout(this.timer);
    this.around.gone(this.columns.map((c) => alone(() => c.stop()) ?? c.text()).join("\n\n"));
  }

  // --- when `near` has fallen (W16)

  /** Does it, unless `near` has fallen or falls over it: null. */
  tries<T>(does: () => T): T | null {
    try {
      return does();
    } catch (why) {
      if (why instanceof Fallen) return null;
      throw why;
    }
  }
  /** Does it. False: `near` has fallen, and nothing has come of it. */
  comesOf(does: () => void): boolean {
    const { deeds } = this;
    return this.tries(() => (does(), true)) ?? this.deeds > deeds;
  }
  /** It is done in the next page. */
  keeps(one: WaitingKey): void {
    this.unsent.push(fallenTurn(one));
    this.hasKept();
  }
  hasKept(): void {
    this.deeds++;
  }
  /** A wish has to be answered before one sees where the cursor is: for all columns, also one that has begun since (W6). */
  get waits(): boolean {
    return !this.isGone && (this.tries(() => this.near.waits()) ?? false);
  }
  /** Where the cursor of this window is, in whichever column. */
  get cursor(): Pick<Shown, "caret" | "anchor"> {
    return { caret: this.caret, anchor: this.anchor };
  }
  private knows({ place, caret, anchor }: Shown): void {
    [this.place, this.caret, this.anchor] = [place, caret, anchor];
    this.waitsNow();
    alone(() => standsAt(place, caret));
  }
  /** Something was heard, or he has left a page for which an Undo waited: the keys go on, also where nothing is drawn of it. Not from `follow`:
   *  who only ends looking at something is to play no key (H3). */
  waitsNow(): void {
    const { waits, hasWaited } = this;
    this.hasWaited = waits;
    if (waits && !hasWaited) this.waitsFrom = turnNow();
    if (!waits && hasWaited) this.plays();
  }

  /**
   * It is not asked any more. All that it had answered is told already; what is still to come waits, and is left for the page that the app
   * loads in place of this one, as soon as all is here that was given to this one.
   */
  private async falls(at: string): Promise<void> {
    if (this.isGone) return;
    this.isGone = this.isFallen = true;
    this.life.abort();
    clearTimeout(this.timer);
    for (const column of this.columns) alone(() => column.falls());
    await undefined; // what it has fallen over comes to its end first
    alone(() => this.around.leaves());
    // the input method would go on with its word in the next page, where it does not stand
    const hurry = new Promise<void>((come) => (this.hurry = come));
    for (const column of this.columns) await Promise.race([column.wordEnds(), hurry]);
    await this.core.fell(at).then(hasCome).catch(reportError);
    const all = this.columns.flatMap((c) => alone(() => c.left(this.place, this.caret)) ?? []);
    const front = all.find((one) => one.isFront) ?? { place: null, page: null, stood: null, isFront: true, waiting: [] };
    const left = [{ ...front, waiting: [...this.unsent, ...front.waiting].sort((a, b) => a.n - b.n) }, ...all.filter((one) => one !== front)];
    // what only this page can bring is brought to its end first; the app goes on with the rest
    const lost: string[] = [];
    await Promise.all([...this.bringing].map((file) => file.offered ?? file.end.catch(() => lost.push(file.name))));
    const hasLeft = alone(() => (leave(left, lost), true)) ?? false;
    const files = [...this.bringing].filter((file) => file.offered !== null);
    if (await this.core.comesAgain(hasLeft, this.isFurther, at, files).catch((why: Error) => (reportError(why), false))) location.reload();
    else this.around.notSaved(wordsLeft(left.flatMap((one) => one.waiting.map(({ what }) => what))));
  }

  /** What the page before this one has left is done here, in the column with the keys or out of sight, before all that comes now. */
  /** Answers with the field that had the keys, if one had. */
  takesUp(front: Column): FieldLeft | null {
    const before = found();
    if (!before) return null;
    for (const left of before.left) {
      if (left.isFront) front.takesUp(left);
      else this.takesUpAside(left);
    }
    this.isWhole = before.isWhole;
    for (const name of before.lost) this.around.notAdded(name, "");
    if (before.again) this.around.homeless(before.again);
    return before.field;
  }
  takesUpAside(left: Left): void {
    if (!left.waiting.length) return;
    if (left.page === null) return this.homeless(wordsOf(left.waiting.map(({ what }) => what)));
    this.aside(this.nameOf(left.page, this.signal).then((name) => [name]), {}).takesUp(left);
  }

  // --- files

  /** On the page, or nowhere. */
  private dropped(files: readonly Incoming[], at: Point): void {
    if (!files.length || this.columnAt(at)?.drops(files, at)) return;
    this.around.notPasted("Elsewhere");
    this.leave(files);
  }

  /** There is no place for them. */
  leave(files: readonly Incoming[]): void {
    for (const file of files) this.core.leave(file);
  }

  /** The wish goes out at once and waits in the core for the files (T17): so Undo has it in its place, and no key waits. */
  attach(files: readonly Incoming[], to: Omit<Attach, "files">, from: Column, section: number, after?: (file: string) => void): void {
    const all = files.map((file) => ({ name: file.name, ...this.core.bring(file) }));
    const what = { Attach: { ...to, files: all.map(({ name, number }) => ({ number, name, file: null })) } };
    if (this.columns.includes(from)) from.transfer.attached(what, section);
    else this.wish(what, "Nothing", null, null);
    for (const file of all) void this.untilBrought(file, after);
  }

  /** He knows that they don't come. */
  private stopFiles(which: (number: number) => boolean): void {
    for (const file of [...this.bringing]) {
      if (!which(file.number)) continue;
      this.bringing.delete(file);
      file.stop();
    }
  }

  private async untilBrought(file: Bringing & { readonly name: string }, after?: (file: string) => void): Promise<void> {
    this.bringing.add(file);
    try {
      const saved = await file.end;
      if (saved && this.bringing.has(file)) after?.(saved);
    } catch (why) {
      if (this.bringing.has(file)) this.around.notAdded(file.name, typeof why === "string" ? why : "");
    } finally {
      this.bringing.delete(file);
      this.isTakenIn();
    }
  }

  // --- what was not answered

  /** From this number on, nothing new: what was sent before and has no answer (T2). */
  private again(number: number): void {
    for (const submission of this.near.unanswered()) if (submission.number >= number) this.core.tell({ Submit: submission });
  }

  private watch(): void {
    if (this.isGone) return;
    clearTimeout(this.timer);
    const patience = document.hidden ? PATIENCE_AT_THE_BACK : PATIENCE;
    this.timer = window.setTimeout(() => {
      if (!this.near.unanswered().length) return;
      if (performance.now() - this.heardAt >= patience) this.again(0);
      this.watch();
    }, patience);
  }

  /** The row that is being composed is told when a window goes to the back (N13). */
  private frontOrBack(): void {
    if (document.hidden) this.tellAll();
    this.core.tell({ InFront: !document.hidden });
    this.watch();
  }

  private tellAll(): void {
    if (!this.isGone) this.each((column) => column.tellAll());
  }

  private takeSign(sign: number): void {
    this.sign = Math.max(this.sign, sign);
    this.isTakenIn();
  }

  /** The app tells the core of keys and presses; this is for what comes without them, as from the panel of an input method. */
  private given(): void {
    if (this.isGiven) return;
    this.isGiven = true;
    this.core.tell("Given");
  }

  private isAsked(request: number | "close", sign: number): void {
    this.isGiven = false;
    this.asks = [...this.asks, { request, sign }];
    this.isTakenIn();
  }

  /**
   * Keys that waited are in the text now, or a sign has come: whoever has waited for that is answered. No time ends it: keys
   * that wait for a page (W6), or a paste that is being read, go into the text first.
   */
  isTakenIn(): void {
    if (this.isFallen) return; // the next page is asked
    const owes = !this.isGone && (!this.areFieldsRead || this.columns.some((c) => c.owes));
    const brings = !this.isGone && this.bringing.size > 0; // only a window that is there can bring them to their end
    const beside = !this.isGone && !owes && this.asks.some((a) => a.request === "close" && a.sign <= this.sign) ? this.around.closes() : "goes";
    const writes = beside !== "goes";
    this.isUnread = beside === "unread" && !brings;
    const isAnswered = ({ request, sign }: { readonly request: number | "close"; readonly sign: number }): boolean => sign <= this.sign && !owes && !(request === "close" && (brings || writes));
    const waitsOnlyForFiles = brings && !owes && this.asks.some((a) => a.request === "close" && a.sign <= this.sign);
    this.waitsForFiles(waitsOnlyForFiles ? this.filesComing() : []);
    const done = this.asks.filter(isAnswered);
    if (!done.length) return;
    this.asks = this.asks.filter((a) => !isAnswered(a));
    this.tellAll();
    for (const { request } of done) {
      if (request === "close") {
        this.around.leaves();
        this.core.tell("Closed");
      }
      else if (!this.isGone) this.core.tell({ LastNumber: { request, number: this.near.last_number() } });
    }
  }

  /** Asked twice, the first is enough: its sign may be the only one that comes. */
  private close(sign: number): void {
    const closes = (): boolean => this.asks.some((a) => a.request === "close");
    if (this.fields.size && this.areFieldsRead && !closes()) {
      this.areFieldsRead = false;
      const all = [...this.fields].map((read) => read());
      void Promise.allSettled(all).then(() => {
        this.areFieldsRead = true;
        this.isTakenIn();
      });
    }
    if (!closes()) this.isAsked("close", sign);
    if (closes()) setTimeout(() => closes() && this.saysClosing(), TAKES_IN);
  }

  private saysClosing(): void {
    if (this.isUnread) return; // it would push what he is to read away under his press
    this.isClosingSaid = true;
    this.around.takesIn(this.closesBehind ? this.filesComing() : []);
  }

  private filesComing = (): string[] => [...this.bringing].map((f) => f.name);

  /** All else is taken in; whoever closes once more is asked about these. None: it waits for something else, or for nothing. */
  private waitsForFiles(files: readonly string[]): void {
    const known = files.join("/"); // in no name
    if (known === this.closesBehind) return;
    this.closesBehind = known;
    this.core.tell({ ClosesBehind: [...files] });
    if (this.isClosingSaid && this.asks.some((a) => a.request === "close")) this.saysClosing();
  }
}

/** Nothing has changed. */
export const NOTHING: Shown = { rows: [], embeds: false, caret: null, made: null, anchor: null, place: null, behind: null, selected: null, undone: null, elsewhere: [], changed_there: [], asks_answers: false, waits: false, told: [], refused: [], refused_by: null, called_off: [], step: null, settled: [] };

/** What two changes, one after the other, come to on the screen. Where the cursor is, the later one says. */
export function inOne(a: Shown, b: Shown): Shown {
  const isElsewhere = b.caret !== null || b.selected !== null;
  return {
    ...b,
    rows: [...a.rows, ...b.rows],
    embeds: a.embeds || b.embeds,
    caret: isElsewhere ? b.caret : a.caret,
    selected: isElsewhere ? b.selected : a.selected,
    undone: b.undone ?? a.undone,
    behind: b.behind ?? a.behind,
    told: [...a.told, ...b.told],
  };
}

export function now(): Moment {
  const d = new Date();
  return { day: { year: d.getFullYear(), month: d.getMonth() + 1, day: d.getDate() }, hour: d.getHours(), minute: d.getMinutes(), second: d.getSeconds() };
}
