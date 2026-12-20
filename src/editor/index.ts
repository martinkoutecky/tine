// Block editor door: engine selection/preload, mobile dock, and shared editor helpers.
// The CodeMirror engine module itself is never exported here: it stays a lazily loaded chunk.
export { applyCompletion, fuzzyScore, pageInsert, withRefCompletionSpace } from "./autocomplete";
export { cm6EditorEnabled, initCm6EditorSetting, setCm6EditorEnabled } from "./cm6Setting";
export { recordImeTrace } from "./imeTrace";
export { MobileKeyboardToolbar } from "./MobileKeyboardToolbar";
export { keepCaretThroughRewrite } from "./restoreMovedSelection";
export { SELECTION_ACTIONS, type SelectionAction } from "./selectionActions";
export { selectionActionLabel } from "./SelectionActionLabel";
export { trackSelectionToolbarHeight } from "./selectionToolbarPlacement";
export { applyTemplateVars, prepareTemplateVars } from "./templateVars";
export { installTextareaPrimarySelectionGuard } from "./textareaPrimarySelection";
export { preloadChosenEditor } from "./windowEngine";
