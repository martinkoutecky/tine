// Doing a command, and what a button, a menu and the list of all commands show of it (H2).
import { createMemo, createRoot, type Accessor } from "solid-js";
import { type Begun, type Core, isPublished, type PageName } from "../channel";
import { type Aim, type Column, type Reference, isHeld, isLetter, type Link, nameKey, nameOf, type WaitingKey, whyReadOnly } from "../surface";
import { say } from "../speech";
import { ADDED, type Answer, type AnyCommand, type AnyName, type CommandName, commands, type Now, type OnThing, type Things, things, wordsOf } from "./commands";
import { isForReaders } from "./commands/published";
import type { Frame, Hand, Here, How } from "./frame";
import { isMac, isPlain, Keys, readable, written } from "./keys";
import type { ShownQuery } from "./look";
import type { Menus } from "./menus";
import { nameOfShow, wholePage } from "./names";
import { type Found, openOn } from "./opening";
import { type Box, type Choice, choiceOf, keepsSteps, layers, opens, pointOf, undoes } from "./parts";
import type { KeptTexts } from "./kept";
import { presses } from "./parts/press";
import type { Notices } from "./notices";
import { Trash } from "./trash";

/** A notice that goes by itself: `soon`, with the next key or press or after a moment, as he can do nothing about it; or
 *  `withAPress` of the mouse, as he may be typing and hasn't looked up yet; or `whenOld`, with a press too, but not with those of
 *  the first moments: by one of these he goes where he types next. */
export type Passes = "soon" | "withAPress" | "whenOld" | "atNext";

/** One writes there, in a column or in a field. */
export const isText = (at: EventTarget | null): boolean => at instanceof HTMLElement && (at.isContentEditable || at.closest("input, textarea, select") !== null);
/** Keys with Ctrl that a field has for itself. */
const OF_FIELDS: ReadonlySet<string> = new Set(["a", "c", "v", "x", "y", "z", "shift+z", "left", "right"].map((key) => `mod+${key}`));
/** Where nothing has the focus, as the field that had it is gone, the web view writes, composes and deletes where its own selection
    was left: in a block that nobody has chosen. */
function selectsNothing(): void {
  const its = document.getSelection();
  const on = its?.anchorNode;
  if (document.activeElement === document.body && (on instanceof HTMLElement ? on : on?.parentElement)?.isContentEditable) its!.removeAllRanges();
}
/** And where a button has the focus, of a question that lies over the text, it does the same: only what has the keys is written in. */
function writesOnlyAtTheKeys(e: InputEvent): void {
  if (e.target instanceof HTMLElement && e.target.isContentEditable && !e.target.contains(document.activeElement)) stop(e);
}
const stop = (e: Event): void => (e.preventDefault(), e.stopPropagation());
const UNDOES: Readonly<Record<string, "undo" | "redo">> = { "mod+z": "undo", "mod+shift+z": "redo", "mod+y": "redo" };
/** True also if there is nothing to take back: it never means the page behind. */
export function undoesInField(e: KeyboardEvent): boolean {
  const back = isText(e.target) && !(e.target instanceof HTMLSelectElement) ? UNDOES[nameOf(e)] : undefined;
  if (back) undoes(e.target, back);
  return back !== undefined;
}
/** Keys that write nothing in a field, whatever it is. */
const OF_WINDOW = /^(mod\+|ctrl\+|meta\+|alt\+|f\d|shift\+f\d)/;
/** With these one presses a button, or leaves it. */
const OF_BUTTONS = /^(shift\+)?(enter|space|tab|backspace|delete|up|down|left|right|home|end|pageup|pagedown)$/;

/** What a command is given: where the user is, or that of it on which a menu was opened, as it was then. */
export type Target = Partial<Here & Things> & { readonly aim?: Aim; readonly query?: ShownQuery; readonly reference?: Reference };

const ofThings: ReadonlyMap<string, OnThing> = new Map(things.map((c) => [c.name, c]));
/** Undefined: what had it is gone, with its plugin. */
const named = (name: AnyName): AnyCommand | OnThing | undefined => commands().get(name) ?? ofThings.get(name);
/** It is for the text of a column, not for the window. */
const isOfText = (c: AnyCommand | OnThing): boolean => "act" in c || "move" in c || "opens" in c || "reference" in c || "result" in c;
/** It is for what can be written. */
const writes = (c: AnyCommand | OnThing): boolean => "act" in c || "opens" in c || (("move" in c || "reference" in c) && c.writes === true);

/** Not in a published site. */
const isAway = (c: AnyCommand | OnThing): boolean => isPublished && !isForReaders(c.name, writes(c));

/** After so long, in ms, one who knows the second key would have pressed it. */
const UNSURE = 700;

/** What takes something away; it stands last, and red. */
const HARMS: ReadonlySet<AnyName> = new Set<CommandName>(["page/delete", "editor/delete-selection", "workspace/delete"]);
/** By what two presses of one command are for the same. */
type Subject = Target[keyof Target] | Here | Frame | Here["tab"]["tab"] | Things["row"]["goal"] | PageName | string | (() => void);
export class Do {
  private readonly press = presses<AnyCommand | OnThing, Subject>();
  readonly frame: Frame;
  private readonly hand: Hand;
  /** In the box for captures: what a command does that is none for the text; null: nothing. */
  ofBox: ((name: AnyName) => (() => void) | null) | null = null;
  readonly keys: Accessor<Keys>;

  changeKeys(name: AnyName, keys: readonly string[] | null): Promise<boolean> {
    return this.frame.set({ Shortcut: { command: name, keys: keys && keys.map(written) } });
  }
  private waiting = 0;
  readonly tell: (what: string, passes: Passes) => void;
  readonly trash: Trash;
  readonly kept: KeptTexts;
  readonly notices: Notices;

  constructor(frame: Frame, hand: Hand, core: Core, kept: KeptTexts, notices: Notices) {
    this.notices = notices;
    const tell = (what: string, passes: Passes): void => notices.put("command", what, { passes });
    this.frame = frame;
    this.keys = createRoot(() => createMemo<Keys>((before) => new Keys(commands(), frame.settings.shortcuts, before)));
    this.kept = kept;
    this.hand = hand;
    keepsSteps();
    this.tell = tell;
    for (const event of ["pointerdown", "focusin", "blur", "compositionstart", "beforeinput"]) {
      window.addEventListener(event, () => this.keys().anew(), true);
    }
    for (const event of ["selectionchange", "keydown"]) document.addEventListener(event, selectsNothing, true);
    window.addEventListener("beforeinput", writesOnlyAtTheKeys, true);
    // what is bound to nothing does nothing: WebKitGTK would write it, and for Delete a sign that nobody sees
    window.addEventListener("keydown", (e) => !isMac && e.metaKey && e.keyCode !== 229 && !isLetter(e) && e.preventDefault());
    this.trash = new Trash(core, (what, page) => {
      const open = (to: PageName) => ({ says: say("command.page/open"), does: () => (notices.away("command"), frame.go({ Page: to })) });
      notices.put("command", what, { passes: "withAPress", ...(page !== null && { button: open(page) }) });
    });
    frame.menuOf = (show, e) => {
      e.preventDefault();
      this.menu("page", nameOfShow(show), { show }, pointOf(e));
    };
    frame.menu = (which, label, target, at) => this.menu(which, label, target, at);
    frame.choose = (name, target) => this.choose(name, target);
    frame.buildQuery = (query) => this.run("query/build", { query });
    frame.tell = tell;
  }

  /** Where the user is, for a box that asks him what to do there. */
  here(): Here {
    return this.hand.here();
  }

  /**
   * A key by its name, pressed in this column, or where no text has the focus. False: it means nothing.
   * `hasWaited`: he pressed it without seeing where it would go. So a letter was meant as text and begins no command; who has kept
   * it offers it back.
   */
  key(name: string, column: Column = this.hand.here().column, hasWaited: boolean = column.isPlaying): boolean {
    if (hasWaited && isPlain(name)) return false;
    const wanted = this.keys().press(name, column);
    if (wanted === "writes") this.tell(say("command.noCursor"), "withAPress");
    if (wanted === "begins") this.tellIfItWaits();
    if (!wanted || typeof wanted === "string") return wanted === "begins";
    if (column.isAside) return "act" in wanted && this.run(wanted.name, { column }) !== false;
    const here = this.hand.of(column);
    if (this.run(wanted.name, column.ofCell ? { ...here, column, byKey: true } : { ...here, byKey: true }) !== false) return true;
    const saysWhy = "act" in wanted && (wanted.act.nowhere || (wanted.act.ofWhole && /^(mod|meta|alt)\+/.test(name)));
    if (isOfText(wanted) && !saysWhy && !(writes(wanted) && column.aims.readOnly !== null) && wanted.keys.includes(name)) return false;
    this.notHere(wanted.name, here);
    return true;
  }

  /** A field keeps what types, selects or edits text, also in Find and over a dialog. */
  fromField(e: KeyboardEvent, name: string = nameOf(e)): AnyCommand | undefined {
    if (isLetter(e) || !OF_WINDOW.test(name) || OF_FIELDS.has(name)) return undefined;
    return this.keys().single(name);
  }

  /** Else one who has pressed the first of two keys by mistake wonders what the next one does. */
  private tellIfItWaits(): void {
    clearTimeout(this.waiting);
    this.waiting = window.setTimeout(() => {
      const { first } = this.keys();
      if (first) this.tell(say(first.includes(" ") ? "keys.more" : "command.secondKey", { key: readable(first) }), "atNext");
    }, UNSURE);
  }

  /**
   * A key wherever no column has the focus: the one place that says who has it. The text of a column has heard it itself
   * (`glass/keys.ts`). From a field the window's commands work by Ctrl, Alt, Meta or F1 to F12, but for the field's own; a button in a column
   * keeps what presses or leaves it. False: it means nothing here.
   */
  keyElsewhere(e: KeyboardEvent): boolean {
    const [name, at] = [nameOf(e), e.target];
    if (at instanceof HTMLElement && at.isContentEditable) return false;
    if (isHeld(e)) return false;
    // a list of choices has no text, so no undo of its own
    if (at instanceof HTMLSelectElement && OF_FIELDS.has(name)) return this.key(name);
    if (undoesInField(e)) return true;
    if (isText(at)) {
      const c = this.fromField(e, name);
      return !!c && !isOfText(c) && this.run(c.name, { ...this.hand.here(), byKey: true }) !== false;
    }
    if (at instanceof HTMLElement && at.closest(".column") && OF_BUTTONS.test(name)) return false;
    return this.key(name, undefined, !e.isTrusted); // `pressAgain`
  }

  /**
   * The one way into a command, for a key, a menu, a button, the list of all commands and the menu at `/`. Without a target it is
   * for where the user is. `sign`: what was typed to find it goes, in the same step as an act. False: it is not here.
   */
  run(name: AnyName, target: Target = this.hand.here(), sign?: Begun["sign"]): boolean | Promise<boolean> {
    const command = named(name);
    const answer = command !== undefined && this.answer(command, target, sign);
    document.dispatchEvent(new CustomEvent("command", { detail: { name, answer } })); // for tests: nobody in the program hears it
    return answer;
  }
  private answer(command: AnyCommand | OnThing, target: Target, sign: Begun["sign"] | undefined): boolean | Promise<boolean> {
    if (sign !== undefined && "act" in command) return target.column!.actInstead(sign, command.act);
    if (sign !== undefined && "opens" in command) {
      const aim = target.column!.aimInstead(sign);
      return aim !== null && this.press(command, target.column, () => command.opens(target.column!, aim, this.frame, this), target.column!.signal);
    }
    const found = this.find(command, target);
    if (!found || found.now.not !== undefined) return false;
    const column = target.column ?? this.hand.here().column;
    const { window } = this.frame;
    const [before, sent] = [layers(), window.submitted];
    const done = this.press(command, found.subject, found.does, column.signal);
    // it still asks: what he types meanwhile is for the box that opens, or for after that; what is wished already holds up nothing
    if (done instanceof Promise && layers() === before && window.submitted === sent) void column.opensLater(() => Promise.race([opens(), window.submits(), done.then(() => {})]));
    return done;
  }

  /** Finds in what was given what the command is for; null: it is not here. */
  private find(c: AnyCommand | OnThing, target: Target): { readonly now: NonNullable<Now>; readonly subject: Subject; readonly does: () => Answer } | null {
    if (isAway(c)) return null;
    const { frame } = this;
    const { column, aim } = target;
    const one = <T extends Subject>(it: T | null | undefined, now: ((frame: Frame, it: T) => Now) | undefined, does: (it: T) => Answer, subject: Subject = it): ReturnType<Do["find"]> => {
      const stands = it === null || it === undefined ? null : now ? now(frame, it) : {};
      return stands && { now: stands, subject, does: () => does(it!) };
    };
    if (this.ofBox && !isOfText(c) && commands().has(c.name)) return one(this.ofBox(c.name), undefined, (does) => does());
    if (aim && column && isOfText(c) && !column.aims.hasStill(aim)) return null; // the block of the menu is gone
    if ("act" in c) return one(column, "now" in c ? (_, it) => c.now!(frame, it.aims.onFor(c.act, aim)) : undefined, (it) => it.act(c.act, aim));
    if ("move" in c) return one(column, undefined, (it) => c.move(it, aim));
    if ("result" in c) return one((aim ?? column?.aims.now())?.result, undefined, (text) => c.result(frame, text));
    if ("opens" in c) return one(column, c.now ? (_, it) => c.now!(frame, (aim ?? it.aims.now()).on) : undefined, (it) => c.opens(it, aim ?? it.aims.now(), frame, this));
    if ("reference" in c) return one(target.reference ?? column?.aims.referenceHere(), undefined, (it) => c.reference(frame, column!, it, this));
    if ("clause" in c) return one(target.clause, c.now, (it) => c.clause(frame, it, this));
    if ("workspace" in c) return one(target.workspace, c.now, (it) => c.workspace(frame, it, this));
    if ("unlessHidden" in c) return one(frame, c.now, c.unlessHidden);
    if ("favourite" in c) return one(target.favourite, c.now, (it) => c.favourite(frame, it, this));
    if ("favourites" in c) return one(target.favourites, c.now, (it) => c.favourites(frame, it, this), frame);
    if ("field" in c) return one(target.field, c.now, (it) => c.field(frame, it, this));
    if ("listed" in c) return one(target.listed, c.now && ((_, it) => c.now!(it)), c.listed, target.listed?.graph.drawer);
    if ("right" in c) return one(target.right, c.now, (it) => c.right(frame, it, this));
    if ("row" in c) return one(target.row, c.now, (it) => c.row(frame, it, this), target.row?.goal);
    if ("selected" in c) return one(target.selected, c.now, (it) => c.selected(frame, it, this));
    const { show, tab } = target; // not filled up from where the user is: a menu of several blocks has nothing to open
    const given = column?.pageHere();
    if ("page" in c) {
      const page = given ? given.name : show && wholePage(show);
      return one(page, c.now, (name) => c.page(frame, name, this, given?.page ?? null), page && nameKey(page));
    }
    if ("place" in c) return one(show, c.now, (it) => c.place(frame, it));
    if ("query" in c) return one(target.query ?? (column && frame.queryIn(column)), c.now, (it) => c.query(frame, it));
    if ("tab" in c && c.parked && target.parked) return one(target.parked, undefined, (it) => c.parked!(frame, it));
    if ("tab" in c) return one(tab && frame.has(tab) ? tab : null, c.now, (it) => c.tab(frame, it), tab?.tab);
    return one({ ...(column ? this.hand.of(column) : this.hand.here()), ...target }, undefined, (here) => c.run(frame, here, this, aim), column ?? frame);
  }

  /** Not here is only what says so itself: other commands are listed, and tell it when they are chosen. */
  isHere(name: AnyName, target: Target): boolean {
    const command = named(name);
    if (command === undefined || isAway(command)) return false;
    return !("now" in command && command.now) || this.find(command, target) !== null;
  }

  /**
   * From a menu, a button or a list: it says if there was nothing to do, and the keys go on where they went. What was aimed at
   * with the mouse may stand elsewhere, in the side bar or in another split: he goes on writing where he wrote.
   */
  choose(name: AnyName, target?: Target, sign?: Begun["sign"]): void {
    this.chosen(name, target, sign);
  }

  /** Undo in a field is the field's. `isBehind`: something lies over the page, and what is for the page does nothing. */
  fromMenuBar(name: CommandName, isBehind: boolean): void {
    const which = name === "editor/undo" ? "undo" : name === "editor/redo" ? "redo" : null;
    if (which && undoes(document.activeElement, which)) return;
    if (!isBehind || name.startsWith("ui/zoom-")) this.choose(name);
  }

  private chosen(name: AnyName, target?: Target, sign?: Begun["sign"]): boolean | Promise<boolean> {
    const command = named(name);
    const result = this.run(name, target, sign);
    if (result === false) this.notHere(name, target);
    if (sign === undefined && command && ("act" in command || "move" in command)) this.frame.focus(target?.aim ? undefined : target?.column);
    return result;
  }

  /** The menu of a thing: a name in `menus.ts`, and what it is opened on. */
  menu(which: keyof Menus, label: string, target: Target, at: Box): void {
    if (!openOn((name, on) => this.found(name, on), which, label, target, at)) this.tell(say("command.notHere"), "soon");
  }
  private found(name: AnyName, target: Target): readonly Found[] {
    const command = named(name);
    if (!command) return [];
    if ("clause" in command && command.each && target.clause && !target.clause.into) return command.each(target.clause).flatMap((clause) => this.found(name, { ...target, clause }));
    const found = this.find(command, target);
    const isMeant = !("act" in command) || !target.aim || target.column!.aims.means(command.act, target.aim);
    if (!found || !isMeant) return [];
    const { now } = found;
    // what a command says of itself depends on what it is on, and is asked again then
    const words = (): string | undefined => now.words && (this.find(command, target)?.now.words ?? now.words);
    return [{ now, words, entry: this.entry(command, target), ...(HARMS.has(name) ? { harms: true } : {}) }];
  }

  /** Keys pressed before a small window went, and meant for what comes after it. */
  presses(keys: readonly WaitingKey[]): boolean {
    const { column } = this.hand.here();
    if (!column.hasKeys) return false;
    column.presses(keys);
    return true;
  }
  /** What lies over the window gives the keys back to this, and words that are nobody's. */
  readonly behind = {
    back: (): void => this.frame.focus(),
    presses: (key: WaitingKey): boolean => this.presses([key]),
    offers: (words: string): void => this.frame.window.around.homeless(words),
  };

  /** Goes where a link leads. */
  follow(link: Link | null, how: How): boolean {
    if (link && "page" in link) this.frame.go({ Page: link.page }, how);
    else if (link && "address" in link) this.frame.openAddress(link.address, false, how);
    else if (link) void this.frame.goToId(link.block, how).then((found) => found || this.tell(say("notice.noBlock"), "withAPress"));
    return link !== null;
  }

  /** The one place that says why a command does nothing. */
  private notHere(name: AnyName, target: Target = this.hand.here()): void {
    const command = named(name);
    if (!command) return this.tell(say("command.gone", { name: name.slice(ADDED.length) }), "soon");
    const { column, aim } = target;
    const not = this.find(command, target)?.now.not;
    if (not !== undefined) return this.tell(not, "soon");
    const why = writes(command) && !aim?.on ? column?.aims.readOnly : null;
    const isGone = aim?.on || !commands().has(name) || "tab" in command || "place" in command || "query" in command || ("act" in command && "now" in command);
    if ("act" in command && command.act.nowhere) return this.tell(command.act.nowhere(), "soon");
    if (!why && "reference" in command) return this.tell(say("command.noReference"), "soon");
    this.tell(why ? whyReadOnly(why) : say(isGone ? "command.notHere" : "page" in command ? "command.noPage" : "command.nothingHere"), "soon");
  }

  /** What a button needs to do this. */
  button(name: CommandName, target?: Target): { words: string; keys: string | undefined; does: () => void } {
    return { words: say(`command.${name}`), keys: this.keys().label(name), does: () => this.choose(name, target) };
  }
  /** Its line in a menu. */
  entry(command: AnyCommand | OnThing, on?: Target): Choice {
    const { name } = command;
    return choiceOf(() => wordsOf(command), { keys: () => this.keys().short(name), does: () => this.chosen(name, on) });
  }
}
