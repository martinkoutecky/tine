/** Where a floating box stands, what it lies over, and which one has the keys.
 *
 * Every box (menu, picker, panel, preview, tooltip, dialog) is mounted at the end of its window's body when it opens,
 * outside every pane: the one opened last lies on top. It is placed when it opens, by its measured size, in the part
 * of the window one can see (above the keyboard, inside the safe areas, at any interface zoom); what does not fit
 * scrolls inside it. After that it stays where it is, whatever changes in it, until the window itself changes or the
 * box is given another class. A box takes the focus and the keys (`keys={false}`: neither, and it follows its anchor
 * instead, but not while one works in it); Escape closes the topmost alone, and closing it gives the focus back, and
 * the key that closed it does nothing more.
 *
 * Rows marked `.ctx-submenu` open their `.ctx-submenu-menu`, a box of its own, beside the row or, where the window is
 * too narrow for that, under or over it; never across it.
 *
 * Placing costs O(1) layout reads; nothing is measured while a box stays open and the window keeps its size. */
import { Show, createEffect, on, onCleanup, onMount, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import { isRtlContext } from "../base/dom";
import { cssInterfaceZoom } from "../prefs/state";
import { documentOf, isHTMLElementNode, onEachWindow, requestFrame, useOwnerWindow, windowOf } from "../windowRealm";
import { boxOnTop, focusWhatIsOpen, registerBoxLayer, type BoxLayer, type TransientDismissReason } from "./transientLayers";

const EDGE = 6; // kept free between a box and the edge of what one can see
const ROW = 32; // a submenu is never clamped below one row; it may then leave the window
const FEW_ROWS = 64; // with less room than this on both sides of its anchor, a box covers the anchor

type Rect = { left: number; top: number; right: number; bottom: number };
/** What a box stands at, in viewport pixels: the point it was asked for, the control it belongs to, the line a function
 *  finds (null: nowhere yet, the box is hidden; `ceiling`: it may reach up to there), the centre of the window, its bottom edge, or all of it. */
export type BoxAnchor = { x: number; y: number } | Element | (() => Rect & { ceiling?: number } | null) | "centre" | "bottom" | "window";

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

/** Which side of its anchor a box stands on, and how much room it has there. The side it asks for (below), unless only
 *  the other one holds `height`, or neither does and the other is larger. `stay`: the side it stands on already, left
 *  only when it is too low there and the other side holds it. Pure. */
export function placeBeside(anchor: { top: number; bottom: number }, height: number, view: { top: number; bottom: number }, gap: number,
  first: "below" | "above" = "below", stay?: "below" | "above"): { side: "below" | "above" | "across"; room: number } {
  const below = view.bottom - EDGE - gap - anchor.bottom, above = anchor.top - gap - view.top - EDGE;
  if (stay && height > (stay === "above" ? above : below) && height <= (stay === "above" ? below : above)) stay = undefined;
  const up = stay ? stay === "above" : first === "above" ? height <= above || above > below : height > below && above > below;
  const room = up ? above : below;
  if (room < Math.min(height, FEW_ROWS)) return { side: "across", room: view.bottom - view.top - 2 * EDGE };
  return { side: up ? "above" : "below", room };
}

/** The part of `el`'s window one can see and reach, in viewport pixels. A pinch-zoomed view is a magnifier, not a
 *  smaller window, so it does not count. The editing dock is below the end of the page. O(1). */
function visiblePart(el: Element) {
  const win = windowOf(el), visual = win.visualViewport;
  const view = visual && !(visual.scale > 1.01) ? visual : null;
  const root = getComputedStyle(documentOf(el).documentElement);
  // The gutters for what is fixed (app.css says which: none at the bottom while it is under a keyboard).
  const inset = (side: string) => parseFloat(root.getPropertyValue(`--overlay-inset-${side}`)) || 0;
  const left = Math.max(view?.offsetLeft ?? 0, inset("left")), top = Math.max(view?.offsetTop ?? 0, inset("top"));
  const right = Math.min(view ? view.offsetLeft + view.width : win.innerWidth, win.innerWidth - inset("right"));
  const floor = floorOf(el), bottom = Math.min(view ? view.offsetTop + view.height : win.innerHeight, floor - inset("bottom"));
  return { left, top, right, bottom, width: right - left, height: bottom - top, floor };
}

/** Where fixed boxes end, in viewport pixels: the window's lower edge, or the page's while it ends above the editing
 *  dock (app.css). */
function floorOf(el: Element): number {
  const doc = documentOf(el);
  return doc.documentElement.hasAttribute("data-mobile-editing-dock") ? doc.body.getBoundingClientRect().bottom : windowOf(el).innerHeight;
}

/** A size is written on a box only where the window leaves less than the box's own style asks for: that style may change. */
const capped = (room: number, most: string) => pixels(most) <= room ? "" : `${room}px`;
const pixels = (most: string) => most.endsWith("px") ? parseFloat(most) : Infinity;

/** Puts `el` at viewport pixels, capped so that it ends inside `view`. `up`: `top` is where its lower edge stays. */
function stand(el: HTMLElement, left: number, top: number, view: { top?: number; right: number; bottom: number }, up = false): void {
  const zoom = cssInterfaceZoom(), css = (px: number) => `${px / zoom}px`;
  Object.assign(el.style, { left: css(left), top: up ? "auto" : css(top), bottom: up ? css(floorOf(el) - top) : "auto", maxWidth: "", maxHeight: "" });
  const own = getComputedStyle(el), cap = (px: number, most: string) => capped(Math.ceil(px / zoom), most);
  el.style.maxWidth = cap(view.right - EDGE - left, own.maxWidth);
  el.style.maxHeight = cap(up ? top - (view.top ?? 0) - EDGE : view.bottom - EDGE - top, own.maxHeight);
}

/** Where the focus was before each open box took it, by the box: the first of them that is still there gets it back. */
const homes = new WeakMap<Element, HTMLElement[]>();
/** Tells each open box of a box opened from inside it. */
const holders = new WeakMap<Element, (held: boolean) => void>();

/* The last press in each window; every window has its own clock. The second press of a double-click belongs to what the
   first one hit: when the first one opened a box, or changed what stands there in a box, or when a box has just been
   placed again, it does nothing. `spent`: the press closed a box, the veil under it does nothing more with it. */
const noPress = () => ({ time: -Infinity, x: 0, y: 0, on: null as Element | null, spot: { left: 0, top: 0, right: 0, bottom: 0 }, opened: null as Element | null, movedAt: -Infinity, stray: false, spent: false });
const presses = new WeakMap<object, ReturnType<typeof noPress>>();
const pressIn = (win: object) => presses.get(win) ?? presses.set(win, noPress()).get(win)!;
/* The keys, by window, that have done their work: such a key does nothing more, by its keypress, its repeats or,
   Space, its release, whatever has the focus by then, until it is released or pressed anew. */
const spentKeys = new WeakMap<object, Set<string>>();
/** `key` has done its work: what is left of the press does nothing, the event now being handled included. For whoever
 *  moves the focus away from under it. O(1). */
export function spendKey(win: Window, key: string): void {
  (spentKeys.get(win) ?? spentKeys.set(win, new Set()).get(win)!).add(key);
  const now = win.event as KeyboardEvent | undefined;
  if (now?.key === key) now.preventDefault();
}
const CONTROL = "button, a, input, select, textarea, label, [role], .ctx-item";
onEachWindow((win) => {
  if (typeof win.addEventListener !== "function") return;
  const press = pressIn(win);
  const key = (event: KeyboardEvent) => {
    const spent = spentKeys.get(win);
    if (event.type === "keydown" && !event.repeat) spent?.delete(event.key);
    if (!spent?.has(event.key)) return;
    if (event.type === "keyup") spent.delete(event.key);
    event.preventDefault();
    if (event.type === "keydown") event.stopImmediatePropagation();
  };
  const dropped = () => spentKeys.delete(win); // the release goes elsewhere
  const pressed = (event: PointerEvent) => {
    press.spent = false;
    const target = event.target as Element, on = target.closest?.(CONTROL) ?? target, inBox = !!target.closest?.(".floating-veil");
    const away = Math.hypot(event.clientX - press.x, event.clientY - press.y), { left, top, right, bottom } = press.spot;
    const same = away <= 8 || away <= 24 && event.clientX >= left && event.clientX <= right && event.clientY >= top && event.clientY <= bottom;
    press.stray = event.timeStamp - press.time < 500 && same && (press.opened?.isConnected || inBox && on !== press.on)
      || inBox && event.timeStamp - press.movedAt < 300;
    if (press.stray) press.time = event.timeStamp;
    else Object.assign(press, { time: event.timeStamp, x: event.clientX, y: event.clientY, on, spot: on.getBoundingClientRect?.() ?? press.spot, opened: null });
  };
  const clicked = (event: MouseEvent) => {
    if (press.stray && event.detail) { event.preventDefault(); event.stopPropagation(); } // a click without a press is a key's
    press.stray = false;
  };
  // A press that asks for a menu leaves the keyboard in the open editor, or in Find's bar, which the editor lent it to.
  const asked = (event: MouseEvent) => {
    const editors = ".block-editor, [data-block-editor]", target = event.target as Element;
    const holder = win.document.activeElement?.closest(`${editors}, .inpage-find-bar`);
    if (event.button !== 2 || !holder || holder.contains(target)) return;
    if (!holder.matches(".inpage-find-bar") || !target.closest?.(editors)) event.preventDefault();
  };
  win.addEventListener("pointerdown", pressed, true);
  win.addEventListener("click", clicked, true);
  win.addEventListener("mousedown", asked, true);
  for (const type of ["keydown", "keypress", "keyup"] as const) win.addEventListener(type, key, true);
  win.addEventListener("blur", dropped);
  return () => {
    for (const type of ["keydown", "keypress", "keyup"] as const) win.removeEventListener(type, key, true);
    win.removeEventListener("blur", dropped);
    win.removeEventListener("pointerdown", pressed, true);
    win.removeEventListener("click", clicked, true);
    win.removeEventListener("mousedown", asked, true);
  };
});

export type FloatingBoxProps = BoxProps & (
  /** False: typing goes on where it is, and the box follows its anchor. */
  | { keys: false; veilClass?: undefined }
  /** `veilClass`: a full-window layer under the box that takes the presses outside it. Null: there is none, such a press
   *  closes the box and still reaches what it hit, so it may change the note. */
  | { keys?: boolean; veilClass: string | null });
interface BoxProps {
  /** Names its layer for Escape and Back. */
  id: string;
  at: BoxAnchor;
  class: string;
  /** At a point, short of room below: open upwards from the point, or be raised until it fits. */
  tight?: "flip" | "lift";
  /** The side of its control it stands on where there is room. */
  side?: "below" | "above";
  /** The edge it shares with its control, in reading direction. */
  align?: "start" | "end";
  /** CSS pixels between the box and its control. */
  gap?: number;
  /** CSS pixels: how high it may still grow, when what it lists comes later. */
  room?: number;
  role?: JSX.AriaAttributes["role"];
  label?: string;
  /** More attributes and handlers of the box's element. */
  attrs?: JSX.HTMLAttributes<HTMLDivElement> & { [data: `data-${string}`]: string | undefined };
  /** What gets the focus back; by default what had it. */
  opener?: HTMLElement;
  /** Closes the box, or one step inside it. `explicit`: a press outside. Without it the box is only shown. */
  dismiss?: (reason: TransientDismissReason) => void;
  /** Offered each command of the app pressed while this box is on top, and how to run it; true when the key was its. */
  runs?: BoxLayer["runs"];
  /** A box opened from inside this one, or closed again. */
  held?: (held: boolean) => void;
  onKeyDown?: (event: KeyboardEvent) => void;
  /** Hands over the box's element. */
  box?: (el: HTMLDivElement) => void;
  children: JSX.Element;
}

export function FloatingBox(props: FloatingBoxProps): JSX.Element {
  // Solid would go on sending the box's events to the block that rendered it (GH #619): they end at the body.
  const place = <Portal mount={useOwnerWindow().document.body}
    ref={(end) => { Object.defineProperty(end, "_$host", { value: undefined, configurable: true }); }}><Box {...props} place={() => place as Text} /></Portal>;
  return place; // an empty text node, where the box is written
}

function Box(props: FloatingBoxProps & { place: () => Text }): JSX.Element {
  let veil: HTMLDivElement | undefined;
  let box!: HTMLDivElement;
  let submenus: ReturnType<typeof holdSubmenus> | undefined;
  let onceDrawn: (() => void) | undefined;
  let placedIn = "", sizedAt = -Infinity;
  let stay: "below" | "above" | undefined; // a box that follows its anchor does not change sides on the way
  const keys = props.keys !== false;
  let inner = 0; // boxes opened from inside it
  // One works in a box without the keys: it neither follows its anchor over the page nor goes out of sight with it.
  const inUse = () => !keys && (inner > 0 || box.contains(documentOf(box).activeElement));
  const active = useOwnerWindow().document.activeElement; // before anything in the box takes the focus

  const place = (always = false) => {
    const view = visiblePart(box), size = [view.width, view.height, view.floor, cssInterfaceZoom()].join();
    if (size === placedIn && !always) return;
    const again = placedIn !== "" && keys, scrolled = box.scrollTop, zoom = cssInterfaceZoom();
    const { at } = props, before = again ? box.getBoundingClientRect() : null;
    if (size !== placedIn) stay = undefined;
    placedIn = size;
    submenus?.shut();
    if (at === "window") return;
    if (at === "centre") {
      // The style sheet centres it once. Raised, and capped, where the visible part is lower than that, it then keeps
      // its upper edge when what is in it grows.
      Object.assign(box.style, { alignSelf: "", top: "0px", maxHeight: "", minHeight: props.room ? `min(${props.room}px, 100%)` : "" });
      const own = box.getBoundingClientRect(), edge = own.height < view.height - 2 * EDGE ? EDGE : 0;
      const top = Math.max(view.top + edge, Math.min(own.top, view.bottom - edge - own.height));
      const { maxHeight } = getComputedStyle(box);
      box.style.alignSelf = "flex-start";
      const start = box.getBoundingClientRect().top;
      Object.assign(box.style, { top: `${(top - start) / zoom}px`, minHeight: "", maxHeight: capped((view.bottom - edge - top) / zoom, maxHeight) });
      // Its most is a share of the window's height.
      box.dataset.needsBottom = String(Math.max(own.top + box.scrollHeight * zoom, view.bottom * box.scrollHeight / pixels(maxHeight)));
    } else if (at === "bottom") {
      box.style.setProperty("--view-height", `${view.height / zoom}px`);
      stand(box, view.left + EDGE, view.bottom, { top: view.top, right: view.right, bottom: view.bottom }, true);
      box.style.right = `${(windowOf(box).innerWidth - view.right + EDGE) / zoom}px`;
    } else {
      box.style.right = "";
      const point = !isElement(at) && "x" in at ? { left: at.x, right: at.x, top: at.y, bottom: at.y } : null;
      const line = typeof at === "function" ? at() : null;
      const anchor = point ?? (typeof at === "function" ? line : (at as Element).getBoundingClientRect());
      const here = !!anchor && (!isElement(at) || at.isConnected);
      // What only belongs to a control goes out of sight with it.
      const seen = here && (keys || !isElement(at) || anchor.bottom >= view.top && anchor.top <= view.bottom && getComputedStyle(at).display !== "none");
      box.style.visibility = seen || inUse() ? "" : "hidden";
      if (!here) {
        // Its control is not in the page yet.
        if (isElement(at)) onceDrawn ??= requestFrame(box, () => { onceDrawn = undefined; place(true); });
        return;
      }
      box.style.setProperty("--anchor-width", `${(anchor.right - anchor.left) / zoom}px`);
      box.style.minHeight = "";
      stand(box, EDGE, EDGE, { right: view.width, bottom: view.height }); // measured with all the room there is
      const { width, height } = box.getBoundingClientRect(), tall = Math.max(height, (props.room ?? 0) * zoom);
      const whole = (box.scrollHeight + box.offsetHeight - box.clientHeight) * zoom;
      if (point) {
        const spot = placeContextMenu(anchor.left - view.left, anchor.top - view.top, width, tall, view.width, view.height);
        if (props.tight === "lift") spot.top = Math.max(EDGE, Math.min(anchor.top - view.top, view.height - tall - EDGE));
        stand(box, view.left + spot.left, view.top + spot.top, view);
        box.dataset.needsBottom = String(anchor.top + Math.max(height, whole));
      } else {
        const gap = (props.gap ?? 4) * zoom, inside = (y: number) => Math.max(view.top, Math.min(y, view.bottom));
        const roof = Math.max(view.top, line?.ceiling ?? 0);
        const beside = { top: inside(anchor.top), bottom: inside(anchor.bottom) };
        const { side, room } = placeBeside(beside, tall, { top: roof, bottom: view.bottom }, gap, props.side, stay);
        if (!keys && side !== "across") stay = side;
        const end = (props.align === "end") !== isRtlContext(box);
        const left = Math.max(view.left + EDGE, Math.min(end ? anchor.right - width : anchor.left, view.right - EDGE - width));
        if (side === "above") {
          // One with the keys keeps its upper edge, and so its rows, when it grows; the others keep to their anchor.
          const lower = beside.top - gap;
          if (keys) {
            stand(box, left, lower - Math.min(tall, room), { right: view.right, bottom: lower + EDGE });
            box.style.minHeight = `${Math.min(tall, room) / zoom}px`;
          } else stand(box, left, lower, { ...view, top: roof }, true);
        } else stand(box, left, side === "below" ? beside.bottom + gap : roof + EDGE + Math.max(0, room - tall), view);
        box.dataset.needsBottom = String(anchor.bottom + gap + Math.max(height, whole));
      }
    }
    box.scrollTop = scrolled;
    if (!before) return;
    const now = box.getBoundingClientRect(), win = windowOf(box), focused = documentOf(box).activeElement;
    if (Math.abs(now.top - before.top) > 1 || Math.abs(now.left - before.left) > 1) pressIn(win).movedAt = win.performance.now();
    if (focused !== box && box.contains(focused)) focused!.scrollIntoView?.({ block: "nearest" });
  };

  onMount(() => {
    const win = windowOf(box), doc = documentOf(box);
    const resized = () => { sizedAt = win.performance.now(); place(); };
    // A keyboard that comes up may pan the view to the field a moment later. One's own pan moves no box.
    const panned = () => { if (win.performance.now() - sizedAt < 1000) place(true); };
    const follow = (event: Event) => { if (typeof props.at !== "string" && !inUse() && !event.composedPath().includes(box)) place(true); };
    submenus = holdSubmenus(box, props.id);
    place();
    // The page's end also moves on its own, after the window's events: the editing dock is measured a frame later.
    const Observer = (win as Window & typeof globalThis).ResizeObserver;
    const page = Observer && new Observer(() => place());
    page?.observe(doc.body);
    win.addEventListener("resize", resized);
    win.visualViewport?.addEventListener("resize", resized);
    if (keys) win.visualViewport?.addEventListener("scroll", panned);
    else win.addEventListener("scroll", follow, true);
    onCleanup(() => {
      onceDrawn?.();
      page?.disconnect();
      submenus?.stop();
      win.removeEventListener("resize", resized);
      win.visualViewport?.removeEventListener("resize", resized);
      win.visualViewport?.removeEventListener("scroll", panned);
      win.removeEventListener("scroll", follow, true);
    });
    holders.set(box, (held) => { inner += held ? 1 : -1; props.held?.(held); });
    onCleanup(() => holders.delete(box));
    if (props.dismiss) {
      onCleanup(registerBoxLayer({ id: props.id, root: () => box, dismiss: (reason) => { props.dismiss!(reason); return true; } },
        { keys, runs: props.runs, place: () => props.place().parentElement }));
      const outside = (event: Event) => {
        const target = event.target as Element, press = pressIn(windowOf(target)), over = target.closest?.(".floating-box") ?? boxOnTop(doc);
        if (veil?.contains(target) || box.contains(target) || press.stray
          || isElement(props.at) && props.at.contains(target) || props.opener?.contains(target)) return;
        // A box opened over this one takes its own presses, and those that close it.
        if (over && over !== box && box.compareDocumentPosition(over) & 4 /* FOLLOWING */) return;
        press.spent = true;
        props.dismiss!("explicit");
      };
      // A press in another window of the app is outside too. Touch and pen deliver the first, some paths only the second.
      if (!props.veilClass) for (const type of ["pointerdown", "mousedown"] as const) onCleanup(onEachWindow((each) => {
        each.document?.addEventListener?.(type, outside, true);
        return () => each.document?.removeEventListener?.(type, outside, true);
      }));
    }
    if (!keys) return;
    const press = pressIn(win);
    press.opened = box;
    const was = isHTMLElementNode(active) && active !== doc.body ? active : null, below = was?.closest(".floating-box");
    const before = below ? homes.get(below) ?? [] : [], control = isElement(props.at) ? props.at : null;
    // Where a press on a control does not focus it, the box around it had the focus: then the control gets it.
    const home = [props.opener, ...(was === below ? [control, was] : [was, control]), ...before].filter(isHTMLElementNode);
    homes.set(box, home);
    const holding = new Set([below, press.on?.closest(".floating-box")].filter((el): el is Element => !!el && el !== box));
    for (const holder of holding) holders.get(holder)?.(true);
    if (!box.contains(doc.activeElement)) box.focus({ preventScroll: true });
    // A caret left in a rich editor would still take what an input method commits. The editor keeps its own place.
    const caret = doc.getSelection();
    if (caret?.isCollapsed && !box.contains(caret.anchorNode)) caret.removeAllRanges();
    onCleanup(() => {
      // The focus goes back to what opened the box: an Enter or Space still down must not press it.
      for (const name of ["Enter", " "]) spendKey(win, name);
      queueMicrotask(() => {
        const now = doc.activeElement;
        if (!now || now === doc.body || box.contains(now)) {
          const to = home.find((el) => el.isConnected && !box.contains(el));
          if (to) to.focus({ preventScroll: true }); else focusWhatIsOpen();
        }
        for (const holder of holding) holders.get(holder)?.(false);
      });
    });
  });
  createEffect(on(cssInterfaceZoom, () => place(), { defer: true }));
  createEffect(on(() => `${props.class} ${props.veilClass}`, () => place(true), { defer: true }));
  if (!keys) createEffect(on(() => typeof props.at === "function" ? props.at() : props.at, () => place(true), { defer: true }));

  // A press that began in the box (text marked with the mouse) and ended outside it does not close it.
  let began = false;
  const outsidePress = (e: MouseEvent) => {
    const press = pressIn(windowOf(e.target as Element));
    if (e.target === veil && !began && !press.spent) props.dismiss?.("explicit");
    began = press.spent = false;
  };
  const body = () => (
    <div {...props.attrs} ref={(el) => { box = el; props.box?.(el); }} class={`floating-box ${props.class}`}
      data-at={typeof props.at === "string" ? props.at : undefined} data-keys={keys ? "" : undefined} tabIndex={keys ? -1 : undefined}
      role={props.role} aria-label={props.label} aria-modal={props.role === "dialog" && props.at === "centre" ? "true" : undefined}
      onPointerDown={() => { began = true; }} onKeyDown={(e) => props.onKeyDown?.(e)}>
      {props.children}
    </div>
  );
  return (
    <Show when={keys} fallback={body()}>
      <div ref={veil} class={`floating-veil ${props.veilClass ?? ""}`} data-through={props.veilClass ? undefined : ""}
        onPointerDown={(e) => { if (e.target === e.currentTarget) began = false; }}
        onClick={outsidePress}
        onContextMenu={(e) => { if (e.target === veil && props.at !== "centre") { e.preventDefault(); outsidePress(e); } }}>
        {body()}
      </div>
    </Show>
  );
}

const isElement = (at: unknown): at is Element => isHTMLElementNode(at as Node) || !!(at as Element | null)?.getBoundingClientRect;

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
    shown = { row, list, at: spot(row), unregister: registerBoxLayer({ id: `${parentId}-submenu`, parentId, root: () => list, dismiss: () => { shut(); return true; } }, { keys: false }) };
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
