// Our own listener, which hears of a key before CodeMirror does: that one swallows keys for a moment after a composition in
// WebKit, and Enter on Android. Keys that belong to the keyboard are left to it; keys whose target is on its way wait (W6).
import { type EditorView, runScopeHandlers } from "@codemirror/view";
import { type Later, wordsIn } from "../later";
import { afterPaint } from "./after-paint";
import { readPending } from "./input";

const isMac = /Mac|iPhone|iPad/.test(navigator.platform);

const NAMES: Readonly<Record<string, string>> = { " ": "space", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up" };
/** What a key bears above another sign, as a keyboard for English has it. */
const ABOVE: Readonly<Record<string, string>> = {
  "!": "1", "@": "2", "#": "3", $: "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0",
  _: "-", "+": "=", "{": "[", "}": "]", "|": "\\", ":": ";", '"': "'", "<": ",", ">": ".", "?": "/", "~": "`",
};
/** The other keys that bear letters in Cyrillic, Greek or Hebrew, by their places. */
const SIGNS: Readonly<Record<string, string>> = {
  Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/",
};

const PLAIN = { ctrlKey: false, metaKey: false, altKey: false };

/**
 * The name of a key as Logseq's `:shortcuts` has it: "mod+shift+up", "tab", "z"; `mod` is Ctrl, or Cmd on a Mac. It goes by
 * the letter printed on the key; by its place only where that is no Latin letter, and for digits with Ctrl. A sign has the
 * same name on every keyboard, with whatever keys it is made: "?" is "shift+/".
 */
export function nameOf(e: KeyboardEvent): string {
  const { ctrlKey, metaKey, altKey } = isLetter(e) ? PLAIN : e;
  const mod = isMac ? metaKey : ctrlKey;
  const other = isMac ? ctrlKey : metaKey;
  const said = e.key === "Unidentified" ? e.code : e.key; // Shift+Tab in WebKitGTK
  let [key, shift] = [NAMES[said] ?? said, e.shiftKey];
  if ([...said].length === 1 && said !== " ") {
    const place = /^(?:Key|Digit)(\w)$/.exec(e.code)?.[1] ?? SIGNS[e.code];
    const byPlace = mod || other || altKey ? /^Digit/.test(e.code) || (isMac && altKey) : false;
    if (place && (byPlace || !/[\p{Script=Latin}\p{Script=Common}]/u.test(said))) key = place;
    else if (ABOVE[said]) [key, shift] = [ABOVE[said], true];
    else if (/[!-/:-@[-`{-~]/.test(said)) shift = false;
  }
  return `${mod ? "mod+" : ""}${other ? (isMac ? "ctrl+" : "meta+") : ""}${altKey ? "alt+" : ""}${shift ? "shift+" : ""}${key.toLowerCase()}`;
}

/**
 * It writes a sign. AltGr and a Mac's Option only choose which one, and so are no part of its name either. Windows has AltGr as
 * Ctrl+Alt; WebView2 says "AltGraph" where the keyboard has a sign there (Chromium's platform_key_map_win.cc), and else it is Ctrl+Alt.
 */
export function isLetter(e: KeyboardEvent): boolean {
  return [...e.key].length === 1 && (e.getModifierState("AltGraph") || !(e.ctrlKey || e.metaKey || (e.altKey && !isMac)));
}

/** It only says how another is meant. WebKitGTK calls the Windows key Super. */
export const isHeld = (e: KeyboardEvent): boolean => /^(Shift|Control|Alt|AltGraph|Meta|Super|Hyper|CapsLock|NumLock|Dead)$/.test(e.key);
/** By it nobody goes on writing or reading where he is: with Alt one goes back and forth. */
export const isAsideKey = (e: KeyboardEvent): boolean => e.altKey || isHeld(e);

function stop(e: Event): void {
  e.preventDefault();
  e.stopPropagation();
}

export type Waiting = KeyboardEvent | string | Later;
const isKey = (one: Waiting): one is KeyboardEvent => one instanceof KeyboardEvent;
/** `n`: what the hand did later has a higher one, in whichever column it was. */
export interface Turn {
  readonly n: number;
  readonly what: Waiting;
  /** When the keys of a composed word were pressed; a key says it itself. */
  readonly pressed?: number;
  /** So often has `near` fallen when its turn had come. */
  readonly fell?: number;
}
let last = 0;
/** What is being done and had waited, in whichever column; null: nothing that had. */
let playing: Turn | null = null;
/** Of what comes of it, or comes now. */
export const turnNow = (): number => playing?.n ?? ++last;
/** `near` has fallen over this: it comes first when there is another. */
export const fallenTurn = (what: Waiting): Turn => ({ ...turned(what, turnNow()), fell: (playing?.fell ?? 0) + 1 });
const turned = (what: Waiting, n: number): Turn => (typeof what === "string" ? { n, what, pressed: pressedAt() } : { n, what });
/** What is done now had waited. */
export const hasWaited = (): boolean => playing !== null;
export const oneMoreTurn = (): number => ++last;

/** When it was made, by `performance.now()`. */
export const timeOf = (e: Event): number => (e.timeStamp > 0 && e.timeStamp <= performance.now() ? e.timeStamp : performance.now());
/** The last key that has written nothing yet. */
let pressed: number | null = null;
/** When the key was pressed of which these letters come, however long it has waited or the page was busy; now, if they come of none. */
export function pressedAt(): number {
  if (playing) return isKey(playing.what) ? timeOf(playing.what) : (playing.pressed ?? performance.now());
  const at = pressed ?? performance.now();
  pressed = null;
  return at;
}

/** What these would have written, for who has no place for them any more. */
export function wordsOf(keys: readonly Waiting[]): string {
  const words: string[] = [];
  for (const key of keys) {
    if (typeof key === "string") words.push(key);
    else if (!isKey(key)) words.push(wordsIn(key));
    else if (isLetter(key)) words.push(key.key);
    else if (key.key === "Enter") words.push("\n");
    else if (key.key === "Backspace") words.push(words.pop()?.slice(0, -1) ?? "");
  }
  return words.join("").trim();
}

export class Keys {
  private readonly view: EditorView;
  /** Does what the key means; false: it means nothing here, and is the editor's or the browser's. */
  private readonly press: (e: KeyboardEvent) => boolean;
  private readonly type: (word: string) => void;
  /** This key was overtaken by a word, and is kept for later. */
  private readonly isLate: (e: KeyboardEvent) => boolean;
  private readonly plays: (one: Later) => void;
  /** An Escape pressed at this time, before which no other waits; true: it has ended the wait. */
  private readonly ends: (time: number) => boolean;
  /** Something has begun to wait. */
  private readonly tells: () => void;
  /** The key played last has given the focus to something else: what was pressed behind it is for that. */
  private readonly leads: (keys: readonly Turn[]) => void;
  /** Does it. False: `near` has fallen before anything came of it. */
  private readonly comesOf: (does: () => void) => boolean;
  /** Letters since the last key that was none, with the time they were pressed at. */
  private lately: { readonly time: number; readonly letter: string }[] = [];
  /** In the order of the hand. */
  private readonly waiting: Turn[] = [];
  private held = false;
  /** Nothing is done here any more. */
  private hasFallen = false;
  /** One of those that have waited is being done. */
  isPlaying = false;
  private seen = true;

  constructor(view: EditorView, press: (e: KeyboardEvent) => boolean, type: (text: string) => void, isLate: (e: KeyboardEvent) => boolean, plays: (one: Later) => void, ends: (time: number) => boolean, tells: () => void, leads: (keys: readonly Turn[]) => void, comesOf: (does: () => void) => boolean) {
    this.view = view;
    this.press = press;
    this.type = type;
    this.isLate = isLate;
    this.plays = plays;
    this.ends = ends;
    this.tells = tells;
    this.leads = leads;
    this.comesOf = comesOf;
    view.dom.addEventListener("keydown", (e) => this.hear(e), true);
  }

  private hear(e: KeyboardEvent): void {
    if (e.target !== this.view.contentDOM) return; // of something in a box
    if (isHeld(e)) return;
    if (this.isLate(e)) return stop(e);
    if (e.isComposing || e.keyCode === 229) return void (pressed = timeOf(e)); // the keyboard's own
    // a key held down is repeated only when the last repeat was on the screen, so nothing runs on after it is let go (W2)
    const runsOn = e.repeat && !this.seen;
    if (!runsOn) this.awaitPaint();
    readPending(this.view);
    pressed = timeOf(e);
    if (isLetter(e)) this.lately = [...this.lately.slice(-20), { time: e.timeStamp, letter: e.key }];
    else this.lately = [];
    // the editor's own keys are played here too: CodeMirror's listener drops them for a moment after a composition
    let isOurs = runsOn || this.waits(e);
    const comes = isOurs || this.comesOf(() => (isOurs = this.press(e) || (!isLetter(e) && runScopeHandlers(this.view, e, "editor"))));
    if (!comes) this.put(fallenTurn(e));
    if (isOurs || !comes) stop(e);
  }

  /** In WebKitGTK keys can reach a busy page before a click that was made before them: what was typed since then. */
  typedAfter(time: number): string {
    const text = this.lately.filter((l) => l.time > time).map((l) => l.letter).join("");
    this.lately = [];
    return text;
  }

  private awaitPaint(): void {
    this.seen = false;
    afterPaint(() => void (this.seen = true));
  }

  private waits(e: KeyboardEvent): boolean {
    if (!this.held) return false;
    const isAnswer = nameOf(e) === "escape" && !this.waiting.some(({ what }) => isKey(what) && nameOf(what) === "escape"); // else it belongs to that one
    if (!isAnswer || !this.ends(e.timeStamp)) this.add(e);
    return true;
  }

  /** Keys wait for their target. */
  get wait(): boolean {
    return this.held;
  }

  /** What is done now has this turn. */
  turn(): number {
    return turnNow();
  }
  /** The first that waits; null: nothing does. */
  get next(): number | null {
    return this.waiting[0]?.n ?? null;
  }

  /** What was composed, is pasted or is clicked goes with the keys that wait. */
  add(what: Waiting, n: number = this.turn()): void {
    this.put(turned(what, n));
    this.tells();
  }
  private put(one: Turn): void {
    const before = this.waiting.findIndex((w) => w.n > one.n);
    this.waiting.splice(before < 0 ? this.waiting.length : before, 0, one);
  }

  /** `near` has fallen: all that comes waits for the next one. */
  falls(): void {
    this.held = this.hasFallen = true;
  }

  /** What they were for is gone: none is played any more. */
  end(): void {
    this.held = true;
  }

  /** The first that waits goes nowhere on the page, and may leave it. */
  get isNextAside(): boolean {
    const what = this.waiting[0]?.what;
    return what !== undefined && isKey(what) && isAsideKey(what);
  }

  /** The first that waits was pressed on something, and is for that: it needs no cursor. */
  get isNextAimed(): boolean {
    const what = this.waiting[0]?.what;
    return typeof what === "object" && !isKey(what) && (("act" in what && what.aim !== null) || ("wish" in what && what.section !== 0));
  }

  /** The turn of the first such one, if it is later than `after`; Infinity: there is none. */
  turnOf(isIt: (one: Later) => boolean, after: number = 0): number {
    return this.waiting.find(({ n, what }) => n > after && typeof what === "object" && !isKey(what) && isIt(what))?.n ?? Infinity;
  }
  /** Those between these two turns wait here no longer. */
  take(after: number = 0, before: number = Infinity): readonly Turn[] {
    const from = this.waiting.filter((w) => w.n <= after).length;
    return this.waiting.splice(from, this.waiting.filter((w) => w.n > after && w.n < before).length);
  }

  /** These were pressed elsewhere or before, but meant for here. */
  later(keys: readonly Waiting[]): void {
    this.takesOver(keys.map((what) => ({ n: this.turn(), what })));
  }
  /** These have waited in another column. */
  takesOver(keys: readonly Turn[]): void {
    for (const one of keys) this.put(one);
    this.hold(this.held);
  }

  hold(on: boolean): void {
    this.held = on || this.hasFallen;
    while (!this.held && this.waiting.length) this.playsNext();
  }
  playsNext(): void {
    this.held = this.hasFallen;
    const [had, was, wasOther] = [document.activeElement, this.isPlaying, playing]; // one that is played may play others
    const one = this.waiting.shift()!;
    [this.isPlaying, playing] = [true, one];
    try {
      if (!this.comesOf(() => this.does(one.what))) this.put(fallenTurn(one.what));
    } finally {
      [this.isPlaying, playing] = [was, wasOther];
    }
    if (document.activeElement !== had && !this.view.hasFocus) this.handOn();
  }
  /** What isn't a key, as a click or a paste, belongs here all the same, and what was pressed behind that. */
  private handOn(): void {
    const keys = this.take(0, this.turnOf(() => true));
    if (keys.length) this.leads(keys);
    if (this.waiting.length) this.view.focus();
  }

  private does(key: Waiting): void {
    if (typeof key === "string") this.type(key);
    else if (!isKey(key)) this.plays(key);
    else if (this.press(key)) return;
    else if (/^(mod\+v|shift\+insert)$/.test(nameOf(key))) this.plays({ paste: "Usual" }); // the browser does it only for a key it is given
    else if (isLetter(key)) this.type(key.key);
    else runScopeHandlers(this.view, key, "editor");
  }
}

const isField = (on: Element): boolean => on.matches("input, textarea, [contenteditable='true']");
/** False: one can't write there. */
export const writeIn = (on: Element, words: string): boolean => isField(on) && document.execCommand("insertText", false, words);

/**
 * A key that has waited, for something other than a column's text: a box, a field, a button. The browser does nothing by itself
 * for such a one. What it writes, unless somebody took it, is for what has the focus after it, as a box may close itself by it.
 */
export function pressAgain(on: Element, key: KeyboardEvent): string | null {
  const { code, ctrlKey, shiftKey, altKey, metaKey } = key;
  const again = new KeyboardEvent("keydown", { key: key.key, code, ctrlKey, shiftKey, altKey, metaKey, modifierAltGraph: key.getModifierState("AltGraph"), bubbles: true, cancelable: true });
  if (!on.dispatchEvent(again)) return null;
  if (isLetter(key)) return key.key;
  if (key.key === "Enter" && on instanceof HTMLButtonElement) on.click();
  else if (key.key === "Enter" && on instanceof HTMLTextAreaElement) return "\n";
  else if (key.key === "Backspace" && isField(on)) document.execCommand("delete");
  return null;
}
