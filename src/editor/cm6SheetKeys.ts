import { EditorSelection } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { node, setRaw, type PendingEdit } from "../document";
import type { EditorNavigationKey, SheetCellCtx } from "../actions";
import { cm6ArrowLeave } from "./cm6ArrowLeave";
import { cellHost } from "./hosts";
import { sheetKeyIntent, type KeyMode } from "./keyIntent";
import type { HidePolicy } from "../text";

/** Adapt CM's visual edge and original buffer to the shared sheet dispatcher. */
export function cm6SheetKeys(id: string, cell: SheetCellCtx, commit: (text: string) => void, mode: KeyMode & { hide(): HidePolicy; deleteSelection(view: EditorView, from: number, to: number): PendingEdit }) {
  const initial = node(id).raw;
  const keydown = (e: EditorNavigationKey, v: EditorView, command: string | null): boolean => {
    const s = v.state.selection.main;
    const grid = cellHost().editsLikeOutline(cell);
    const handled = sheetKeyIntent(e, {
      id, cell, grid, command, read: () => v.state.doc.toString(), start: s.from, end: s.to, commit, ...mode,
      deleteSelection: (from, to) => mode.deleteSelection(v, from, to),
      softNewline: () => v.dispatch(v.state.replaceSelection("\n"), { scrollIntoView: true, userEvent: "input" }),
      cancel() { if (node(id).raw !== initial) setRaw(id, initial, { timetracking: false }); },
      edge() {
        const leave = cm6ArrowLeave(e.key, v);
        if (leave) return { move: leave === "forward" ? "right" : "left", col: 0 };
        if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return null;
        const cursor = EditorSelection.cursor(s.head), rowStart = v.moveToLineBoundary(cursor, false).head;
        if (e.key === "ArrowUp" && rowStart === 0) return { move: "up", col: s.head - rowStart };
        if (e.key === "ArrowDown" && v.moveToLineBoundary(cursor, true).head === cellHost().downEnd(id, cell, v.state.doc.toString(), s.head)) return { move: "down", col: s.head - rowStart };
        return null;
      },
    });
    if (handled || grid) return handled;
    return !!command && cellHost().gridBlocksCommand(id, cell, command);
  };
  return { keydown, blocks: (command: string) => cellHost().gridBlocksCommand(id, cell, command) };
}
