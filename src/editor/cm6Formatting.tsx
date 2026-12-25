import { createSignal, useContext } from "solid-js";
import type { EditorView, ViewUpdate } from "@codemirror/view";
import type { SelectionAction, EditorOriginalKey } from "../actions";
import type { Edit } from "../text";
import { doubleRefKind } from "./autopair";
import { selectionWrapOnKey } from "./typingRules";
import { CaptureCtx } from "../render";
import { SelectionToolbar } from "./SelectionToolbar";
import { selectionToolbarPlacement } from "./selectionToolbarPlacement";
import { touchPrimary } from "../inputCapability";
import { pressIsDown } from "./cm6Press";

/** The selection toolbar and the formatting edit path. CM owns the selection,
 * including its active end; no DOM draft or second undo stack. */
export function cm6Formatting(ctx: {
  format: "md" | "org"; current(): boolean; composing(): boolean; view(): EditorView | undefined;
  closeCompletion(): void; refreshCompletion(): void; comment(): void;
}) {
  const cap = useContext(CaptureCtx);
  const [selected, setSelected] = createSignal(false);
  const [overflow, setOverflow] = createSignal(false);
  const placement = selectionToolbarPlacement(() => ctx.view()?.contentDOM, () => selected() && !touchPrimary(), () => {
    const view = ctx.view();
    if (!view) return null;
    const s = view.state.selection.main;
    const first = view.coordsAtPos(s.from, 1), last = view.coordsAtPos(Math.max(s.from, s.to - 1), -1);
    return first && last ? { first, last } : null;
  });
  const mount = () => { const editor = ctx.view()?.contentDOM; if (editor) placement.follow(editor); };
  const current = () => ctx.current() && !!ctx.view()?.dom.isConnected && !ctx.composing();
  const apply = (edit: Edit) => {
    if (!current()) return;
    const view = ctx.view()!;
    ctx.closeCompletion();
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: edit.text },
      selection: edit.direction === "backward" ? { anchor: edit.end, head: edit.start } : { anchor: edit.start, head: edit.end },
      scrollIntoView: true, userEvent: "format" });
    view.focus();
    setOverflow(false);
  };
  const action = (item: SelectionAction) => {
    if (!current()) return;
    const view = ctx.view()!, s = view.state.selection.main;
    apply(item.apply(view.state.doc.toString(), s.from, s.to, ctx.format, s.anchor > s.head ? "backward" : "forward"));
  };
  const keydown = (event: EditorOriginalKey, command: string | null) => {
    if (!current()) return false;
    const view = ctx.view()!, s = view.state.selection.main;
    const edit = selectionWrapOnKey(event, command, s.from, s.to, () => view.state.doc.toString());
    if (!edit) return false;
    apply(edit);
    if (doubleRefKind(edit.text, edit.start, edit.end)) {
      view.dispatch({ selection: { anchor: edit.end } });
      ctx.refreshCompletion();
    }
    return true;
  };
  const changed = (update: ViewUpdate) => {
    // Not under a pointer that is still selecting: it would cover the text the drag is passing over.
    const hasSelection = !update.state.selection.main.empty && !pressIsDown(update.state);
    setSelected(hasSelection);
    if (!hasSelection) setOverflow(false);
    if (hasSelection) queueMicrotask(placement.position);
  };
  const Toolbar = () => (
    <SelectionToolbar
      shown={selected}
      overflow={overflow}
      setOverflow={setOverflow}
      toolbarRef={placement.toolbar}
      trigger={() => ctx.view()?.contentDOM ?? null}
      capture={!!cap}
      onAction={action}
      onComment={ctx.comment}
      onDismissOverflow={() => {
        const view = ctx.view(), selection = view?.state.selection;
        setOverflow(false);
        queueMicrotask(() => {
          if (!current() || !view || !selection) return;
          view.dispatch({ selection }); view.focus();
        });
      }}
    />
  );
  return { apply, keydown, changed, mount, Toolbar };
}
