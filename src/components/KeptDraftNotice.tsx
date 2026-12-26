import { Show, type JSX } from "solid-js";
import { t } from "../i18n";
import type { KeptBox } from "../keptText";
import "../styles/unsavedRecovery.css";

/** Over a box that was opened with a text that waited for it: what is shown is not the saved version. */
export function KeptDraftNotice(props: { box: KeptBox }): JSX.Element {
  return <Show when={props.box.waited()}>
    <div class="kept-draft-notice" role="status">{t("kept-text-draft")}{" "}
      <button type="button" class="kept-draft-saved" onClick={() => props.box.drop()}>{t("kept-text-show-saved")}</button></div>
  </Show>;
}
