import { revealOutlineBlock } from "./outlineViewport";
import { isKeyboardEventValue, newResizeObserver, onEachWindow, requestFrame, windowOf } from "../windowRealm";

/** Capture the focused editor, visible row starts and innermost intersecting body, in that order.
 * Keep only keys and offsets in history. Live layout costs two rects for a connected row. Let the
 * engine anchor first (as in Logseq) and correct only the remaining displacement. */
class Candidate {
  constructor(readonly id: string, private readonly offset: number, private readonly at: number) {}

  /** The copy of this row nearest to where it was in the content (the same block can be shown twice). */
  nearest(scroller: HTMLElement, copies: Element[]): Element {
    const origin = scroller.getBoundingClientRect().top - scroller.scrollTop;
    const far = (row: Element) => Math.abs(row.getBoundingClientRect().top - origin - this.at);
    return copies.length < 2 ? copies[0] : copies.map(row => [row, far(row)] as const).reduce((a, b) => b[1] < a[1] ? b : a)[0];
  }

  displacement(scroller: HTMLElement, row: Element): number {
    const view = scroller.getBoundingClientRect();
    const delta = row.getBoundingClientRect().top - view.top - this.offset;
    // At CSS zoom some engines already return rects in scroll units (WebKitGTK).
    const zoom = Number(scroller.ownerDocument.documentElement.style.zoom) || 1;
    return zoom !== 1 && Math.abs(view.height - scroller.offsetHeight) > 1 ? delta / zoom : delta;
  }
}
class ReadingPlace {
  constructor(private readonly candidates: Candidate[]) {}

  target(scroller: HTMLElement): number | null {
    let match = findPlace(scroller, this.candidates);
    if (!match.row) for (const candidate of this.candidates) {
      if (revealOutlineBlock(candidate.id, scroller)) {
        match = findPlace(scroller, this.candidates);
        if (match.row) break;
      }
    }
    return match.row ? scroller.scrollTop + match.place.displacement(scroller, match.row) : null;
  }
}
export type { ReadingPlace };

const KEYED = ["data-block-id", "data-query-result", "data-reference-block"];
const TITLED = "h1.journal-title, .page-property-reference-row";
const ROWS = `${KEYED.map(name => `[${name}]`).join()}, ${TITLED}`;
const EDITOR = "textarea, [contenteditable='true']";
const holds = new WeakMap<HTMLElement, { place: () => ReadingPlace | null; capture: () => void; layout: number }>();
const touching = new WeakSet<HTMLElement>();

// A fling may already run when a change lands: its lifetime is the user's scroll. scrollend ends it; older WebKit
// falls back to a quiet period after the last momentum scroll.
onEachWindow(win => {
  const doc = win.document;
  if (!doc?.addEventListener) return;
  let scroller: HTMLElement | null = null;
  let held = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const clear = () => { clearTimeout(timer); if (scroller) touching.delete(scroller); scroller = null; held = false; };
  const settle = () => { clearTimeout(timer); if (!held) timer = setTimeout(clear, 200); };
  const listeners: Record<string, (event: Event) => void> = {
    touchstart: event => {
      clear();
      for (let el = event.target as Element | null; el; el = el.parentElement) {
        if (holds.has(el as HTMLElement)) { scroller = el as HTMLElement; held = true; touching.add(scroller); break; }
      }
    },
    touchend: () => { held = false; settle(); },
    touchcancel: () => { held = false; settle(); },
    scroll: event => { if (event.target === scroller) settle(); },
    scrollend: event => { if (event.target === scroller && !held) clear(); },
  };
  for (const [type, listener] of Object.entries(listeners)) doc.addEventListener(type, listener, { passive: true, capture: true });
  return () => { clear(); for (const [type, listener] of Object.entries(listeners)) doc.removeEventListener(type, listener, true); };
});

function rowId(el: Element): string {
  const row = el.matches(EDITOR) ? el.closest(ROWS) ?? el : el;
  for (const name of KEYED) { const id = row.getAttribute(name); if (id) return id; }
  return row.textContent ?? "";
}

/** The rows of `root` that meet the view, in document order. An element's children follow each other down the
 * page or stand side by side from one top edge, so the first one in view is found by halving: rows off screen are not
 * measured, and every column of a board is entered. An element without height can still hold rows
 * (the page title's wrapper has no box of its own), so it is entered when it is rendered at all. */
function* rowsInView(root: Element, view: DOMRect): Generator<readonly [Element, DOMRect]> {
  const children = root.children;
  let from = 0;
  for (let to = children.length; from < to;) {
    const middle = (from + to) >> 1;
    let probe = middle, box = children[probe].getBoundingClientRect();
    while (box.height <= 0 && ++probe < to) box = children[probe].getBoundingClientRect();
    if (box.height > 0 && box.top <= view.top) from = probe + 1;
    else to = middle;
  }
  // Back over the line of children that covers the top edge: columns start together and may end apart.
  for (let at = from - 1, line: number | undefined; at >= 0; at--) {
    const box = children[at].getBoundingClientRect();
    if (box.height > 0 && box.top < (line ??= box.top) - 0.5) break;
    from = at;
  }
  for (; from < children.length; from++) {
    const child = children[from], box = child.getBoundingClientRect();
    if (box.height > 0 ? box.bottom <= view.top : windowOf(child).getComputedStyle(child).display === "none") continue;
    if (box.height > 0 && box.top >= view.bottom) return;
    if (box.height > 0 && child.matches(ROWS)) yield [child, box];
    yield* rowsInView(child, view);
  }
}

// The first visible successor that survives a deletion can keep its own offset.
function visiblePlaces(scroller: HTMLElement) {
  const view = scroller.getBoundingClientRect();
  const active = scroller.ownerDocument.activeElement;
  const places: Candidate[] = [];
  const add = (row: Element, top: number) => places.push(new Candidate(rowId(row), top - view.top, top - view.top + scroller.scrollTop));
  let first: Element | null = null;
  let covering: Element | null = null;
  let host: Element | null = null; // the row that holds the editor
  if (active && active !== scroller && scroller.contains(active) && active.matches(EDITOR)) {
    const box = active.getBoundingClientRect();
    if (box.bottom > view.top && box.top < view.bottom) {
      first = active;
      host = active.closest(ROWS);
      add(active, box.top);
    }
  }
  if (scroller.scrollTop > 0) for (const [row, box] of rowsInView(scroller, view)) {
    if ((first === active && row.contains(active)) || row.closest(".sticky-ancestor")) continue;
    if (box.top < view.top - 0.5) {
      const body = row.querySelector(":scope > .block-main");
      if ((!body || body.getBoundingClientRect().bottom > view.top) && (!covering || covering.contains(row))) covering = row;
      continue;
    }
    first ??= row;
    add(row, box.top);
  }
  if (covering) {
    first ??= covering;
    add(covering, covering.getBoundingClientRect().top);
  }
  return { first, places, host };
}

// The same lookup serves replacement, return from a reload, and route restore. Bound the
// temporary index by the old visible rows, even when Search mounts every hit.
function findPlace(scroller: HTMLElement, places: Candidate[]) {
  const ranks = new Map<string, number>();
  for (let i = places.length - 1; i >= 0; i--) ranks.set(places[i].id, i);
  let best = places.length;
  let copies: Element[] = [];
  for (const candidate of scroller.querySelectorAll(ROWS)) {
    const rank = ranks.get(rowId(candidate));
    if (rank === undefined || rank > best || candidate.closest(".sticky-ancestor")) continue;
    if (rank < best) copies = [];
    copies.push(candidate);
    best = rank;
  }
  const place = places[best];
  return { row: place?.nearest(scroller, copies) ?? null, place };
}

/** Hold the reader's place in `scroller` until the returned release (its unmount). One hold per scroller. */
export function holdReadingPlace(scroller: HTMLElement): () => void {
  if (holds.has(scroller)) return () => {};
  let view = visiblePlaces(scroller);
  let interrupted: Candidate | undefined;
  let clamped = false;
  // The scrollTop the hold last saw or wrote: any other value is someone else's scroll, which moves the place.
  let known = scroller.scrollTop;
  let range = scroller.scrollHeight;
  let frame: (() => void) | undefined;
  const capture = () => {
    frame?.();
    frame = undefined;
    known = scroller.scrollTop;
    range = scroller.scrollHeight;
    interrupted = undefined;
    clamped = false;
    view = visiblePlaces(scroller);
  };
  // Someone else's scroll: not the hold's own write, and not the browser clamping to a range that shrank under the
  // place (a shrink near the bottom, a reload's brief shorter state), which the hold takes as its own.
  const moved = () => {
    const top = scroller.scrollTop;
    if (Math.abs(top - known) < 1) return false;
    if (top < known && Math.abs(top - (scroller.scrollHeight - scroller.clientHeight)) <= 1) { known = top; clamped = true; return false; }
    return true;
  };
  const hold = { place: () => { if (frame) capture(); return view.places.length ? new ReadingPlace(view.places) : null; }, capture, layout: 0 };
  const restore = () => {
    hold.layout++;
    if (moved()) { capture(); return; }
    // The finger owns the view: what it shows now is the place, unless its row is away for a moment.
    if (touching.has(scroller)) { if (view.first && scroller.contains(view.first)) capture(); return; }
    const preferred = view.places[0];
    let row = view.first;
    let place = preferred;
    const returned = interrupted && findPlace(scroller, [interrupted]);
    if (returned?.row) {
      ({ row, place } = returned);
      interrupted = undefined;
    } else if (row && !scroller.contains(row)) {
      const active = scroller.ownerDocument.activeElement;
      if (row.matches(EDITOR) && active?.matches(EDITOR) && scroller.contains(active) && rowId(active) === preferred.id) row = active;
      else if (view.host && scroller.contains(view.host) && rowId(view.host) === preferred.id) row = view.host;
      else ({ row, place } = findPlace(scroller, view.places));
    }
    const gap = clamped;
    clamped = false;
    if (!row || !place) {
      view = visiblePlaces(scroller);
      if (gap || !view.first) interrupted ??= preferred;
      return;
    }
    const displacement = place.displacement(scroller, row);
    if (Math.abs(displacement) > 0.5) {
      scroller.scrollTop += displacement;
      known = scroller.scrollTop;
    }
    const grown = range !== (range = scroller.scrollHeight);
    if (place !== preferred || grown) view = visiblePlaces(scroller);
    if (place === preferred) view = { ...view, first: row, places: [preferred, ...view.places.filter(other => other.id !== preferred.id)] };
  };
  const scrolled = () => { if (moved()) frame ??= requestFrame(scroller, capture); };
  const resize = newResizeObserver(scroller, restore);
  resize?.observe(scroller);
  for (const child of scroller.children) resize?.observe(child);
  // The scroller's own children are fixed per mount (`.main-content-inner`; the sidebar's header and body).
  const mutation = new (windowOf(scroller) as Window & typeof globalThis).MutationObserver(restore);
  mutation.observe(scroller, { childList: true, subtree: true });
  const focus = () => { frame ??= requestFrame(scroller, capture); };
  scroller.addEventListener("scroll", scrolled, { passive: true });
  scroller.addEventListener("focusin", focus);
  scroller.addEventListener("focusout", focus);
  holds.set(scroller, hold);
  return () => {
    frame?.(); resize?.disconnect(); mutation.disconnect();
    scroller.removeEventListener("scroll", scrolled);
    scroller.removeEventListener("focusin", focus);
    scroller.removeEventListener("focusout", focus);
    holds.delete(scroller);
  };
}

/** The held place of `scroller` (a route saves it when it is left), or null. */
export function readingPlaceOf(scroller: HTMLElement): ReadingPlace | null {
  return holds.get(scroller)?.place() ?? null;
}

/** Restore a route. Try saved candidates when layout changes. A lost list gets one fallback
 * placement and a quiet window for late mounts. Pixel-only sessions may still need more days. */
export function restoreReadingPlace(el: HTMLElement, place: ReadingPlace | undefined, target: number,
  current: () => boolean, extend: () => Promise<boolean>, onEnd?: (placed: boolean) => void): void {
  let range = -1, layout = -1, idle = 0, tries = 0;
  let entered = false;
  void revealPlace(el, () => {
    if (!el.isConnected) return true;
    const max = Math.max(0, el.scrollHeight - el.clientHeight);
    const revision = holds.get(el)?.layout ?? 0;
    if (range !== max || revision !== layout) {
      range = max;
      layout = revision;
      idle = 0;
      const anchored = place?.target(el);
      const want = Math.max(0, Math.min(anchored ?? target, max));
      if ((anchored != null || !entered) && Math.abs(el.scrollTop - want) > 0.5) el.scrollTop = want;
      entered = target <= max + 1;
      const placed = anchored != null
        ? anchored >= -0.5 && anchored <= max + 1 && Math.abs(el.scrollTop - anchored) <= 1
        : !place && entered;
      if (placed) return true;
    }
    if (!entered && tries < 60) return extend().then(grew => { if (!grew) tries++; return false; });
    return !!place && entered && ++idle >= 30;
  }, current, 600, onEnd);
}

const GESTURES = ["wheel", "touchstart", "pointerdown", "keydown"] as const;
const MODIFIER_KEYS = new Set(["Alt", "AltGraph", "Control", "Meta", "Shift", "OS"]);

/** An explicit reveal (a route restore, a Seen step): from the next frame, while `current()`, `step()` puts the row
 * it wants and says whether it is there. Once it is, the reveal ends and the hold keeps that place like any other.
 * Resolves true when placed or after `frames` frames (the row never came), false on a user gesture (not a bare
 * modifier key) or when `current()` turns false: the reader owns the view then. One `step()` per frame. Either way
 * the hold takes the place in view when it ends. */
export function revealPlace(scroller: HTMLElement, step: () => boolean | Promise<boolean>, current: () => boolean,
  frames: number, onEnd?: (placed: boolean) => void): Promise<boolean> {
  return new Promise(resolve => {
    const doc = scroller.ownerDocument as Document | undefined;
    let done = false;
    let n = 0;
    const end = (placed: boolean) => {
      if (done) return;
      done = true;
      for (const type of GESTURES) doc?.removeEventListener(type, gesture, true);
      holds.get(scroller)?.capture();
      onEnd?.(placed);
      resolve(placed);
    };
    const gesture = (event: Event) => { if (!(isKeyboardEventValue(event) && MODIFIER_KEYS.has(event.key))) end(false); };
    const after = (placed: boolean) => {
      if (done) return;
      if (placed || ++n >= frames) return end(true);
      requestFrame(scroller, tick);
    };
    const tick = () => {
      if (done) return;
      if (!current()) return end(false);
      // From the first frame on: the key press that asked for this reveal is still being dispatched before it.
      if (n === 0) for (const type of GESTURES) doc?.addEventListener(type, gesture, { capture: true, passive: true });
      const result = step();
      if (typeof result === "boolean") after(result);
      else void result.then(after);
    };
    requestFrame(scroller, tick);
  });
}
