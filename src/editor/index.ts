// Block editor door: engine selection/preload, mobile dock, and shared editor helpers.
// The CodeMirror engine module itself is never exported here: it stays a lazily loaded chunk.
export { applyCompletion, fuzzyScore, pageInsert, withRefCompletionSpace } from "./autocomplete";
import "./clockEntries";
export { cm6EditorEnabled, initCm6EditorSetting, setCm6EditorEnabled } from "./cm6Setting";
export { EditorCellContext, registerCellHost, registerCommentHost, registerSlashCommands, type CellHost, type CommentHost, type SheetKeyCtx, type SlashCommandSource } from "./hosts";
export { MobileKeyboardToolbar } from "./MobileKeyboardToolbar";
export { keepCaretThroughRewrite } from "./restoreMovedSelection";
export { applyTemplateVars, prepareTemplateVars } from "./templateVars";
export { installTextareaPrimarySelectionGuard } from "./textareaPrimarySelection";
export { preloadChosenEditor } from "./windowEngine";
