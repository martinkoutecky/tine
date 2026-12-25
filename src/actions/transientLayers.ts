/** One dismissal stack for transient UI.  Registration order, rather than DOM
 * listener order, is the authority for Escape and Android Back.
 *
 * "The user pressed outside" is a different question from Escape/Back, and
 * `FloatingBox.tsx` is its one producer for the whole app (GH #472, master
 * 8198daf34). */
import { createMemo, createRoot, createSignal } from "solid-js";
import { imeOwnsKey } from "../base/shortcutKey";
import { focusableElements } from "./focusableElements";
import { MAIN_WINDOW_ID, activeWindowId, documentOf, isKeyboardEventValue, isNodeValue, onEachWindow, queryAllWindows, windowById, windowIds } from "../windowRealm";

export type TransientDismissReason = "escape" | "back" | "explicit";
export interface TransientLayer {
  id: string;
  /** Semantic parent for branch-local dismissal order; unrelated to DOM containment. */
  parentId?: string;
  root?: () => HTMLElement | null;
  trigger?: () => HTMLElement | null;
  dismiss: (reason: TransientDismissReason) => boolean;
}

type LayerKey = string | symbol;
/** `keys`: it has the focus and the keys while it is topmost. `runs`: offered each command of the app pressed then, and
 *  how to run it; true when that key was the box's. `place`: what it is written in, though it is drawn at the end of
 *  the window. */
export interface BoxLayer { keys: boolean; runs?: (command: string, run: () => void) => boolean; place?: () => Element | null }
/** `box`: a floating box, which lies over every other layer and gives the focus back itself. */
type Entry = { key: LayerKey; layer: TransientLayer; token: number; box?: BoxLayer };
let serial = 0;
const layers = new Map<LayerKey, Entry>();
/** Moves whenever a layer registers or unregisters, so the overlay window
 * below re-reads the registry. */
const [layerVersion, setLayerVersion] = createSignal(0);
const bumpLayers = () => setLayerVersion((v) => v + 1);

function containsEventTarget(root: HTMLElement, target: EventTarget | null): boolean {
  try {
    return target != null && root.contains(target as Node);
  } catch {
    return false;
  }
}

export function registerTransientLayer(layer: TransientLayer): () => void {
  return registerLayer(layer, layer.id);
}

/** The layer of a floating box (`FloatingBox.tsx`), whose root is the box. */
export function registerBoxLayer(layer: TransientLayer & Required<Pick<TransientLayer, "root">>, box: BoxLayer): () => void {
  return registerLayer(layer, Symbol(), box);
}

function removeEntry(entry: Entry) {
  if (layers.get(entry.key) !== entry) return;
  layers.delete(entry.key);
  bumpLayers();
}

function registerLayer(layer: TransientLayer, key: LayerKey, box?: BoxLayer): () => void {
  const entry: Entry = { key, layer: { ...layer }, token: ++serial, box };
  layers.delete(key);
  layers.set(key, entry);
  bumpLayers();
  // A box opened later lies on top, wherever the pointer or the focus goes.
  if (box) return () => removeEntry(entry);
  // A visible owner can be brought in front of another visible owner without a
  // remount (for example two right-sidebar editors).  Bind this at the actual
  // registered root rather than relying on a registry-only test call.
  const activateFromEvent = (event: Event) => {
    const root = entry.layer.root?.();
    const target = event.target;
    if (layers.get(key) === entry && root && containsEventTarget(root, target)) {
      entry.token = ++serial;
    }
  };
  // Every Tine window: a layer can live in a workspace window (OG-MULTIWINDOW P1).
  const stopListening = onEachWindow((win) => {
    const doc = win.document;
    if (typeof doc?.addEventListener !== "function") return;
    doc.addEventListener("focusin", activateFromEvent, true);
    doc.addEventListener("pointerdown", activateFromEvent, true);
    return () => {
      doc.removeEventListener("focusin", activateFromEvent, true);
      doc.removeEventListener("pointerdown", activateFromEvent, true);
    };
  });
  return () => {
    stopListening();
    removeEntry(entry);
  };
}

/** The topmost open box of `doc` that takes the keys. O(open layers). */
function keyedBox(doc: Document): { root: HTMLElement; box: BoxLayer } | undefined {
  let top: { root: HTMLElement; box: BoxLayer } | undefined;
  for (const { layer, box } of layers.values()) {
    const root = box?.keys ? layer.root?.() : null;
    if (root?.isConnected && root.ownerDocument === doc) top = { root, box: box! };
  }
  return top;
}
export const boxOnTop = (doc: Document): HTMLElement | undefined => keyedBox(doc)?.root;

/** The topmost box, when this key, input or paste is its: no command and no editor behind the box gets it. One aimed at
 *  the page behind is stopped here, and the focus comes back to the box; one inside the box, or at a toast over it, goes
 *  on to its control. Tab stays in the box. Undefined with no box open, and for a block's editor inside the box, which
 *  has its own commands. O(open layers). */
export function boxOwnsInput(event: Event): BoxLayer | undefined {
  const top = keyedBox(documentOf(event));
  if (!top) return;
  const { root, box } = top, target = isNodeValue(event.target) ? event.target as Element : null;
  const inside = containsEventTarget(root, target) || !!target?.closest?.(".toast-stack");
  if (inside && target?.closest?.(".block-editor, [data-block-editor]")) return;
  if (isKeyboardEventValue(event) && event.key === "Tab" && !imeOwnsKey(event)) {
    event.preventDefault();
    const stops = focusableElements(root).filter((el) => el.tabIndex >= 0 && !el.matches(":disabled"));
    const active = root.ownerDocument.activeElement as HTMLElement, back = event.shiftKey;
    let at = stops.indexOf(active);
    // A control that was disabled under the focus still says where Tab goes on from.
    if (at < 0 && active !== root && root.contains(active)) {
      const next = stops.findIndex((el) => active.compareDocumentPosition(el) & 4 /* FOLLOWING */);
      at = back ? (next < 0 ? stops.length : next) : (next < 0 ? stops.length : next) - 1;
    }
    stops.at(back ? (at < 0 ? -1 : at - 1) : (at + 1) % stops.length)?.focus();
  }
  if (inside) return box;
  if (!root.contains(root.ownerDocument.activeElement)) root.focus({ preventScroll: true });
  event.stopPropagation();
  event.preventDefault();
  return box;
}

/** Whether a connected modal or floating box owns selection keys in this document. O(open layers). */
export function modalOpenIn(doc: Document): boolean {
  for (const { key, layer, box } of layers.values()) {
    const root = (box ? box.keys : typeof key === "symbol") ? layer.root?.() : null;
    if (root?.isConnected && root.ownerDocument === doc) return true;
  }
  return false;
}

export function topTransientLayer(): TransientLayer | undefined {
  return topLayerEntry()?.layer;
}

function topLayerEntry(): Entry | undefined {
  // Normalize the live parent graph before ranking it.  A missing parent is a
  // root; every member of a detected cycle becomes a root, while descendants of
  // those members retain their edge.  The resulting graph is a forest.
  const byId = new Map<string, Entry>();
  for (const entry of layers.values()) byId.set(entry.layer.id, entry);
  const parent = new Map<Entry, Entry | undefined>();
  for (const entry of layers.values()) {
    const { parentId } = entry.layer, root = entry.layer.root?.();
    // A layer drawn inside a box is one of its steps; so is one drawn nowhere (a drag) that began while the box was open.
    const around = parentId || entry.box ? undefined
      : [...layers.values()].filter((it) => it.box && (root ? it.layer.root?.()?.contains(root) : it.token < entry.token)).at(-1);
    parent.set(entry, parentId ? byId.get(parentId) : around);
  }
  const visited = new Set<Entry>();
  for (const start of parent.keys()) {
    if (visited.has(start)) continue;
    const path: Entry[] = [];
    const position = new Map<Entry, number>();
    let current: Entry | undefined = start;
    while (current && !visited.has(current)) {
      const prior = position.get(current);
      if (prior != null) {
        for (const member of path.slice(prior)) parent.set(member, undefined);
        break;
      }
      position.set(current, path.length);
      path.push(current);
      current = parent.get(current);
    }
    for (const entry of path) visited.add(entry);
  }

  const children = new Map<Entry, Entry[]>();
  const roots: Entry[] = [];
  for (const [entry, owner] of parent) {
    if (!owner) roots.push(entry);
    else (children.get(owner) ?? children.set(owner, []).get(owner)!).push(entry);
  }
  const subtreeMax = new Map<Entry, number>();
  const maximumToken = (entry: Entry): number => {
    const cached = subtreeMax.get(entry);
    if (cached != null) return cached;
    let maximum = entry.token;
    for (const child of children.get(entry) ?? []) maximum = Math.max(maximum, maximumToken(child));
    subtreeMax.set(entry, maximum);
    return maximum;
  };
  const greatest = (entries: Entry[]) => entries.reduce((best, entry) => {
    const candidateToken = maximumToken(entry);
    const bestToken = maximumToken(best);
    return candidateToken > bestToken || (candidateToken === bestToken && entry.layer.id > best.layer.id) ? entry : best;
  });

  if (!roots.length) return undefined;
  const boxes = roots.filter(({ box }) => box);
  let entry = greatest(boxes.length ? boxes : roots);
  for (;;) {
    const directChildren = children.get(entry);
    if (!directChildren?.length) return entry;
    entry = greatest(directChildren);
  }
}

/** Test-only control for literal token-tie coverage of the public total order. */
export function setTransientLayerTokenForTest(id: string, token: number) {
  const layer = layers.get(id);
  if (!layer) return;
  layer.token = token;
  serial = Math.max(serial, token);
}

/** A false/stale top layer is removed but does not allow one physical gesture
 * to fall through and dismiss a lower layer. */
export function dismissTopTransient(reason: TransientDismissReason): boolean {
  const top = topLayerEntry();
  if (!top) return false;
  const handled = top.layer.dismiss(reason);
  if (!handled) removeEntry(top);
  else if (!top.box) queueMicrotask(() => restoreAfterTransientDismissal(top.layer));
  return true;
}

function isFocusCandidate(candidate: HTMLElement): boolean {
  if (!candidate.isConnected) return false;
  for (let element: HTMLElement | null = candidate; element; element = element.parentElement) {
    if (element.hidden || element.getAttribute("aria-hidden") === "true" || element.inert || element.hasAttribute("inert")) return false;
  }
  if (candidate.matches(":disabled") || candidate.hasAttribute("disabled")) return false;
  return candidate.matches('button, input, select, textarea, a[href], [tabindex], [contenteditable="true"]');
}

/** Attempt only candidates that can own focus, and never mistake an ignored
 * focus call for success. */
function tryFocus(candidate: HTMLElement | null | undefined): boolean {
  if (!candidate || !isFocusCandidate(candidate)) return false;
  try {
    candidate.focus();
  } catch {
    return false;
  }
  return documentOf(candidate).activeElement === candidate;
}

function tryFocusRoot(root: HTMLElement | null | undefined): boolean {
  if (!root?.isConnected) return false;
  for (const candidate of root.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href], [tabindex], [contenteditable="true"]')) {
    if (tryFocus(candidate)) return true;
  }
  return tryFocus(root);
}

/** Restore to the exact dismissed opener first, then the surviving semantic
 * owner, and finally the active drawer.  The registry deliberately stays
 * independent of ui.ts. */
function restoreAfterTransientDismissal(top: TransientLayer) {
  if (typeof document !== "undefined" && !tryFocus(top.trigger?.())) focusWhatIsOpen();
}

/** The focus goes to the topmost layer still open, or else into an open drawer. */
export function focusWhatIsOpen(): void {
  const newer = topTransientLayer();
  if (newer && tryFocus(newer.trigger?.())) return;
  if (newer && tryFocusRoot(newer.root?.())) return;
  const drawer = queryAllWindows<HTMLElement>("[data-active-drawer='left'] .left-sidebar, [data-active-drawer='right'] .right-sidebar");
  tryFocusRoot(drawer);
}

export function clearTransientLayersForTest() {
  layers.clear();
  serial = 0;
  bumpLayers();
}

/** Is an app-level overlay (a layer that does not belong to a pane, such as
 * the switcher, a context menu or a dialog) open? Pane-local popovers do not
 * count, and a box opened from another counts as that one. Reactive; O(layers). */
function appOverlayOpen(): boolean {
  layerVersion();
  for (const entry of layers.values()) {
    const root = entry.box?.place?.() ?? entry.layer.root?.();
    if (root?.isConnected && !root.closest("[data-pane-id], .floating-box")) return true;
  }
  return false;
}

/** OG-MULTIWINDOW P1: the Tine window that hosts the app-level overlays
 * (switcher, menus, dialogs, toasts). It follows the window the user is in,
 * but holds still while an overlay is open there, so an open dialog is never
 * torn out of the window it was opened in. Falls back to main when its window
 * closes. Reactive; O(layers) per change. */
export const overlayWindowId = createRoot(() => createMemo<string>((previous) => {
  const active = activeWindowId();
  const ids = windowIds();
  if (previous && previous !== active && ids.includes(previous) && appOverlayOpen()) return previous;
  return windowById(active) ? active : MAIN_WINDOW_ID;
}));
