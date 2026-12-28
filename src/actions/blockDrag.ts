// Mouse-drag block selection, matching OG Logseq: a drag that starts inside a
// block selects text *within* that block normally, but the moment it crosses
// into another block it switches to whole-block (multi-block) selection. The
// block-selection state + ops (copy/cut/delete/indent/move) already exist in the
// store and are keyboard-wired; this only adds the pointer entry point.

import { extendSelectionTo } from "./selection";
import { scrollHome, startEdgeAutoscroll, viewportPoint, type EdgeAutoscroll } from "./edgeAutoscroll";
import { documentOf, onEachWindow } from "../windowRealm";
import { rowHostOf, rowPosition, rowPositionOf, selectAtPosition } from "./embedRowHost";

// Interactive chrome whose drags mean something else (bullet = reorder handle,
// links/buttons/chips = clicks). A text-selection drag must not start on these.
const CHROME = ".bullet-container, .comment-handle, .block-controls, .collapse-toggle, a, button, .date-chip";
const SHEET_INTERNAL =
  ".block-sheet-container, .sheet-grid, .sheet-table, .sheet-board, .sheet-cell, .sheet-board-card";

/** The row of `el`. What an open editor draws of another block belongs to the editor's own row. */
const rowOf = (el: Element | null) => (el?.closest('[data-block-editor="cm6"]') ?? el)?.closest("[data-block-id]") ?? null;

function blockRowAt(doc: Document, x: number, y: number, paneId: string | null): Element | null {
  const el = doc.elementFromPoint(x, y);
  if (paneId) {
    const overPane = el?.closest("[data-pane-id]")?.getAttribute("data-pane-id") ?? null;
    if (overPane !== paneId) return null;
  }
  return rowOf(el);
}

let armed = false; // a potential drag started inside a block's content
let converting = false; // crossed a boundary → now in block-selection mode

/** The editor's press ended before the button came up: something was typed or changed. The text may have moved under a
 *  pointer that has not, so what is under it now says nothing. A drag that selects blocks already goes on. */
export function endTextDrag(): void { if (!converting) armed = false; }

function installBlockSelectionDrag(): void {
  let startId: string | null = null;
  let startRow: Element | null = null;
  let startPaneId: string | null = null;
  let startHome: HTMLElement | null = null;
  // Edge autoscroll (GH #731): only once converted. Until then the drag is a
  // native text selection and the browser scrolls it itself.
  let autoscroll: EdgeAutoscroll | null = null;
  const stopAutoscroll = () => {
    autoscroll?.stop();
    autoscroll = null;
  };

  const onMouseDown = (e: MouseEvent) => {
    armed = false;
    stopAutoscroll();
    converting = false;
    startId = null;
    startRow = null;
    startPaneId = null;
    if (e.button !== 0) return;
    const target = e.target as Element | null;
    if (!target || target.closest(CHROME)) return;
    if (target.closest(SHEET_INTERNAL)) return;
    const block = rowOf(target);
    if (!block) return; // not in the outline (sidebar, title, dialogs, …)
    startHome = scrollHome(target);
    startRow = block;
    startId = block.getAttribute("data-block-id");
    startPaneId = block.closest("[data-pane-id]")?.getAttribute("data-pane-id") ?? null;
    armed = !!startId;
  };

  // One step of the gesture at a hit point: the pointer's, or the one the
  // autoscroll reports after it scrolled the content under a still pointer.
  const follow = (doc: Document, x: number, y: number): boolean => {
    if (startId === null) return false;
    const overRow = blockRowAt(doc, x, y, startPaneId);
    const overId = overRow?.getAttribute("data-block-id") ?? null;
    if (overId === null) return false; // off the outline — keep current selection
    // Still inside the start block and haven't crossed yet: leave the native
    // in-textarea text selection alone (this is the "select part of a bullet" case).
    if (!converting && overId === startId) return false;
    // An embed's root row selects as its host and never extends into the
    // source rows inside it (D-20261030-EMB).
    const start = rowHostOf(startRow);
    const over = start && startRow?.contains(overRow) ? start.id : rowHostOf(overRow)?.id ?? overId;
    if (!converting) {
      converting = true;
      selectAtPosition(rowPositionOf(startRow) ?? rowPosition(undefined, startId, null)); // exits editing (commits via blur), anchor = focus = start
    }
    extendSelectionTo(over);
    doc.getSelection()?.removeAllRanges(); // drop the half-formed text highlight
    return true;
  };

  const onMouseMove = (e: MouseEvent) => {
    if (!armed || startId === null) return;
    if (e.buttons === 0) {
      armed = false; // button was released without a mouseup reaching us
      stopAutoscroll();
      return;
    }
    const doc = documentOf(e);
    const p = viewportPoint(doc, e.clientX, e.clientY);
    if (!converting) {
      if (!follow(doc, p.x, p.y)) return;
      autoscroll = startEdgeAutoscroll(doc, (x, y) => follow(doc, x, y), startHome);
    }
    const hit = autoscroll?.update(e.clientX, e.clientY, e.buttons) ?? p;
    follow(doc, hit.x, hit.y);
    e.preventDefault();
  };

  const onMouseUp = (e: MouseEvent) => {
    armed = false;
    stopAutoscroll();
    startPaneId = null;
    if (!converting) return;
    converting = false;
    // Swallow the click the browser synthesizes after this drag so it doesn't
    // start editing a block and clear the fresh selection. The synthetic click
    // fires synchronously before the timeout, so the timeout is just cleanup.
    const swallow = (ev: MouseEvent) => {
      ev.preventDefault();
      ev.stopPropagation();
      doc.removeEventListener("click", swallow, true);
    };
    // The synthetic click lands in the window the drag happened in.
    const doc = documentOf(e);
    doc.addEventListener("click", swallow, true);
    setTimeout(() => doc.removeEventListener("click", swallow, true), 0);
  };

  // Every Tine window (main and workspace popups) gets the gesture.
  onEachWindow((win) => {
    const doc = win.document;
    doc.addEventListener("mousedown", onMouseDown, true);
    doc.addEventListener("mousemove", onMouseMove, true);
    doc.addEventListener("mouseup", onMouseUp, true);
    return () => {
      stopAutoscroll();
      doc.removeEventListener("mousedown", onMouseDown, true);
      doc.removeEventListener("mousemove", onMouseMove, true);
      doc.removeEventListener("mouseup", onMouseUp, true);
    };
  });
}

// Every window that draws blocks loads this module with them (the app, quick capture, workspace windows).
installBlockSelectionDrag();
