import { onCleanup } from "solid-js";
import { documentOf, newResizeObserver } from "../windowRealm";

/** Marks rendered content belonging to another outline, such as a query's results. */
export const BLOCK_SURFACE_ATTR = "data-block-surface";

/** Does this element sit in a right-to-left context? Reads the `dir` attributes
 *  this feature sets, so it costs no style recalculation. */
export function isRtlContext(el: Element): boolean {
  return el.closest("[dir]")?.getAttribute("dir") === "rtl";
}

/** Is the interface itself mirrored? True only under a right-to-left language. */
export function rootIsRtl(): boolean {
  return typeof document !== "undefined" && document.documentElement.getAttribute("dir") === "rtl";
}

/** The mobile formatting row can wrap at high interface zoom. Publish its
 * layout height so the help button clears the whole row, including a wrap. */
export function trackSelectionToolbarHeight(toolbar: HTMLDivElement): void {
  const root = documentOf(toolbar).documentElement;
  const update = () => {
    if (toolbar.isConnected && toolbar.offsetHeight > 0) {
      root.style.setProperty("--mobile-selection-toolbar-height", `${toolbar.offsetHeight}px`);
    }
  };
  const observer = newResizeObserver(toolbar, update);
  observer?.observe(toolbar);
  queueMicrotask(update);
  onCleanup(() => {
    observer?.disconnect();
    root.style.removeProperty("--mobile-selection-toolbar-height");
  });
}
