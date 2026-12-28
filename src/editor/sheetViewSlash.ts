import { insertEmptyChildBlock, node as docNode, setBlockProperty, withUndoUnit, endEdit, startEditing } from "../document";

type SheetSlashView = "grid" | "table" | "board";

// Extracted unchanged so the oversized Block component has room for its
// experimental editor entry seam without growing past the source-size ratchet.
export function applySheetViewSlashAction(id: string, view: SheetSlashView): string | null {
  const node = docNode(id);
  if (!node) return null;
  const seededCellId = withUndoUnit(`sheet:view:${view}`, [node.page], () => {
    const shouldSeedGrid = view === "grid" && (docNode(id)?.children.length ?? 0) === 0;
    setBlockProperty(id, "tine.view", view);
    if (view === "board") setBlockProperty(id, "tine.group-by", "state");
    const rowId = shouldSeedGrid ? insertEmptyChildBlock(id, 0) : null;
    return rowId && insertEmptyChildBlock(rowId, 0);
  }) ?? null;
  endEdit("select-block");
  if (seededCellId) startEditing(seededCellId, 0);
  return seededCellId;
}
