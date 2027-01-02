import type { Dress, MadeTheme } from "../channel";

declare global {
  interface Window {
    /** From `app/src/wears.js`, which has run before this page was read. */
    wears(dress: Dress): void;
    wearsMade(element: HTMLElement, made: MadeTheme | null): void;
  }
}

/** Puts on the page how everything is to look on this device; the styles go by it. */
export function wears(dress: Dress): void {
  globalThis.window.wears(dress);
  if (dress.made || document.documentElement.classList.contains("own-selection")) marksSelection();
}
/** The colour of chosen words is the system's until somebody gives one: a rule for it that says nothing would already change their letters. */
export function marksSelection(): void {
  document.documentElement.classList.toggle("own-selection", getComputedStyle(document.body).getPropertyValue("--selection").trim() !== "");
}
/** The colours of this theme for what stands in this element. */
export const wearsMade = (element: HTMLElement, made: MadeTheme | null): void => globalThis.window.wearsMade(element, made);
