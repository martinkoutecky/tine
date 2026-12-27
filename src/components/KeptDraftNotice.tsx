import { Show, type JSX } from "solid-js";
import { t } from "../i18n";
import "../styles/unsavedRecovery.css";

/** What a kept box (../keptText.ts) shows over a text that is not the saved version. */
export function KeptDraftNotice(props: { say: "draft" | "changed" | "query-changed" | undefined; drop: () => void }): JSX.Element {
  return <Show when={props.say}>
    <div class="kept-draft-notice" role="status">{t(props.say === "changed" ? "kept-text-changed" : props.say === "query-changed" ? "kept-text-query-changed" : "kept-text-draft")}{" "}
      <button type="button" class="kept-draft-saved" onClick={() => props.drop()}>{t("kept-text-show-saved")}</button></div>
  </Show>;
}
