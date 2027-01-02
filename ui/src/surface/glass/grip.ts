// A press that lets go where it began is a click; one that moves first takes hold of something.

/** So many pixels a hand may tremble. */
const TREMBLE = 5;

/** Exactly one of the two is called, once: `moved` as soon as the mouse is that far away, or `clicked` when it is let go. */
export function clickOrDrag(press: MouseEvent, clicked: () => void, moved: (now: MouseEvent) => void): void {
  const over = new AbortController();
  const { signal } = over;
  const ends = (then: () => void): void => (over.abort(), then());
  const isFar = (e: MouseEvent): boolean => Math.hypot(e.clientX - press.clientX, e.clientY - press.clientY) > TREMBLE;
  window.addEventListener("mousemove", (e) => isFar(e) && ends(() => moved(e)), { signal });
  window.addEventListener("mouseup", (e) => e.button === press.button && ends(clicked), { signal });
}
