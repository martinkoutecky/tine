// Something is taken with the mouse or a finger and put somewhere else. Where it will land is seen before; Escape gives up
// (chapter 10). A tab goes into its row, into the column of tabs, into another split, or to an edge of one, where a new split comes.
import { isMirrored } from "../speech";
import { type Accessor, createSignal } from "solid-js";
import type { Split, Tab } from "../channel";
import { noClick } from "../surface";
import type { Place, Way } from "./areas";
import type { Frame } from "./frame";

interface InRow {
  readonly split: Split;
  /** Before the tab that is there now. */
  readonly tabAt: number;
  /** The mouse is over what the split shows, not over its tabs. */
  readonly isOver?: true;
}
/** So near to an edge of a split, of its width or height, a new one comes there. */
const EDGE = 0.25;
/** So many pixels a hand may shake while it clicks. */
const SHAKES = 6;

const [where, setLanding] = createSignal<InRow | Place | null>(null);
/** Where the tab that is dragged would come. */
export const landing: Accessor<InRow | Place | null> = where;
/** What of the window takes a tab: a tab, before it or behind it by which half is under the pointer; or a whole row, at its end. */
const places = new WeakMap<Element, { readonly split: Split; readonly at: () => number; readonly down: boolean }>();
/** What a split is drawn in takes one too. */
const splits = new WeakMap<Element, Split>();

export const takesTabs = (element: HTMLElement, split: Split, at: () => number, down = false): void => void places.set(element, { split, at, down });
export const takesAtEdges = (element: HTMLElement, split: Split): void => void splits.set(element, split);
export const landsAt = (split: Split, at: number): boolean => {
  const to = landing();
  return to !== null && "tabAt" in to && to.split === split && to.tabAt === at;
};

/** At which edge it is, if it is near one. */
function edgeUnder({ clientX, clientY }: PointerEvent, { left, top, width, height }: DOMRect): Way | null {
  const [x, y] = [(clientX - left) / width, (clientY - top) / height];
  const [near, side] = ([[x, "left"], [1 - x, "right"], [y, "up"], [1 - y, "down"]] as const).reduce((a, b) => (b[0] < a[0] ? b : a));
  return near < EDGE ? side : null;
}

function under(frame: Frame, from: Split, e: PointerEvent): InRow | Place | null {
  for (let element = document.elementFromPoint(e.clientX, e.clientY); element; element = element.parentElement) {
    const split = splits.get(element);
    if (split) {
      const side = frame.narrow() ? null : edgeUnder(e, element.getBoundingClientRect());
      if (side) return { beside: frame.now.splits.indexOf(split), side };
      return split === from ? null : { split, tabAt: split.tabs.length, isOver: true };
    }
    const place = places.get(element);
    if (!place) continue;
    const box = element.getBoundingClientRect();
    const behind = place.down ? e.clientY > (box.top + box.bottom) / 2 : e.clientX > (box.left + box.right) / 2 !== isMirrored();
    const at = place.at();
    return { split: place.split, tabAt: at < place.split.tabs.length && behind ? at + 1 : at };
  }
  return null;
}

/** What is done with the thing that is dragged. `P`: a place it can be put. */
interface Dragging<P> {
  readonly under: (e: PointerEvent) => P | null;
  /** Shows where it would land. */
  readonly show: (to: P | null) => void;
  readonly land: (to: P) => void;
}

export function drag<P>(e: PointerEvent, { under, show, land }: Dragging<P>): void {
  if (e.button !== 0) return;
  let on = false;
  const move = (m: PointerEvent): void => {
    on ||= Math.hypot(m.clientX - e.clientX, m.clientY - e.clientY) > SHAKES;
    if (on) show(under(m));
  };
  const end = (to: P | null): void => {
    for (const [type, listener] of listeners) window.removeEventListener(type, listener, true);
    show(null);
    if (!on) return;
    noClick();
    if (to !== null) land(to);
  };
  const listeners: readonly (readonly [string, (e: Event) => void])[] = [
    ["pointermove", (m) => move(m as PointerEvent)],
    ["pointerup", (u) => end(on ? under(u as PointerEvent) : null)],
    ["pointercancel", () => end(null)],
    ["keydown", (k) => (k as KeyboardEvent).key === "Escape" && on && (k.preventDefault(), k.stopPropagation(), end(null))],
  ];
  for (const [type, listener] of listeners) window.addEventListener(type, listener, true);
}

export function dragTab(frame: Frame, split: Split, tab: Tab, e: PointerEvent): void {
  drag(e, {
    under: (now) => under(frame, split, now),
    show: setLanding,
    land(to) {
      if (!frame.has({ split, tab })) return; // it was closed meanwhile
      if ("tabAt" in to) frame.moveTab(split, split.tabs.indexOf(tab), to.split, to.tabAt);
      else frame.carryTab({ split, tab }, to);
    },
  });
}
