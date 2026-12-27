/** Pointer gestures on a rendered block, split out of Block.tsx: the bullet's
 * drag-to-reorder and the click-or-drag gesture on rendered content.
 *
 * - `beginDrag(id, e)` arms a bullet drag from a mousedown. Past a 4 px
 *   threshold it ends editing, tracks a drop indicator (`dropInd`) under the
 *   pointer and, on mouseup, moves the active selection (or just the block) with
 *   one `moveBlocksRelative` call. Alt-drop of one block inserts a durable ref.
 *   The move is refused when the graph changed
 *   during the drag (binding check), when another program changed a block it
 *   takes since that was chosen, or when the target is inside a moved subtree.
 * - `beginEditGesture(...)` starts editing at the captured offset on mousedown
 *   (OG, GH #368) and hands the press to the editor it opens. */
import { createSignal } from "solid-js";
import { captureBinding, bindingCurrent } from "../binding";
import { blockExternalId, blockWritable, ensureBlockId, insertOutlineAfter, insertOutlineBefore, insertOutlineChildren, moveBlocksRelative, node as docNode, bodyScopeOf, editingId, endEdit, keepTitleOpen, startEditing } from "../document";
import { canExtendSelection, clearSelection, extendSelectionTo, dragTargets, selectionScope } from "./selection";
import { dropSelection, setDragSelectionSuppressed } from "./dragSelectionGuard";
import { scrollHome, startEdgeAutoscroll, type EdgeAutoscroll } from "./edgeAutoscroll";
import { msg } from "../i18n";
import { pushToast } from "../toasts";
import { blockDropPosition, type BlockDropPosition } from "./blockDropPosition";
import { isRtlContext } from "../base/dom";
import { documentOf } from "../windowRealm";
import { movedPastOutlinePress } from "./press";
import { rowHostOf, rowPositionOf, selectAtPosition } from "./embedRowHost";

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
  let taken: ReturnType<typeof dragTargets> | undefined;
  let dropped = () => {};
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
      taken = dragTargets(id);
      setDragId(id);
      endEdit("drag-start");
      dropped = keepTitleOpen(() => true);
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
    dropped();
    const ind = dropInd();
    const ids = bindingCurrent(binding) && dragMoved && ind && docNode(ind.id) ? taken!() : null;
    if (ids) {
      // One transaction: normalizes nested captures, refuses a drop into a
      // moved subtree, and persists a cross-page move as one save group.
      // OG 0.10.9 handler/dnd.cljs move-blocks: Alt at drop time references a
      // single block; a multiple-block selection still moves together.
      if (ev.altKey && ids.length === 1) {
        void referenceDrop(ids[0], ind!.id, ind!.position);
      } else {
        void moveBlocksRelative(ids, ind!.id, ind!.position);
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
    if (!bindingCurrent(binding)) return;
    if (docNode(sourceId) !== source || docNode(targetId) !== target
      || source.page !== sourcePage || target.page !== targetPage || !uuid || blockExternalId(sourceId) !== uuid) {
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

/** A row held in place where the page could not scroll: `by` pixels further down by a margin, or further up by room to
 *  scroll at the end of `home`, so it never covers the row above. It stays through all clicks of a double or triple
 *  click and goes with the next press elsewhere or the next key. */
let heldRow: { release(): void } | undefined;
function holdRow(row: HTMLElement, home: HTMLElement | null, by: number) {
  const doc = row.ownerDocument;
  const next = (e: MouseEvent) => {
    if (e.detail < 2 && !row.contains(e.target as Node)) doc.addEventListener("mouseup", held.release, { once: true, capture: true });
  };
  const key = (e: KeyboardEvent) => { if (!["Shift", "Control", "Alt", "Meta"].includes(e.key)) held.release(); };
  // Room after the last thing in `home`, not padding of `home` itself: a new WebKit leaves that out of what a flex
  // column scrolls, and the page's scroller is one.
  const end = home?.lastElementChild as HTMLElement | null | undefined;
  const held = { release() {
    row.style.marginTop = "";
    if (home) home.style.scrollbarWidth = "";
    if (end) end.style.marginBottom = "";
    doc.removeEventListener("mousedown", next, true);
    doc.removeEventListener("keydown", key, true);
    doc.removeEventListener("mouseup", held.release, true);
    if (heldRow === held) heldRow = undefined;
  } };
  if (by > 0) row.style.marginTop = `${by}px`;
  else if (home && end) {
    // A scroll bar that comes with the room would take width from the text.
    if (home.scrollHeight <= home.clientHeight) home.style.scrollbarWidth = "none";
    const room = home.clientHeight - by;
    end.style.marginBottom = `${room}px`;
    home.scrollTop -= by;
    end.style.marginBottom = `${room - (home.scrollHeight - home.clientHeight - home.scrollTop)}px`;
  }
  doc.addEventListener("mousedown", next, true);
  doc.addEventListener("keydown", key, true);
  heldRow = held;
}

// --- Click / drag gesture on rendered block content -------------------------
//
// OG enters edit mode from block-content-on-mouse-down (GH #368), not from
// mouseup: a held click must show the caret immediately instead of making the
// app feel one click behind. The press opens the editor and is the editor's own
// from then on: it reads both ends of a drag and shows the markup on release.
// A drag into another block is blockDrag.ts's, for every editor.
export function beginEditGesture(
  e: MouseEvent,
  blockId: string,
  /** Null for a press that names no character: the editor opens at the end. `top`: where that character is drawn. */
  place: { at: number; side: 1 | -1; top?: number } | null,
  owner: string | null,
  /** False for a press on a block another component draws whole (a query, an embed): it opens as source at once. */
  namesText: boolean,
): void {
  // A selection over a whole-block embed's root row selects its host, and never
  // extends from there into the source rows inside it (D-20261030-EMB).
  const startRow = (e.target as Element | null)?.closest?.(".ls-block");
  const anchor = rowPositionOf(startRow);
  if (e.shiftKey) {
    const editing = editingId();
    if (!editing && !canExtendSelection()) return;
    // OG block.cljs block-content-on-mouse-down: suppress native text
    // selection, leave editing and highlight the complete block range (#924).
    e.preventDefault();
    dropSelection(e);
    if (editing) {
      // The editing row's own outline (an embed's rows sit in the embed's scope),
      // so a click outside that outline cannot extend across it.
      const from = rowPositionOf(documentOf(e).activeElement?.closest(".ls-block"));
      if (!from) return;
      selectAtPosition(from);
    }
    // Never across an outline boundary: an unscoped selection must not run into an
    // embed's rows (it would take the source parent with it), nor out of one.
    if (!anchor || selectionScope() !== anchor.scope) return;
    extendSelectionTo(anchor.id, anchor.scope);
    return;
  }
  // Measured before the press draws anything again.
  const doc = documentOf(e), home = scrollHome(e.target), row = startRow as HTMLElement | null, rowTop = row?.getBoundingClientRect().top ?? 0;
  let across = 0;
  for (let el = e.target as Element | null; el && el !== row && !across; el = el.parentElement) across = el.scrollLeft;
  clearSelection(); // a plain gesture replaces any active block selection (shift-click returns before this)
  // The old rendered target is replaced synchronously. Prevent its native
  // focus default from blurring the newly mounted textarea back out, then enter
  // edit before mouseup exactly like OG's mousedown path.
  e.preventDefault();
  /** The editor this press closes may leave a shorter or taller block above, and this one shows blank lines and
   *  properties where the view does not. The text under the pointer stays there: `top` says where its top has gone. */
  const settle = (top?: () => number | undefined) => {
    heldRow?.release();
    if (!row) return;
    const now = top?.();
    const at = () => row.getBoundingClientRect().top, goal = at() + (now !== undefined && place?.top !== undefined ? place.top - now : rowTop - at());
    if (home) home.scrollTop += at() - goal;
    if (Math.abs(at() - goal) < 1) return; // else there is nothing left to scroll
    holdRow(row, home ?? row.closest<HTMLElement>(".main-content, .right-sidebar"), goal - at());
  };
  let over = false; // the editor itself may load after the release
  doc.addEventListener("mouseup", () => { over = true; }, { once: true, capture: true });
  startEditing(blockId, namesText ? { press: e, offset: place?.at ?? null, side: place?.side ?? -1, settle, over: () => over, across, moved: to => movedPastOutlinePress(to, e.clientX, e.clientY) } : place?.at ?? null, owner);
}
