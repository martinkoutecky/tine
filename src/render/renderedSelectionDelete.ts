import { startEditing, editingId } from "../editorController";
import { locateRenderedSelection } from "./renderedSelection";
import { selectionOf } from "../windowRealm";

// The key that handed a rendered selection to its editor, while it is held:
// its auto-repeat must not reach the editor that just opened and delete the
// selection the user has not seen yet. Set only by a consumed handoff; cleared
// by that key's keyup, a window blur, or a keydown of any other key.
let heldHandoffKey: string | null = null;

/** The global keydown handler's first step: true when `e` is the held handoff
 *  key's auto-repeat, which is then consumed and stopped before any editor. O(1). */
export function swallowHeldHandoffRepeat(e: KeyboardEvent): boolean {
  if (heldHandoffKey === null) return false;
  if (e.key === heldHandoffKey && e.repeat) {
    e.preventDefault();
    e.stopImmediatePropagation();
    return true;
  }
  heldHandoffKey = null;
  return false;
}

/** Window keyup (capture) and blur listener ending the hold. O(1). */
export function releaseHeldHandoffKey(e: Event): void {
  if (e.type !== "keyup" || (e as KeyboardEvent).key === heldHandoffKey) heldHandoffKey = null;
}

/** Open the selecting instance at its rendered range, consuming the key
 * without writing. The next press acts on the selection the editor shows. */
export function openRenderedSelectionInEditor(key: string): boolean {
  if (typeof window === "undefined" || typeof document === "undefined") return false;
  const sel = selectionOf();
  if (!sel) return false;
  const target = locateRenderedSelection(sel, { mode: "handoff", editingBlockId: editingId() });
  if (!target) return false;
  const { blockId: id, start, end, direction, codeBodyStart, instanceOwner } = target;
  const range = sel.getRangeAt(0);
  heldHandoffKey = key;
  startEditing(id, { start, end, direction, codeBodyStart }, instanceOwner);
  // The editor now shows the range; on a refused entry the selection is the guard's to keep or move.
  // Clear only a document selection that is still the rendered range: in WebKit
  // a focused textarea's own selection IS the document selection, and clearing
  // that would drop the range the editor was just given.
  const now = sel.rangeCount ? sel.getRangeAt(0) : null;
  if (editingId() === id && now && now.startContainer === range.startContainer && now.startOffset === range.startOffset
    && now.endContainer === range.endContainer && now.endOffset === range.endOffset) sel.removeAllRanges();
  return true;
}
