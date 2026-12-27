import { Show } from "solid-js";
import { t } from "../i18n";
import { parserFailed } from "../text/parse";
import { DrawerBackground } from "./MobileDrawerShell";

/** What a window says when its block parser could not be loaded. */
export function ParserFailedNotice() {
  return (
    <Show when={parserFailed()}>
      <DrawerBackground class="parser-error-banner" blockedBy="any" role="alert">{t("app-the-block-renderer-failed-to-load")}</DrawerBackground>
    </Show>
  );
}
