import { t } from "../i18n";
import { createSignal, createEffect, onCleanup, For, Show } from "solid-js";
import { FloatingBox } from "../actions/FloatingBox";
import type { LinkTarget } from "../interface/ipc.gen";
import "./DeepLinkGraphChoice.css";
const [choice, setChoice] = createSignal<{ candidates: LinkTarget[]; finish: (target: LinkTarget | null) => void } | null>(null);
/** One explicit choice for a copied graph. O(number of matching known roots).
 * Cancellation resolves null; a subsequent chooser cancels its predecessor. */
export function chooseLinkGraph(candidates: LinkTarget[]): Promise<LinkTarget | null> {
  choice()?.finish(null);
  return new Promise((resolve) => setChoice({ candidates, finish: (target) => { setChoice(null); resolve(target); } }));
}
export function DeepLinkGraphChoice() {
  let root: HTMLElement | undefined;
  createEffect(() => {
    if (!choice()) return;
    queueMicrotask(() => root?.querySelector<HTMLButtonElement>("button")?.focus());
  });
  onCleanup(() => choice()?.finish(null));
  return <Show when={choice()}>{(pending) =>
      <FloatingBox id="tine-link-choice" at="centre" veilClass="modal-overlay" class="tine-link-choice" role="dialog" label={t("deep-link-graph-choice-choose-graph-for-tine-link")}
        box={(el) => { root = el; }} dismiss={(reason) => { if (reason !== "explicit") pending().finish(null); }}>
        <h2>{t("deep-link-graph-choice-choose-graph-for-tine-link")}</h2>
        <p>{t("deep-link-graph-choice-this-link-matches-more-than-one-copy-of")}</p>
        <div class="tine-link-roots"><For each={pending().candidates}>{(target) => <button type="button" onClick={() => pending().finish(target)}>{target.displayRoot || target.root}</button>}</For></div>
        <button type="button" onClick={() => pending().finish(null)}>{t("deep-link-graph-choice-cancel")}</button>
      </FloatingBox>
  }</Show>;
}
