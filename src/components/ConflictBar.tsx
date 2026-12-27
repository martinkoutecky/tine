import { Rich } from "../i18n/Rich";
import { t, msg } from "../i18n";
import { For, Show, type JSX } from "solid-js";
import { answerTaken, conflictReason, conflicts, loadedPage, resolveConflict, takenWords } from "../document";
import { liveConflictForPage, requestConflictReview } from "../liveConflicts";
import { open } from "../navigation";
import { fromFile as file } from "../names";
import { DiskOrMineChoice } from "./DiskOrMineChoice";

// Global save-conflict surface. The page host refuses to overwrite a file that
// changed on disk under this window's input (external edit / Syncthing) and
// keeps that input's crash-recovery copy; the page stays in `conflicts` until
// resolved, so it MUST be surfaced wherever the page lives (main view, journals
// feed, sidebar, or a query result). Every conflict offers the two whole-page
// choices (GH #1090). One with a file on disk also offers "Review", the in-page
// block-by-block resolver; one with no file (a file appeared under a page that
// had none, or the file was deleted, GH #541) has nothing to review: there Use
// disk version accepts the deletion and Keep mine recreates the file.
export function ConflictBar(): JSX.Element {
  return (
    <Show when={conflicts().length + takenWords().length > 0}>
      <div class="conflict-stack">
        <For each={conflicts()}>
          {(name) => {
            const live = () => liveConflictForPage(name, loadedPage(name)?.id);
            return (
              <div class="conflict-banner">
                <span class="conflict-msg">
                  <Rich message={live() ? msg("conflict-bar-live-notice", { name })
                    : conflictReason(name)?.kind === "not-removed" ? msg("conflict-bar-not-removed-notice", { name })
                    : msg("conflict-bar-unsaved-notice", { name, deleted: conflictReason(name)?.observedRev === null ? 1 : 0 })} /></span>
                <span class="conflict-actions">
                  <Show when={live()}>
                    <button class="conflict-btn" onClick={() => {
                      const c = live();
                      if (!c) return;
                      // Opens the page when it is not the current one (a no-op when it
                      // is), then brings its resolver into view (GH #858).
                      open(file(c.page_path, c.page_name, c.kind));
                      requestConflictReview(c.page_path);
                    }}>{t("conflict-bar-review")}</button>
                  </Show>
                  <DiskOrMineChoice buttonClass="conflict-btn"
                    onKeepMine={() => void resolveConflict(name, "mine")} onUseDisk={() => void resolveConflict(name, "disk")} />
                </span>
              </div>
            );
          }}
        </For>
        {/* Nothing waits for this answer: the page is what the other program wrote. */}
        <For each={takenWords()}>
          {({ name, blocks }) => (
            <div class="conflict-banner conflict-quiet" role="status">
              <span class="conflict-msg">
                {t("conflict-bar-taken", { name, words: shortened(blocks[0]), more: blocks.length - 1 })}</span>
              <span class="conflict-actions">
                <button class="conflict-btn" onClick={() => void answerTaken(name, true)}>{t("conflict-bar-put-back")}</button>
                <button class="conflict-btn" onClick={() => void answerTaken(name, false)}>{t("conflict-bar-leave-out")}</button>
              </span>
            </div>
          )}
        </For>
      </div>
    </Show>
  );
}

function shortened(block: string): string {
  const words = block.trim().replace(/\s+/g, " ");
  return words.length > 120 ? `${words.slice(0, 120).trimEnd()}…` : words;
}
