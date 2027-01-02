// What lies over the window: menus, small windows, dialogs, one above the other. While there is one, no key reaches what is
// behind it; Escape closes the topmost only, and afterwards the focus is where it was (chapter 18).
import { createSignal, For, type JSX, onCleanup, onMount, type Accessor } from "solid-js";
import { isHeld, isLetter, nameOf, type WaitingKey } from "../../surface";
import { type Back, closing, goesBack, isDrawn, isNowhere, liesOver, presses } from "./back";
import { over } from "./over";
import { Retry } from "./retry";
import { type Box, placeAt, room, wholeRoom, type Spot } from "./place";
import "./layers.css";

export interface Layer {
  /** A click beside a menu or a small window closes it; a dialog wants an answer. */
  readonly kind: "menu" | "small" | "dialog";
  /** Its name for who hears it read. */
  readonly label: string | (() => string);
  /** Nothing in it waits for an answer: it goes for the list of all commands. */
  readonly givesWay?: true;
  /** While recording even Tab is a possible answer. Escape and composition still belong to the layer and keyboard. */
  readonly record?: (e: KeyboardEvent) => boolean;
  /** What it stands at; without it, in the middle. */
  readonly at?: Box;
  /** `close`: what `open` answers with, which isn't there yet while this is drawn. */
  readonly view: (close: () => void) => JSX.Element;
  /** It is closed: by Escape, by a click beside it, or by the program. */
  readonly closed?: (by?: "escape" | "beside") => void;
}
interface Opened extends Layer {
  readonly number: number;
  /** The last key before it: mostly the one that opened it. */
  readonly keyed: number;
  readonly before: Element | null;
}

const [all, setAll] = createSignal<readonly Opened[]>([]);
const elements = new Map<number, HTMLElement>();
let count = 0;
/** The key that is held down; and the one that was held when a layer came or went: its repeats are for nobody. */
let [down, spent] = ["", ""];
/** When the last key was pressed. */
let keyed = 0;
/** While one menu leads to another: where the focus goes after both. */
let inherited: Element | null = null;

export const layers: Accessor<readonly Layer[]> = all;

const awaited: (() => void)[] = [];
/** The next one is there. */
export const opens = (): Promise<void> => new Promise((come) => awaited.push(come));

/** Answers with what closes it, with all that was opened from it. */
export function open(layer: Layer): () => void {
  const number = ++count;
  spent = down;
  setAll((l) => [...l, { ...layer, number, keyed, before: inherited ?? document.activeElement }]);
  for (const come of awaited.splice(0)) come();
  return () => close(number);
}

/** These letters have opened the topmost, and are pressed in it as well: whoever writes on a date means its calendar. */
export function pressedInto(letters: string): void {
  for (const key of letters) document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key, code: down, bubbles: true, cancelable: true }));
  spent = down;
}

function close(from: number, by?: "escape" | "beside", until = Infinity): void {
  const going = all().filter((l) => l.number >= from && l.number < until);
  const first = going[0];
  if (!first) return;
  spent = down;
  closing(going.map((l) => elements.get(l.number)), first.before, () => void setAll((l) => l.filter((x) => !going.includes(x))));
  for (const l of going.reverse()) l.closed?.(by);
}

/** The lowest of the menus that lie on top. */
function firstMenu(): Opened | undefined {
  const l = all();
  const below = [...l].reverse().find((x) => x.kind !== "menu");
  return l.find((x) => x.number > (below?.number ?? 0));
}

/** Something was chosen: the menus it was chosen from go, whatever they were opened from stays. */
export function closeMenus(): void {
  const first = firstMenu();
  if (first) close(first.number);
}

/** A menu leads to another, which takes its place. The text doesn't get the focus in between: WebKit, given it a second time
    before its cursor was set, brings the top of the page into sight. */
export function insteadOfMenus(opens: () => void): void {
  const first = firstMenu();
  const before = count;
  inherited = first?.before ?? null;
  opens();
  inherited = null;
  if (first) close(first.number, undefined, count > before ? before + 1 : Infinity);
}

/** Everything goes that lies over the window; false: something there wants an answer first. */
export function clear(): boolean {
  const [first] = all();
  if (!all().every((l) => l.givesWay)) return false;
  if (first) close(first.number);
  return true;
}

/** What is drawn goes, and one may write in it: for `TextField`. */
export const lay = {
  /** Something lies over it, for a while. */
  over: (element: Element): boolean => all().length > 0 && !elements.get(all().at(-1)!.number)?.contains(element),
  /** The layer that it stood in closes. */
  isClosing: (element: Element): boolean => element.closest(".layer") !== null && !all().some((l) => elements.get(l.number)?.contains(element)),
  /** The keys go to the topmost again. */
  again(): void {
    const element = elements.get(all().at(-1)?.number ?? 0);
    if (element && !element.contains(document.activeElement)) hadKeys(element).focus({ preventScroll: true });
  },
};

/** What is still to be looked at after his last key or click. True: the keys go elsewhere now. */
let looks: (() => boolean) | null = null;

/**
 * After what he has done the keys are somewhere: if what had them has gone by it, or he has pressed Escape and is in no text, they go to
 * where he is (17, H11). So whatever can be opened and closed does nothing for it. The next key may come sooner than that: then it is
 * looked at first.
 */
function looksAfter(e: KeyboardEvent | MouseEvent): void {
  const focused = document.activeElement;
  // on a Mac a button that the mouse presses doesn't get the focus
  const had = focused === document.body && e instanceof MouseEvent && e.target instanceof Element ? e.target.closest("button") : focused;
  const isEscape = e instanceof KeyboardEvent && nameOf(e) === "escape";
  if (!had || had === document.body || (e instanceof KeyboardEvent && isLetter(e))) return;
  const isOfText = had.matches("input, textarea, select") || (had instanceof HTMLElement && had.isContentEditable);
  const look = (): boolean => {
    if (looks !== look) return false; // another key came meanwhile
    looks = null;
    const now = document.activeElement;
    if (all().length || !document.hasFocus() || now === null) return false;
    const isLost = (isNowhere(now) && !isDrawn(had)) || (isEscape && !isOfText && (now === document.body || (now === had && now.matches("button, [role=button], summary"))));
    if (isLost) goesBack();
    return isLost;
  };
  looks = look;
  setTimeout(look);
}

/** Presses that are still out, with who types behind them. */
const out = new Set<{ isTyped: boolean }>();
/** What changes now comes from letters behind such a press: they take back nothing of what was pressed. */
export const isTypedBehind = (): boolean => [...out].some((one) => one.isTyped);

/**
 * What he types behind a press that is still out is for where he wrote before, however long the answer takes: it goes there once the box has
 * closed (`isAccepted`). Until then it stands in the field too, in case the press is refused. With a click, or a key that is no letter, he is
 * back in the box, and may take back what he has pressed.
 */
export function typedBehind(): (isAccepted: boolean) => void {
  const at = document.activeElement;
  const typed: WaitingKey[] = [];
  const mine = { isTyped: false };
  const hearing = new AbortController();
  const ends = (): void => (hearing.abort(), void out.delete(mine));
  const hears = (e: Event): void => {
    if (e.target !== at && e.target !== document.body) return; // the button may have been switched off, and has no keys then
    if (e instanceof CompositionEvent) return void (e.data && typed.push(e.data));
    if (!(e instanceof KeyboardEvent)) return;
    const isEnter = nameOf(e) === "enter";
    if (isTheKeyboards(e)) mine.isTyped = true;
    else if (mine.isTyped || isLetter(e)) {
      mine.isTyped = true;
      typed.push(e);
      if (isEnter || at?.matches("button")) e.preventDefault(); // it would press again
    } else if (!isHeld(e) && !isEnter) ends();
  };
  out.add(mine);
  for (const type of ["keydown", "compositionend"]) window.addEventListener(type, hears, { capture: true, signal: hearing.signal });
  window.addEventListener("mousedown", ends, { capture: true, signal: hearing.signal });
  return (isAccepted) => {
    ends();
    if (isAccepted && !at?.isConnected) typed.every((one) => presses(one));
  };
}

const isTheKeyboards = (e: KeyboardEvent): boolean => e.isComposing || e.keyCode === 229;

function stop(e: Event): void {
  e.preventDefault();
  e.stopPropagation();
}

/** The browser does these to what is selected, wherever the focus is. */
const OF_SELECTION: ReadonlySet<string> = new Set(["mod+x", "mod+c", "mod+v", "mod+insert", "shift+insert", "shift+delete"]);

const reached = "button:not(:disabled), input, textarea, select, [tabindex='0'], [contenteditable='true']";

function onKey(e: KeyboardEvent): void {
  if (looks?.() && e.target === document.body && presses(e)) return stop(e);
  if (!e.repeat && !isTheKeyboards(e)) looksAfter(e);
  keyed = e.timeStamp;
  if (e.repeat && e.code === spent) return stop(e);
  if (!e.repeat) [down, spent] = [e.code, ""];
  const top = all().at(-1);
  const element = top && elements.get(top.number);
  if (!element || isTheKeyboards(e)) return;
  if (nameOf(e) === "escape") {
    stop(e);
    close(top.number, "escape");
  } else if (!(e.target instanceof Node && element.contains(e.target))) {
    const to = hadKeys(element);
    // a page that came behind the layer has taken the focus for a moment: his letter is for the field
    if (isLetter(e) && to.matches("input, textarea")) e.stopPropagation();
    else stop(e);
    to.focus();
  } else if (top.record?.(e)) {
    stop(e);
  } else if (OF_SELECTION.has(nameOf(e)) && !(e.target as Element).closest("input, textarea") && !element.contains(getSelection()?.anchorNode ?? null)) {
    e.preventDefault(); // else what is selected behind the layer is cut, or pasted over
  } else if (e.key === "Tab" || (e.key === "Unidentified" && e.code === "Tab")) {
    const round = [...element.querySelectorAll<HTMLElement>(reached)].filter((item) => !item.matches('[role="tab"][tabindex="-1"]'));
    const at = round.indexOf(document.activeElement as HTMLElement);
    const next = e.shiftKey ? (at <= 0 ? round.length - 1 : at - 1) : (at + 1) % round.length;
    stop(e);
    round[next]?.focus();
  }
}

/** For a field, or a list at the cursor: the last key before it came. */
const since = new WeakMap<Element, number>();
/** A list came up at the cursor, without the focus. */
export const cameUp = (list: Element): void => void since.set(list, keyed);

/** Made before what this key opened could be seen: also a moment after it, as times are given in whole milliseconds. */
const isBefore = (e: MouseEvent, key: number): boolean => e.timeStamp < key + 5;

/** The window manager may keep a press back while keys go on to the page. What came by such a key wasn't there when he pressed. */
function isLate(e: MouseEvent): boolean {
  const { target } = e;
  if (!(target instanceof Element)) return false;
  const top = all().at(-1);
  if (top) return isBefore(e, top.keyed) && !!elements.get(top.number)?.contains(target);
  return [target.closest(".completing"), document.activeElement].some((at) => at && isBefore(e, since.get(at) ?? 0));
}

/** The last press was late: all of it is for nobody. */
let late = false;
function onMouse(e: MouseEvent): void {
  if (/down$/.test(e.type)) late = isLate(e);
  if (e.button > 2 && all().length) return stop(e); // a side button turns the page, and that lies behind the box
  const isByKey = (e.type === "click" && !e.detail) || (e.type === "contextmenu" && e.button !== 2);
  if (e.type === "click" && !(late && !isByKey)) looksAfter(e);
  if (late && !isByKey) stop(e);
  else if (e.type === "mousedown") onPress(e);
}

function onPress(e: MouseEvent): void {
  const top = all().at(-1);
  // beside a dialog, on its shadow: nothing is there, and the keys stay in its field
  if (e.target instanceof Element && e.target.matches(".layer")) e.preventDefault();
  if (top && isBefore(e, top.keyed)) {
    return; // WebKitGTK may give the page a key before the click that was made before it: the click is for what was there then
  }
  const beside = (l: Opened): boolean => l.kind !== "dialog" && !(e.target instanceof Node && elements.get(l.number)?.contains(e.target));
  const kept = [...all()].reverse().find((l) => !beside(l));
  const first = all().find((l) => l.number > (kept?.number ?? 0));
  if (!first) return;
  close(first.number, "beside");
  // what stands in the middle has darkened all behind it: a press there closes it, and presses nothing that he can't see well
  if (first.kind === "small" && !first.at) (late = true), stop(e);
}

/** What gets the focus when a layer opens. `data-begins`: it, though a field stands before it. `data-answer`: a button that can't be
 *  pressed yet; with `autofocus` WebKit would give it the focus as soon as it can. */
const firstOf = (box: HTMLElement): HTMLElement => box.querySelector<HTMLElement>("[data-begins]") ?? box.querySelector<HTMLElement>("input, textarea, [autofocus], [data-answer=true]") ?? box.querySelector<HTMLElement>(reached) ?? box;

/** What had the focus last in the topmost layer. */
let held: HTMLElement | undefined;

/** What gets them again. */
const hadKeys = (element: HTMLElement): HTMLElement => (held && element.contains(held) ? held : firstOf(element));

/** A click from just before a layer came may give the focus to the text once more: it comes back, or the letters would go there. */
function onFocus({ target }: FocusEvent): void {
  const top = all().at(-1);
  const element = top && elements.get(top.number);
  if (target instanceof Element && target.matches("input, textarea")) since.set(target, keyed);
  if (!element || !(target instanceof HTMLElement)) return;
  if (element.contains(target)) held = target;
  else
    setTimeout(() => {
      if (all().at(-1) === top && !element.contains(document.activeElement)) hadKeys(element).focus({ preventScroll: true });
    });
}

function One(props: { layer: Opened }): JSX.Element {
  let box!: HTMLDivElement;
  const [spot, setSpot] = createSignal<Spot>();
  const [free, setFree] = createSignal(inRoom(props.layer.kind === "dialog"));
  const { layer } = props;
  /** On which side of a menu there is more than one sees. */
  const [more, setMore] = createSignal({ above: false, below: false });
  const look = (): void => void setMore({ above: box.scrollTop > 1, below: box.scrollTop + box.clientHeight < box.scrollHeight - 1 });
  const place = (): void => {
    queueMicrotask(look); // as high as it is now, once it has its place
    if (!layer.at) return void setFree(inRoom(layer.kind === "dialog"));
    setSpot(placeAt(layer.at, { width: box.offsetWidth, height: box.scrollHeight + box.offsetHeight - box.clientHeight }, spot()?.up, true));
  };
  const watch = new ResizeObserver(place);
  onMount(() => {
    elements.set(layer.number, box);
    place();
    watch.observe(box);
    for (const child of box.children) watch.observe(child);
    window.addEventListener("resize", place);
    firstOf(box).focus({ preventScroll: true });
  });
  onCleanup(() => {
    elements.delete(layer.number);
    watch.disconnect();
    window.removeEventListener("resize", place);
  });
  const style = (): JSX.CSSProperties => {
    const s = spot();
    return s ? { left: `${s.left}px`, top: `${s.top}px`, "max-height": `${s.height}px` } : {};
  };
  return (
    <div ref={over("layer", null)} class="layer" classList={{ dialog: layer.kind === "dialog", small: layer.kind === "small", menu: layer.kind === "menu", free: !layer.at }} style={layer.at ? {} : free()}>
      <div ref={box} class="box" classList={{ above: more().above, below: more().below }} onScroll={look} style={style()} role={layer.kind === "menu" ? "menu" : "dialog"} aria-label={typeof layer.label === "function" ? layer.label() : layer.label} aria-modal={layer.kind === "dialog"} tabindex={-1}>
        <Retry keepsTyped>{layer.view(() => close(layer.number))}</Retry>
      </div>
    </div>
  );
}

/** A dialog stands in the middle of the window, whatever lies there. */
const inRoom = (isDialog = false): JSX.CSSProperties => {
  const { left, top, right, bottom } = isDialog ? wholeRoom() : room();
  return { left: `${left}px`, top: `${top}px`, width: `${right - left}px`, height: `${bottom - top}px` };
};

/** What lies over the window without taking the keys: notices. */
export function Room(props: { readonly children: JSX.Element }): JSX.Element {
  const [tick, setTick] = createSignal(0);
  const bump = (): void => void setTick((n) => n + 1);
  onMount(() => window.addEventListener("resize", bump));
  onCleanup(() => window.removeEventListener("resize", bump));
  const style = (): JSX.CSSProperties => {
    tick();
    return inRoom();
  };
  return (
    <div ref={over("notices", null)} class="room-over" style={style()}>
      {props.children}
    </div>
  );
}

/** Stands once in the window, behind everything else in the page. */
export function Layers(props: Back): JSX.Element {
  liesOver(props, () => all().length > 0 && (lay.again(), true));
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("keyup", () => void ([down, spent] = ["", ""]), true);
  for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup", "click", "auxclick", "contextmenu"] as const) window.addEventListener(type, onMouse, true);
  window.addEventListener("focusin", onFocus, true);
  return <For each={all()}>{(layer) => <One layer={layer} />}</For>;
}
