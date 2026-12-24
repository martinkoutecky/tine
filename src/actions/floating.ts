// Where a floating piece (a menu, a list, a popup, a tooltip) stands in the visible part of its window.
import { newResizeObserver, viewportOf, windowOf } from "../windowRealm";
import { isRtlContext } from "../base/dom";
import { cssInterfaceZoom } from "../prefs/state";

const GAP = 4; // slack kept past the piece, on its far side from the anchor
const EDGE = 8; // breathing room kept against the viewport edge
const MIN_HEIGHT = 120; // never clamp a popover below this; it would be unusable

interface PopoverPlacement {
  /** Open upward (`bottom:100%`) instead of downward. */
  flip: boolean;
  /** Clamp to this many px and scroll inside; `null` = natural height. */
  maxHeight: number | null;
}

/** Pure placement arithmetic: `needed` is the popover's natural height, `below`/`above` the free px each side. */
function placePopover(needed: number, below: number, above: number): PopoverPlacement {
  if (needed <= below) return { flip: false, maxHeight: null };
  if (needed <= above) return { flip: true, maxHeight: null };
  const flip = above > below;
  const room = flip ? above : below;
  return { flip, maxHeight: Math.max(MIN_HEIGHT, Math.floor(room)) };
}

/** The part of `el`'s window a floating piece may use: the visual viewport, under the top bar and above the
 *  mobile editing dock. In viewport pixels. O(1). */
function visibleBounds(el: Element) {
  const viewport = viewportOf(el);
  const visual = viewport.visual;
  const left = visual?.offsetLeft ?? 0;
  let top = visual?.offsetTop ?? 0;
  let bottom = top + (visual?.height ?? viewport.height);
  const doc = el.ownerDocument;
  top = Math.max(top, doc.querySelector(".topbar")?.getBoundingClientRect().bottom ?? top);
  const dock = doc.querySelector(".mobile-keyboard-toolbar")?.getBoundingClientRect();
  if (dock && dock.height > 0) bottom = Math.min(bottom, dock.top);
  return { left, right: left + (visual?.width ?? viewport.width), top, bottom };
}

/** The visible part of the window, narrowed to the scrollers around `el`: they clip whatever is positioned
 *  inside `el`. O(depth of `el`). */
function clippedBounds(el: Element) {
  const view = visibleBounds(el);
  for (let up = el.parentElement; up; up = up.parentElement) {
    const { overflowX, overflowY } = getComputedStyle(up);
    if (![overflowX, overflowY].some((o) => o === "auto" || o === "scroll")) continue;
    const box = up.getBoundingClientRect();
    view.left = Math.max(view.left, box.left);
    view.right = Math.min(view.right, box.right);
    view.top = Math.max(view.top, box.top);
    view.bottom = Math.min(view.bottom, box.bottom);
  }
  return view;
}

const MIN_ROOM = 64; // about two rows: less than this on both sides and a list takes the whole visible part

/** Where a floating piece stands against `anchor` (viewport pixels), as CSS pixels. It goes below the anchor,
 *  or above it when only that side (or the larger one) holds `height`, and stays inside the visible part of
 *  `el`'s window. `tight` says what happens when a side is short: "scroll" returns the `room` the piece must
 *  be clamped to, "cover" moves a piece that cannot scroll over the anchor, `undefined` leaves it alone (a
 *  window that grows to fit its popups). "clear" is "scroll" for a piece that must never cross its anchor:
 *  its `room` is what that side has, at least a row, and it may then leave the window. The coordinates are for
 *  a `position:fixed` piece, unless `inside` gives the bounds of a piece absolutely positioned in `el`: then they are read from `el`'s box. `width` and
 *  `height` are CSS pixels.
 *
 *  `window` is for a popup that never covers its anchor: the box it measured, taken from the corner and in rect
 *  pixels (no zoom correction, and `el` is not read). The side is chosen with `gap` and the edge margin taken
 *  off both, `free` is the px left on that side, and `room` clamps a piece that neither side holds (`null`
 *  while one does). `at` is the coordinates. O(1). */
export function floatingPosition(el: Element, anchor: { left: number; top: number; bottom: number },
  piece: { width: number; height: number; gap: number; tight?: "scroll" | "clear" | "cover";
    inside?: ReturnType<typeof visibleBounds>; window?: { width: number; height: number } }) {
  const box = piece.window;
  const zoom = box ? 1 : cssInterfaceZoom();
  const view = box ? { left: 0, top: 0, right: box.width, bottom: box.height } : piece.inside ?? visibleBounds(el);
  const origin = piece.inside ? el.getBoundingClientRect() : { left: 0, top: 0, bottom: box?.height ?? viewportOf(el).height };
  const { tight, gap } = piece;
  // A list follows a caret line that left the view back to its edge; a hover box stays with its anchor.
  const within = (y: number) => tight === "scroll" ? Math.min(Math.max(y, view.top), view.bottom) : y;
  const anchorTop = within(anchor.top), anchorBottom = within(anchor.bottom);
  const margin = box ? gap + EDGE : 0;
  const below = view.bottom - anchorBottom - margin, above = anchorTop - (tight ? view.top : 0) - margin;
  const { flip, maxHeight } = placePopover(piece.height * zoom, below, above);
  const free = flip ? above : below;
  const left = Math.max(view.left + EDGE, Math.min(anchor.left, view.right - piece.width * zoom - EDGE));
  const css = (px: number) => `${px / zoom}px`;
  const style: { left: string; top?: string; bottom?: string } = { left: css(left - origin.left) };
  if (flip) style.bottom = css(origin.bottom - anchorTop + gap);
  else style.top = css(anchorBottom + gap - origin.top);
  let room: number | null = box ? maxHeight : null;
  const side = free - gap - GAP;
  if (tight === "scroll") {
    room = Math.floor(side / zoom);
    if (side < MIN_ROOM) {
      delete style.bottom;
      style.top = css(view.top - origin.top);
      room = Math.floor((view.bottom - view.top - GAP) / zoom);
    }
  } else if (tight === "clear") {
    room = Math.floor(Math.max(side, MIN_ROOM / 2) / zoom);
  } else if (tight === "cover" && side < piece.height * zoom - gap - GAP) {
    delete style.bottom;
    style.top = css(Math.max(view.top, view.bottom - piece.height * zoom) - origin.top);
  }
  return { at: style, flip, free, room };
}

/** Stand `piece`, a `position:fixed` box whose stylesheet cap depends only on the window, where all of it can be
 *  reached, and keep it there as it, the window, the keyboard or a scroller changes. Returns the stop.
 *  `{y, least}`: a popup opened at a point (viewport px); only `top` is set: at `y`, lifted until the box, or
 *  `least` CSS px if it is shorter, ends above the window's visible bottom.
 *  `{anchor, beside}`: a list hanging off a row or button. "below" goes under the anchor or above it, never
 *  across it, so in a very short window it may leave the window; "left"/"right" stands at that side, lifted to
 *  fit. It is clamped, and scrolls, when short of room. */
export function holdFloating(piece: HTMLElement,
  at: { y: number; least?: number } | { anchor: Element; beside: "below" | "left" | "right" }): () => void {
  const place = () => {
    const zoom = cssInterfaceZoom();
    const view = visibleBounds(piece);
    if ("y" in at) {
      const top = (viewportOf(piece).visual?.offsetTop ?? 0) / zoom + EDGE;
      const lifted = view.bottom / zoom - Math.max(piece.offsetHeight + EDGE, at.least ?? 0);
      piece.style.top = `${Math.max(top, Math.min(at.y / zoom, lifted))}px`;
      return;
    }
    // Measured at its natural height; taking the clamp off would otherwise reset the box's own scroll.
    const scrolled = piece.scrollTop;
    piece.style.maxHeight = "";
    const width = piece.offsetWidth, height = piece.offsetHeight;
    const box = at.anchor.getBoundingClientRect();
    let room: number | null;
    if (at.beside === "below") {
      const left = isRtlContext(piece) ? box.right - width * zoom : box.left;
      const spot = floatingPosition(at.anchor, { left, top: box.top, bottom: box.bottom },
        { width, height, gap: 0, tight: "clear" });
      // Both side edges: a stylesheet's inline-start is `right` in right-to-left, and would stretch the piece.
      Object.assign(piece.style, { left: spot.at.left, right: "auto", top: spot.at.top ?? "auto", bottom: spot.at.bottom ?? "auto" });
      room = spot.room;
    } else {
      const floor = view.bottom - 6;
      room = Math.floor((floor - 6) / zoom);
      const top = Math.max(6, Math.min(box.top - 4 * zoom, floor - Math.min(height, room) * zoom));
      const left = at.beside === "right" ? box.right : box.left - width * zoom;
      Object.assign(piece.style, { left: `${left / zoom}px`, right: "auto", top: `${top / zoom}px`, bottom: "auto" });
    }
    if (room !== null && room < height) piece.style.maxHeight = `${room}px`;
    piece.scrollTop = scrolled;
  };
  const moved = (event: Event) => { if (!piece.contains(event.target as Node)) place(); };
  const win = windowOf(piece);
  win.addEventListener("resize", place);
  win.addEventListener("scroll", moved, true);
  win.visualViewport?.addEventListener("resize", place);
  win.visualViewport?.addEventListener("scroll", place);
  const observer = newResizeObserver(piece, place);
  observer?.observe(piece);
  place();
  return () => {
    observer?.disconnect();
    win.removeEventListener("resize", place);
    win.removeEventListener("scroll", moved, true);
    win.visualViewport?.removeEventListener("resize", place);
    win.visualViewport?.removeEventListener("scroll", place);
  };
}

/** Place a hover tooltip, an absolute child of its anchor, so the window and the scrollers around it show it
 *  whole. Being a child it follows the anchor afterwards. A hidden tooltip (no size) is left alone. */
export function fitTooltip(tip: HTMLElement): void {
  const anchor = tip.parentElement;
  if (!anchor || !tip.isConnected) return;
  const zoom = cssInterfaceZoom();
  const view = clippedBounds(anchor);
  Object.assign(tip.style, { left: "0px", top: "0px", right: "auto", bottom: "auto" });
  tip.style.setProperty("--tooltip-room", `${(view.right - view.left - 2 * EDGE) / zoom}px`);
  const width = tip.offsetWidth, height = tip.offsetHeight;
  if (!width) return;
  const box = anchor.getBoundingClientRect();
  const left = isRtlContext(tip) ? box.right - width * zoom : box.left;
  const { at } = floatingPosition(anchor, { left, top: box.top, bottom: box.bottom },
    { width, height: height + 10, gap: 6, tight: "cover", inside: view });
  Object.assign(tip.style, { left: at.left, top: at.top ?? "auto", bottom: at.bottom ?? "auto" });
}
