import { createSignal, onCleanup } from "solid-js";
import { textareaCaretLineRect } from "./caretRows";
import { nearestScrollableY } from "./scrollAnchor";
import { listen, newResizeObserver } from "../windowRealm";

/** What the desktop selection toolbar stands at (UI-SEL-TOOLBAR): the marked lines. `active` is false on touch or with
 * no selection. */
export function selectionToolbarPlacement(editor: () => HTMLElement | undefined, active: () => boolean,
  selection?: () => { first: { top: number; bottom: number; left: number }; last: { top: number; bottom: number } } | null) {
  const [moved, setMoved] = createSignal(0);
  const position = () => { if (active()) setMoved((n) => n + 1); };
  /** The marked lines, starting where the selection starts. Null with none in sight: a selection scrolled out of its
   *  pane, or under a notice that stays on top of it, leaves no stray toolbar over other text. */
  const at = () => {
    moved();
    const ref = editor();
    if (!active() || !ref?.isConnected) return null;
    const pane = ref.closest<HTMLElement>(".main-content, .right-sidebar") ?? nearestScrollableY(ref);
    const bounds = pane?.getBoundingClientRect();
    const notice = pane?.querySelector<HTMLElement>("[data-seen-header]")?.getBoundingClientRect();
    const box = ref.getBoundingClientRect();
    const measured = selection?.();
    const textarea = ref as HTMLTextAreaElement;
    // `box` is the fallback where the engine gives no caret geometry.
    const line = selection ? measured?.first ?? box : textareaCaretLineRect(textarea, textarea.selectionStart) ?? box;
    const end = selection ? measured?.last ?? line : textareaCaretLineRect(textarea, Math.max(textarea.selectionStart, textarea.selectionEnd - 1)) ?? line;
    const topEdge = Math.max(0, bounds?.top ?? 0, notice?.bottom ?? 0);
    if (end.bottom < topEdge || line.top > (bounds?.bottom ?? Infinity)) return null;
    return { left: line.left, right: line.left, top: line.top, bottom: end.bottom, ceiling: topEdge };
  };
  return {
    position,
    at,
    /** Call from the editor's onMount: follows scroll and editor resizing. */
    follow: (ref: HTMLElement) => {
      onCleanup(listen(ref, "scroll", position, true));
      onCleanup(listen(ref, "resize", position));
      const observer = newResizeObserver(ref, position);
      observer?.observe(ref);
      onCleanup(() => observer?.disconnect());
    },
  };
}
