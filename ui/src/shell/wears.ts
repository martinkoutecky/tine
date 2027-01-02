import type { Dress } from "../channel";

declare global {
  interface Window {
    /** From `app/src/wears.js`, which has run before this page was read. */
    wears(dress: Dress): void;
  }
}

/** Puts on the page how everything is to look on this device; the styles go by it. */
export const wears = (dress: Dress): void => globalThis.window.wears(dress);
