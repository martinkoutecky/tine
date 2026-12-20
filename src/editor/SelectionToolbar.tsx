import { createEffect, createUniqueId, For, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import { essentialSelectionActions, secondarySelectionActions, type SelectionAction } from "./selectionActions";
import { selectionActionLabel } from "./SelectionActionLabel";
import { registerTransientLayer } from "../actions";
import { touchPrimary } from "../inputCapability";
import { t } from "../i18n";

export interface SelectionToolbarProps {
  shown: Accessor<boolean>;
  overflow: Accessor<boolean>;
  setOverflow: (next: boolean | ((prev: boolean) => boolean)) => void;
  toolbarRef: (el: HTMLDivElement) => void;
  trigger: () => HTMLElement | null;
  capture: boolean;
  onAction: (action: SelectionAction) => void;
  onComment: () => void;
  onDismissOverflow: () => void;
}

/** Floating selection formatting bar shared by both block editors (UI-SEL-TOOLBAR). */
export function SelectionToolbar(props: SelectionToolbarProps): JSX.Element {
  let overflowRef: HTMLDivElement | undefined;
  const layerId = `editor-selection-overflow-${createUniqueId()}`;
  createEffect(() => {
    if (!props.overflow() || !props.shown()) return;
    onCleanup(registerTransientLayer({
      id: layerId,
      root: () => overflowRef ?? null,
      trigger: props.trigger,
      dismiss: () => { props.onDismissOverflow(); return true; },
    }));
  });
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
  return (
    <Show when={props.shown()}>
      <div
        ref={props.toolbarRef}
        class="sel-toolbar"
        classList={{ "sel-toolbar-mobile": touchPrimary() }}
        data-mobile-selection-toolbar={touchPrimary() ? "" : undefined}
        onPointerDown={event => event.preventDefault()}
        onMouseDown={event => event.preventDefault()}
      >
        <For each={essentialSelectionActions}>{item => button(item)}</For>
        <div class="sel-toolbar-secondary">
          <For each={secondarySelectionActions}>{item => button(item)}</For>
        </div>
        <button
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
          <div ref={overflowRef} class="sel-toolbar-overflow" role="menu" aria-label={t("editor-block-more-formatting")}>
            <For each={secondarySelectionActions}>{item => button(item, true)}</For>
          </div>
        </Show>
      </div>
    </Show>
  );
}
