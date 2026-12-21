/** Nearest ancestor that actually scrolls vertically — used to pin the scroll
 *  position across a textarea autosize measure (WebKitGTK reveals the caret on
 *  the transient height:auto collapse, jumping tall blocks to the bottom). */
export function nearestScrollableY(el: HTMLElement): HTMLElement | null {
  let n: HTMLElement | null = el.parentElement;
  while (n) {
    if (n.scrollHeight > n.clientHeight) {
      const oy = getComputedStyle(n).overflowY;
      if (oy === "auto" || oy === "scroll" || oy === "overlay") return n;
    }
    n = n.parentElement;
  }
  return null;
}

/** Fit a border-box textarea's rendered content, O(editor content), preserving the
 * nearest vertically scrollable ancestor's scrollTop across measurement and the
 * final height assignment. Detached editors are ignored; uses current CSS/width. */
export function resizeBlockEditor(editor: HTMLTextAreaElement): void {
  if (!editor?.isConnected) return;
  // WebKitGTK can reveal the caret during the transient height:auto collapse.
  const scroller = nearestScrollableY(editor);
  const top = scroller?.scrollTop;
  editor.style.height = "auto";
  // scrollHeight excludes borders even though the height uses border-box.
  const style = getComputedStyle(editor);
  const borders = (parseFloat(style.borderTopWidth) || 0) + (parseFloat(style.borderBottomWidth) || 0);
  const scrollbar = Math.max(0, editor.offsetHeight - editor.clientHeight - borders);
  editor.style.height = `${editor.scrollHeight + borders + scrollbar}px`;
  if (scroller && top !== undefined && scroller.scrollTop !== top) scroller.scrollTop = top;
}
