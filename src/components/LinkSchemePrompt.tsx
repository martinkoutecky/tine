import { Show, createSignal, onCleanup, onMount } from "solid-js";
import { linkSchemeRequest, type LinkSchemeRequest } from "../linkSchemePrompt";
import { FloatingBox } from "../actions/FloatingBox";
import { t } from "../i18n";
import { DialogActions } from "./DialogActions";
import "./LinkSchemePrompt.css";

/** The same explicit consent on desktop and mobile. Cancel, Escape, Back and
 * outside clicks never save the checkbox choice or open the target. */
export function LinkSchemePrompt() {
  return <Show when={linkSchemeRequest()} keyed>{request => <Prompt request={request} />}</Show>;
}

function Prompt(props: { request: LinkSchemeRequest }) {
  const request = props.request;
  const [always, setAlways] = createSignal(false);
  let cancel!: HTMLButtonElement;
  const dismiss = () => request.finish("cancel");
  onMount(() => {
    cancel.focus();
    onCleanup(dismiss);
  });
  // tine#985: an outside-graph file names its path and offers "allow for this
  // graph" (memory only, this window's binding) instead of a device setting.
  const file = request.file;
  const title = file ? t("links-open-outside-file-title") : t("links-open-custom-scheme-title", { scheme: request.scheme });
  return <FloatingBox id="link-scheme" at="centre" veilClass="modal-overlay" class="export-modal graph-name-prompt link-scheme-prompt"
    role="dialog" label={title} dismiss={dismiss}>
    <form class="floating-form"
      onSubmit={event => { event.preventDefault(); request.finish(always() ? "always" : "open"); }}>
      <div class="export-head">{title}</div>
      <p class="link-scheme-target">{file
        ? t("links-open-outside-file-confirm", { path: request.url })
        : t("links-open-custom-scheme-confirm", { scheme: request.scheme, url: request.url })}</p>
      <Show when={file?.lossy}><p>{t("links-outside-file-unreadable-name")}</p></Show>
      <Show when={!file || file.remember}>
        <label><input type="checkbox" checked={always()} onChange={event => setAlways(event.currentTarget.checked)} />
          {file ? t("links-always-open-outside-files") : t("links-always-open-scheme", { scheme: request.scheme })}
        </label>
        <p>{file ? t("links-outside-file-graph-hint") : t("links-consent-device-hint")}</p>
      </Show>
      <DialogActions cancel={<button ref={cancel} type="button" class="export-btn-secondary" onClick={dismiss}>{t("confirm-cancel")}</button>}
        primary={<button type="submit" class="export-btn-primary">{t("confirm-open-link")}</button>} />
    </form>
  </FloatingBox>;
}
