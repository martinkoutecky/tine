import { createContext, onCleanup, onMount, useContext } from "solid-js";
import { documentOf, isElementNode } from "../windowRealm";
import { rootOutline } from "./fold";
import { blankOutlineSelection, clearSelection, type OutlineSelectionTarget } from "./selection";
import { movedPastOutlinePress, primaryPress } from "./press";

interface OutlineBoundary extends OutlineSelectionTarget {
  page?: string;
}
interface OutlineOwner {
  boundary?: OutlineBoundary;
  live?: OutlineSelectionTarget;
}
const zones = new WeakMap<Element, { owner: OutlineOwner; binding: boolean }>();
export const OutlineBlankOwner = createContext<OutlineOwner>();

/** Give each rendered outline its own identity, including while its roots are cold. O(1).
 * With `root`, the outline of one block (a zoom, a sidebar card), whose top block folds there only (`rootOutline`). */
export function createOutlineOwner(of: { surface: string; root: () => string }): OutlineOwner & ReturnType<typeof rootOutline>;
export function createOutlineOwner(boundary?: OutlineBoundary): OutlineOwner;
export function createOutlineOwner(of?: OutlineBoundary | { surface: string; root: () => string }): OutlineOwner {
  if (!of || !("root" in of)) return { boundary: of };
  const outline = rootOutline(of.root, of.surface);
  return { ...outline, boundary: { surface: of.surface, scope: outline.scope } };
}

function register(element: Element, owner: OutlineOwner, binding: boolean): void {
  const zone = { owner, binding };
  zones.set(element, zone);
  onCleanup(() => { if (zones.get(element) === zone) zones.delete(element); });
}

/** Register the outline's shell for its lifetime. Routed bindings also own
 * their pane's scroller and inner padding. Each registration and cleanup costs O(1). */
export function bindOutlineSelection(element: Element, owner: OutlineOwner, routed = false): void {
  register(element, owner, true);
  if (routed) onMount(() => {
    const inner = element.closest(".main-content-inner");
    if (!inner?.parentElement?.matches(".main-content")) return;
    register(inner.parentElement, owner, true);
    register(inner, owner, false);
  });
}

/** Register this element's blank layout for its render lifetime, in O(1).
 * Shared row renderers outside a blank outline have no owner to register. */
export function registerOutlineBlankZone(element: Element, owner = useContext(OutlineBlankOwner)): void {
  if (owner) register(element, owner, false);
}

/** Publish the live scope on its existing shell in O(1), for this binding's
 * lifetime. A cold or retired binding leaves the shell's ownership intact. */
export function bindLiveOutlineSelection(owner: OutlineOwner | undefined, boundary: OutlineSelectionTarget) {
  // Occurrence roots follow result order. Only navigation and selection may use it.
  boundary.scope.navOnly = true;
  if (owner) {
    owner.live = boundary;
    onCleanup(() => { if (owner.live === boundary) owner.live = undefined; });
  }
  return boundary.scope;
}

/** Resolve blank outline space at click in O(DOM depth). Row padding
 * and child indentation belong to the enclosing outline. Embedded outlines
 * are reached before the parent's text wrapper. A cold outline owns its hit
 * without loading its source. A stored hit reads the shell's current scope
 * and expires when the owner or its page leaves. */
function outlineSelectionAt(element: Element) {
  const owner = zones.get(element)?.owner;
  if (!owner) return;
  for (let at: Element | null = element; at; at = at.parentElement) {
    const zone = zones.get(at);
    if (zone?.owner !== owner) return;
    if (!zone.binding) continue;
    if (at.closest(".right-sidebar, .peek-popup:not(.comment-thread-popup)")) return;
    const registered = new WeakRef(zone);
    const page = owner.boundary?.page;
    const host = new WeakRef(at);
    return () => {
      const element = host.deref();
      const zone = registered.deref();
      if (element?.isConnected && zone && zones.get(element) === zone && zone.owner.boundary?.page === page) {
        return { host: element, outline: zone.owner.live ?? zone.owner.boundary };
      }
    };
  }
}

/** Qualify a blank click and retain its outline for the next Select All. */
export function createOutlinePresses(canArm: () => boolean) {
  const hits = new WeakMap<Document, NonNullable<ReturnType<typeof outlineSelectionAt>>>();
  const attach = (win: Window) => {
    const doc = win.document;
    const retire = () => {
      hits.delete(doc);
      if (blankOutlineSelection()) clearSelection();
    };
    let press: { id: number; at: EventTarget | null; up?: EventTarget | null; x: number; y: number; moved: boolean } | undefined;
    const cancel = () => { if (press) press.moved = true; };
    const listeners = new AbortController();
    const capture = { capture: true, signal: listeners.signal };
    win.addEventListener("pointerdown", e => {
      retire();
      press = { id: e.pointerId, at: e.target, x: e.clientX, y: e.clientY, moved: !primaryPress(e, false) };
    }, capture);
    win.addEventListener("pointermove", e => {
      if (press?.id === e.pointerId && !press.moved) press.moved = movedPastOutlinePress(e, press.x, press.y);
    }, { ...capture, passive: true });
    win.addEventListener("pointerup", e => {
      if (!press || press.id !== e.pointerId) return;
      press.moved ||= movedPastOutlinePress(e, press.x, press.y) || !primaryPress(e, false);
      // Capture can retarget pointerup. Resolve the physical release instead.
      const ownerDocument = documentOf(e);
      press.up = ownerDocument.elementFromPoint ? ownerDocument.elementFromPoint(e.clientX, e.clientY) : e.target;
    }, capture);
    for (const type of ["pointercancel", "dragstart"]) win.addEventListener(type, cancel, capture);
    for (const type of ["focusin", "focusout"]) win.addEventListener(type, retire, capture);
    win.addEventListener("wheel", retire, { ...capture, passive: true });
    win.addEventListener("click", e => {
      retire();
      const at = e.target, p = press;
      press = undefined;
      if (p && (p.moved || p.at !== at || p.up !== at)) return;
      if (!primaryPress(e, false) || !isElementNode(at) || !canArm()) return;
      const hit = outlineSelectionAt(at);
      if (hit) hits.set(doc, hit);
    }, capture);
    win.addEventListener("blur", retire, { signal: listeners.signal });
    return () => { listeners.abort(); retire(); };
  };
  return { attach, take(doc: Document, forSelectAll: boolean) {
    const hit = forSelectAll ? hits.get(doc) : undefined;
    hits.delete(doc);
    return hit;
  } };
}
