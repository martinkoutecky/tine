// The part of "Unsaved work" for texts that are not the open graph's (src-tauri/src/root_identity_elsewhere.rs
// says which). They can be read and copied, never opened, saved or removed here. They are read when the list
// opens, not while it stays open.
import { For, Show, createSignal, onCleanup, onMount } from "solid-js";
import { backend } from "../interface";
import type { ElsewhereText, ElsewhereTexts } from "../interface/ipc.gen";
import { t } from "../i18n";
import { bindingOwner, readOwned, writeOwned } from "../owned";
import { graphMeta } from "../graphSession";
import { writeClipboardText } from "../actions";
import { keptPlaceName, placeOf } from "../keptText";
import { setReminder } from "./RootRecoveryNotice";

const textName = (text: ElsewhereText) =>
  text.page ?? (text.unreadable !== null ? text.unreadable : keptPlaceName({ place: placeOf(text.place) }));
const graphName = ({ graph }: ElsewhereTexts) =>
  graph.folder === null ? t("unsaved-elsewhere-unnamed") : t("unsaved-elsewhere-graph", { name: graph.name ?? "", folder: graph.folder });

function Text(props: { text: ElsewhereText }) {
  const [message, setMessage] = createSignal("");
  const copy = (text: string) => void writeClipboardText(text)
    .then(() => setMessage(t("kept-text-copied")), () => setMessage(t("kept-text-not-copied")));
  return <Show when={props.text.unreadable === null} fallback={<p role="alert">{t("unsaved-elsewhere-unreadable", { file: props.text.unreadable ?? "" })}</p>}>
    <h4>{textName(props.text)}</h4>
    <Show when={props.text.earlier}><p>{t("unsaved-elsewhere-earlier")}</p></Show>
    <Show when={props.text.text !== null} fallback={<p>{t("unsaved-elsewhere-deletion")}</p>}>
      <pre tabIndex={0}>{props.text.text}</pre>
      <button class="settings-btn" type="button" onClick={() => copy(props.text.text ?? "")}>{t("unsaved-recovery-copy-draft")}</button>
      <p role="status">{message()}</p>
    </Show>
  </Show>;
}

function Reminder(props: { kept: ElsewhereTexts; failed: (error: unknown) => void }) {
  const [busy, setBusy] = createSignal(false);
  const [on, setOn] = createSignal(props.kept.graph.remind !== false);
  const change = async (box: HTMLInputElement) => {
    const { id, folder } = props.kept.graph, remind = box.checked;
    setBusy(true);
    try {
      // The notice follows also when this panel was closed meanwhile.
      const result = await writeOwned(bindingOwner(), backend().remindOfKeptElsewhere!(id, remind));
      if (result.kind === "stale") return;
      setOn(remind);
      setReminder({ id, old_root: folder ?? "" }, remind);
    } catch (error) { box.checked = on(); props.failed(error); }
    finally { setBusy(false); }
  };
  return <p><label><input type="checkbox" checked={on()} disabled={busy()} onChange={(event) => void change(event.currentTarget)} /> {t("unsaved-elsewhere-remind")}</label></p>;
}

/** `shown` says whether there is anything to list, for the panel around it. */
export function ElsewhereSection(props: { shown: (any: boolean) => void }) {
  const [graphs, setGraphs] = createSignal<ElsewhereTexts[]>([]);
  const [message, setMessage] = createSignal("");
  let alive = true;
  onCleanup(() => { alive = false; });
  const failed = (error: unknown) => {
    if (alive) setMessage(t("unsaved-elsewhere-failed", { error: error instanceof Error ? error.message : String(error) }));
  };
  onMount(async () => {
    const read = backend().readKeptElsewhere;
    // Which texts are another graph's is asked from an open one.
    if (!read || !graphMeta()) return props.shown(false);
    try {
      const result = await readOwned(bindingOwner(() => alive), read.call(backend()));
      if (result.kind !== "current") return;
      setGraphs(result.value);
      props.shown(result.value.length > 0);
    } catch (error) { failed(error); if (alive) props.shown(false); }
  });
  return <>
    <Show when={message()}><p role="status">{message()}</p></Show>
    <For each={graphs()}>{(kept) => <section class="unsaved-recovery-entry unsaved-elsewhere">
      <h3>{graphName(kept)}</h3>
      <p>{t("unsaved-elsewhere-help")}</p>
      <Show when={kept.graph.folder === null}><p>{t("unsaved-elsewhere-unnamed-help")}</p></Show>
      <Show when={kept.graph.remind !== null}><Reminder kept={kept} failed={failed} /></Show>
      <For each={kept.texts}>{(text) => <Text text={text} />}</For>
    </section>}</For>
  </>;
}
