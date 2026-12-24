import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { graphNameRequest, type GraphNameRequest, type NewGraphMoves } from "../graphNamePrompt";
import { registerModalLayer } from "../actions/transientLayers";
import { refuseStaleWrite } from "../binding";
import { t } from "../i18n";
import { DialogActions } from "./DialogActions";

export function GraphNamePrompt() {
  return <Show when={graphNameRequest()}>{request => <NameForm request={request()} />}</Show>;
}

function NameForm(props: { request: GraphNameRequest }) {
  const request = props.request;
  onCleanup(() => request.finish(null));
  const [place, setPlace] = createSignal(request.place);
  const [name, setName] = createSignal(request.place.suggestion);
  const [acceptsAppStorage, setAcceptsAppStorage] = createSignal(false);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal<null | "create" | "move">(null);
  let root!: HTMLFormElement;
  let input: HTMLInputElement | undefined;
  let allow: HTMLButtonElement | undefined;
  // App storage is offered only as a second, explicit choice.
  const warning = () => place().inApp && !acceptsAppStorage();
  const cancel = () => { if (!busy()) request.finish(null); };
  onMount(() => {
    onCleanup(registerModalLayer({ id: "graph-name", root: () => root,
      dismiss: () => { cancel(); return true; } }));
  });
  createEffect(() => {
    if (warning()) allow?.focus();
    else { input?.focus(); input?.select(); }
  });
  const run = async (kind: "create" | "move", step: () => Promise<void>) => {
    if (busy()) return;
    if (graphNameRequest() !== request) return refuseStaleWrite("Graph creation");
    setBusy(kind); setError("");
    try { await step(); }
    catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally { setBusy(null); if (error()) input?.focus(); }
  };
  const move = (how: keyof NewGraphMoves) => run("move", async () => {
    const next = await request.moves?.[how]();
    if (!next) return;
    if (name() === place().suggestion) setName(next.suggestion);
    setPlace(next);
    if (how === "allowAccess" && next.inApp) setError(t("graph-name-prompt-access-still-off", { setting: next.ordinaryPermission ? "storage" : "all-files" }));
  });
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (warning()) void move("allowAccess");
    else void run("create", async () => request.finish(await request.create(place().dir, name())));
  };
  return <div class="modal-overlay graph-name-overlay" onClick={cancel}>
    <form ref={root} class="export-modal graph-name-prompt" role="dialog" aria-modal="true"
      aria-label={t("graph-name-prompt-create-a-new-graph")} onClick={event => event.stopPropagation()} onSubmit={submit}>
      <div class="export-head">{t("graph-name-prompt-create-a-new-graph")}</div>
      <Show when={!warning()} fallback={<div class="graph-app-storage">
        <p>{t("graph-name-prompt-app-storage-intro")}</p>
        <ul><li>{t("graph-name-prompt-app-storage-no-sync")}</li><li>{t("graph-name-prompt-app-storage-erased")}</li></ul>
        <Show when={!error()}><p>{t("graph-name-prompt-app-storage-instead")}</p></Show>
      </div>}>
        <label class="graph-name-field">{t("graph-name-prompt-graph-name")}<input ref={input} value={name()} disabled={!!busy()} aria-invalid={!!error()}
            aria-describedby={error() ? "graph-name-error" : undefined}
            onInput={event => { setName(event.currentTarget.value); setError(""); }} />
        </label>
        <Show when={request.moves}><p class="graph-name-place">
          <Show when={place().inApp} fallback={<>{t("graph-name-prompt-folder")} <bdi dir="ltr">{`${place().dir.replace(/\/+$/, "")}/${name()}`}</bdi></>}>
            {t("graph-name-prompt-in-app-storage")}</Show>
        </p></Show>
      </Show>
      <Show when={error()}><p id="graph-name-error" class="graph-name-error" role="alert">{error() === "wsl-rootfs" ? t("graph-wsl-rootfs-refused") : error()}</p></Show>
      <DialogActions
        aux={request.moves && <Show when={!warning()} fallback={
            <button type="button" class="export-btn-secondary" disabled={!!busy()} onClick={() => { setError(""); setAcceptsAppStorage(true); }}>{t("graph-name-prompt-use-app-storage")}</button>}>
          <button type="button" class="export-btn-secondary" disabled={!!busy()} onClick={() => void move(place().inApp ? "allowAccess" : "pickFolder")}>
            {place().inApp ? t("graph-name-prompt-allow-file-access") : t("git-clone-change-location")}</button>
        </Show>}
        cancel={<button type="button" class="export-btn-secondary" disabled={!!busy()} onClick={cancel}>{t("graph-name-prompt-cancel")}</button>}
        primary={<button ref={allow} type="submit" class="export-btn-primary" disabled={!!busy()}>{warning() ? t("graph-name-prompt-allow-file-access")
          : busy() === "create" ? t("graph-name-prompt-creating") : t("graph-name-prompt-create-graph")}</button>} />
    </form>
  </div>;
}
