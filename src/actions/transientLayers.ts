/** One dismissal stack for transient UI.  Registration order, rather than DOM
 * listener order, is the authority for Escape and Android Back.
 *
 * "The user pressed outside" is a different question from Escape/Back, and
 * `dismissOnOutsidePointer` below is its one producer for the whole app
 * (GH #472, master 8198daf34). */
import { createEffect, createMemo, createRoot, createSignal, onCleanup } from "solid-js";
import { MAIN_WINDOW_ID, activeWindowId, documentOf, onEachWindow, queryAllWindows, windowById, windowIds } from "../windowRealm";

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
type Entry = { key: LayerKey; layer: TransientLayer; token: number };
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

export function registerModalLayer(layer: TransientLayer & Required<Pick<TransientLayer, "root">>): () => void {
  return registerLayer(layer, Symbol());
}

function removeEntry(entry: Entry) {
  if (layers.get(entry.key) !== entry) return;
  layers.delete(entry.key);
  bumpLayers();
}

function registerLayer(layer: TransientLayer, key: LayerKey): () => void {
  const entry: Entry = { key, layer: { ...layer }, token: ++serial };
  layers.delete(key);
  layers.set(key, entry);
  bumpLayers();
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

/** Whether a connected modal owns selection keys in this document. O(open layers). */
export function modalOpenIn(doc: Document): boolean {
  for (const { key, layer } of layers.values()) {
    const root = typeof key === "symbol" ? layer.root?.() : null;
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
    const { parentId } = entry.layer;
    parent.set(entry, parentId ? byId.get(parentId) : undefined);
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
  let entry = greatest(roots);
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
  if (handled) queueMicrotask(() => restoreAfterTransientDismissal(top.layer));
  else removeEntry(top);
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
  if (typeof document === "undefined") return;
  if (tryFocus(top.trigger?.())) return;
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

/** Is an app-level overlay (a layer whose root is not inside a pane, such as
 * the switcher, a context menu or a dialog) open? Pane-local popovers do not
 * count. Reactive; O(layers). */
function appOverlayOpen(): boolean {
  layerVersion();
  for (const entry of layers.values()) {
    const root = entry.layer.root?.();
    if (root?.isConnected && !root.closest("[data-pane-id]")) return true;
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

/** Close a popover when a pointer goes down outside it.
 *
 * The registry above answers Escape and Android Back.  "The user pressed
 * somewhere else" is a SEPARATE question, and this is its one producer — call
 * it, never hand-roll another capture listener.  GH #472 is what the hand-rolled
 * version costs: a popover that forgot it stayed open while the user clicked
 * away, while the one beside it closed.
 *
 * `inside` lists what does NOT count as outside.  It must include the trigger as
 * well as the popover root: a press on the trigger of an open popover has to
 * reach the trigger's own toggle, rather than being closed here and immediately
 * reopened by the click that follows.  It is read per event, so a portalled root
 * looked up by id is fine.
 *
 * Both `pointerdown` and `mousedown` are observed in the CAPTURE phase: touch
 * and pen deliver the first, synthesized and compatibility paths sometimes only
 * the second, and these popovers sit inside surfaces that stop propagation.
 * Dismissing twice is harmless — the effect tears its listeners down as soon as
 * `open` goes false. */
export function dismissOnOutsidePointer(options: {
  open: () => boolean;
  inside: () => (HTMLElement | null | undefined)[];
  dismiss: () => void;
}): void {
  createEffect(() => {
    if (!options.open()) return;
    if (typeof document === "undefined") return;
    const onDown = (event: Event) => {
      const target = event.target;
      for (const element of options.inside()) {
        if (element && containsEventTarget(element, target)) return;
      }
      options.dismiss();
    };
    // A press in ANY Tine window is outside a popover unless it hit `inside`,
    // so clicking into another workspace window closes it too.
    onCleanup(onEachWindow((win) => {
      const doc = win.document;
      if (typeof doc?.addEventListener !== "function") return;
      for (const type of ["pointerdown", "mousedown"] as const) doc.addEventListener(type, onDown, true);
      return () => { for (const type of ["pointerdown", "mousedown"] as const) doc.removeEventListener(type, onDown, true); };
    }));
  });
}
