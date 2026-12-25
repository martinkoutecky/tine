/** The controls Tab can reach inside `root`, in its order. */
export function focusableElements(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>("button, input, textarea, select, summary, [href], [tabindex]")]
    .filter((element) => element.tabIndex >= 0 && !element.matches(":disabled") && !folded(element) && visible(element));
}

/** In a closed disclosure: all of it but its heading. */
function folded(element: Element): boolean {
  for (let around = element.closest("details:not([open])"); around; around = around.parentElement!.closest("details:not([open])"))
    if (!around.querySelector(":scope > summary")?.contains(element)) return true;
  return false;
}

function visible(element: Element): boolean {
  const styleOf = (at: Element) => at.ownerDocument.defaultView!.getComputedStyle(at);
  for (let at: Element | null = element; at; at = at.parentElement) if (styleOf(at).display === "none") return false;
  return styleOf(element).visibility !== "hidden";
}
