import type { ReaderBounds } from "../channel";

/** What is to be seen of it: a reader lies over all, so it would also cover what a side bar has scrolled it under. */
export function measure(el: HTMLElement): ReaderBounds | null {
  let { left, top, right, bottom } = el.getBoundingClientRect();
  for (let over = el.parentElement; over; over = over.parentElement) {
    if (getComputedStyle(over).overflow === "visible") continue;
    const box = over.getBoundingClientRect();
    [left, top, right, bottom] = [Math.max(left, box.left), Math.max(top, box.top), Math.min(right, box.right), Math.min(bottom, box.bottom)];
  }
  if (right - left < 10 || bottom - top < 10) return null;
  return { x: left, y: top, width: right - left, height: bottom - top };
}

/** Tells once when this element no longer stands where it does now, whatever has moved it: what is left of the window when all around
 *  the element is taken away is seen to hold as much of it as now. Until the answer is called. */
export function whenMoved(el: HTMLElement, tells: () => void): () => void {
  const box = el.getBoundingClientRect();
  const rootMargin = [box.top, innerWidth - box.right, innerHeight - box.bottom, box.left].map((px) => `${-Math.floor(px)}px`).join(" ");
  let watch: IntersectionObserver;
  const looks = (threshold: number): void => {
    let isFirst = true;
    watch = new IntersectionObserver(
      ([seen]) => {
        if (!seen) return;
        const { top, left } = seen.boundingClientRect;
        const isThere = Math.abs(top - box.top) < 1 && Math.abs(left - box.left) < 1;
        if (!isFirst || !isThere) return (watch.disconnect(), tells());
        isFirst = false;
        if (Math.abs(seen.intersectionRatio - threshold) < 0.001) return;
        watch.disconnect();
        looks(seen.intersectionRatio); // a part of it is hidden
      },
      { rootMargin, threshold },
    );
    watch.observe(el);
  };
  looks(1);
  return () => watch.disconnect();
}

