import { createEffect, createSignal, createUniqueId, For, onCleanup, Show, useContext } from "solid-js";
import type { EditorView, ViewUpdate } from "@codemirror/view";
import { essentialSelectionActions, secondarySelectionActions, type SelectionAction } from "./selectionActions";
import type { Edit } from "../text";
import { doubleRefKind } from "./autopair";
import { selectionWrapOnKey } from "./typingRules";
import type { EditorOriginalKey } from "../ctrlArrowAlias";
import { CaptureCtx } from "../render";
import { selectionActionLabel } from "../components/SelectionActionLabel";
import { registerTransientLayer } from "../transientLayers";
import { touchPrimary } from "../inputCapability";
import { t } from "../i18n";
import { selectionToolbarPlacement } from "../render/block/selectionToolbarPlacement";

/** The selection toolbar and the formatting edit path. CM owns the selection,
 * including its active end; no DOM draft or second undo stack. */
export function cm6Formatting(ctx: {
  format: "md" | "org"; current(): boolean; view(): EditorView | undefined;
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
  let overflowRef: HTMLDivElement | undefined;
  const layerId = `cm6-selection-overflow-${createUniqueId()}`;
  const current = () => ctx.current() && !!ctx.view()?.dom.isConnected && !ctx.view()!.compositionStarted;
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
  const action = (action: SelectionAction) => {
    if (!current()) return;
    const view = ctx.view()!, s = view.state.selection.main;
    apply(action.apply(view.state.doc.toString(), s.from, s.to, ctx.format, s.anchor > s.head ? "backward" : "forward"));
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
    const hasSelection = !update.state.selection.main.empty;
    setSelected(hasSelection);
    if (!hasSelection) setOverflow(false);
    if (update.selectionSet || update.docChanged) queueMicrotask(placement.position);
  };
  createEffect(() => {
    if (!overflow() || !selected()) return;
    onCleanup(registerTransientLayer({ id: layerId, root: () => overflowRef ?? null,
      trigger: () => ctx.view()?.contentDOM ?? null,
      dismiss: () => {
        const view = ctx.view(), selection = view?.state.selection;
        setOverflow(false);
        queueMicrotask(() => {
          if (!current() || !view || !selection) return;
          view.dispatch({ selection }); view.focus();
        });
        return true;
      } }));
  });
  const button = (item: SelectionAction, menu = false) => <button type="button" role={menu ? "menuitem" : undefined}
    classList={{ "sel-action-page-link": item.id === "page-link" }} title={item.title} aria-label={item.title}
    data-selection-action={item.id} onClick={() => action(item)}>{selectionActionLabel(item)}</button>;
  const Toolbar = () => <Show when={selected()}>
    <div ref={placement.toolbar} class="sel-toolbar" classList={{ "sel-toolbar-mobile": touchPrimary() }} data-mobile-selection-toolbar={touchPrimary() ? "" : undefined}
      onPointerDown={event => event.preventDefault()} onMouseDown={event => event.preventDefault()}>
      <For each={essentialSelectionActions}>{item => button(item)}</For>
      <div class="sel-toolbar-secondary"><For each={secondarySelectionActions}>{item => button(item)}</For></div>
      <button type="button" class="sel-toolbar-more" title={t("editor-block-more-formatting")} aria-label={t("editor-block-more-formatting")}
        aria-haspopup="menu" aria-expanded={overflow()} onClick={() => setOverflow(value => !value)}>…</button>
      <Show when={!cap}><button type="button" data-selection-action="comment" title={t("comment-toolbar-shortcut")} aria-label={t("comment-toolbar")} onClick={() => ctx.comment()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 11.5a8.5 8.5 0 0 1-8.5 8.5H4l-3 3V11.5a10 10 0 0 1 20 0Z" /></svg>
      </button></Show>
      <Show when={overflow()}><div ref={overflowRef} class="sel-toolbar-overflow" role="menu" aria-label={t("editor-block-more-formatting")}>
        <For each={secondarySelectionActions}>{item => button(item, true)}</For>
      </div></Show>
    </div>
  </Show>;
  return { apply, keydown, changed, mount, Toolbar };
}
