// Whether Android would erase the open graph with an app, the one-time notice
// about it, and the old copy a move leaves behind.
import { graphScopedSignal, refuseStaleWrite } from "./binding";
import { graphMeta } from "./graphSession";
import { t, msg } from "./i18n";
import { backend } from "./interface";
import { bindingOwner, readOwned, writeOwned } from "./owned";
import { platformKind } from "./platform";
import { pref, setPref } from "./prefs";
import { pushToast } from "./toasts";

interface GraphHomeState {
  /** What erases the graph: Tine's own storage, or a shared folder an app owns. */
  erasedWith: "app" | "shared" | null;
  /** The user was told, on this device, for this graph. */
  told: boolean;
  /** Where the graph was before it was moved here, until that folder is deleted. */
  oldCopy: string | null;
  /** What is left of an old copy whose deletion was cut short. */
  left: string | null;
}

/** Null until known, and always null outside Android. */
export const [graphHomeState, setGraphHome] = graphScopedSignal<GraphHomeState>("binding");

/** Read where the graph that just opened is. One platform read; on Android also
 * one native command, off the open path. */
export async function refreshGraphHome(): Promise<void> {
  const owner = bindingOwner();
  if (await platformKind() !== "android" || !owner()) return;
  try {
    const read = await readOwned(owner, backend().graphHome());
    if (read.kind === "stale") return;
    const { in_app_storage, removed_with_app, old_copy, left } = read.value;
    setGraphHome({
      erasedWith: in_app_storage ? "app" : removed_with_app ? "shared" : null,
      told: pref("graphHomeTold").includes(graphMeta()?.root), oldCopy: old_copy, left: left ?? null,
    });
  } catch { console.warn("Could not read where the graph is"); }
}

/** The user knows where this graph is: do not show the notice for it again. */
export function noteGraphHomeTold(): void {
  const root = graphMeta()?.root;
  if (!root) return;
  if (!pref("graphHomeTold").includes(root)) setPref("graphHomeTold", [...pref("graphHomeTold"), root]);
  const home = graphHomeState();
  if (home) setGraphHome({ ...home, told: true });
}

/** Delete `path`, the folder the open graph was moved out of or what is left of
 * it, after the user confirmed. A button that outlived its graph changes nothing and says so. */
export async function deleteOldGraphCopy(path: string): Promise<void> {
  const partial = graphHomeState()?.left === path;
  if (!partial && graphHomeState()?.oldCopy !== path) return refuseStaleWrite(t("graph-home-delete-old"));
  const owner = bindingOwner();
  try {
    const confirmed = await readOwned(owner, backend().confirm(t("graph-home-delete-old-confirm", { path }),
      { okLabel: t("graph-home-delete-old"), cancelLabel: t("confirm-cancel") }));
    if (confirmed.kind === "stale" || !confirmed.value) return;
    const deleted = await writeOwned(owner, backend().deleteOldGraphCopy(path));
    if (deleted.kind === "stale") return;
    if (deleted.value) pushToast(msg("graph-home-old-deleted"), "success");
    else pushToast(msg(partial ? "graph-home-left-kept" : "graph-home-old-changed", { path }), "error", { sticky: true });
  } catch (error) {
    pushToast(msg("graph-home-delete-old-failed", { error: String(error) }), "error");
  }
  if (owner()) await refreshGraphHome();
}
