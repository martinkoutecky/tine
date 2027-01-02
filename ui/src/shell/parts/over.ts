// What lies over the window, and what of it is on top: a new box says which kind it is and what closes it (`ref={over("find", close)}`),
// and that is all: Escape closes it, and the keys go to where he is (`back.ts`). The order
// stands in `over.css`, and no other sheet has a number so high (a wall). A web view of its own, as of a PDF or a player, lies over the
// whole page whatever number that has: so each asks `isUnder`, and goes from under what lies there.
import { createSignal, onCleanup } from "solid-js";
import { type Column, nameOf } from "../../surface";
import { closing } from "./back";
import { type Box, boxOf } from "./place";
import "./over.css";

/** From below to above, as in `over.css`; `beside` is the ground beside a side bar that lies over a narrow window. */
const KINDS = ["beside", "find", "bar", "completing", "writing", "layer", "notices"] as const;
export type Kind = (typeof KINDS)[number];

interface Opened {
  readonly element: Element;
  /** Null: it stands in the page, and only who is in it closes it. */
  readonly kind: Kind | null;
  readonly closes: () => void;
  /** Escape, pressed in this column or where no text is, is not for it. */
  readonly stays: (column?: Column) => boolean;
}
/** In the order in which they came. */
let opened: readonly Opened[] = [];
const shuts = (one: Opened, column?: Column): boolean => !one.stays(column) && (closing([one.element], null, one.closes), true);
/** Escape is for the topmost that is there, or for the one in which he is. A layer has all keys (`layers.tsx`), so it comes here only without one. */
export const escape = (column?: Column): boolean => [...KINDS].reverse().some((kind) => opened.some((one) => one.kind === kind && shuts(one, column)));

function opens(element: Element, kind: Kind | null, closes: () => void, stays: Opened["stays"] = () => false): void {
  const mine: Opened = { element, kind, closes, stays };
  opened = [...opened, mine];
  // on its way up: what stands in it, a smaller box or a field with words to drop, has been asked
  element.addEventListener("keydown", (e) => {
    if (!(e instanceof KeyboardEvent) || e.defaultPrevented || e.isComposing || e.keyCode === 229 || nameOf(e) !== "escape" || !shuts(mine)) return;
    e.preventDefault();
    e.stopPropagation();
  });
  onCleanup(() => (opened = opened.filter((one) => one !== mine)));
}
/** For the `ref` of a box that opens in the page itself. */
export const opensHere = (closes: () => void) => (element: HTMLElement): void => opens(element, null, closes);

const [all, setAll] = createSignal<readonly (() => Box | null)[]>([], { equals: false });

/** For the `ref` of a box. `closes`: null, if Escape is not for it: what it stands at closes it, or it passes.
 *  `stays`: an Escape pressed there is for something else. */
export function over(kind: Kind, closes: (() => void) | null, stays?: Opened["stays"]): (element: HTMLElement) => void {
  return (element) => {
    if (closes) opens(element, kind, closes, stays);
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
