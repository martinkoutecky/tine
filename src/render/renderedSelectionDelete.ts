import { startEditing, editingId } from "../editorController";
import { locateRenderedSelection } from "./renderedSelection";
import { selectionOf } from "../windowRealm";

/** Open the selecting instance at its rendered range, consuming the key
 * without writing. The next press acts on the selection the editor shows. */
export function openRenderedSelectionInEditor(hold: () => void): boolean {
  if (typeof window === "undefined" || typeof document === "undefined") return false;
  const sel = selectionOf();
  if (!sel) return false;
  const target = locateRenderedSelection(sel, { mode: "handoff", editingBlockId: editingId() });
  if (!target) return false;
  const { blockId: id, start, end, direction, codeBodyStart, instanceOwner } = target;
  const range = sel.getRangeAt(0);
  hold();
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
