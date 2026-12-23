import { onCleanup } from "solid-js";
import { textareaCaretLineRect } from "./caretRows";
import { nearestScrollableY } from "./scrollAnchor";
import { listen, newResizeObserver, viewportOf } from "../windowRealm";
import { trackSelectionToolbarHeight } from "../base/dom";

/** Desktop selection toolbar placement (UI-SEL-TOOLBAR): above the selection's
 * first line, below its last when there is no room, starting where the selection
 * starts, clamped to the pane and
 * below a sticky seen notice. `active` is false on touch or with no selection. */
export function selectionToolbarPlacement(editor: () => HTMLElement | undefined, active: () => boolean,
  selection?: () => { first: { top: number; bottom: number; left: number }; last: { top: number; bottom: number } } | null) {
  let toolbarRef: HTMLDivElement | undefined;
  const position = () => {
    const ref = editor();
    if (!active() || !toolbarRef || !ref?.isConnected) return;
    const toolbar = toolbarRef;
    const pane = ref.closest<HTMLElement>(".main-content, .right-sidebar") ?? nearestScrollableY(ref);
    const viewport = viewportOf(ref);
    const bounds = pane?.getBoundingClientRect();
    const leftEdge = Math.max(0, bounds?.left ?? 0) + 8;
    const rightEdge = Math.min(viewport.width, bounds?.right ?? viewport.width) - 8;
    const notice = pane?.querySelector<HTMLElement>("[data-seen-header]")?.getBoundingClientRect();
    const topEdge = Math.max(0, bounds?.top ?? 0, notice?.bottom ?? 0) + 4;
    const bottomEdge = Math.min(viewport.height, bounds?.bottom ?? viewport.height) - 4;
    toolbar.style.maxWidth = `${Math.max(0, rightEdge - leftEdge)}px`;
    const box = ref.getBoundingClientRect();
    const measured = selection?.();
    const textarea = ref as HTMLTextAreaElement;
    const line = selection ? measured?.first ?? box : textareaCaretLineRect(textarea, textarea.selectionStart) ?? box;
    const end = selection ? measured?.last ?? line : textareaCaretLineRect(textarea, Math.max(textarea.selectionStart, textarea.selectionEnd - 1)) ?? line;
    const size = toolbar.getBoundingClientRect();
    const above = line.top - size.height - 4;
    const top = Math.max(topEdge, Math.min(above >= topEdge ? above : end.bottom + 4, bottomEdge - size.height));
    // `box` is the fallback where the engine gives no caret geometry.
    const start = getComputedStyle(ref).direction === "rtl" ? line.left - size.width : line.left;
    const left = Math.max(leftEdge, Math.min(start, rightEdge - size.width));
    const parent = toolbar.offsetParent as HTMLElement | null;
    const origin = parent?.getBoundingClientRect();
    toolbar.style.top = `${top - (origin?.top ?? 0) + (parent?.scrollTop ?? 0) - (parent?.clientTop ?? 0)}px`;
    toolbar.style.left = `${left - (origin?.left ?? 0) + (parent?.scrollLeft ?? 0) - (parent?.clientLeft ?? 0)}px`;
    // A selection scrolled wholly out of the pane must not leave a stray menu
    // clamped on top of unrelated text. It reappears when that selection returns.
    toolbar.style.visibility = end.bottom < topEdge || line.top > bottomEdge ? "hidden" : "";
  };
  return {
    position,
    toolbar: (el: HTMLDivElement) => {
      toolbarRef = el;
      trackSelectionToolbarHeight(el);
      queueMicrotask(position);
    },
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
