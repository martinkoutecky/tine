// What a box of a text is called in the user's language; one that Tine doesn't know is called what the text calls it.
import type { Boxed } from "../channel";
import { type Key, say } from "../speech";

/** In the order of the menu. */
export const BOXES: Readonly<Record<Boxed, Key>> = {
  Quote: "box.quote",
  Note: "box.note",
  Tip: "box.tip",
  Important: "box.important",
  Warning: "box.warning",
  Caution: "box.caution",
  Pinned: "box.pinned",
  Example: "box.example",
  Center: "box.center",
  Verse: "box.verse",
};

export function boxName(kind: string): string {
  const name = kind.slice(0, 1).toUpperCase() + kind.slice(1);
  return Object.hasOwn(BOXES, name) ? say(BOXES[name as Boxed] as "box.note") : name;
}
