import { Show, type JSX } from "solid-js";
import { t } from "../i18n";
import "../styles/unsavedRecovery.css";

/** What a kept box (../keptText.ts) that was opened with a waiting text shows over it. */
export function KeptDraftNotice(props: { box: { waited(): boolean; drop(): void } }): JSX.Element {
  return <Show when={props.box.waited()}>
    <div class="kept-draft-notice" role="status">{t("kept-text-draft")}{" "}
      <button type="button" class="kept-draft-saved" onClick={() => props.box.drop()}>{t("kept-text-show-saved")}</button></div>
  </Show>;
}
