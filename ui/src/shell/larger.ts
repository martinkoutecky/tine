// Everything larger or smaller (chapter 18). How large is a setting of this device; here are the wheel that changes it, and what a
// window does when it has changed.
import type { Core } from "../channel";
import type { Window } from "../surface";
import type { Frame } from "./frame";
import { isMac } from "./keys";

/** What one step of a mouse's wheel is at least, in pixels; a finger on a touchpad sends many smaller ones, and as much of them makes a step. */
const STEP = 40;
/** A finger that has rested so long, in ms, begins anew. */
const RESTS = 250;

/**
 * With the modifier the wheel makes everything larger. Whoever does something else with it, as a large picture, has prevented that. A scroll that
 * runs on when the key goes down stays one. Two fingers that move apart come as a wheel with Ctrl, too, though nobody holds that key: they do nothing here.
 */
export function resizesByWheel(frame: Frame): void {
  const key = isMac ? "Meta" : "Control"; // on a Mac Ctrl and the wheel belong to the system
  let [sum, last, scrolled] = [0, 0, -Infinity];
  let isHeld = false;
  addEventListener("keydown", (e) => void (isHeld ||= e.key === key), true);
  addEventListener("keyup", (e) => void (isHeld &&= e.key !== key), true);
  addEventListener("blur", () => void (isHeld = false));
  const turned = (e: WheelEvent): void => {
    if (e.defaultPrevented || !e.deltaY || e.altKey) return;
    if (!(isMac ? e.metaKey : e.ctrlKey) || e.timeStamp - scrolled < RESTS) {
      scrolled = e.timeStamp;
      return;
    }
    const isNotch = e.deltaMode !== WheelEvent.DOM_DELTA_PIXEL || Math.abs(e.deltaY) >= STEP / 2;
    if (!isHeld && !isNotch && !isMac) return e.preventDefault(); // without a notch it may be the fingers; with one the key went down where no page heard of it
    e.preventDefault();
    if (e.timeStamp - last > RESTS || Math.sign(sum) !== Math.sign(e.deltaY)) sum = 0;
    last = e.timeStamp;
    sum = isNotch ? Math.sign(e.deltaY) * STEP : sum + e.deltaY;
    if (Math.abs(sum) < STEP) return;
    frame.resize(-Math.sign(sum));
    sum = 0;
  };
  addEventListener("wheel", turned, { passive: false });
}

/**
 * Another size holds. The app gives it to the web view, and the page hears of it as of a window that has become smaller or larger. What he looks at is
 * brought to its place at each such news, before anything is drawn, until the app has done all that it was asked for: of several sizes, one soon after
 * the other, the first is where he was.
 */
export function resizer(core: Core, window: Window): (size: number) => void {
  let back: (() => void) | null = null;
  let asked = 0;
  addEventListener("resize", () => back?.());
  return (size) => {
    back ??= window.keepsInSight();
    asked++;
    void core.applySize().then(() => {
      // WebKitGTK 2.50 keeps drawn bullets where they were, until something that each row inherits is another
      document.documentElement.style.setProperty("--everything", `${size / 100}`);
      back?.();
      if (!--asked) back = null;
    });
  };
}
