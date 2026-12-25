import { createUniqueId, For, Show, type Accessor, type JSX } from "solid-js";
import { essentialSelectionActions, secondarySelectionActions, type SelectionAction, selectionActionLabel } from "../actions";
import { FloatingBox } from "../actions/FloatingBox";
import { trackSelectionToolbarHeight } from "../base/dom";
import { touchPrimary } from "../inputCapability";
import { t } from "../i18n";

export interface SelectionToolbarProps {
  shown: Accessor<boolean>;
  overflow: Accessor<boolean>;
  setOverflow: (next: boolean | ((prev: boolean) => boolean)) => void;
  /** The marked lines; it stands over them. A touch screen has it on the editing dock instead. */
  at: () => { left: number; right: number; top: number; bottom: number } | null;
  trigger: () => HTMLElement | null;
  capture: boolean;
  onAction: (action: SelectionAction) => void;
  onComment: () => void;
  onDismissOverflow: () => void;
}

/** Floating selection formatting bar shared by both block editors (UI-SEL-TOOLBAR). */
export function SelectionToolbar(props: SelectionToolbarProps): JSX.Element {
  let more!: HTMLButtonElement;
  const layerId = `editor-selection-overflow-${createUniqueId()}`;
  const button = (item: SelectionAction, menu = false) => (
    <button
      type="button"
      role={menu ? "menuitem" : undefined}
      classList={{ "sel-action-page-link": item.id === "page-link" }}
      title={item.title}
      aria-label={item.title}
      data-selection-action={item.id}
      onClick={() => props.onAction(item)}
    >{selectionActionLabel(item)}</button>
  );
  // A press on it leaves the caret and the selection in the editor.
  const hold = (event: Event) => event.preventDefault();
  const attrs = { onPointerDown: hold, onMouseDown: hold };
  const tools = () => <>
        <For each={essentialSelectionActions}>{item => button(item)}</For>
        <div class="sel-toolbar-secondary">
          <For each={secondarySelectionActions}>{item => button(item)}</For>
        </div>
        <button
          ref={more}
          type="button"
          class="sel-toolbar-more"
          title={t("editor-block-more-formatting")}
          aria-label={t("editor-block-more-formatting")}
          aria-haspopup="menu"
          aria-expanded={props.overflow()}
          onClick={() => props.setOverflow(value => !value)}
        >…</button>
        <Show when={!props.capture}>
          <button
            type="button"
            data-selection-action="comment"
            title={t("comment-toolbar-shortcut")}
            aria-label={t("comment-toolbar")}
            onClick={() => props.onComment()}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 11.5a8.5 8.5 0 0 1-8.5 8.5H4l-3 3V11.5a10 10 0 0 1 20 0Z" /></svg>
          </button>
        </Show>
        <Show when={props.overflow()}>
          <FloatingBox id={layerId} keys={false} at={more} side={props.capture ? "below" : "above"} align="end" class="sel-toolbar-overflow" role="menu"
            label={t("editor-block-more-formatting")} attrs={attrs} dismiss={() => props.onDismissOverflow()}>
            <For each={secondarySelectionActions}>{item => button(item, true)}</For>
          </FloatingBox>
        </Show>
  </>;
  return (
    <Show when={props.shown()}>
      <Show when={touchPrimary()} fallback={
        <FloatingBox id={`${layerId}-toolbar`} keys={false} at={props.at} side={props.capture ? "below" : "above"} class="sel-toolbar"
          attrs={attrs}>{tools()}</FloatingBox>
      }>
        <div ref={trackSelectionToolbarHeight} class="sel-toolbar sel-toolbar-mobile" data-mobile-selection-toolbar=""
          onPointerDown={hold} onMouseDown={hold}>{tools()}</div>
      </Show>
    </Show>
  );
}
