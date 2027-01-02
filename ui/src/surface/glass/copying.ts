// A piece of code among words and an address have a button behind them while one points there: a press copies them as they are
// written (chapter 03), and the cursor stays where it is.
import { copyText } from "../../channel";

/** So long it waits for the mouse on its way from the words. */
const STAYS = 300;
/** As long as the tick stands that says it is done. */
const SEEN = 1500;

export interface Copyable {
  readonly box: Element;
  readonly text: string;
}

export class Copying {
  private readonly lifetime = new AbortController();
  private readonly button = document.createElement("button");
  private of: Copyable | null = null;
  private goes: ReturnType<typeof setTimeout> | undefined;

  /** `at`: what one points at, if it can be copied. */
  constructor(view: HTMLElement, scroller: HTMLElement, words: () => readonly [string, string], at: (e: MouseEvent) => Copyable | null) {
    this.button.className = "copies";
    this.button.type = "button";
    this.button.tabIndex = -1;
    this.button.hidden = true;
    view.append(this.button);
    view.addEventListener("mouseover", (e) => {
      if (e.target === this.button) return clearTimeout(this.goes);
      const of = e.buttons ? null : at(e);
      if (!of) return this.leaves();
      clearTimeout(this.goes);
      if (of.box === this.of?.box) return;
      this.of = of;
      const place = [...of.box.getClientRects()].at(-1);
      if (!place) return this.hides();
      this.says(words()[0], false);
      this.button.hidden = false;
      // small, in the same line: above or below it the letters of another line would be covered
      const { width, height } = this.button.getBoundingClientRect();
      this.button.style.left = `${Math.min(place.right + 3, scroller.getBoundingClientRect().right - width)}px`;
      this.button.style.top = `${(place.top + place.bottom - height) / 2}px`;
    });
    view.addEventListener("mouseleave", () => this.leaves());
    scroller.addEventListener("scroll", () => this.hides(), { passive: true });
    const seen = new ResizeObserver(() => this.hides());
    seen.observe(view); // the words are elsewhere then
    const { signal } = this.lifetime;
    signal.addEventListener("abort", () => seen.disconnect());
    window.addEventListener("keydown", () => this.hides(), { capture: true, signal });
    this.button.addEventListener("mousedown", (e) => (e.preventDefault(), e.stopPropagation()));
    this.button.addEventListener("click", () => {
      if (!this.of) return;
      const of = this.of;
      void copyText(of.text).then((ok) => {
        if (!ok || this.of !== of) return;
        this.says(words()[1], true);
        clearTimeout(this.goes);
        this.goes = setTimeout(() => this.hides(), SEEN);
      });
    });
  }

  destroy(): void {
    this.lifetime.abort();
    this.hides();
  }

  /** Drawn as a picture; the words are for the ear, and for who stays on it. */
  private says(words: string, isDone: boolean): void {
    this.button.title = this.button.ariaLabel = words;
    this.button.classList.toggle("done", isDone);
  }
  private leaves(): void {
    if (!this.of) return;
    clearTimeout(this.goes);
    this.goes = setTimeout(() => this.hides(), STAYS);
  }
  private hides(): void {
    if (!this.of) return; // each key comes here, in every split
    clearTimeout(this.goes);
    this.of = null;
    if (!this.button.hidden) this.button.hidden = true; // with each key, in each column: an attribute set again is a change, too
  }
}
