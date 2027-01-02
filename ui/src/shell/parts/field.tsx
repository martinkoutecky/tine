// Where one writes belongs to the window, not to what is drawn (design/17, H13). Every text field of `shell` is a `TextField`, and
// bin/walls refuses a bare one. Who uses it does nothing for it: if what it was drawn in goes while he writes, the window takes the
// very element into a box of its own, with its words, its cursor and a word that is half composed. (A new one would not do: where
// a field goes in the middle of a composition, WebKitGTK gives no other one a letter till he presses somewhere.)
import { type Accessor, createEffect, createSignal, createUniqueId, type JSX, onCleanup, Show, splitProps } from "solid-js";
import { say } from "../../speech";
import { nameOf, writesIn } from "../../surface";
import { over } from "./over";
import { IconButton } from "./icon";
import { type Back, lay, Layers, layers } from "./layers";
import { begins } from "./undoing";
import "./field.css";

type Element = HTMLInputElement | HTMLTextAreaElement;
type Hears<E extends Event> = (e: E & { readonly currentTarget: Element; readonly target: globalThis.Element }) => void;
interface Heard {
  readonly onInput?: Hears<InputEvent>;
  readonly onChange?: Hears<Event>;
  readonly onKeyDown?: Hears<KeyboardEvent>;
  readonly onFocus?: Hears<FocusEvent>;
  readonly onBlur?: Hears<FocusEvent>;
  readonly onCompositionEnd?: Hears<CompositionEvent>;
  readonly onCopy?: Hears<ClipboardEvent>;
  readonly onCut?: Hears<ClipboardEvent>;
  readonly onPaste?: Hears<ClipboardEvent>;
}

/** Whose the words still are when what was drawn is gone. */
export interface Owner {
  /** With each letter that he writes in the box. */
  readonly writes?: (words: string) => void;
  /** He goes on from there. */
  readonly hands: (words: string) => void;
  /** He gives them up, or they have no place any more. */
  readonly drops?: () => void;
  /** Whether that where they go is still there, as long as the box stands. Without it, it is. */
  readonly stands?: () => Accessor<boolean>;
}
interface Own extends Heard {
  /** What one writes there: for who hears it read, and above the box. */
  readonly label: string;
  /** Asked when it goes; without it, or if it has none, the words are offered back to him. */
  readonly gone?: () => Owner | null;
  /** It can have more than one line. */
  readonly lines?: true;
  readonly ref?: Element | ((element: never) => void);
  readonly "data-begins"?: string | boolean | undefined;
}
type Plain<A> = Omit<A, keyof Own | "disabled" | "aria-label" | "children" | `on${string}`>;
/** No `disabled`: it would take the keys from him; `readOnly` does it. */
export type FieldOf = Own & Plain<JSX.InputHTMLAttributes<HTMLInputElement>> & Pick<JSX.TextareaHTMLAttributes<HTMLTextAreaElement>, "rows">;

/** The one in which he writes, till he goes elsewhere; a menu or a dialog over it is not elsewhere. */
let his: His | null = null;
interface His {
  readonly element: Element;
  readonly gone: Own["gone"];
  readonly label: string;
  isWritten: boolean;
}
/** Those he goes back to when what lies over them closes, with a field of its own in which he may write meanwhile. */
let under: readonly His[] = [];
function isHis(element: Element, { label, gone }: Pick<Own, "label" | "gone">): { isWritten: boolean } {
  if (his?.element !== element) {
    const at = under.findIndex((one) => one.element === element);
    const before = under[at];
    if (before) under = under.slice(0, at);
    else if (his && lay.over(his.element)) under = [...under, his];
    his = before ?? { element, gone, label, isWritten: false };
  }
  writesIn({ label, words: element.value });
  return his;
}
function isLeft(): void {
  his = under.at(-1) ?? null;
  under = under.slice(0, -1);
  writesIn(his && { label: his.label, words: his.element.value });
}

/** What goes now goes by what he does at this moment, and by no other program and no other window. */
const isHisDeed = (): boolean => /^(key|mouse|pointer|touch|click|submit|focus|blur|input|beforeinput|composition|change|paste|cut)/.test(window.event?.type ?? "");

const HEARD = { input: "onInput", change: "onChange", keydown: "onKeyDown", focus: "onFocus", blur: "onBlur", compositionend: "onCompositionEnd", copy: "onCopy", cut: "onCut", paste: "onPaste" } as const satisfies Readonly<Record<string, keyof Heard>>;

export function TextField(props: FieldOf): JSX.Element {
  const [own, heard, rest] = splitProps(props, ["label", "gone", "lines", "ref"], Object.values(HEARD));
  let element!: Element;
  let isGone = false;
  const hears = (which: keyof Heard, e: Event): void => {
    if (e instanceof KeyboardEvent) {
      // what the input method has is for nobody else: not for the field, nor for what it is drawn in
      if (e.isComposing || e.keyCode === 229) return e.stopPropagation();
      if (e.key === "Escape" && nameOf(e) !== "escape") return; // with Ctrl, Alt or Shift it is another key
    }
    if (isGone) return; // in the box it is nobody's but the window's
    if (which === "onInput") isHis(element, own).isWritten = true;
    if (which === "onFocus") isHis(element, own);
    // by these he has handed it over or given it up, whatever becomes of the field by it
    if (e instanceof KeyboardEvent && /^(enter|escape|(shift\+)?tab)$/.test(nameOf(e))) isHis(element, own).isWritten = false;
    if (which === "onBlur" && his?.element === element && document.hasFocus() && !lay.over(element)) isLeft();
    (heard[which] as Hears<Event> | undefined)?.(e as Parameters<Hears<Event>>[0]);
  };
  const begins = (one: Element): void => {
    element = one;
    // at the element itself: what it is drawn in may let no key out
    for (const type of Object.keys(HEARD) as (keyof typeof HEARD)[]) one.addEventListener(type, (e) => hears(HEARD[type], e));
    (own.ref as ((element: Element) => void) | undefined)?.(one);
  };
  onCleanup(() => {
    // he goes elsewhere with one press, and nobody else is to have the words: that is leaving it, though WebKit says so to nobody
    if (his?.element === element && his.isWritten && !own.gone && isHisDeed() && !lay.isClosing(element)) for (const type of ["change", "blur"]) element.dispatchEvent(new Event(type));
    isGone = true;
    const one = his?.element === element ? his : under.find((each) => each.element === element);
    if (!one) return;
    const { isWritten } = one;
    if (one === his) isLeft();
    else under = under.filter((each) => each !== one);
    if (lay.isClosing(element)) return; // with all that its words were for
    const to = own.gone?.() ?? null;
    if (isHisDeed()) return isWritten ? to?.hands(element.value) : undefined;
    takes({ element, label: own.label, to, at: element.getBoundingClientRect() }, isWritten);
  });
  return own.lines ? <textarea {...(rest as JSX.TextareaHTMLAttributes<HTMLTextAreaElement>)} aria-label={own.label} ref={begins} /> : <input {...rest} aria-label={own.label} ref={begins} />;
}

// --- the box

/** One writes in it as in the page: the words are in their block with each letter. */
interface Editor {
  /** The block is there no more. */
  readonly isLost: boolean;
  moved(): void;
  close(): void;
}
interface Gone {
  readonly element: Element | HTMLElement;
  readonly label: string;
  readonly to: Owner | null;
  /** Where he looks. */
  readonly at: { readonly left: number; readonly top: number } | null;
  /** What he wrote before has been handed over already. */
  readonly isAfter?: true;
  /** What stands in the element, if that is no field. */
  readonly editor?: Editor;
}
const [gone, setGone] = createSignal<Gone | null>(null);
const [isSeen, setSeen] = createSignal(false);
/** What it has to do for the element is done: this is for his next words, which have no owner. */
const [isHandedOver, setHandedOver] = createSignal(false);
/** What the words are for is still there. */
const [stands, setStands] = createSignal(true);
/** Who takes them, as it is now. */
const ownerOf = ({ to }: Gone): Owner | null => (isHandedOver() || !stands() ? null : to);
let offers = (_: string): void => {};
let goesBack = (): void => {};
/** Where they were to go they can't, and nothing in sight tells him. */
export const givesBack = (words: string): void => offers(words);

/** All else belongs to where it stood. */
const KEEPS = /^(type|aria-label|spellcheck|inputmode|dir|rows|autocomplete)$/;

const wordsIn = ({ element }: Gone): string => ("value" in element ? element.value : "");

function takes(one: Gone, isWritten: boolean): void {
  const { element, to, editor } = one;
  if (editor?.isLost) return editor.close(), losesPlace(one.label, "");
  const [from, until] = "value" in element ? [element.selectionStart, element.selectionEnd] : [];
  const words = isWritten || to ? wordsIn(one) : "";
  const isInLayer = element.closest(".layer") !== null;
  // what was drawn goes in this same turn; the keys may have gone elsewhere with it
  queueMicrotask(() => {
    const before = gone();
    if (before) leaves(before);
    setHandedOver(false);
    setStands(true);
    const now = document.activeElement;
    const isElsewhere = now !== null && now !== document.body && now !== element && !layers().length;
    if (isElsewhere || isInLayer) {
      editor?.close();
      if (isWritten) hands(one, words);
      return isInLayer ? lay.again() : undefined;
    }
    for (const name of element.getAttributeNames()) if (!KEEPS.test(name)) element.removeAttribute(name);
    if ("value" in element && element.value !== words) begins(element, (element.value = words));
    setSeen(editor !== undefined || (isWritten && words !== ""));
    setGone(one);
    if (layers().length) return; // the box has the keys when that closes
    if (!("value" in element)) return editor!.moved();
    element.focus({ preventScroll: true });
    element.setSelectionRange(Math.min(from ?? 0, words.length), Math.min(until ?? 0, words.length));
    writesIn({ label: one.label, words });
  });
}

/** What stands there goes to whom it belongs. */
function hands(one: Gone, words: string): void {
  const to = ownerOf(one);
  if (to) return to.hands(words);
  if (!isHandedOver()) one.to?.drops?.();
  if (words.trim()) offers(words);
}
function leaves(one: Gone): void {
  setGone(null);
  writesIn(null);
  one.editor?.close();
  if (isSeen() || one.to) hands(one, wordsIn(one));
}

/** The window is to be closed: what he has written in a title or the like is done first. Answers with what stands in the box and is nobody's. */
export function handsOver(): { readonly label: string; readonly words: string } | null {
  const box = gone();
  if (box) {
    const words = wordsIn(box);
    if (ownerOf(box)) return leaves(box), null;
    if (!isHandedOver()) box.to?.drops?.();
    setGone(null);
    box.editor?.close();
    return isSeen() && words.trim() ? { label: box.label, words } : null;
  }
  if (!his?.isWritten) return null;
  his.isWritten = false;
  const owner = his.gone?.();
  if (!owner?.writes) owner?.hands(his.element.value); // else it has each letter already
  return null;
}

/**
 * The words of a block, which he wrote in an editor of their own: what was drawn round it goes, and the same element goes on in the box.
 * Answers with what a key does there, which it asks first; until now it has asked what goes.
 */
export function goesOn(element: HTMLElement, label: string, editor: Editor): (key: string) => boolean {
  if (isHisDeed()) editor.close();
  else takes({ element, label, to: null, at: element.getBoundingClientRect(), editor }, false);
  return (key) => {
    const one = gone();
    if (one?.element !== element || !/^(escape|enter|(shift\+)?tab)$/.test(key)) return false;
    leaves(one);
    if (key === "escape") goesBack();
    else takesNext(label); // his next letters are for no block that he hasn't chosen
    return true;
  };
}

/** In the page before this one he wrote in a field; what he types next has no place. */
export const losesPlace = (label: string, words: string): void => takesNext(label, words, {});
function takesNext(label: string, words = "", how: Pick<Gone, "isAfter"> = { isAfter: true }): void {
  const element = document.createElement("input");
  element.spellcheck = false;
  element.value = words;
  element.setSelectionRange(words.length, words.length);
  element.setAttribute("aria-label", label);
  takes({ element, label, to: null, at: null, ...how }, words !== "");
}

/** What lies over everything else, once in the window. `back`: the keys go to where the user is. */
export function Above(props: Back & { readonly offers: (words: string) => void }): JSX.Element {
  return (
    <>
      <Writing {...props} />
      <Layers presses={props.presses} back={() => {
        const one = gone();
        if (!one) props.back();
        else if (one.editor) one.editor.moved();
        else one.element.focus({ preventScroll: true });
      }} />
    </>
  );
}
function Writing(props: { readonly offers: (words: string) => void; readonly back: () => void }): JSX.Element {
  [offers, goesBack] = [props.offers, props.back];
  const id = createUniqueId();
  return (
    <Show when={gone()} keyed>
      {(one) => {
        const { element, label, to, at } = one;
        const isThere = to?.stands?.();
        if (isThere) createEffect(() => setStands(isThere()));
        element.setAttribute("aria-describedby", id);
        const closes = (): void => {
          const [words, its] = [wordsIn(one), isHandedOver() ? null : to];
          setGone(null);
          writesIn(null);
          one.editor?.close();
          its?.drops?.();
          if (isSeen() && words.trim()) offers(words);
          props.back();
        };
        const key = (e: KeyboardEvent): void => {
          if (!("value" in element) || e.target !== element || e.isComposing || e.keyCode === 229 || !/^(escape|enter|(shift\+)?tab)$/.test(nameOf(e))) return;
          e.preventDefault();
          if (e.key === "Escape") return closes();
          // and it keeps the keys: his next letters are for no block that he hasn't chosen
          hands(one, element.value);
          setHandedOver(true);
          setSeen(false);
          element.value = "";
          begins(element, "");
          writesIn({ label, words: "" });
        };
        const writes = (): void => {
          if (!("value" in element)) return;
          setSeen(true);
          if (!isHandedOver()) to?.writes?.(element.value);
          writesIn({ label, words: element.value });
        };
        const goes = (e: FocusEvent): void => {
          const box = e.currentTarget as HTMLElement;
          if (document.hasFocus() && !layers().length) queueMicrotask(() => gone() === one && !box.contains(document.activeElement) && leaves(one));
        };
        const place = at && { left: `${Math.max(8, Math.min(at.left, innerWidth - 360))}px`, top: `${Math.max(8, Math.min(at.top, innerHeight - 140))}px` };
        return (
          <section ref={over("writing")} class="writing" classList={{ unseen: !isSeen() }} style={place ?? {}} onKeyDown={key} onInput={writes} onFocusOut={goes}>
            <p id={id}>{say(isHandedOver() || one.isAfter ? "field.after" : one.editor ? "field.goneBlock" : ownerOf(one) ? "field.goneKnown" : "field.gone", { label })}</p>
            {element}
            <IconButton of="close" words={say("field.close")} does={closes} />
          </section>
        );
      }}
    </Show>
  );
}
