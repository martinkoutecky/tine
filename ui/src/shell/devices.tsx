import { createSignal, type JSX, Show } from "solid-js";
import type { DeviceDifferences } from "../channel";
import { say, sayNumber } from "../speech";
import type { Frame } from "./frame";
import { openDialog, TextField } from "./parts";
import "./devices.css";

/** What would break the line, or turn the letters around it, is shown by its number. */
const shown = (path: string): string => path.replace(/[\p{Cc}\u2028-\u202e\u2066-\u2069]/gu, (sign) => `\\u${sign.charCodeAt(0).toString(16).padStart(4, "0")}`);

function Paths(props: { readonly title: string; readonly paths: readonly string[] }): JSX.Element {
  return (
    <Show when={props.paths.length}>
      <strong>{props.title} ({sayNumber(props.paths.length)})</strong>
      <pre dir="ltr">{props.paths.map(shown).join("\n")}</pre>
    </Show>
  );
}

function Differences(props: { readonly found: DeviceDifferences }): JSX.Element {
  const isSame = (): boolean => !props.found.only_here.length && !props.found.only_there.length && !props.found.different.length;
  return (
    <>
      <Show when={!props.found.here}><p>{say("devices.local")}</p></Show>
      <Show when={!props.found.there}><p>{say("devices.remote")}</p></Show>
      <Show when={!isSame()} fallback={<Show when={props.found.here && props.found.there}>{say("devices.same")}</Show>}>
        <div class="differences" tabindex="0">
          <Paths title={say("devices.here")} paths={props.found.only_here} />
          <Paths title={say("devices.there")} paths={props.found.only_there} />
          <Paths title={say("devices.different")} paths={props.found.different} />
        </div>
      </Show>
    </>
  );
}

/** Do two devices hold the same graph (chapter 12)? The report of one is pasted into the other. */
export function devices({ core, window }: Frame): void {
  let input!: HTMLTextAreaElement;
  let cancel: (() => void) | undefined;
  const [busy, setBusy] = createSignal(false);
  const [told, setTold] = createSignal("");
  const [found, setFound] = createSignal<DeviceDifferences>();
  const clear = (): void => {
    setTold("");
    setFound(undefined);
  };
  const copy = async (text: string, stable: boolean): Promise<void> => {
    const isThere = (await window.clipboard.put({ text, clip: null })) !== false;
    setTold(!isThere ? say("notice.notCopied") : say("trouble.copied") + (stable ? "" : " · " + say("devices.local")));
  };
  const ask = (pasted: string | null): void => {
    if (busy()) return;
    clear();
    setBusy(true);
    cancel = core.compare(pasted, async (answer) => {
      if (answer === "Invalid") setTold(say("devices.invalid"));
      else if (answer === "TooLarge") setTold(say("devices.large"));
      else if ("Differences" in answer) setFound(answer.Differences);
      else await copy(answer.Copy.text, answer.Copy.stable);
      setBusy(false);
    });
  };
  openDialog(() => say("command.graph/compare"), (close) => (
    <div class="devices">
      <p>{say("devices.about")}</p>
      <p><small>{say("devices.scope")}</small></p>
      <div class="buttons">
        {/* not `disabled`, which would take the focus from whoever has pressed it */}
        <button type="button" class="aside" aria-disabled={busy()} onClick={() => ask(null)}>{say("trouble.copy")}</button>
      </div>
      <label>{say("devices.paste")}
        <TextField lines label={say("devices.paste")} autofocus ref={input} dir="ltr" spellcheck={false} readOnly={busy()} rows={3} onInput={clear} />
      </label>
      <div role="status">
        {busy() ? say("devices.reading") : told()}
        <Show when={found()}>{(found) => <Differences found={found()} />}</Show>
      </div>
      <div class="buttons">
        <button type="button" onClick={close}>{say("trouble.close")}</button>
        <button type="button" class="yes" aria-disabled={busy()} onClick={() => ask(input.value)}>{say("devices.compare")}</button>
      </div>
    </div>
  ), () => cancel?.());
}
