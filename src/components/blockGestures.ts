/** Pointer gestures on a rendered block, split out of Block.tsx: the bullet's
 * drag-to-reorder and the click-or-drag gesture on rendered content.
 *
 * - `renderedClickOffset(...)` maps a click on rendered content to the raw
 *   offset the editor should open at, or null when no trustworthy mapping exists.
 * - `beginDrag(id, e)` arms a bullet drag from a mousedown. Past a 4 px
 *   threshold it ends editing, tracks a drop indicator (`dropInd`) under the
 *   pointer and, on mouseup, moves the active selection (or just the block) with
 *   one `moveBlocksRelative` call. Alt-drop of one block inserts a durable ref.
 *   The move is refused when the graph changed
 *   during the drag (binding check) or when the target is inside a moved subtree.
 * - `beginEditGesture(...)` starts editing at the captured offset on mousedown
 *   (OG, GH #368); a drag inside the block selects editor text, and one that
 *   crosses into another block escalates to block selection. Callers need not
 *   know the listeners. */
import { createSignal } from "solid-js";
import { captureBinding, bindingCurrent } from "../binding";
import { blockExternalId, blockWritable, ensureBlockId, insertOutlineAfter, insertOutlineBefore, insertOutlineChildren, moveBlocksRelative, node as docNode, type OutlineScope } from "../document";
import { clearSelection, extendSelectionTo, hasSelection, selectionScope, selectBlock, topSelected } from "../actions";
import { msg } from "../i18n";
import { pushToast } from "../toasts";
import { editingId, endEdit, startEditing } from "../editorController";
import { dropSelection, setDragSelectionSuppressed } from "../dragSelectionGuard";
import { EDGE_ZONE_PX, PRESS_ZONE_PX, scrollHome, startEdgeAutoscroll, type EdgeAutoscroll } from "../edgeAutoscroll";
import { codeFences } from "../editor/fences";
import { codeBodyProjection } from "../editor/codeFence";
import { blockDropPosition, type BlockDropPosition } from "../editor/blockDrag";
import { isRtlContext } from "../render/textDirection";
import { textareaCaretPoints } from "../editor/caretRows";
import { BUILTIN_HIDE, splitProps } from "../editor/properties";
import { FOREIGN_SOURCE_ATTR, clickBeyondRenderedEnd, codeCardOffsetFromRange, editorOffsetFromRenderedRange } from "../render/spans";
import { documentOf, isElementTag } from "../windowRealm";
import { rowHostOf, rowPositionOf, type RowHost } from "./block/embedRowHost";
import { bodyScopeOf } from "../document";

// Pointer-based drag reorder (HTML5 DnD is unreliable in WebKitGTK).
const [dragId, setDragId] = createSignal<string | null>(null);
const [dropInd, setDropInd] = createSignal<{ id: string; position: BlockDropPosition } | null>(null);
let dragMoved = false;

/** True from the drag threshold until the tick after mouseup: the bullet's click
 *  handler reads it to tell a finished drag from a click. */
export function bulletDragMoved(): boolean {
  return dragMoved;
}

/** The block being dragged by its bullet, and the current drop indicator. */
export { dragId, dropInd };

export function beginDrag(id: string, e: MouseEvent) {
  const bodyScope = bodyScopeOf(id);
  if (bodyScope === undefined) return;
  const binding = captureBinding(), startX = e.clientX;
  const startY = e.clientY;
  // The drag's own window: listeners and hit tests follow the pointer's document.
  const doc = documentOf(e);
  let capturedIds: string[] | null = null;
  const home = scrollHome(e.target);
  // Edge autoscroll (GH #731): the pointer-driven drag gets no native DnD scroll.
  let autoscroll: EdgeAutoscroll | null = null;
  dragMoved = false;
  // The drop indicator under a hit point: the pointer's, or the one the
  // autoscroll reports after it scrolled the content under a still pointer.
  const track = (x: number, y: number) => {
    const el = (doc.elementFromPoint(x, y) as HTMLElement | null)?.closest(".ls-block") as HTMLElement | null;
    const tid = el?.dataset.blockId;
    if (tid && bodyScopeOf(tid) === bodyScope) {
      const main = el!.querySelector(".block-main")!.getBoundingClientRect();
      const position = blockDropPosition(x, y, el!.getBoundingClientRect(), main, isRtlContext(el!));
      // A whole-block embed's root row sits where its host does: a drop beside
      // it lands beside the host; a child drop joins the source's children.
      const host = position === "child" ? null : rowHostOf(el);
      setDropInd({ id: host?.id ?? tid, position });
    } else {
      setDropInd(null);
    }
  };
  const onMove = (ev: MouseEvent) => {
    if (!dragMoved && Math.hypot(ev.clientX - startX, ev.clientY - startY) < 4) return;
    if (!dragMoved) {
      dragMoved = true;
      // A bullet drag moves the active selection when there is one (GH #240).
      const selected = topSelected();
      capturedIds = selected.length ? [...selected] : [id];
      setDragId(id);
      endEdit("drag-start");
      // Moving a block is not a text gesture. WebKit otherwise runs its own
      // selection drag from the bullet and paints every block the pointer
      // crosses blue (GH #424, macOS; Chromium does not do this).
      setDragSelectionSuppressed(true, doc);
      autoscroll = startEdgeAutoscroll(doc, (x, y) => {
        dropSelection(doc);
        track(x, y);
      }, home);
    }
    // WebKit can re-anchor a selection mid-drag; the class alone is not enough.
    dropSelection(doc);
    // Past the window with no scroller to push on, keep the raw pointer: a drop
    // outside the window still cancels, as with OG's native drag.
    const hit = autoscroll?.update(ev.clientX, ev.clientY);
    if (hit?.edge) track(hit.x, hit.y);
    else track(ev.clientX, ev.clientY);
  };
  const onUp = (ev: MouseEvent) => {
    doc.removeEventListener("mousemove", onMove);
    doc.removeEventListener("mouseup", onUp);
    autoscroll?.stop();
    setDragSelectionSuppressed(false);
    const ind = dropInd();
    if (bindingCurrent(binding) && dragMoved && ind && docNode(ind.id)) {
      // One transaction: normalizes nested captures, refuses a drop into a
      // moved subtree, and persists a cross-page move as one save group.
      const ids = capturedIds ?? [id];
      // OG 0.10.9 handler/dnd.cljs move-blocks: Alt at drop time references a
      // single block; a multiple-block selection still moves together.
      if (ev.altKey && ids.length === 1) {
        void referenceDrop(ids[0], ind.id, ind.position);
      } else {
        void moveBlocksRelative(ids, ind.id, ind.position);
      }
    }
    setDragId(null);
    setDropInd(null);
    setTimeout(() => (dragMoved = false), 0);
  };
  doc.addEventListener("mousemove", onMove);
  doc.addEventListener("mouseup", onUp);
}

/** Publish the source ID through the guarded save path before inserting a ref.
 * A failed save or a changed graph/owner during that barrier inserts nothing. */
async function referenceDrop(sourceId: string, targetId: string, position: BlockDropPosition) {
  const binding = captureBinding();
  const source = docNode(sourceId), target = docNode(targetId);
  if (!source || !target || !blockWritable(sourceId) || !blockWritable(targetId)) return;
  const sourcePage = source.page, targetPage = target.page;
  try {
    const uuid = await ensureBlockId(sourceId);
    if (!bindingCurrent(binding) || docNode(sourceId) !== source || docNode(targetId) !== target
      || source.page !== sourcePage || target.page !== targetPage) return;
    if (!uuid || blockExternalId(sourceId) !== uuid) {
      pushToast(msg("editor-block-could-not-save-the-block-reference-resolve-the-page-save-and-try-again"), "error");
      return;
    }
    const outline = [{ raw: `((${uuid}))`, children: [] }];
    if (position === "child") insertOutlineChildren(targetId, outline);
    else if (position === "before") insertOutlineBefore(targetId, outline);
    else insertOutlineAfter(targetId, outline);
  } catch (error) {
    if (bindingCurrent(binding)) pushToast(msg("editor-block-could-not-save-the-block-reference", { detail: String(error) }), "error");
  }
}

// --- Click / drag gesture on rendered block content -------------------------
//
// OG enters edit mode from block-content-on-mouse-down (GH #368), not from
// mouseup: a held click must show the caret immediately instead of making the
// app feel one click behind. The caret offset is captured at MOUSEDOWN (before
// the previously-edited block's blur reflows the layout), and editing starts at
// once. The document-level drag escalation stays: a drag inside the block
// selects raw text in the editor, and the moment the pointer enters a different
// block the gesture escalates to Tine's block selection (deterministic: purely
// "did the pointer enter a different block", never timing).
export const DRAG_THRESHOLD_PX = 4;

interface EditGesture {
  blockId: string;
  offset: number;
  owner: string | null;
  startX: number;
  startY: number;
  escalated: boolean;
  /** Caret stops of the mounted textarea, measured lazily on the first in-block
   *  drag move (undefined = not yet measured, null = no layout available). */
  caretPoints: Array<{ x: number; y: number }> | null | undefined;
}

function rowAtPoint(doc: Document, x: number, y: number): Element | null {
  return doc.elementFromPoint(x, y)?.closest?.(".ls-block") ?? null;
}

export function beginEditGesture(
  e: MouseEvent,
  blockId: string,
  offset: number,
  owner: string | null,
  outlineScope: OutlineScope | null,
): void {
  // A selection over a whole-block embed's root row selects its host, and never
  // extends from there into the source rows inside it (D-20261030-EMB).
  const startRow = (e.target as Element | null)?.closest?.(".ls-block");
  const startHost = rowHostOf(startRow);
  const anchor: RowHost = startHost ?? rowPositionOf(startRow) ?? { id: blockId, scope: outlineScope };
  if (e.shiftKey) {
    const editing = editingId();
    if (!editing && !hasSelection()) return;
    // OG block.cljs block-content-on-mouse-down: suppress native text
    // selection, leave editing and highlight the complete block range (#924).
    e.preventDefault();
    dropSelection(e);
    if (editing) {
      // The editing row's own outline (an embed's rows sit in the embed's scope),
      // so a click outside that outline cannot extend across it.
      const row = documentOf(e).activeElement?.closest(".ls-block");
      const from: RowHost = rowPositionOf(row) ?? { id: editing, scope: outlineScope };
      selectBlock(from.id, from.scope, from.surface);
    }
    // Never across an outline boundary: an unscoped selection must not run into an
    // embed's rows (it would take the source parent with it), nor out of one.
    if (selectionScope() !== anchor.scope) return;
    extendSelectionTo(anchor.id, anchor.scope);
    return;
  }
  const home = scrollHome(e.target); // before the press re-renders its target
  clearSelection(); // a plain gesture replaces any active block selection (shift-click returns before this)
  const g: EditGesture = {
    blockId,
    offset,
    owner,
    startX: e.clientX,
    startY: e.clientY,
    escalated: false,
    caretPoints: undefined,
  };
  // The old rendered target is replaced synchronously. Prevent its native
  // focus default from blurring the newly mounted textarea back out, then enter
  // edit before mouseup exactly like OG's mousedown path.
  e.preventDefault();
  startEditing(g.blockId, g.offset, g.owner);
  // The gesture's own window: listeners and hit tests follow the pointer's document.
  const doc = documentOf(e);
  // Edge autoscroll (GH #731): this press was preventDefault-ed, so there is no
  // native selection to scroll the page. `step` runs at the pointer's hit
  // point, or at the one the autoscroll reports after it scrolled the content
  // under a still pointer.
  let autoscroll: EdgeAutoscroll | null = null;
  const step = (px: number, py: number) => {
    const row = rowAtPoint(doc, px, py);
    const over = row?.getAttribute("data-block-id") ?? null;
    const overSelection = startHost && row !== startRow && startRow?.contains(row) ? null : rowHostOf(row)?.id ?? over;
    if (g.escalated) {
      if (overSelection) extendSelectionTo(overSelection, anchor.scope);
      return;
    }
    if (over === g.blockId) {
      const active = doc.activeElement;
      if (isElementTag(active, "textarea") && active.classList.contains("block-editor")) {
        if (g.caretPoints === undefined) {
          // Edit entry maps raw source offsets into the actual textarea (code
          // wrappers, for example, are hidden). Continue from that native
          // anchor rather than mixing raw-block and editor coordinates.
          g.offset = active.selectionStart;
          g.caretPoints = textareaCaretPoints(active);
        }
        const points = g.caretPoints;
        if (points?.length) {
          const rect = active.getBoundingClientRect();
          const x = px - rect.left + active.scrollLeft;
          const y = py - rect.top + active.scrollTop;
          const lineHeight = parseFloat(getComputedStyle(active).lineHeight) || 26;
          let best = 0;
          let bestScore = Infinity;
          for (let i = 0; i < points.length; i++) {
            // Prefer the correct visual row overwhelmingly, then the nearest
            // horizontal caret stop on that row.
            const score = Math.abs(points[i].y + lineHeight / 2 - y) * 10_000 + Math.abs(points[i].x - x);
            if (score < bestScore) {
              best = i;
              bestScore = score;
            }
          }
          active.setSelectionRange(
            Math.min(g.offset, best),
            Math.max(g.offset, best),
            best < g.offset ? "backward" : "forward",
          );
        }
      }
      return;
    }
    if (over && over !== g.blockId && overSelection) {
      // Crossed into another block: escalate to block selection for the rest of
      // the gesture (never de-escalate — flipping modes mid-drag is jarring).
      g.escalated = true;
      endEdit("select-block");
      doc.getSelection()?.removeAllRanges();
      selectBlock(anchor.id, anchor.scope, anchor.surface);
      extendSelectionTo(overSelection!, anchor.scope);
    }
  };
  const onMove = (ev: MouseEvent) => {
    const moved =
      Math.abs(ev.clientX - g.startX) > DRAG_THRESHOLD_PX || Math.abs(ev.clientY - g.startY) > DRAG_THRESHOLD_PX;
    if (!moved) return;
    autoscroll ??= startEdgeAutoscroll(doc, step, home);
    // A press that may still be a click or an in-block selection only scrolls
    // when pushed against the edge; once it is a block selection, the full zone.
    const hit = autoscroll.update(ev.clientX, ev.clientY, undefined, g.escalated ? EDGE_ZONE_PX : PRESS_ZONE_PX);
    step(hit.x, hit.y);
  };
  const onUp = (ev: MouseEvent) => {
    doc.removeEventListener("mousemove", onMove, true);
    doc.removeEventListener("mouseup", onUp, true);
    autoscroll?.stop();
    if (g.escalated) return; // block selection stands
  };
  doc.addEventListener("mousemove", onMove, true);
  doc.addEventListener("mouseup", onUp, true);
}

/** The code card (`pre.code-block`) in `contentRef` holding `node`, or null, and whether the block renders it from
 *  its own source. A card an embed, a query's results, a block reference's target or a macro's expansion draws
 *  inside the block (under a {@link FOREIGN_SOURCE_ATTR} element) is another source's, never one of this block's
 *  fences. O(depth of `node`). */
function codeCardOf(contentRef: Element, node: Node): { card: Element; own: boolean } | null {
  const el = node.nodeType === Node.ELEMENT_NODE ? node as Element : node.parentElement;
  const card = el?.closest("pre.code-block");
  if (!card || !contentRef.contains(card)) return null;
  for (let up = card.parentElement; up && up !== contentRef; up = up.parentElement) {
    if (up.hasAttribute(FOREIGN_SOURCE_ATTR)) return { card, own: false };
  }
  return { card, own: true };
}

/** The ordinal of `card` among the block's own code cards, in document order. Foreign subtrees and card interiors
 *  are skipped whole, so the cost is the host's own elements before `card`, whatever the foreign sources draw. */
function ownCodeCardIndex(contentRef: Element, card: Element): number {
  let index = 0;
  const walk = (parent: Element): boolean => {
    for (let c = parent.firstElementChild; c; c = c.nextElementSibling) {
      if (c === card) return true;
      if (c.hasAttribute(FOREIGN_SOURCE_ATTR)) continue;
      if (c.tagName === "PRE" && c.classList.contains("code-block")) { index++; continue; }
      if (walk(c)) return true;
    }
    return false;
  };
  walk(contentRef);
  return index;
}

/** The block's own code card holding `target`, with its parser-owned fence: the card's body start in visible
 *  source, and `offset(point)`, a point in the card as a body click maps it (the body's end when the point cannot
 *  be mapped). The card chooses body mode even then. null when `target` is in none of the block's own cards, or
 *  the card has no parser-owned body (GH #489/#510).
 *  Cost: O(visible text) + O(the block's own elements before the card); foreign subtrees are never walked. */
export function codeCardBodyAt(
  contentRef: Element,
  visible: string,
  fmt: "md" | "org",
  target: Node,
): { card: Element; bodyStart: number; offset: (point: Pick<Range, "startContainer" | "startOffset"> | null) => number } | null {
  const hit = codeCardOf(contentRef, target);
  if (!hit?.own) return null;
  const card = hit.card;
  const fence = codeFences(visible, fmt).filter(f => f.lang !== "calc")[ownCodeCardIndex(contentRef, card)];
  const projection = fence && codeBodyProjection(visible, fmt, fence.openEnd);
  if (!projection) return null;
  const length = projection.body.length;
  return {
    card,
    bodyStart: projection.open.length,
    offset: point => Math.min((point && codeCardOffsetFromRange(card, point)) ?? length, length),
  };
}

/** Click on rendered block content -> raw caret offset for the editor, placing
 *  the caret WHERE you clicked when lsdoc span data can map the rendered leaf
 *  back through source bytes and hidden props. Anything without trustworthy
 *  span data (chips, macro hosts, parser fallback) returns null and the caller
 *  keeps the old end-of-block behaviour. */
export function renderedClickOffset(contentRef: HTMLElement, raw: string, fmt: "md" | "org", e: MouseEvent): number | null {
  const d = document as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null };
  // GH #489/#510: highlight.js has no inline spans. Find the clicked card's
  // parser-owned fence, then map its rendered body to visible-raw coordinates.
  const visible = splitProps(raw, BUILTIN_HIDE, fmt).visible;
  const range = d.caretRangeFromPoint?.(e.clientX, e.clientY);
  const card = codeCardBodyAt(contentRef, visible, fmt, e.target as Node);
  if (card) return card.bodyStart + card.offset(range ?? null);
  // Another source's code card names none of this block's text: the click opens the block at its end, in source.
  if (codeCardOf(contentRef, e.target as Node)?.own === false) return visible.length;
  // An outside edge can resolve to a nearby code glyph; it still chooses source.
  if (range && codeCardOf(contentRef, range.startContainer)?.card.querySelector(":scope > code")?.contains(range.startContainer)) return visible.length;
  // GH #465: a click in the empty run-out past the last glyph means "the end",
  // whatever the block ends with. Asked before the span map, because a trailing
  // construct with an invisible closing delimiter (`*italic*`) maps that click
  // to a legitimate-looking interior offset just before the delimiter.
  if (clickBeyondRenderedEnd(contentRef, e.clientX, e.clientY)) return splitProps(raw, BUILTIN_HIDE, fmt).visible.length;
  if (!range) return null;
  return editorOffsetFromRenderedRange(contentRef, range, raw, BUILTIN_HIDE, fmt);
}
