// A picture among the words of a row: which one the mouse is on, and pulling it larger or smaller by the grip that stands at its
// corner (chapter 03).
import type { Caret, DrawingKind, SlotKind } from "../../channel";

/** A picture that stands in a text: its link, with all that belongs to it, from `at` to `to`. */
export interface OnPicture {
  readonly at: Caret;
  readonly to: number;
  /** Its way from the graph's folder. */
  readonly file: string;
  readonly drawing: DrawingKind | null;
}

/** What a box shows, and where its text begins in that of the row, as it was when the box was made. */
export const pictureOfBox: WeakMap<Element, { readonly file: string; readonly drawing: DrawingKind | null; readonly from: number; readonly length: number }> = new WeakMap();

export function holdsPicture(box: HTMLElement, what: SlotKind, from: number, source: string): void {
  if ("Picture" in what) pictureOfBox.set(box, { file: what.Picture.file, drawing: what.Picture.drawing, from, length: source.length });
  else if ("Media" in what && what.Media.grip) pictureOfBox.set(box, { file: what.Media.file, drawing: null, from, length: source.length });
  else pictureOfBox.delete(box);
}

/** The box of the picture under the mouse; of one that isn't there the text is meant. */
export function pictureUnder(target: EventTarget | null): HTMLElement | null {
  const box = target instanceof Element && target.matches("img, .grip") ? target.closest<HTMLElement>(".slot") : null;
  return box && pictureOfBox.has(box) ? box : null;
}

/** Hundredths of the room. A smaller one could hardly be taken hold of again. */
const LEAST = 5;

/** So much room, in points of the screen, a box has in its row. */
function roomOf(box: HTMLElement): number {
  const line = box.parentElement!.closest<HTMLElement>(".cm-line, td, th") ?? box.parentElement!;
  const { paddingLeft, paddingRight } = getComputedStyle(line);
  return line.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight);
}

/** From the press on the grip until it is let go: the picture follows the mouse. Escape, or another button, leaves it as it was. */
export function pull(box: HTMLElement, press: MouseEvent, done: (width: number) => void): void {
  const picture = box.querySelector<HTMLImageElement | HTMLVideoElement>("img, video")!;
  const [room, began, before] = [roomOf(box), picture.offsetWidth, [box.style.width, picture.style.cssText, picture.className] as const];
  const over = new AbortController();
  const { signal } = over;
  let width: number | null = null;
  const ends = (): void => {
    over.abort();
    document.documentElement.classList.remove("pulling");
    // what the text says is drawn in the same task
    [box.style.width, picture.style.cssText, picture.className] = before;
  };
  document.documentElement.classList.add("pulling");
  window.addEventListener(
    "mousemove",
    (e) => {
      if (!(e.buttons & 1)) return ends(); // it was let go outside the window
      const now = Math.round(((began + e.clientX - press.clientX) / room) * 100);
      width = Math.min(100, Math.max(LEAST, now));
      picture.className = "sized";
      picture.style.cssText = "";
      box.style.width = `${width}%`;
    },
    { signal },
  );
  window.addEventListener(
    "mouseup",
    () => {
      ends();
      if (width !== null) done(width);
    },
    { signal },
  );
  window.addEventListener("mousedown", ends, { signal, capture: true });
  window.addEventListener("blur", ends, { signal });
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      ends();
    },
    { signal, capture: true },
  );
}
