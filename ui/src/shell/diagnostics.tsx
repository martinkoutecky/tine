import { createSignal, For, Show } from "solid-js";
import { copyText, type Core, type Inspected, type Inspection } from "../channel";
import { say } from "../speech";
import { timeOf } from "../surface";
import type { Notices } from "./notices";
import { Action, openDialog, submission } from "./parts";
import "./diagnostics.css";

export function watchTyping(core: Core): void {
  // At most one sample per frame, from the first key. No key value, target or selection.
  let pending = false;
  document.addEventListener("keydown", (e) => {
    if (pending || !(e.target instanceof HTMLElement && e.target.isContentEditable)) return;
    pending = true;
    const began = timeOf(e);
    requestAnimationFrame(() => {
      pending = false;
      if (!document.hidden) core.measure("KeyToFrame", performance.now() - began);
    });
  }, true);
}

export function recentErrors(notices: Notices): void {
  openDialog(say("command.ui/recent-errors"), (close) => <>
    <Show when={notices.recent().length} fallback={<p>{say("trouble.none")}</p>}>
      <p>{say("trouble.review")}</p>
      <div class="recent-errors">
        <For each={notices.recent()}>{(n) => <p>
          {n.text} <Show when={n.count > 1}>×{n.count} </Show>
          <Action type="button" does={() => copyText(n.text)}>{say("notice.copy")}</Action>
        </p>}</For>
      </div>
    </Show>
    <div class="buttons"><button autofocus onClick={close}>{say("trouble.close")}</button></div>
  </>);
}

export function diagnostics(core: Core, notices: Notices): void {
  const [preview, show] = createSignal<Inspected>(null);
  const [busy, wait] = createSignal(false);
  const [status, sayWhat] = createSignal("");
  openDialog(say("command.ui/diagnostics"), (close) => {
    const submit = submission();
    const inspect = (action: Inspection): void => submit(async () => {
      wait(true);
      const result = await core.inspect(action).finally(() => wait(false));
      const saving = typeof action === "object" && "Save" in action;
      if (!result) return sayWhat(saving ? "" : say("trouble.busy")), false;
      if (!saving) show(result);
      if (action === "Clear") notices.clearRecent();
      sayWhat(!result[3] ? say(saving ? "trouble.saveFailed" : "trouble.failed") : saving ? say("trouble.saved") : action === "Clear" ? say("trouble.cleared") : "");
      return result[3];
    });
    const copy = (): Promise<boolean> => copyText(preview()![1], () => sayWhat(say("notice.notCopied")));
    inspect("Preview");
    return <div class="diagnostics">
      <p>{say("trouble.about")}</p>
      <Show when={preview()}>{(data) => <>
        <small>{say("trouble.legend")}</small>
        <pre tabindex="0">{data()[1]}</pre>
        <p><button disabled={busy()} onClick={() => inspect({ Logging: !data()[2] })}>{say(data()[2] ? "trouble.stop" : "trouble.start")}</button></p>
        <Show when={data()[2]}><p>{say("trouble.log")}</p></Show>
      </>}</Show>
      <span role="status">{status()}</span>
      <p><button onClick={() => core.tell("ShowDiagnostics")}>{say("trouble.folder")}</button></p>
      <div class="buttons">
        <button class="aside" disabled={busy()} onClick={() => inspect("Clear")}>{say("trouble.clear")}</button>
        <button onClick={close}>{say("trouble.close")}</button>
        <button disabled={busy() || !preview()} onClick={() => inspect({ Save: preview()![0] })}>{say("trouble.save")}</button>
        <Action class="yes" disabled={busy() || !preview()} does={copy} accepted={() => sayWhat(say("trouble.copied"))}>{say("trouble.copy")}</Action>
      </div>
    </div>;
  });
}
