// Who has the keys when something has closed (17, H11): the one place that says it, for what lies over the window and for a box in the
// page alike. What had them before gets them again, if it waited under a menu or a dialog and is still there; else what still lies there;
// else the text where the user is: what he could leave, as the find bar, has been left by him. Who draws something that opens and closes
// writes nothing for it.
import { isLetter, type WaitingKey } from "../../surface";

export interface Back {
  /** The keys go to where the user is. */
  readonly back: () => void;
  /** This one came before they were there. False: nobody there takes it. */
  readonly presses: (key: WaitingKey) => boolean;
}
let behind: Back = { back() {}, presses: () => false };
/** What still lies there takes them. False: nothing does. */
let below = (): boolean => false;
export const liesOver = (all: Back, takes: typeof below): void => void ([behind, below] = [all, takes]);
export const goesBack = (): void => behind.back();
/** To who has the keys now: a field takes only letters. */
export function presses(key: WaitingKey): boolean {
  if (!document.activeElement?.matches("input, textarea")) return behind.presses(key);
  const words = typeof key === "string" ? key : key instanceof KeyboardEvent && isLetter(key) ? key.key : null;
  return words !== null && document.execCommand("insertText", false, words);
}

export const isDrawn = (element: Element): boolean => element.isConnected && element.checkVisibility();
/** Nothing that one sees has the keys. */
export const isNowhere = (at: Element | null): boolean => at === null || at === document.body || !isDrawn(at);

/** Buttons that have the focus only because the mouse has pressed them: nobody was there, and nobody wants to go back to them. */
const pressed = new WeakSet<Element>();
window.addEventListener("focusin", ({ target }) => target instanceof Element && (target.matches("button:not(:focus-visible)") ? pressed.add(target) : pressed.delete(target)), true);

function givesKeys(before: Element | null): void {
  if (before instanceof HTMLElement && before !== document.body && !pressed.has(before)) before.focus({ preventScroll: true });
  if (document.activeElement !== before || isNowhere(before)) below() || goesBack();
}

/** What this changes may take away what has the keys. */
export function keepsKeys(change: () => void): void {
  const wasSomewhere = !isNowhere(document.activeElement);
  change();
  if (wasSomewhere && isNowhere(document.activeElement)) givesKeys(null);
}

/** `closes` takes these away, and may lead elsewhere. `before`: what has waited under them. */
export function closing(gone: readonly (Element | undefined)[], before: Element | null, closes: () => void): void {
  const had = document.activeElement;
  const isInside = gone.some((element) => element?.contains(had));
  closes();
  const now = document.activeElement;
  if (isNowhere(now) || (isInside && now === had)) givesKeys(before);
}
