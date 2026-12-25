import { Show, createSignal, createUniqueId, type JSX } from "solid-js";
import { t } from "../i18n";
import { FloatingBox } from "../actions/FloatingBox";

/** One native disclosure works with pointer, keyboard and touch. Actions live
 * here; the host owns all reads and the existing guarded writes. */
export function QueryActions(props: {
  editable: boolean;
  results: boolean;
  edit: (tab: "filter" | "display" | "text") => void;
  copy: () => void;
  search: () => void;
  export: () => void;
  share: () => void;
  fold?: (collapsed: boolean) => void;
  folded?: boolean;
}): JSX.Element {
  const [open, setOpen] = createSignal(false);
  const id = `query-actions-${createUniqueId()}`;
  let summary!: HTMLElement;
  let details: HTMLDetailsElement | undefined;
  const close = () => { if (details) details.open = false; setOpen(false); };
  const run = (action: () => void) => { close(); action(); };
  return <details ref={details} class="qc-actions" onToggle={(event) => setOpen(event.currentTarget.open)}
    onMouseDown={(event) => event.stopPropagation()} onClick={(event) => event.stopPropagation()}
    onKeyDown={(event) => event.stopPropagation()}>
    <summary ref={summary} aria-label={t("query-calm-actions")} aria-controls={id}>⋯</summary>
    <Show when={open()}><FloatingBox id={id} veilClass={null} at={summary} align="end" gap={0} class="qc-menu" attrs={{ id }} opener={summary} dismiss={close}
      box={(box) => queueMicrotask(() => box.querySelector("button")?.focus())}>
      <Show when={props.editable}>
        <button type="button" onClick={() => run(() => props.edit("display"))}>{t("query-calm-view")}</button>
        <button type="button" onClick={() => run(() => props.edit("filter"))}>{t("query-calm-edit")}</button>
        <button type="button" onClick={() => run(() => props.edit("text"))}>{t("query-calm-text")}</button>
      </Show>
      <button type="button" disabled={!props.results} onClick={() => run(props.copy)}>{t("query-calm-copy")}</button>
      <Show when={props.fold}>
        <button type="button" disabled={!props.results} onClick={() => run(() => props.fold?.(!props.folded))}>{t(props.folded ? "query-calm-expand" : "query-calm-collapse")}</button>
      </Show>
      <button type="button" onClick={() => run(props.search)}>{t("query-calm-search")}</button>
      <button type="button" disabled={!props.results} onClick={() => run(props.export)}>{t("query-calm-export")}</button>
      <button type="button" onClick={() => run(props.share)}>{t("query-calm-share")}</button>
    </FloatingBox></Show>
  </details>;
}
