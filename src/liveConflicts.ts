import { msg, render } from "./i18n";
// Concord live-draft conflicts (og 8e): an editor draft the page host could
// not save because its file changed on disk, as an object for the in-page
// resolver. The host keeps that draft's crash-recovery copy until the conflict
// is resolved, so the only draft is the open page's text, which the resolver
// reads at each review. Derived on every read; nothing here is stored.
import { createSignal, untrack } from "solid-js";
import { conflictReason, conflicts, journalDraft, loadedPage } from "./document";
import { conflictForPage, conflictQueue, syncConflicts } from "./conflictQueue";
import type { ConflictObject, PageKind } from "./interface/ipc.gen";

type LiveConflict = Omit<ConflictObject, "source"> & {
  source: "live-save";
  live: { base_rev: string | null;
    /** Moves when the host compared other texts: a review read before describes older ones. */
    readonly comparison: string | null };
};

export type ReviewConflict = (ConflictObject & { live?: never }) | LiveConflict;

function liveObject(name: string, path: string, kind: PageKind, live: LiveConflict["live"]): LiveConflict {
  return {
    id: `live:${path}`,
    source: "live-save",
    page_name: name,
    page_path: path,
    kind,
    sides: [
      { role: "mine", get label() { return render(msg("live-conflicts-your-unsaved-edits")); } },
      { role: "theirs", get label() { return render(msg("live-conflicts-the-file-on-disk-now")); }, path },
    ],
    live,
  };
}

/** The live-draft conflict to resolve at page `name` loaded from `path`, if
 *  any; none while its file is deleted. Tracks which texts the host compared,
 *  never the page's blocks, and copies none of them: only a review reads the
 *  draft (`liveConflictDraft`). O(1). */
export function liveConflictForPage(name: string, path: string | undefined): LiveConflict | undefined {
  const comparison = () => conflictReason(name)?.comparison ?? null;
  if (!path || !conflicts().includes(name) || !comparison()) return undefined;
  const page = untrack(() => loadedPage(name));
  return page && liveObject(name, path, page.kind, { base_rev: untrack(() => journalDraft(name).rev), get comparison() { return comparison(); } });
}

/** The one conflict the page at `name`/`path` resolves next (GH #800). A page
 *  can hold its own refused save AND a queued artifact (a sync copy, VCS
 *  markers, a duplicate day) at once. Every artifact fold refuses while the
 *  page holds unsaved input it has not reviewed (the native writers meet it as
 *  a changed-on-disk refusal), so the live draft's review comes FIRST: once it
 *  is resolved the page is clean and the artifact's panel follows. Showing the
 *  artifact first left its Apply refusing forever, the save conflict's review
 *  unreachable. Nothing is written by choosing; every version stays where it
 *  is (the draft in the host's drafts, the copy beside the page). */
export function pageConflictToResolve(name: string, path: string | undefined): ReviewConflict | undefined {
  return liveConflictForPage(name, path) ?? conflictForPage(path);
}

/** Every live-draft conflict, for the overview's "Unsaved drafts" group
 *  (master ConflictOverview). O(conflicts). */
export function liveConflictObjects(): LiveConflict[] {
  return conflicts().flatMap((name) => {
    const live = liveConflictForPage(name, loadedPage(name)?.id);
    return live ? [live] : [];
  });
}

/** THE count of items needing a decision, one answer for the sidebar badge,
 *  the Settings pointer and the Conflicts overview (master counts its one
 *  combined queue): the derived artifact queue, a copy whose page is gone
 *  (nothing else points at it), and every live-draft conflict.
 *  O(conflicts + records). */
export function pendingConflictCount(): number {
  return conflictQueue().length + syncConflicts().filter((c) => !c.base_path).length + liveConflictObjects().length;
}

/** GH #858: the conflict banner's Review asks the page's resolver to come
 *  into view. Review on the page already open used to do nothing, so on a long
 *  page scrolled down the resolver stayed above the viewport. Keyed by the
 *  page's file path; `at` lets a resolver that mounts just after the click
 *  (Review on another page opens it first) still answer it. */
const [reviewRequest, setReviewRequest] = createSignal<{ path: string; at: number } | null>(null);
export const conflictReviewRequest = reviewRequest;
export function requestConflictReview(path: string): void {
  setReviewRequest({ path, at: Date.now() });
}
let claimedReview = 0;
/** The first resolver to answer a request claims it; a later mount of the
 *  same page (another visit, another pane) does not jump again. */
export function claimConflictReview(request: { at: number }): boolean {
  if (request.at <= claimedReview) return false;
  claimedReview = request.at;
  return true;
}
