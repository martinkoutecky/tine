// Bring one seen item (a changed block or a removed-block marker) into view for
// Previous / Next change (ADR 0079, D-20261029-SS). The same reveal the router
// and in-page find use: open the collapsed ancestors without an edit, mount the
// window that holds the row, scroll it in below the sticky notice, flash it.
// It never focuses a block or opens an editor.
import { node as docNode, revealNode } from "../document";
import { renderedBlocks } from "../lazyObserve";
import { revealOutlineBlock } from "../navigation/leaf";
import { windowOf } from "../windowRealm";
import type { SeenItem } from "./steps";

const FLASH_MS = 1200;

function find(item: SeenItem, scroller: HTMLElement): HTMLElement | null {
  const wanted = item.kind === "block" ? item.reveal : item.key;
  if (!wanted) return null;
  const candidates = item.kind === "block"
    ? scroller.querySelectorAll<HTMLElement>(".ls-block[data-block-id]")
    : scroller.querySelectorAll<HTMLElement>("[data-seen-item]");
  const attribute = item.kind === "block" ? "data-block-id" : "data-seen-item";
  for (const el of candidates) if (el.getAttribute(attribute) === wanted) return el;
  return null;
}

/** Is `el` in the scroller's view below the notice? A taller-than-view row only
 *  needs its top there. */
function placed(el: HTMLElement, scroller: HTMLElement): boolean {
  const view = scroller.getBoundingClientRect();
  const reserved = parseFloat(windowOf(scroller).getComputedStyle(scroller).getPropertyValue("--seen-header-height")) || 0;
  const top = view.top + scroller.clientTop + reserved;
  const bottom = view.top + scroller.clientTop + scroller.clientHeight;
  const box = el.getBoundingClientRect();
  return box.top >= top - 0.5 && (box.bottom <= bottom + 0.5 || (box.height > bottom - top && box.top <= bottom));
}

function bringIn(el: HTMLElement, scroller: HTMLElement): void {
  if (typeof el.scrollIntoView !== "function") return;
  const tall = el.getBoundingClientRect().height > scroller.clientHeight * 0.8;
  // scroll-padding-top on the scroller keeps the row clear of the sticky notice.
  el.scrollIntoView({ block: tall ? "start" : "center", behavior: "auto" });
}

function flash(el: HTMLElement): void {
  el.classList.add("block-flash");
  windowOf(el).setTimeout(() => el.classList.remove("block-flash"), FLASH_MS);
}

/** One Seen step, as a reveal of the reader's place (`revealPlace`): open the item's collapsed ancestors in memory
 *  now; then, per frame, mount the window that holds the row and, once it exists, flash it and scroll it in below
 *  the notice if it is not already there. The hold keeps it there through later remounts. */
export function seenItemStep(item: SeenItem, scroller: HTMLElement): () => boolean {
  if (item.reveal) {
    renderedBlocks.add(item.reveal);
    // A collapsed parent renders none of its children; open them in memory only.
    for (let parent = docNode(item.reveal)?.parent ?? null; parent !== null; ) {
      const ancestor = docNode(parent);
      if (!ancestor) break;
      if (ancestor.collapsed) revealNode(parent);
      parent = ancestor.parent;
    }
  }
  // Only the stop we are on is highlighted, not the one stepped away from a moment ago.
  for (const old of scroller.querySelectorAll(".block-flash")) old.classList.remove("block-flash");
  return () => {
    if (item.reveal) revealOutlineBlock(item.reveal, scroller);
    const el = find(item, scroller);
    if (!el) return false;
    flash(el);
    if (!placed(el, scroller)) bringIn(el, scroller);
    return true;
  };
}
