import { BLOCK_SURFACE_ATTR } from "../render/blockSurface";
import { isHTMLElementNode } from "../windowRealm";
// Controls keep their own gesture. Entering edit first can remove them before click.
const CONTROLS = [
  "a, button, input, textarea, select",
  "video, audio, iframe, details, summary",
  '[data-block-editor="cm6"], .block-ref, .block-controls, .embed-block, .ref-block',
  // An inert opening-text checkbox is part of the text.
  '.block-checkbox:not([aria-disabled="true"])',
  ".block-marker, .cloze, .clock-badge, .date-chip:not([data-sheet-display-only]), .hl-prefix",
  ".inline-image-wrap, .media-embed-wrap, .embed-iframe-wrap",
  ".query-collapse, .query-title-editable, .query-page, .query-crumb, .qt-page, .query-table th",
].join(", ");
const SHEET_CONTROLS = `${CONTROLS}, [contenteditable='true']`;

function controlInHost(e: MouseEvent, selector: string): boolean {
  const control = (e.target as Element | null)?.closest?.(selector);
  return !!control && (e.currentTarget as Element).contains(control);
}

// A native scrollbar's hit target is its scroll container, not an interactive
// DOM child, so a press on a code block's horizontal scrollbar would otherwise
// arm edit entry and unmount the node whose scrollbar the browser is dragging.
// Geometry is in the element's own unscaled offset units so a zoomed page (CSS
// transform / browser zoom) still hits the gutter, not the text above it.
function pressIsOnHorizontalScrollbar(node: HTMLElement, e: MouseEvent): boolean {
  if (node.scrollWidth <= node.clientWidth) return false;
  if (!node.offsetWidth || !node.offsetHeight) return false;
  const rect = node.getBoundingClientRect();
  if (!rect.width || !rect.height) return false;
  const x = ((e.clientX - rect.left) * node.offsetWidth) / rect.width;
  const y = ((e.clientY - rect.top) * node.offsetHeight) / rect.height;
  const style = getComputedStyle(node);
  const right = node.offsetWidth - (parseFloat(style.borderRightWidth) || 0);
  const bottom = node.offsetHeight - (parseFloat(style.borderBottomWidth) || 0);
  return y >= node.clientTop + node.clientHeight && y < bottom && x >= node.clientLeft && x < right;
}

export function primaryPress(e: MouseEvent, allowShift = true): boolean {
  return e.button === 0 && !e.ctrlKey && !e.metaKey && !e.altKey && (allowShift || !e.shiftKey);
}

/** A blank click and outline edit use the same drag threshold on each axis. */
export function movedPastOutlinePress(e: MouseEvent, x: number, y: number): boolean {
  return Math.abs(e.clientX - x) > 4 || Math.abs(e.clientY - y) > 4;
}

/** Take a text press for editing or yield to the control at that point. */
export function takeTextPress(e: MouseEvent,
  surface: "outline" | "row-padding" | "mixed-code" | "opening" | "cell" | "nested-cell" | "grid" = "outline"): boolean {
  if (surface === "mixed-code" ? e.button !== 0 : surface !== "opening" && !primaryPress(e, surface !== "nested-cell")) return false;
  const target = e.target as Element | null;
  const host = e.currentTarget as Element;
  // A press that is not in this host's DOM at all still arrives here when a
  // surface was floated through a bare `<Portal>` (Solid walks `_$host`, the
  // LOGICAL parent): the query sheet is exactly that. It landed on the floating
  // surface, never on this block's text, and entering the editor would unmount
  // the surface before its own click could run (GH #619). `FloatingPortal`
  // severs that chain; this is the second line, ported from master 2617ff194.
  if (target && !host.contains(target)) return false;
  const sheet = surface === "grid" || surface === "cell" || surface === "nested-cell";
  if (sheet ? sheetControlAt(e) : controlInHost(e, CONTROLS)) return false;
  for (let node = target; node; node = node.parentElement) {
    if (isHTMLElementNode(node) && pressIsOnHorizontalScrollbar(node, e)) return false;
    if (node === host) break;
  }
  const outline = surface === "outline" || surface === "row-padding";
  const results = outline && !e.shiftKey && target?.closest?.(`[${BLOCK_SURFACE_ATTR}]`);
  const inResults = !!results && host.contains(results);
  const takesDefault = inResults || surface === "cell" || surface === "nested-cell" || surface === "mixed-code";
  if (takesDefault) e.preventDefault();
  if (takesDefault || surface === "outline") e.stopPropagation();
  return !inResults;
}

/** Whether a control inside the receiving sheet surface owns the gesture. */
export function sheetControlAt(e: MouseEvent): boolean {
  return controlInHost(e, SHEET_CONTROLS);
}

/** Sidebar form controls keep their press instead of reordering their row. */
export function sidebarControlAt(target: EventTarget | null, rightSidebar = false): boolean {
  return !!(target as Element | null)?.closest?.(rightSidebar
    ? "a, button, input, textarea, [contenteditable='true']"
    : "a, button, input, [contenteditable='true']");
}

/** A nested cell bullet holds its press for zoom. A primary outline bullet press can drag. */
export function takeBulletPress(e: MouseEvent, surface: "cell" | "outline" = "cell"): boolean {
  if (surface === "outline") return e.button === 0;
  e.preventDefault();
  e.stopPropagation();
  return false;
}

/** Source reveal owns the preview's primary press before a nested gesture can start. */
export function takePreviewPress(e: MouseEvent): boolean {
  if ((e.target as Element | null)?.closest?.("button.code-language")) return false;
  if (e.type !== "click" && e.button !== 0) return false;
  e.stopPropagation();
  if (e.type === "pointerdown" && (e as PointerEvent).pointerType === "mouse") return false;
  e.preventDefault();
  return e.type !== "click";
}
