import { documentOf } from "../windowRealm";
/** One editor commit/frame owns only displacement caused above that editor.
 * User scrolling and another focus/scroll owner always take precedence.
 * Returns null unless `editor` is connected and focused inside a scroller;
 * otherwise a handle whose `restore(currentEditor?)` scrolls by the editor's
 * vertical displacement (> 0.5px) since capture, only if no wheel/touch/pointer
 * gesture, focus change, scroll-owner change or disconnect intervened, and
 * `cancel()` drops it. Both detach the gesture listeners. O(1). */
export function captureEditorScrollAnchor(editor: HTMLElement, scroller: HTMLElement | null) {
  if (!scroller || !editor.isConnected || documentOf(editor).activeElement !== editor) return null;
  const top = editor.getBoundingClientRect().top;
  const scrollTop = scroller.scrollTop;
  let canceled = false;
  const cancel = () => { canceled = true; };
  const gestures = ["wheel", "touchstart", "pointerdown"] as const;
  for (const type of gestures) scroller.addEventListener(type, cancel, { passive: true, capture: true });
  const cleanup = () => {
    for (const type of gestures) scroller.removeEventListener(type, cancel, true);
  };
  return {
    cancel() { cancel(); cleanup(); },
    restore(currentEditor: HTMLElement | null = editor) {
      cleanup();
      if (canceled || !currentEditor?.isConnected || !scroller.isConnected || !scroller.contains(currentEditor) ||
          documentOf(currentEditor).activeElement !== currentEditor || scroller.scrollTop !== scrollTop) return;
      const displacement = currentEditor.getBoundingClientRect().top - top;
      if (Math.abs(displacement) > 0.5) scroller.scrollTop += displacement;
    },
  };
}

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
