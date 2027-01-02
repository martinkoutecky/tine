// Where a menu or a small window stands, so that all of it can be seen (chapter 10, Menus).

import { isMirrored } from "../../speech";

export interface Box {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}
export interface Spot {
  readonly left: number;
  readonly top: number;
  /** Beyond this it scrolls inside. */
  readonly height: number;
  /** It grows upwards from what it belongs to. */
  readonly up: boolean;
}

/** Free at the window's edge. */
const EDGE = 8;
/** Minimum free horizontal strip width (in px) to prefer beside a child webview (17, H11). */
const MIN_FREE_STRIP = 320;

let blockedBoxes: () => readonly Box[] = () => [];

/** Registers boxes occupied by native child webviews so `room()` keeps notices and small windows clear of them. */
export function excludeFromRoom(boxes: () => readonly Box[]): void {
  blockedBoxes = boxes;
}

export const boxOf = (e: Element): Box => e.getBoundingClientRect();
export const pointOf = (e: Pick<MouseEvent, "clientX" | "clientY">): Box => ({ left: e.clientX, right: e.clientX, top: e.clientY, bottom: e.clientY });

/** The whole window, less while a keyboard stands on the screen: for a dialog, before which a child webview goes. */
export function wholeRoom(): Box {
  const v = window.visualViewport;
  const [left, top] = [v?.offsetLeft ?? 0, v?.offsetTop ?? 0];
  return { left: left + EDGE, top: top + EDGE, right: left + (v?.width ?? innerWidth) - EDGE, bottom: top + (v?.height ?? innerHeight) - EDGE };
}

/** Where something else may lie over the window: beside a child webview, if there is enough room (H11). These two alone measure it. */
export function room(): Box {
  const full = wholeRoom();
  const blocked = blockedBoxes();
  if (!blocked.length) return full;
  // Subtract horizontal spans of visible child webviews to find the widest free horizontal strip.
  let spans: readonly (readonly [number, number])[] = [[full.left, full.right]];
  for (const b of blocked) {
    const [bl, br] = [b.left - EDGE, b.right + EDGE];
    const next: [number, number][] = [];
    for (const [sl, sr] of spans) {
      if (br <= sl || bl >= sr) {
        next.push([sl, sr]);
      } else {
        if (bl > sl) next.push([sl, bl]);
        if (br < sr) next.push([br, sr]);
      }
    }
    spans = next;
  }
  let best: readonly [number, number] | null = null;
  for (const span of spans) {
    if (!best || span[1] - span[0] > best[1] - best[0]) best = span;
  }
  if (best && best[1] - best[0] >= MIN_FREE_STRIP) {
    return { ...full, left: best[0], right: best[1] };
  }
  return full;
}

/**
 * `up`: which way it went before, so that it does not jump while its content changes.
 * `covers`: all of it is to be seen, so it goes the other way if it has outgrown its place, and with room on neither side it
 * is moved over what it belongs to. Else that stays free, as one writes there, and it scrolls inside.
 */
export function placeAt(at: Box, size: { readonly width: number; readonly height: number }, up?: boolean, covers = false): Spot {
  const view = room();
  const begins = isMirrored() ? at.right - size.width : at.left;
  const left = Math.max(view.left, Math.min(begins, view.right - size.width));
  const moved = { top: Math.max(view.top, Math.min(at.top, view.bottom - size.height)), height: view.bottom - view.top, up: false };
  const [above, below] = [Math.max(at.top - view.top, 0), Math.max(view.bottom - at.bottom, 0)];
  const [fitsAbove, fitsBelow] = [size.height <= above, size.height <= below];
  if (covers && !fitsAbove && !fitsBelow) return { ...moved, left };
  const stays = up !== undefined && (!covers || (up ? fitsAbove : fitsBelow));
  const goesUp = stays ? up : !fitsBelow && (fitsAbove || above > below);
  const height = goesUp ? above : below;
  return { left, top: goesUp ? at.top - Math.min(size.height, height) : at.bottom, height, up: goesUp };
}
