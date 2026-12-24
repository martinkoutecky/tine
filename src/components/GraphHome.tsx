import { Show, createSignal, type JSX } from "solid-js";
import { deleteOldGraphCopy, graphHomeState, noteGraphHomeTold } from "../graphHome";
import { moveGraph } from "../graph";
import { graphTransitioning } from "../graphSession";
import { t } from "../i18n";

function MoveButton() {
  return <button class="settings-btn" disabled={graphTransitioning()} onClick={() => void moveGraph()}>{t("graph-home-move")}</button>;
}

/** Said once per graph: Android erases it with an app. Settings keeps saying it. */
export function GraphHomeNotice(): JSX.Element {
  return <Show when={!graphHomeState()?.told && graphHomeState()?.erasedWith}>{place =>
    <div class="root-recovery-notice" role="status" data-testid="graph-home-notice">
      <span>{t("graph-home-notice", { place: place() })}</span>
      <MoveButton />
      <button class="settings-btn" onClick={noteGraphHomeTold}>{t("root-recovery-not-now")}</button>
    </div>
  }</Show>;
}

/** The same in Settings → Graph, and what a move left behind. */
export function GraphHomeSetting(): JSX.Element {
  const [deleting, setDeleting] = createSignal(false);
  const remove = async (path: string) => {
    setDeleting(true);
    try { await deleteOldGraphCopy(path); }
    finally { setDeleting(false); }
  };
  const DeleteButton = (props: { path: string }) =>
    <button class="settings-btn" disabled={deleting() || graphTransitioning()} onClick={() => void remove(props.path)}>{t("graph-home-delete-old")}</button>;
  return <>
    <Show when={graphHomeState()?.erasedWith}>{place =>
      <div class="settings-hint" data-graph-home><p>{t("graph-home-notice", { place: place() })}</p><MoveButton /></div>
    }</Show>
    <Show when={graphHomeState()?.oldCopy}>{path =>
      <div class="settings-hint" data-graph-old-copy><p>{t("graph-home-old-copy", { path: path() })}</p><DeleteButton path={path()} /></div>
    }</Show>
    <Show when={graphHomeState()?.left}>{path =>
      <div class="settings-hint" data-graph-old-copy-left><p>{t("graph-home-old-left", { path: path() })}</p><DeleteButton path={path()} /></div>
    }</Show>
  </>;
}
