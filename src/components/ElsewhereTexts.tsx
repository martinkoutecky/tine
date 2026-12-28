// The part of "Unsaved work" for texts that are not the open graph's (src-tauri/src/root_identity_elsewhere.rs
// says which). They can be read, copied and thrown away, never opened or saved here. They are read when the
// list opens and after a removal, not while it stays open.
import { For, Show, createSignal, onCleanup, onMount } from "solid-js";
import { backend } from "../interface";
import type { ElsewhereText, ElsewhereTexts } from "../interface/ipc.gen";
import { t } from "../i18n";
import { bindingOwner, readOwned, writeOwned } from "../owned";
import { writeClipboardText } from "../actions";
import { keptPlaceName, placeOf } from "../keptText";
import { refreshKeptElsewhere } from "../rootRecoveryState";
import { dropRootRecoveryOffer } from "./RootRecoveryNotice";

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

/** `shown` says whether there is anything to list, for the panel around it. */
export function ElsewhereSection(props: { shown: (any: boolean) => void }) {
  const [graphs, setGraphs] = createSignal<ElsewhereTexts[]>([]);
  const [message, setMessage] = createSignal("");
  let alive = true;
  onCleanup(() => { alive = false; });
  const owner = bindingOwner(() => alive);
  const failed = (error: unknown) => {
    const token = error instanceof Error ? error.message : String(error);
    setMessage(token === "kept-elsewhere-back" ? t("unsaved-elsewhere-back")
      : token === "draft-recovery-owner-held" ? t("unsaved-elsewhere-held")
      : t("unsaved-elsewhere-failed", { error: token }));
  };
  const load = async () => {
    const read = backend().readKeptElsewhere;
    if (!read) return props.shown(false);
    try {
      const result = await readOwned(owner, read.call(backend()));
      if (result.kind !== "current") return;
      setGraphs(result.value);
      props.shown(result.value.length > 0);
    } catch (error) { if (alive) { failed(error); props.shown(false); } }
  };
  onMount(() => void load());
  const throwAway = async (kept: ElsewhereTexts) => {
    // The answer is about the files that were shown with the question.
    const { graph: { id }, files } = kept;
    const sure = await readOwned(owner, backend().confirm(
      t("unsaved-elsewhere-confirmation", { graph: graphName(kept), texts: kept.texts.map(textName).join(", ") }),
      { title: t("command-ui-unsaved-work"), okLabel: t("unsaved-recovery-throw-away"), cancelLabel: t("confirm-cancel") }));
    if (sure.kind === "stale" || !sure.value) return;
    setMessage("");
    try {
      // The texts are gone for the whole window, also when this panel was closed meanwhile.
      const result = await writeOwned(bindingOwner(), backend().throwAwayKeptElsewhere!(id, files));
      if (result.kind === "stale") return;
      // Nothing is left to offer; what the user put aside with "Not now" stays put aside.
      if (result.value) dropRootRecoveryOffer(id);
    } catch (error) { if (alive) failed(error); }
    await Promise.all([refreshKeptElsewhere(), alive ? load() : undefined]);
  };
  return <>
    <Show when={message()}><p role="status">{message()}</p></Show>
    <For each={graphs()}>{(kept) => <section class="unsaved-recovery-entry unsaved-elsewhere">
      <h3>{graphName(kept)}</h3>
      <p>{t("unsaved-elsewhere-help")}</p>
      <Show when={kept.graph.folder === null}><p>{t("unsaved-elsewhere-unnamed-help")}</p></Show>
      <For each={kept.texts}>{(text) => <Text text={text} />}</For>
      <button class="settings-btn" type="button" onClick={() => void throwAway(kept)}>{t("unsaved-recovery-throw-away")}</button>
    </section>}</For>
  </>;
}
