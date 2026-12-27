import { onCleanup, onMount } from "solid-js";
import { editingId } from "../document";
import { documentHasFocus, listen, onEachWindow, windowOf } from "../windowRealm";

/** A menu, picker, panel or Find's bar, which takes the focus from an editor and gives it back. A dialog ends the edit. */
export const LENT_FOCUS = '.floating-box:not([data-at="centre"]):not([data-at="window"]), .inpage-find-bar';

/** App switches preserve a transaction; moving to another Tine window ends it.
 * Each adapter restores its own selection coordinates after native focus returns. */
export function editorWindowFocus<Selection>(ctx: {
  id: string;
  element(): HTMLElement | undefined;
  selection(): Selection;
  focus(selection: Selection | null): void;
  exit(): void;
}): { remember(): void } {
  let saved: Selection | null = null;
  onMount(() => onCleanup(onEachWindow(win => listen(win, "focus", () => {
    const element = ctx.element();
    if (editingId() !== ctx.id || !element?.isConnected) return;
    if (win === windowOf(element)) {
      ctx.focus(saved);
      saved = null;
    } else if (!documentHasFocus(element)) {
      saved = null;
      ctx.exit();
    }
  }))));
  // WebKit can deliver input before the window focus event. The edit
  // supersedes the blur selection, even if the new caret is only one character away.
  const forget = () => { saved = null; };
  return { remember: () => {
    saved = ctx.selection();
    // The focus alone, given back by a box that closes, would put a rich editor's caret at its start.
    ctx.element()?.addEventListener("focus", () => queueMicrotask(() => ctx.focus(null)), { once: true });
    ctx.element()?.addEventListener("input", forget, { once: true, capture: true });
  } };
}
