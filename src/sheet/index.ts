import { cellOwner, cellSel, registerCommands, registerMenuSection } from "../actions";
import { startEditing } from "../editorController";
import { msg } from "../i18n";
import { canConvertPipeTableToGrid, convertGridToPipeTable, convertPipeTableToGrid, delimitedCellCount, matrixGridNode } from "./conversions";
import { type StructuralWriters, editsLikeOutline, enterGridEdit, gridBlocksCommand, gridEditKey, gridNestedBlock, gridOutlineScope, openGridTarget, runGridOutline, structuralWriters } from "./gridEditMove";
import { containingGridCell, gridEntry } from "./gridNeighbour";
import { appendSheetCellChild, deleteColumn, setBoardGroupBy, structuralSheetPasteNode } from "./mutations";
import { cellBlockId, cellForBlockId, focusCell, handleCellSelectionKey, handleSheetPasteEvent, moveCellAfterEdit, selectCellAfterEdit, selectTopRowSeamAfterEdit, setCellSel } from "./selection";
import { SheetMenu } from "./SheetMenu";
export { boardGroupField, formulaReferenceNames } from "./boardColumns";
export { childrenSheetConfig } from "./childrenSheet";
export { SHEET_BUILTIN_FIELDS, sheetConfig } from "./config";
export { SheetCellContext } from "./context";
export { canConvertPipeTableToGrid, convertGridToPipeTable, convertPipeTableToGrid, delimitedCellCount, matrixGridNode };
export { exportSheets } from "./exportSheets";
export { type FieldId, fieldIdsForBlocks, fieldLabel, isFieldId, readField, writeFieldVisibly } from "./fields";
export { revealFindSheetBlock } from "./find";
export { type Ast, type BinaryOp, astToExpr, encodeFormulaExpr, formulaNameValid, parseFormula } from "./formula";
export { type FormulaEvalRow } from "./formulaEval";
export { formulasOf } from "./formulaFields";
export { type StructuralWriters, editsLikeOutline, enterGridEdit, gridBlocksCommand, gridEditKey, gridNestedBlock, gridOutlineScope, openGridTarget, runGridOutline, structuralWriters };
export { containingGridCell, gridEntry };
export { appendSheetCellChild, deleteColumn, setBoardGroupBy, structuralSheetPasteNode };
export { sheetFaceGridId, sheetOutlineNeighbor } from "./outlineNavigation";
export { canFlatten, flatten, hierarchify } from "./restructure";
export { sheetSurfaceKey as cellSurfaceKey } from "../actions";
export { cellBlockId, cellForBlockId, focusCell, handleCellSelectionKey, handleSheetPasteEvent, moveCellAfterEdit, selectCellAfterEdit, selectTopRowSeamAfterEdit, setCellSel };
export { SheetBoard } from "./SheetBoard";
export { SheetContainer } from "./SheetContainer";
export { SheetGrid } from "./SheetGrid";
export { SheetTable } from "./SheetTable";
export { type SheetExport, type SheetInput, type SheetScope } from "./staticExport";
export { fieldIdsForRecords, recordFacets } from "./tableFields";
export { QUERY_SORT_BUILTINS, queryColumnName, queryFieldEncodable, querySortFieldName } from "./tablePresentation";
export { type DelimitedKind, parseDelimitedText } from "./tsv";
export { daysInCalendarMonth, parseIsoDateLike, utcCalendarMillis } from "./typed";
export { createTagTableAvailabilityResource, createTagTableResource } from "./tagTable";

registerCommands("sheet", {
  "sheet/edit-selected-grid-child": ({ id, caret, forceExpandedRoot, focusedGridSurface }: {
    id: string; caret: "start" | "end"; forceExpandedRoot: string; focusedGridSurface: (gridId: string) => string | null;
  }) => {
    const cell = containingGridCell(id, "");
    const surface = cell && cellBlockId(cell) === forceExpandedRoot ? focusedGridSurface(cell.gridId) : null;
    if (!cell || surface === null) return false;
    openGridTarget({ blockId: id, cell: { ...cell, surfaceId: surface }, caret });
    return true;
  },
  "sheet/enter-grid-edit": (gridId: string, surface: string) => enterGridEdit(gridId, surface),
  "sheet/cell-selection-key": (e: KeyboardEvent) => handleCellSelectionKey(e),
  "sheet/paste-event": (e: ClipboardEvent) => handleSheetPasteEvent(e),
  "sheet/delete-column": (gridId: string, col: number) => deleteColumn(gridId, col),
  "sheet/add-cell-child": (id: string, surfaceId?: string) => {
    const active = cellSel();
    const activeCell = active && active.kind !== "row-seam" && active.kind !== "col-seam" ? focusCell(active) : null;
    const sel = activeCell && cellBlockId(activeCell) === id && (!surfaceId || activeCell.surfaceId === surfaceId)
      ? activeCell : surfaceId ? cellForBlockId(id, surfaceId) : null;
    const child = appendSheetCellChild(id);
    if (!child) return;
    if (sel) { setCellSel(sel); startEditing(child, 0, cellOwner(sel)); } else startEditing(child, 0);
  },
});
registerMenuSection("block-sheet", ({ id }: { id: string }) =>
  canConvertPipeTableToGrid(id) ? [{ label: msg("context-menu-ui-convert-to-grid"), run: () => { convertPipeTableToGrid(id); } }] : []);
registerMenuSection("sheet", SheetMenu);
