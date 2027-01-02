// How high is what somebody has drawn into a box (W9)? One observer looks at all of them: each observer is called by itself, and what
// it tells would be a change of its own, with a layout of its own. Who draws needs to know nothing of it.

/** Bare words, in no element: nobody can observe them, and the line has the height they need. */
export const isBare = (box: Element): boolean => [...box.childNodes].some((node) => node instanceof Text && node.data.trim() !== "");

/** From the top of the first to the bottom of the last that takes room; what lies over the others, as the grip of a picture, takes none. */
function heightIn(box: Element): number {
  const all = [...box.children].filter((e): e is HTMLElement => e instanceof HTMLElement && e.offsetHeight > 0 && getComputedStyle(e).position !== "absolute");
  return all.length ? Math.max(...all.map((e) => e.offsetTop + e.offsetHeight)) - Math.min(...all.map((e) => e.offsetTop)) : 0;
}

export class Heights {
  private readonly tells = new Map<Element, (pixels: number) => void>();
  private readonly sizes = new ResizeObserver((entries) => {
    for (const box of new Set(entries.map(({ target }) => target.parentElement))) {
      const tell = box && this.tells.get(box);
      // one that is words among others has the height of its lines, whatever it is given
      if (!tell || getComputedStyle(box).display === "inline") continue;
      const pixels = heightIn(box);
      if (pixels) tell(pixels); // it is empty for a moment: until a picture is there, or while its player stands elsewhere
    }
  });
  private readonly comings = new MutationObserver((records) => {
    for (const { target, addedNodes } of records) {
      if (!this.tells.has(target as Element)) continue;
      for (const node of addedNodes) if (node instanceof Element && node.parentElement === target) this.sizes.observe(node);
    }
  });

  /** Tells how high that is which stands in the box, soon and whenever it changes. */
  watch(box: Element, tell: (pixels: number) => void): () => void {
    this.tells.set(box, tell);
    this.comings.observe(box, { childList: true });
    for (const child of box.children) this.sizes.observe(child);
    return () => {
      if (this.tells.get(box) === tell) this.tells.delete(box);
      for (const child of box.children) this.sizes.unobserve(child);
    };
  }
}
