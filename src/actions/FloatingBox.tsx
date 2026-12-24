/** Where a floating box stands, what it lies over, and that it has the keys.
 *
 * A box is drawn at the top of its window, outside every pane, in one of the named layers of `floating.css`. It is
 * placed when it opens, by its measured size, in the part of the window one can see (above the keyboard, inside the
 * safe areas, at any interface zoom); what does not fit scrolls inside it. After that it stays where it is, whatever
 * changes in it, until the window itself changes size. While it is the topmost layer no key reaches the page behind
 * it, Escape closes it alone, and closing it gives the focus back.
 *
 * Rows marked `.ctx-submenu` open their `.ctx-submenu-menu`, a box of its own, beside the row or, where the window is
 * too narrow for that, under or over it; never across it. */
import { createEffect, on, onCleanup, onMount, type JSX } from "solid-js";
import "../styles/floating.css";
import { isRtlContext } from "../base/dom";
import { cssInterfaceZoom } from "../prefs/state";
import { documentOf, isHTMLElementNode, viewportOf, windowOf } from "../windowRealm";
import { registerBoxLayer, type TransientDismissReason } from "./transientLayers";

const EDGE = 6; // kept free between a box and the edge of what one can see
const ROW = 32; // a submenu is never clamped below one row; it may then leave the window

/** Viewport-clamped placement for a menu opened at (x, y). Opens DOWN from the
 *  cursor by default; opens UP (bottom anchored at the cursor) when opening down
 *  would overflow the bottom edge; clamps to the window when the menu is larger
 *  than the viewport in either axis. Pure so the flip logic is unit-testable
 *  (the DOM can't lay out in jsdom). `margin` keeps a small gap from the edge. */
export function placeContextMenu(
  x: number,
  y: number,
  w: number,
  h: number,
  vw: number,
  vh: number,
  margin = EDGE,
): { left: number; top: number } {
  const left = Math.max(margin, Math.min(x, vw - w - margin));
  let top = y + h > vh - margin ? Math.min(y, vh - margin) - h : y;
  if (top < margin) top = margin;
  return { left, top };
}

/** Which side a submenu opens on, once the parent menu itself has been placed.
 *  Right by default; left when the right side would leave the window; `over`
 *  (under or over its row) when the viewport is too narrow for the pair, the
 *  phone case (GH #471). Pure, because jsdom cannot lay out. */
export function placeSubmenu(
  menuLeft: number,
  menuWidth: number,
  submenuWidth: number,
  vw: number,
  margin = EDGE,
  rtl = false,
): "right" | "left" | "over" {
  if (rtl && menuLeft - submenuWidth >= margin) return "left";
  if (menuLeft + menuWidth + submenuWidth <= vw - margin) return "right";
  if (menuLeft - submenuWidth >= margin) return "left";
  return "over";
}

/** The part of `el`'s window one can see and reach, in viewport pixels. A pinch-zoomed view is a magnifier, not a
 *  smaller window, so it does not count. O(1). */
function visiblePart(el: Element) {
  const { width, height, visual } = viewportOf(el);
  const view = visual && !(visual.scale > 1.01) ? visual : null;
  const root = getComputedStyle(documentOf(el).documentElement);
  const inset = (side: string) => parseFloat(root.getPropertyValue(`--system-inset-${side}`)) || 0;
  const left = Math.max(view?.offsetLeft ?? 0, inset("left")), top = Math.max(view?.offsetTop ?? 0, inset("top"));
  const right = Math.min(view ? view.offsetLeft + view.width : width, width - inset("right"));
  const bottom = Math.min(view ? view.offsetTop + view.height : height, height - inset("bottom"));
  return { left, top, right, bottom, width: right - left, height: bottom - top };
}

/** Puts `el` at viewport pixels, capped so that it ends inside `view`. */
function stand(el: HTMLElement, left: number, top: number, view: { right: number; bottom: number }): void {
  const zoom = cssInterfaceZoom();
  Object.assign(el.style, { left: `${left / zoom}px`, top: `${top / zoom}px`,
    maxWidth: `${Math.ceil((view.right - EDGE - left) / zoom)}px`, maxHeight: `${Math.ceil((view.bottom - EDGE - top) / zoom)}px` });
}

/** Where the focus was before the box that now holds it opened, by the box's veil. */
const homes = new WeakMap<Element, HTMLElement>();

export function FloatingBox(props: {
  /** Names its layer for Escape and Back; at most one box of a name is open. */
  id: string;
  layer: "panel" | "menu";
  class: string;
  /** The full-window layer the box stands in; a press on it dismisses the box. */
  veilClass: string;
  /** Viewport pixels: where it was asked for. */
  x: number;
  y: number;
  /** Short of room below: `flip` opens a menu upwards from that point, `lift` raises a panel until it fits. */
  tight: "flip" | "lift";
  role?: "menu";
  label?: string;
  /** What gets the focus back; by default what had it. */
  opener?: HTMLElement;
  /** Closes the box, or one step inside it. `explicit`: a press outside. */
  dismiss: (reason: TransientDismissReason) => void;
  onKeyDown?: (event: KeyboardEvent) => void;
  /** Hands over the box's element. */
  box?: (el: HTMLDivElement) => void;
  children: JSX.Element;
}): JSX.Element {
  let veil!: HTMLDivElement;
  let box!: HTMLDivElement;
  let submenus: ReturnType<typeof holdSubmenus> | undefined;
  let placedIn = "";

  const place = () => {
    const view = visiblePart(box), size = [view.width, view.height, cssInterfaceZoom()].join();
    if (size === placedIn) return; // the view was panned, or nothing changed
    const again = placedIn !== "", scrolled = box.scrollTop;
    placedIn = size;
    submenus?.shut();
    stand(box, EDGE, EDGE, { right: view.width, bottom: view.height }); // measured with all the room there is
    const { width, height } = box.getBoundingClientRect();
    const x = props.x - view.left, y = props.y - view.top;
    const at = placeContextMenu(x, y, width, height, view.width, view.height);
    if (props.tight === "lift") at.top = Math.max(EDGE, Math.min(y, view.height - height - EDGE));
    stand(box, view.left + at.left, view.top + at.top, view);
    box.scrollTop = scrolled;
    const focused = documentOf(box).activeElement;
    if (again && focused !== box && box.contains(focused)) focused!.scrollIntoView?.({ block: "nearest" });
  };

  // The second press of a double-click belongs to what the first one hit. When the first press opened the box, or
  // changed what stands there, the second one does nothing.
  let first = { target: null as EventTarget | null, x: props.x, y: props.y, time: -Infinity };
  let stray = false;
  const pressed = (event: PointerEvent) => {
    const near = event.pointerType === "touch" ? 24 : 6;
    stray = event.timeStamp - first.time < 500 && Math.hypot(event.clientX - first.x, event.clientY - first.y) <= near
      && event.target !== first.target;
    if (!stray) first = { target: event.target, x: event.clientX, y: event.clientY, time: event.timeStamp };
  };
  const clicked = (event: MouseEvent) => {
    if (!stray) return;
    stray = false;
    event.preventDefault();
    event.stopPropagation();
  };

  onMount(() => {
    const win = windowOf(box), active = documentOf(box).activeElement;
    const home = props.opener ?? homes.get(active?.closest(".floating-veil") ?? box) ?? (isHTMLElementNode(active) ? active : null);
    if (home) homes.set(veil, home);
    first.time = win.performance.now(); // the clock of this window's events
    submenus = holdSubmenus(box, props.id);
    place();
    veil.addEventListener("pointerdown", pressed, true);
    veil.addEventListener("click", clicked, true);
    win.addEventListener("resize", place);
    win.visualViewport?.addEventListener("resize", place);
    const unregister = registerBoxLayer({ id: props.id, root: () => box, dismiss: (reason) => { props.dismiss(reason); return true; } });
    onCleanup(() => {
      unregister();
      submenus?.stop();
      win.removeEventListener("resize", place);
      win.visualViewport?.removeEventListener("resize", place);
      const doc = documentOf(box);
      if (home && home !== doc.body) queueMicrotask(() => {
        const now = doc.activeElement;
        if ((!now || now === doc.body || veil.contains(now)) && home.isConnected) home.focus({ preventScroll: true });
      });
    });
  });
  createEffect(on(cssInterfaceZoom, place, { defer: true }));

  return (
    <div ref={veil} class={`floating-veil ${props.veilClass}`} data-layer={props.layer}
      onClick={() => props.dismiss("explicit")}
      onContextMenu={(e) => { e.preventDefault(); props.dismiss("explicit"); }}>
      <div ref={(el) => { box = el; props.box?.(el); }} class={`floating-box ${props.class}`} role={props.role} aria-label={props.label}
        onClick={(e) => e.stopPropagation()} onKeyDown={(e) => props.onKeyDown?.(e)}>
        {props.children}
      </div>
    </div>
  );
}

/** The submenus of `box`'s rows. At most one is open: for the row under the mouse, the row tapped, or the row with
 *  the focus. It is never open away from its row: when the row moves, for whatever reason, it closes. */
function holdSubmenus(box: HTMLElement, parentId: string): { shut: () => void; stop: () => void } {
  let shown: { row: HTMLElement; list: HTMLElement; at: string; unregister: () => void } | undefined;
  let leaving = false;
  const spot = (row: HTMLElement) => { const r = row.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map(Math.round).join(); };
  const shut = () => {
    if (!shown) return;
    const { row, list, unregister } = shown;
    shown = undefined;
    unregister();
    leaving = true;
    if (list.contains(documentOf(box).activeElement)) row.focus({ preventScroll: true });
    leaving = false;
    list.removeAttribute("data-open");
  };
  const open = (row: HTMLElement) => {
    if (shown?.row === row) return;
    shut();
    const list = row.querySelector<HTMLElement>(":scope > .ctx-submenu-menu");
    if (!list) return;
    const view = visiblePart(box), menu = box.getBoundingClientRect(), head = row.getBoundingClientRect(), rtl = isRtlContext(box);
    // One side for the whole menu: sibling submenus opening opposite ways would be worse than either.
    const lists = [...box.querySelectorAll<HTMLElement>(".ctx-submenu-menu")];
    for (const each of lists) stand(each, EDGE, EDGE, { right: view.width, bottom: view.height });
    const side = placeSubmenu(menu.left - view.left, menu.width, Math.max(...lists.map((each) => each.getBoundingClientRect().width)), view.width, EDGE, rtl);
    const { width, height } = list.getBoundingClientRect();
    if (side === "over") {
      const below = view.bottom - EDGE - head.bottom, above = head.top - view.top - EDGE;
      const up = height > below && above > below;
      const tall = Math.min(height, Math.max(up ? above : below, ROW));
      const left = Math.max(view.left + EDGE, Math.min(rtl ? head.right - width : head.left, view.right - EDGE - width));
      const top = up ? head.top - tall : head.bottom;
      stand(list, left, top, { right: view.right, bottom: top + tall + EDGE });
    } else {
      const top = Math.max(view.top + EDGE, Math.min(head.top - 4 * cssInterfaceZoom(), view.bottom - EDGE - height));
      stand(list, side === "right" ? head.right : head.left - width, top, view);
    }
    list.setAttribute("data-open", "");
    shown = { row, list, at: spot(row), unregister: registerBoxLayer({ id: `${parentId}-submenu`, parentId, root: () => list, dismiss: () => { shut(); return true; } }) };
  };
  const rowOf = (event: Event) => (event.target as Element).closest<HTMLElement>(".ctx-submenu");
  const follow = (event: Event) => { const row = rowOf(event); if (row) open(row); else if (event.target !== box) shut(); };
  // A finger that starts a scroll also "enters" a row: touch opens on the tap.
  const over = (event: PointerEvent) => { if (event.pointerType !== "touch") follow(event); };
  const left = (event: PointerEvent) => { if (event.pointerType !== "touch" && !shown?.row.contains(documentOf(box).activeElement)) shut(); };
  const tapped = (event: Event) => { const row = rowOf(event); if (row) open(row); };
  const focused = (event: Event) => { if (!leaving) follow(event); };
  const settled = () => { if (shown && spot(shown.row) !== shown.at) shut(); };
  const observer = new (windowOf(box) as Window & typeof globalThis).MutationObserver(settled);
  observer.observe(box, { childList: true, characterData: true, subtree: true });
  box.addEventListener("pointerover", over);
  box.addEventListener("pointerleave", left);
  box.addEventListener("click", tapped, true);
  box.addEventListener("focusin", focused);
  box.addEventListener("scroll", settled);
  return { shut, stop: () => { shown?.unregister(); observer.disconnect(); } };
}
