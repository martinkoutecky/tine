import { msg } from "../i18n";
// EXPERIMENTAL, opt-in (Settings → Appearance, default OFF). WebKitGTK never
// synthesizes scroll momentum — each mouse-wheel notch jumps a fixed ~90px with
// no acceleration and no coast (see tine-rendering-perf / webkit-scroll-research).
// Lenis re-animates those discrete jumps into continuous motion. We tune it for
// *smoothing*, not inertia (high lerp ⇒ it catches up fast, minimal coast), since
// the complaint is the stepped feel, not a wish for long gliding.
//
// Scoped to the journal feed scroller (`.main-content`) so it never hijacks the
// sidebar / modals / PDF pane (all siblings, outside the wrapper). The one
// in-feed scroller — the autocomplete dropdown — carries `data-lenis-prevent`.
// Designed to be trivially revertible: delete this file + its Settings toggle +
// the `lenis` dep, and Tine is back to native scrolling.

import { createSignal } from "solid-js";
import Lenis from "lenis";
import { filePref } from "./index";
import { backend } from "../interface";
import { writePreference, seedPreference, preferenceRevision, preferenceReadCurrent } from "./preferenceWrites";
import { readOwned, ownedWhen } from "../owned";
import { pushToast } from "../toasts";
import { mainWindow, requestFrame, windowOf } from "../windowRealm";

const [enabled, setEnabled] = createSignal(filePref("smooth_scroll").defaultValue);
/** Reactive: is smooth scrolling currently on? (drives the Settings toggle) */
export const smoothScrollEnabled = enabled;

// Every pane's scroller that is on screen, and its Lenis while smoothing is on.
const scrollers = new Map<HTMLElement, Lenis | null>();
let cancelFrame: (() => void) | undefined;

const loop = (t: number) => {
  for (const lenis of scrollers.values()) lenis?.raf(t);
  cancelFrame = requestFrame(mainWindow, loop);
};

function install(): void {
  for (const [wrapper, lenis] of scrollers) {
    if (lenis) continue;
    scrollers.set(wrapper, new Lenis({
      wrapper,
      content: wrapper.firstElementChild as HTMLElement,
      smoothWheel: true,
      // lerp = per-frame catch-up toward the target (fps-normalized). Higher =
      // snappier / less coast. 0.2 smooths the ~90px steps but settles quickly —
      // this is THE knob to tune if it feels too floaty (raise) or too abrupt (lower).
      lerp: 0.2,
      wheelMultiplier: 1, // don't change scroll *speed*, only smooth it
    }));
  }
  if (scrollers.size) cancelFrame ??= requestFrame(mainWindow, loop);
}

function destroy(): void {
  cancelFrame?.();
  cancelFrame = undefined;
  for (const [wrapper, lenis] of scrollers) {
    lenis?.destroy();
    scrollers.set(wrapper, null);
  }
}

/** A pane announces its scroller, whose one child is the page column; call the
 * returned function when that scroller goes. O(panes). */
export function smoothScroller(wrapper: HTMLElement): () => void {
  // Lenis tests elements against this window's classes; a workspace window scrolls natively.
  if (windowOf(wrapper) !== mainWindow) return () => {};
  scrollers.set(wrapper, null);
  if (enabled()) install();
  return () => {
    scrollers.get(wrapper)?.destroy();
    scrollers.delete(wrapper);
    if (!scrollers.size) destroy();
  };
}

function apply(on: boolean): void {
  setEnabled(on);
  if (on) install();
  else destroy();
}

/** Apply live immediately, then queue a device-local write. Failure restores
 * the last confirmed value and scroller state and toasts. Return does not
 * confirm persistence. O(panes) plus write. */
export function setSmoothScroll(on: boolean): void {
  writePreference(enabled, apply, on, (next) => backend().setSmoothScroll(next), msg("toast-save-smooth-scroll-failed"));
}

/** Load the preference at startup (default OFF); read failure toasts and resolves. */
export async function initSmoothScroll(): Promise<void> {
  const revision = preferenceRevision(enabled);
  const owner = ownedWhen(() => preferenceReadCurrent(enabled, revision));
  try {
    const result = await readOwned(owner, backend().getSmoothScroll());
    if (result.kind === "current") { apply(result.value); seedPreference(enabled); }
  } catch {
    pushToast(msg("smooth-scroll-could-not-load-smooth-scrolling-preference"), "error");
  }
}
