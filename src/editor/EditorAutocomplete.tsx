import { t } from "../i18n";
import { For, Show, createEffect, type JSX } from "solid-js";
import { FloatingBox } from "../actions/FloatingBox";
import { documentOf } from "../windowRealm";

/** The editor's portaled completion surface. Pending and failed block reads
 * stay local to this popup, preserving the text and offering an explicit retry.
 * Rendering costs O(supplied completion items); no graph reads or writes. */
export function EditorAutocomplete<T extends { label: string; sub?: string }>(props: {
  items: readonly T[];
  index: number;
  id: string;
  /** The caret's line, `left` the editor's; it stands under it, or over it, and follows it. */
  at: () => { left: number; top: number; bottom: number } | null;
  dismiss: () => void;
  select: (item: T) => void;
  blockState: "pending" | "error" | "ready" | null;
  retry: () => void;
}): JSX.Element {
  let list: HTMLDivElement | undefined;
  createEffect(() => {
    props.index;
    queueMicrotask(() => list?.querySelector(".ac-item.active")?.scrollIntoView({ block: "nearest" }));
  });
  // The top bar stays free, like the editing dock.
  const line = () => {
    const at = props.at(), bar = documentOf(list).querySelector(".topbar");
    return at && { ...at, right: at.left, ceiling: bar?.getBoundingClientRect().bottom };
  };
  return <FloatingBox id={props.id} keys={false} at={line} room={280} class="autocomplete" box={(element) => { list = element; }}
    attrs={{ "data-lenis-prevent": "" }} dismiss={(reason) => { if (reason !== "explicit") props.dismiss(); }}>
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
  </FloatingBox>;
}
