// Lengths that the style sheet decides and the program must know before anything is drawn.

const read = new Map<string, number>();
/** A length of look.css, in pixels. Read once: to ask for it makes the window reckon its styles. */
export function lengthOf(name: `--${string}`): number {
  let length = read.get(name);
  if (length === undefined) read.set(name, (length = parseFloat(getComputedStyle(document.documentElement).getPropertyValue(name))));
  return length;
}
