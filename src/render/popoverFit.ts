import { newResizeObserver, requestFrame, viewportOf, windowOf } from "../windowRealm";
import { isRtlContext } from "../base/dom";
import { cssInterfaceZoom } from "../prefs/state";
// **A query-sheet popover always fits the viewport (GH #619).** The popovers are `position:absolute` under their
// trigger. A long list (the Task value list in the original report, the field chooser) hung off the bottom of
// the screen, and since the sheet is `position:fixed` nothing could scroll it back: the wheel had nowhere to
// go. The popover now measures the room above and below its trigger and either flips upward, or is clamped to
// the larger side and scrolls inside itself (its `.qs-options` list is the part that shrinks).

const GAP = 4; // the .qs-menu margin between trigger and popover
const EDGE = 8; // breathing room kept against the viewport edge
const MIN_HEIGHT = 120; // never clamp a popover below this; it would be unusable

export interface PopoverPlacement {
  /** Open upward (`bottom:100%`) instead of downward. */
  flip: boolean;
  /** Clamp to this many px and scroll inside; `null` = natural height. */
  maxHeight: number | null;
}

/** Pure placement arithmetic: `needed` is the popover's natural height, `below`/`above` the free px each side. */
export function placePopover(needed: number, below: number, above: number): PopoverPlacement {
  if (needed <= below) return { flip: false, maxHeight: null };
  if (needed <= above) return { flip: true, maxHeight: null };
  const flip = above > below;
  const room = flip ? above : below;
  return { flip, maxHeight: Math.max(MIN_HEIGHT, Math.floor(room)) };
}

/** Where the wide-layout query sheet's top edge goes (GH #619). The sheet is `position:fixed` under its
 *  sentence, so a sentence near the bottom of the window left the sheet's lower half off screen with nothing to
 *  scroll it back. It stays under the sentence when it fits there, else sits above it when it fits there, else is
 *  pushed up to the viewport's bottom edge (covering the sentence rather than leaving controls unreachable). */
export function placeSheetTop(sentenceTop: number, sentenceBottom: number, sheetHeight: number, viewHeight: number): number {
  if (sheetHeight <= 0) return sentenceBottom;
  if (sentenceBottom + sheetHeight <= viewHeight - EDGE) return sentenceBottom;
  if (sentenceTop - sheetHeight >= EDGE) return sentenceTop - sheetHeight;
  return Math.max(EDGE, viewHeight - sheetHeight - EDGE);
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
 *  window that grows to fit its popups). The coordinates are for a `position:fixed` piece, unless `inside`
 *  gives the bounds of a piece absolutely positioned in `el`: then they are read from `el`'s box. `width` and
 *  `height` are CSS pixels. O(1). */
export function floatingPosition(el: Element, anchor: { left: number; top: number; bottom: number },
  piece: { width: number; height: number; gap: number; tight?: "scroll" | "cover";
    inside?: ReturnType<typeof visibleBounds> }) {
  const zoom = cssInterfaceZoom();
  const view = piece.inside ?? visibleBounds(el);
  const origin = piece.inside ? el.getBoundingClientRect() : { left: 0, top: 0, bottom: viewportOf(el).height };
  const { tight, gap } = piece;
  // A list follows a caret line that left the view back to its edge; a hover box stays with its anchor.
  const within = (y: number) => tight === "scroll" ? Math.min(Math.max(y, view.top), view.bottom) : y;
  const anchorTop = within(anchor.top), anchorBottom = within(anchor.bottom);
  const below = view.bottom - anchorBottom, above = anchorTop - (tight ? view.top : 0);
  const { flip } = placePopover(piece.height * zoom, below, above);
  const left = Math.max(view.left + EDGE, Math.min(anchor.left, view.right - piece.width * zoom - EDGE));
  const css = (px: number) => `${px / zoom}px`;
  const style: { left: string; top?: string; bottom?: string } = { left: css(left - origin.left) };
  if (flip) style.bottom = css(origin.bottom - anchorTop + gap);
  else style.top = css(anchorBottom + gap - origin.top);
  let room: number | null = null;
  const side = (flip ? above : below) - gap - GAP;
  if (tight === "scroll") {
    room = Math.floor(side / zoom);
    if (side < MIN_ROOM) {
      delete style.bottom;
      style.top = css(view.top - origin.top);
      room = Math.floor((view.bottom - view.top - GAP) / zoom);
    }
  } else if (tight === "cover" && side < piece.height * zoom - gap - GAP) {
    delete style.bottom;
    style.top = css(Math.max(view.top, view.bottom - piece.height * zoom) - origin.top);
  }
  return { ...style, room };
}

/** Stand `piece`, a `position:fixed` box whose stylesheet cap depends only on the window, where all of it can be
 *  reached, and keep it there as it, the window, the keyboard or a scroller changes. Returns the stop.
 *  `{y, least}`: a popup opened at a point (viewport px); only `top` is set: at `y`, lifted until the box, or
 *  `least` CSS px if it is shorter, ends above the window's visible bottom.
 *  `{anchor, beside}`: a list hanging off a row or button. "below" goes under the anchor or above it, never
 *  across it; "left"/"right" stands at that side, lifted to fit. It is clamped, and scrolls, when short of room. */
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
        { width, height, gap: 0, tight: "scroll" });
      Object.assign(piece.style, { left: spot.left, top: spot.top ?? "auto", bottom: spot.bottom ?? "auto" });
      room = spot.room;
    } else {
      const floor = view.bottom - 6;
      room = Math.floor((floor - 6) / zoom);
      const top = Math.max(6, Math.min(box.top - 4 * zoom, floor - Math.min(height, room) * zoom));
      const left = at.beside === "right" ? box.right : box.left - width * zoom;
      Object.assign(piece.style, { left: `${left / zoom}px`, top: `${top / zoom}px`, bottom: "auto" });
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
  const at = floatingPosition(anchor, { left, top: box.top, bottom: box.bottom },
    { width, height: height + 10, gap: 6, tight: "cover", inside: view });
  Object.assign(tip.style, { left: at.left, top: at.top ?? "auto", bottom: at.bottom ?? "auto" });
}

/** The nearest ancestor that clips and scrolls its content (the bottom sheet on a phone), if any. A popover
 *  inside one cannot flip upward: the part above the scroller's top edge is clipped and unreachable. It opens
 *  downward and the scroller's own scroll reveals it. */
function scrollingAncestor(menu: HTMLElement): HTMLElement | null {
  for (let el = menu.parentElement; el; el = el.parentElement) {
    const overflow = getComputedStyle(el).overflowY;
    if (overflow === "auto" || overflow === "scroll") return el;
  }
  return null;
}

/** Fit `menu` (a `.qs-menu`) to the viewport relative to its positioned parent, now and on every resize of
 *  the popover, scroll or window resize. Returns the cleanup. */
export function fitPopoverToViewport(menu: HTMLElement): () => void {
  let frame: (() => void) | undefined;
  let alive = true;
  let revealed = false;
  // Listeners and the observer come from the window the menu is INSERTED into
  // (OG-MULTIWINDOW P1), which is only known once it is connected.
  let stopWatching: (() => void) | undefined;
  const watch = () => {
    const win = windowOf(menu);
    win.addEventListener("resize", schedule);
    win.addEventListener("scroll", schedule, true);
    const observer = newResizeObserver(menu, schedule);
    observer?.observe(menu);
    for (const child of Array.from(menu.children)) observer?.observe(child);
    stopWatching = () => {
      win.removeEventListener("resize", schedule);
      win.removeEventListener("scroll", schedule, true);
      observer?.disconnect();
    };
  };
  const apply = () => {
    frame = undefined;
    if (!alive) return;
    const anchor = menu.offsetParent ?? menu.parentElement;
    if (!menu.isConnected || !anchor) {
      frame = requestFrame(undefined, apply);
      return;
    }
    if (!stopWatching) watch();
    const viewport = viewportOf(menu);
    const view = viewport.visual;
    const height = view?.height ?? viewport.height;
    const width = view?.width ?? viewport.width;
    const box = anchor.getBoundingClientRect();
    // Measure the NATURAL height: with last frame's clamp still applied the list had already shrunk, which read
    // as "fits" and flipped the popover into an oscillation.
    const held = menu.style.maxHeight;
    if (held) menu.style.maxHeight = "";
    const chrome = menu.offsetHeight - menu.clientHeight;
    const needed = menu.scrollHeight + chrome;
    const below = height - box.bottom - GAP - EDGE;
    const above = box.top - GAP - EDGE;
    const scroller = scrollingAncestor(menu);
    const placement = scroller ? { flip: false, maxHeight: null } : placePopover(needed, below, above);
    const next = placement.maxHeight === null ? "" : `${placement.maxHeight}px`;
    menu.style.maxHeight = next;
    const top = placement.flip ? "auto" : "";
    if (menu.style.top !== top) {
      menu.style.top = top;
      menu.style.bottom = placement.flip ? "100%" : "";
      menu.style.marginTop = placement.flip ? "0" : "";
      menu.style.marginBottom = placement.flip ? `${GAP}px` : "";
    }
    if (scroller && !revealed) {
      revealed = true;
      menu.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    }
    // Horizontal: a popover that would cross the right edge hangs off its trigger's right side instead.
    const wide = Math.min(menu.offsetWidth, width);
    if (isRtlContext(menu)) {
      // The CSS default anchors at inline-start (the trigger's physical right).
      // Clamp that actual position, then express it in physical coordinates,
      // overriding both sides so a remaining logical inset cannot stretch it.
      const left = Math.max(EDGE, Math.min(box.right - wide, width - wide - EDGE));
      menu.style.left = `${left - box.left}px`;
      menu.style.right = "auto";
      return;
    }
    const crosses = box.left + wide > width - EDGE && box.right - wide >= EDGE;
    const left = crosses ? "auto" : "";
    if (menu.style.left !== left) {
      menu.style.left = left;
      menu.style.right = crosses ? "0" : "";
    }
  };
  function schedule() {
    if (!alive) return;
    frame?.();
    frame = requestFrame(menu.isConnected ? menu : undefined, apply);
  }
  schedule();
  return () => {
    alive = false;
    frame?.();
    stopWatching?.();
  };
}
