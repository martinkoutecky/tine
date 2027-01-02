// What lies over the window, and what of it is on top: a new box says which kind it is (`ref={over("bar")}`), and that is all. The order
// stands in `over.css`, and no other sheet has a number so high (a wall). A web view of its own, as of a PDF or a player, lies over the
// whole page whatever number that has: so each asks `isUnder`, and goes from under what lies there.
import { createSignal, onCleanup } from "solid-js";
import type { Column } from "../../surface";
import { type Box, boxOf } from "./place";
import "./over.css";

/** From below to above, as in `over.css`; `beside` is the ground beside a side bar that lies over a narrow window. */
const KINDS = ["beside", "find", "bar", "completing", "writing", "layer", "notices"] as const;
export type Kind = (typeof KINDS)[number];

const closing = new Map<Kind, (column?: Column) => boolean>();
/** What Escape does to a box of this kind, pressed in this column; false: none is there, or he writes in it. */
export const onEscape = (kind: Kind, closes: (column?: Column) => boolean): void => void closing.set(kind, closes);
/** Escape is for the topmost that is there. A layer has all keys (`layers.tsx`), so it comes here only without one; a box with a field hears its own. */
export const escape = (column?: Column): boolean => [...KINDS].reverse().some((kind) => closing.get(kind)?.(column) === true);

const [all, setAll] = createSignal<readonly (() => Box | null)[]>([], { equals: false });

/** For the `ref` of a box. */
export function over(kind: Kind): (element: HTMLElement) => void {
  return (element) => {
    element.dataset.over = kind;
    if (kind === "notices") return; // they go beside a web view (`room`), and pass
    const box = (): Box | null => {
      const seen = element.matches(".layer:not(.dialog)") ? element.firstElementChild! : element; // a menu has the window for its frame
      return seen.checkVisibility({ visibilityProperty: true }) ? boxOf(seen) : null;
    };
    setAll((now) => [...now, box]);
    const again = (): void => void setAll((now) => now);
    const [sized, placed] = [new ResizeObserver(again), new MutationObserver(again)];
    for (const one of [element, ...element.children]) sized.observe(one);
    placed.observe(element, { attributes: true, attributeFilter: ["style", "class"], childList: true });
    for (const one of element.children) placed.observe(one, { attributes: true, attributeFilter: ["style", "class"] });
    onCleanup(() => {
      sized.disconnect();
      placed.disconnect();
      setAll((now) => now.filter((one) => one !== box));
    });
  };
}

/** Does something lie over this place now? In an effect it is asked again as soon as anything comes, moves or goes. */
export const isUnder = (place: Box | null): boolean =>
  all().some((box) => {
    const its = box();
    return place !== null && its !== null && its.left < place.right && its.right > place.left && its.top < place.bottom && its.bottom > place.top;
  });
