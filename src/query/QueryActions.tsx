import { Show, createMemo, createSignal, createUniqueId, type JSX } from "solid-js";
import { t } from "../i18n";
import { FloatingBox } from "../actions/FloatingBox";

export interface QueryFoldActions {
  /** Which of the two would change something in what the query shows. */
  offered: () => { collapse: boolean; expand: boolean };
  run: (collapsed: boolean) => void;
}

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
  fold?: QueryFoldActions;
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
      <Show when={props.fold}>{fold => {
        const offered = createMemo(() => fold().offered());
        return <>
          <button type="button" disabled={!offered().collapse} onClick={() => run(() => fold().run(true))}>{t("query-calm-collapse")}</button>
          <button type="button" disabled={!offered().expand} onClick={() => run(() => fold().run(false))}>{t("query-calm-expand")}</button>
        </>;
      }}</Show>
      <button type="button" onClick={() => run(props.search)}>{t("query-calm-search")}</button>
      <button type="button" disabled={!props.results} onClick={() => run(props.export)}>{t("query-calm-export")}</button>
      <button type="button" onClick={() => run(props.share)}>{t("query-calm-share")}</button>
    </FloatingBox></Show>
  </details>;
}
