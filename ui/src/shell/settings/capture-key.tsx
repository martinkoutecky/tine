// Whether the key for captures holds in the whole system; where it doesn't, why, and on Linux how he can give his
// system one (chapter 15).
import { Action } from "../parts";
import { createSignal, type JSX, type Setter, Show as When } from "solid-js";
import { copyText, type CaptureKey } from "../../channel";
import { say } from "../../speech";

const [captureKey, isNow] = createSignal<CaptureKey>("None");
export const takeCaptureKey: Setter<CaptureKey> = isNow;

const isLinux = /Linux/.test(navigator.platform);

export function CaptureKeySays(): JSX.Element {
  const says = (): string => {
    const now = captureKey();
    if (now === "None" && !isLinux) return "";
    if (typeof now === "string") return say(`capture.key.${now}`);
    return now.Not === null ? say("capture.key.Not") : say("capture.key.NotFor", { why: now.Not });
  };
  return (
    <p class="note" role="status">
      {says()}
      <When when={isLinux && captureKey() !== "Holds"}>
        {" "}
        <code>{say("capture.key.command")}</code> <Action does={() => copyText(say("capture.key.command"))}>{say("notice.copy")}</Action>
      </When>
    </p>
  );
}
