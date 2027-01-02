// Blocks are taken by a bullet and let go before, after or under another one, in any column of the window; a line shows where
// (chapter 02). With Alt or Ctrl held they stay, and references to them come there.
import type { BlockId, PageId, Place, What } from "../channel";
import { say } from "../speech";
import type { Landing, Point } from "./glass";
import { givenId } from "./near/near.js";

/** A column, as whoever drags over it sees it. */
export interface Ground {
  /** Where these would come to stand, if they were let go here; null: nowhere. */
  landingAt(at: Point, dragged: ReadonlySet<BlockId>): Landing | null;
  /** Near its upper or lower edge the column moves on. False: it doesn't. */
  scrollAt(at: Point): boolean;
}

const refers = (e: MouseEvent | KeyboardEvent): boolean => e.altKey || e.ctrlKey || e.metaKey;

/** Something dragged was let go: the click that ends it picks nothing. */
export function noClick(): void {
  const swallow = (c: Event): void => c.stopPropagation();
  window.addEventListener("click", swallow, true);
  setTimeout(() => window.removeEventListener("click", swallow, true));
}

/** From the moment the mouse, `now`, goes away with them, held by this button; `under`: the column under the mouse. */
export function drag(blocks: readonly BlockId[], button: number, now: MouseEvent, under: (at: Point) => Ground | null, land: (to: Landing, isReference: boolean) => void): void {
  let at = now;
  let isReference = refers(now);
  let landing: Landing | null = null;
  let frame = 0;
  const over = new AbortController();
  const line = document.createElement("div");
  line.className = "drop-line";
  const word = document.createElement("div");
  word.className = "drop-word";
  word.textContent = say("block.reference");
  document.body.append(line, word);
  document.documentElement.classList.add("dragging");

  const look = (): void => {
    landing = under(at)?.landingAt(at, new Set(isReference ? [] : blocks)) ?? null;
    line.hidden = landing === null;
    line.classList.toggle("reference", isReference);
    word.hidden = !isReference || landing === null;
    Object.assign(word.style, { left: `${at.clientX}px`, top: `${at.clientY}px` });
    document.documentElement.classList.toggle("nowhere", landing === null);
    if (landing) Object.assign(line.style, { left: `${landing.line.left}px`, top: `${landing.line.y}px`, width: `${Math.max(0, landing.line.right - landing.line.left)}px` });
  };
  const again = (): void => {
    frame = requestAnimationFrame(again);
    under(at)?.scrollAt(at);
    look(); // rows also come and go under a mouse that stands still
  };
  const end = (): void => {
    over.abort();
    cancelAnimationFrame(frame);
    line.remove();
    word.remove();
    document.documentElement.classList.remove("dragging", "nowhere");
  };
  /** Where the hand has not moved, that counts which was shown, also if the rows have changed since: WebKit says by itself that
   *  the mouse moves, when something else comes to lie under it. */
  const goesTo = (e: MouseEvent): void => {
    if (e.clientX === at.clientX && e.clientY === at.clientY && refers(e) === isReference) return;
    [at, isReference] = [e, refers(e)];
    look();
  };
  const moved = (e: MouseEvent): void => (e.buttons ? goesTo(e) : end()); // else it was let go where nobody saw it
  const letGo = (e: MouseEvent): void => {
    if (e.button !== button) return;
    goesTo(e);
    end();
    noClick();
    if (landing && !landing.isThere) land(landing, isReference);
  };
  const key = (e: KeyboardEvent): void => {
    if (e.key === "Escape" && e.type === "keydown") {
      e.preventDefault();
      e.stopPropagation();
      return end();
    }
    isReference = refers(e);
    look();
  };
  const how = { signal: over.signal, capture: true };
  window.addEventListener("mousemove", moved, how);
  window.addEventListener("mouseup", letGo, how);
  window.addEventListener("keydown", key, how);
  window.addEventListener("keyup", key, how);
  look();
  again();
}

/** What is wished when they are let go there. */
export const landed = (page: PageId, blocks: readonly BlockId[], to: Place, isReference: boolean): What =>
  isReference ? { Refer: { page, blocks: blocks.map((b) => [b, givenId(crypto.randomUUID())]), to } } : { Move: { page, blocks: [...blocks], to } };
