import { EditorSelection } from "@codemirror/state";
import type { EditorNavigationKey } from "../ctrlArrowAlias";
import type { EditorView } from "@codemirror/view";
import { node, setRaw, type PendingEdit } from "../document";
import { editorCommandFor } from "../actions";
import type { SheetCellCtx } from "../sheet";
import { cm6ArrowLeave } from "./cm6ArrowLeave";
import { editsLikeOutline, gridBlocksCommand } from "../sheet";
import { sheetKeyIntent, type KeyMode } from "./keyIntent";
import type { HidePolicy } from "../text";

/** Adapt CM's visual edge and original buffer to the shared sheet dispatcher. */
export function cm6SheetKeys(id: string, cell: SheetCellCtx, commit: (text: string) => void, mode: KeyMode & { hide(): HidePolicy; deleteSelection(view: EditorView, from: number, to: number): PendingEdit }) {
  const initial = node(id).raw;
  const keydown = (e: EditorNavigationKey, v: EditorView): boolean => {
    const s = v.state.selection.main, raw = v.state.doc.toString();
    const grid = editsLikeOutline(cell);
    const handled = sheetKeyIntent(e, {
      id, cell, grid, raw, start: s.from, end: s.to, commit, ...mode,
      deleteSelection: (from, to) => mode.deleteSelection(v, from, to),
      softNewline: () => v.dispatch(v.state.replaceSelection("\n"), { scrollIntoView: true, userEvent: "input" }),
      cancel() { if (node(id).raw !== initial) setRaw(id, initial, { timetracking: false }); },
      edge() {
        const leave = cm6ArrowLeave(e.key, v);
        if (leave) return { move: leave === "forward" ? "right" : "left", col: 0 };
        if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return null;
        const cursor = EditorSelection.cursor(s.head), rowStart = v.moveToLineBoundary(cursor, false).head;
        if (e.key === "ArrowUp" && rowStart === 0) return { move: "up", col: s.head - rowStart };
        if (e.key === "ArrowDown" && v.moveToLineBoundary(cursor, true).head === raw.length) return { move: "down", col: s.head - rowStart };
        return null;
      },
    });
    if (handled || grid) return handled;
    const cmd = editorCommandFor(e);
    return !!cmd && gridBlocksCommand(id, cell, cmd);
  };
  return { keydown, blocks: (command: string) => gridBlocksCommand(id, cell, command) };
}
