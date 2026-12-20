import { msg, t } from "./i18n";
/** Confirm, flush dirty pages, then restore backup.id; when is display text.
 * Native restore validates the snapshot, takes a safety snapshot, and may replace
 * graph pages, asset sidecars and config. A native failure may leave changed files
 * and recovery copies. A successful restore attempts a forced graph reload;
 * refresh runs only after that reload succeeds. Refusal or stale binding returns
 * silently; most errors toast and resolve, so resolution does not imply success.
 * Busy and transition state are managed here. Cost includes dirty pages, live and
 * snapshot file counts and bytes, and graph reload. */
import { backend, type BackupInfo } from "./interface";
import { bindingOwner, ownedWhen, readOwned, writeOwned } from "./owned";
import { bindHost, consumedAnswer, flushAll, tryFreezeGraphRewrite } from "./document";
import { loadGraphPath } from "./graph";
import { graphMeta } from "./graphSession";
import { pushToast } from "./toasts";
import { setGraphTransitioning } from "./ui";

/** Confirm and flush pending pages, then restore the selected snapshot. The
 * native restore may replace pages, journals, assets and config and can leave
 * changed files or recovery copies on failure. A successful restore force-
 * reloads the graph; refresh runs only after that reload succeeds. Refusal or
 * stale graph ownership returns silently. Most errors toast and resolve, so
 * completion is not proof of success. Cost follows dirty pages, live/snapshot
 * files and bytes, and graph reload. */
export async function restoreBackupFromSettings(
  backup: BackupInfo,
  when: string,
  setBusy: (busy: boolean) => void,
  refresh: () => void,
): Promise<void> {
  const owner = bindingOwner(), root = graphMeta()?.root ?? "";
  const ownsTransition = ownedWhen(() => owner() || (!!root && graphMeta()?.root === root));
  // Busy is held from the click, across the confirmation, so a second Restore
  // cannot start while the first one's dialog is open.
  setBusy(true);
  let transitioning = false;
  let unfreeze: (() => void) | null = null;
  try {
    const confirmed = await readOwned(owner, backend().confirm(
      t("backup-restore-confirmation", { when, files: String(backup.files) })
        + (backup.old_root ? "\n\n" + t("backup-old-location", { path: backup.old_root }) : ""),
      { okLabel: t("confirm-restore-backup"), cancelLabel: t("confirm-cancel") },
    ));
    if (confirmed.kind === "stale" || !confirmed.value) return;
    setGraphTransitioning(true);
    transitioning = true;
    unfreeze = tryFreezeGraphRewrite();
    if (!unfreeze) {
      pushToast(msg("graph-a-rename-is-still-running-switch"), "error");
      return;
    }
    if (!(await flushAll())) {
      if (owner()) pushToast(msg("backup-restore-some-pages-couldn-t-be-saved-resolve-conflicts"), "error");
      return;
    }
    if (!owner()) return;
    const restored = await writeOwned(owner, backend().restoreBackup(backup.id, "replace-page", consumedAnswer()));
    if (restored.kind === "stale") return;
    const { error, reloaded } = restored.value;
    // A stop that could not save every page restores nothing (the host keeps running).
    if (error && !reloaded) throw error;
    // The native stop ended the old session; a flush in loadGraphPath must
    // address the replacement host. Keep input frozen across this handoff.
    if (reloaded) await bindHost();
    unfreeze(); unfreeze = null;
    // The page host relaunched on the tree as it now is (after a partial
    // failure too): reload, which rebinds this window to it.
    const outcome = await loadGraphPath(root, { forceRefresh: true, transitionHeld: true });
    if (!ownsTransition()) return;
    if (outcome.kind !== "loaded" && outcome.kind !== "already_current") {
      pushToast(msg("backup-restore-snapshot-restored-but-the-graph-couldn-t-be"), "error");
      return;
    }
    if (error) {
      pushToast(msg("backup-restore-restore-failed-part-way", { error: String(error) }), "error", { sticky: true });
      return;
    }
    pushToast(msg("backup-restore-restored-snapshot-from", { when: String(when) }), "success");
    refresh();
  } catch (error) {
    pushToast(msg("backup-restore-restore-failed", { error: String(error) }), "error");
  } finally {
    unfreeze?.();
    if (transitioning && ownsTransition()) setGraphTransitioning(false);
    setBusy(false);
  }
}
