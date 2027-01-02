// What names stand on the screen, for whoever asks the core about them: the text says of a link what it names.

/** So long, in ms, the window goes on drawing before it is looked through. */
const PAUSE = 100;

/** Calls `look` now and after whatever is drawn. */
export function whenDrawn(look: () => void): void {
  let timer = 0;
  const later = (): void => {
    timer ||= window.setTimeout(() => {
      timer = 0;
      look();
    }, PAUSE);
  };
  new MutationObserver(later).observe(document.body, { subtree: true, childList: true });
  later();
}

/** What these elements name, each once, in order. */
export const namesDrawn = (elements: string, nameOf: (element: HTMLElement) => string | undefined): string[] =>
  [...new Set([...document.querySelectorAll<HTMLElement>(elements)].flatMap((element) => nameOf(element) ?? []))].sort();
