import { t } from "../i18n";
import { For, Show, createEffect, type JSX } from "solid-js";
import { FloatingPortal } from "../components/FloatingPortal";
import { floatingPosition } from "../actions";

/** Inline style of the completion popup hanging at the caret's line (`anchor`, viewport pixels; `left` is the
 *  editor's). In quick capture the window grows to hold the popup, so it is not clamped there. */
export function completionStyle(editor: Element, anchor: { left: number; top: number; bottom: number } | null,
  list: HTMLElement | undefined, capture: boolean): Record<string, string> {
  if (!anchor) return {};
  // Content-sized (min 240px); 300px is the 280px list plus its gaps.
  const { room, ...at } = floatingPosition(editor, anchor,
    { width: list?.offsetWidth || 240, height: 300, gap: 2, tight: capture ? undefined : "scroll" });
  return room === null ? at : { ...at, "max-height": `min(280px, ${room}px)` };
}

/** The editor's portaled completion surface. Pending and failed block reads
 * stay local to this popup, preserving the text and offering an explicit retry.
 * Rendering costs O(supplied completion items); no graph reads or writes. */
export function EditorAutocomplete<T extends { label: string; sub?: string }>(props: {
  items: readonly T[];
  index: number;
  style: Record<string, string>;
  listRef: (element: HTMLDivElement) => void;
  select: (item: T) => void;
  blockState: "pending" | "error" | "ready" | null;
  retry: () => void;
}): JSX.Element {
  let list: HTMLDivElement | undefined;
  createEffect(() => {
    props.index;
    queueMicrotask(() => list?.querySelector(".ac-item.active")?.scrollIntoView({ block: "nearest" }));
  });
  return <FloatingPortal>
    <div class="autocomplete" ref={(element) => { list = element; props.listRef(element); }} data-pane-focus-neutral data-lenis-prevent style={props.style}>
      <Show when={props.blockState === "pending"}><div class="ac-item" role="status">{t("editor-autocomplete-searching")}</div></Show>
      <Show when={props.blockState === "error"}>
        <div class="ac-item" role="alert">{t("editor-autocomplete-couldn-t-load-blocks")}<button type="button"
          onMouseDown={(event) => event.preventDefault()} onClick={props.retry}>{t("editor-autocomplete-retry")}</button></div>
      </Show>
      <Show when={props.blockState === "ready" && props.items.length === 0}>
        <div class="ac-item" role="status">{t("editor-autocomplete-no-matched-blocks")}</div>
      </Show>
      <For each={props.items}>{(item, index) => <div class="ac-item" classList={{ active: index() === props.index }}
        onMouseDown={(event) => { event.preventDefault(); props.select(item); }}>
        <span class="ac-label">{item.label}</span>
        <Show when={item.sub}><span class="ac-sub">{item.sub}</span></Show>
      </div>}</For>
    </div>
  </FloatingPortal>;
}
