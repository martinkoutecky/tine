import { isPhoneScreen } from "./navigation/leaf";

/** The pinned parent rows: how many stay at the top (`max`; GH #1128: on a
 * phone only the three nearest, so the text under them keeps its room) and the
 * height that `rows` of them take. Reactive. */
export function pinStack(): { max: number; height: (rows: number) => number } {
  const max = isPhoneScreen() ? 3 : Infinity;
  return { max, height: rows => Math.min(rows, max) * 30 };
}

/** A page embed's main row contains the entire foreign outline. Its controls
 * mark the visible host bullet, not the bottom of that outline (GH #898).
 * IO and caret reveal share this; host-kind changes remount the pin. */
export function stickyRow(block: Element): HTMLElement | null {
  return block.querySelector<HTMLElement>(":scope > .block-main > [data-sticky-row]")
    ?? block.querySelector<HTMLElement>(":scope > .block-main");
}
