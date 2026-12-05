import { filePage } from "../routeTypes";
import { Rich } from "../i18n/Rich";
import { t, msg } from "../i18n";
import { For, Show, type JSX } from "solid-js";
import { conflictReason, conflicts, pageByName, resolveConflict } from "../document";
import { liveConflictForPage, requestConflictReview } from "../liveConflicts";
import { open } from "../navigation";
import { DiskOrMineChoice } from "./DiskOrMineChoice";

// Global save-conflict surface. The page host refuses to overwrite a file that
// changed on disk under this window's input (external edit / Syncthing) and
// keeps that input's crash-recovery copy; the page stays in `conflicts` until
// resolved, so it MUST be surfaced wherever the page lives (main view, journals
// feed, sidebar, or a query result). A page with a file is resolved in the
// in-page review, block by block, as in master: the bar offers "Review" and
// never a blind "Keep mine (overwrite)" for it. A page with no file of its own
// yet (a file appeared under its name), or whose file was deleted on disk
// (nothing to review against or open, GH #541), offers the two whole-page
// choices: Use disk version accepts the deletion, Keep mine recreates the file.
export function ConflictBar(): JSX.Element {
  return (
    <Show when={conflicts().length > 0}>
      <div class="conflict-stack">
        <For each={conflicts()}>
          {(name) => {
            const live = () => { const page = pageByName(name); return page?.id ? liveConflictForPage(name, page.id) : undefined; };
            return (
            <Show when={!live()} fallback={
              <div class="conflict-banner">
                <span class="conflict-msg"><Rich message={msg("conflict-bar-live-notice", { name })} /></span>
                <span class="conflict-actions">
                  <button class="conflict-btn" onClick={() => {
                  const c = live();
                  if (!c) return;
                  // Opens the page when it is not the current one (a no-op when it
                  // is), then brings its resolver into view (GH #858).
                  open(filePage(c.page_name, c.kind, c.page_path));
                  requestConflictReview(c.page_path);
                }}>{t("conflict-bar-review")}</button>
                </span>
              </div>
            }>
            <div class="conflict-banner">
              <span class="conflict-msg">
                <Rich message={msg("conflict-bar-unsaved-notice", { name, deleted: conflictReason(name)?.observedRev === null ? 1 : 0 })} /></span>
              <span class="conflict-actions">
                <DiskOrMineChoice buttonClass="conflict-btn"
                  onKeepMine={() => void resolveConflict(name, "mine")} onUseDisk={() => void resolveConflict(name, "disk")} />
              </span>
            </div>
            </Show>
          );}}
        </For>
      </div>
    </Show>
  );
}
