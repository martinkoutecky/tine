import { windowOf } from "../windowRealm";

/** Resolve on mount, after insertion, in the element's own realm. Using the
 * nearest vertical scroller covers panes, sidebars, drawers and previews without
 * binding virtualization to any particular layout's class names. */
export function scrollContainer(el: Element): Element | null {
  const win = windowOf(el);
  for (let parent = el.parentElement; parent; parent = parent.parentElement) {
    if (/^(auto|scroll|overlay)$/.test(win.getComputedStyle(parent).overflowY)) return parent;
  }
  return null;
}

const roots = new WeakMap<Element, Element>();

/** Lazy hosts stay within their pane. Reuse ancestor resolutions, but reject a
 * cached root after moving a host to another pane. No repeated style walk per row. */
export function cachedScrollContainer(el: Element): Element | null {
  const path: Element[] = [];
  const win = windowOf(el);
  for (let parent = el.parentElement; parent; parent = parent.parentElement) {
    const cached = roots.get(parent);
    if (cached?.contains(el)) {
      for (const node of path) roots.set(node, cached);
      return cached;
    }
    path.push(parent);
    if (/^(auto|scroll|overlay)$/.test(win.getComputedStyle(parent).overflowY)) {
      for (const node of path) roots.set(node, parent);
      return parent;
    }
  }
  return null;
}
