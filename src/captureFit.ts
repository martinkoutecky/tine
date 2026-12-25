/**
 * The height Quick Capture's window needs for what it shows now: the capture
 * shell plus every box that floats over or below it, by where the box's lower
 * edge would be with all the room it asks for (`FloatingBox.tsx` says so in
 * `data-needs-bottom`). The window grows to this (with a screen cap) on every
 * fit; the box is placed again once it has.
 */
export function captureContentHeight(doc: Document): number {
  const PAD = 18; // breathing room below the content
  const shell = doc.querySelector<HTMLElement>(".capture-shell");
  let h = shell ? shell.getBoundingClientRect().bottom : 72;
  for (const box of doc.querySelectorAll<HTMLElement>("[data-needs-bottom]")) h = Math.max(h, Number(box.dataset.needsBottom));
  return Math.ceil(h + PAD);
}
