import { msg } from "../i18n";
import { batch } from "solid-js";
import { backend } from "../interface";
import { bindingOwner, graphOwner, readOwned, writeOwned, type Owner } from "../owned";
import type { PageFollower, PageLocation, RenameTarget } from "./dayDestination";
import { admitExit } from "./editorController";
import { flushAll, unpublishedPages } from "./host/wiring";
import { forgetPage, reloadDisposition, reloadPageIfStillSafe } from "./workingSet";
import { doc, loadedPage } from "./model";
import { invalidateUndoForPage } from "./history";
import { graphRewriteFrozen, tryFreezeGraphRewrite } from "./graphRewriteState";
import { pushToast } from "../toasts";
import { showRewriteRefusal } from "../renameRefusal";
import { releaseTitle } from "./typedTitle";
import { pageIdentityKey } from "../pageIdentity";
import type { RenameReport, RenameProbeText } from "../interface/ipc.gen";
import { graphMeta, setGraphMeta } from "../graphSession";
import { favoritesPublished } from "../favorites";
import { activeElement, isHTMLElementNode } from "../windowRealm";

/** `follow`: the rename's one map (`followRename`). `reopened`: the page the
 *  initiating dialog reopens under its new name itself. */
type RenameRefresh = (follow: PageFollower, reopened?: PageLocation) => void;
let refreshRenamedNavigation: RenameRefresh | null = null;

/** The app supplies route/index effects; the document intent owns the flush,
 * edit freeze, disk rewrite and the refresh of the pages it touched. */
export function installRenameRefreshHandler(handler: RenameRefresh): void {
  refreshRenamedNavigation = handler;
}

/** What `renamePageOnDisk` did. The backend's outcome when it ran; otherwise
 *  `busy` (another graph rewrite is in progress), `{ unsaved }` (the name of a
 *  loaded page whose edits could not be saved and the rename would change it:
 *  it is the renamed page or a namespace child, or `mentions` is true and its
 *  unsaved text references one of them) or `stale` (graph ownership retired
 *  first, or the target is no longer wanted: `RenameTarget.still`), all with nothing written; or
 *  `uncertain`: ownership retired after the backend call was made, so the
 *  rename may have committed and disk must be checked. */
export type DiskRename = RenameReport["outcome"] | "busy" | { unsaved: string; mentions: boolean } | "stale" | "uncertain";

/** Freeze user edits, save every pending edit, then ask the backend to rename
 * a page and rewrite references across the graph (merging into `mergeInto`,
 * the confirmed owner of `to`, when given). A page whose edits cannot be saved
 * blocks the rename only when the rename would change it (GH #535); any other
 * such page keeps its unsaved edits, and the backend refuses to rewrite its
 * file (that refusal rejects, naming the page: a stuck merge target, or a
 * stuck page whose file, not its unsaved text, references the old name).
 * Backend errors reject. After a rename or merge, drop the pages it moved under
 * their old names, reload the clean pages it rewrote (their undo is dropped),
 * and refresh navigation; every other loaded page keeps its state, unsaved
 * edits and undo included. `unchanged` touches nothing.
 * Cost grows with graph pages and references, plus one page read per loaded
 * rewritten page. A backend failure can require inspecting disk before
 * retrying. The rename's own write and its bookkeeping (forgetting moved
 * pages, reloading rewritten ones) are owned by the graph binding (R4), so a
 * repaint during the rename cannot skip them. The refresh retires every
 * display owner captured before it, so a caller that must act on success (open
 * the page, confirm) receives the display owner captured after the refresh
 * through `onRefreshed`. Navigation in that
 * callback shares the refresh batch, so views read only the final route. */
export async function renamePageOnDisk(
  from: string, to: string, target?: RenameTarget, mergeInto?: string, onRefreshed?: (owner: Owner) => void, saveFirst?: string,
): Promise<DiskRename> {
  if (graphRewriteFrozen()) return "busy";
  // A recovery click asks for the rename again, whatever wanted it first.
  const still = () => saveFirst !== undefined || target?.still?.() !== false;
  if (!still()) return "stale";
  // Blur is synchronous: commit the current editor buffer before closing the
  // write gate, with no await or input event between the two steps.
  const focused = typeof document !== "undefined" ? activeElement() : null;
  if (isHTMLElementNode(focused)) focused.blur();
  const release = tryFreezeGraphRewrite();
  if (!release) return "busy";
  const owner = bindingOwner();
  try {
    // Delayed intents now fail pageWritable even if they started before this.
    const exit = admitExit("graph-switch");
    if (!exit) return "busy";
    exit();
    if (!still()) return "stale"; // the blur committed other text
    const prepared = await unsavedPathsFor(from, to);
    if (prepared === "stale" || "unsaved" in prepared) return prepared;
    if (!owner()) return "stale";
    let result;
    try {
      result = await writeOwned(owner, backend().renamePage(from, to, "rename-page", target?.path ?? target?.expectedPath, mergeInto, prepared.paths, saveFirst, prepared.keys));
    } catch (error) {
      if (!owner() && !showRewriteRefusal(error)) pushToast(msg("graph-rewrite-rename-failed", { error: String(error) }), "error");
      throw error;
    }
    if (result.kind === "stale") return "uncertain";
    await refreshAfterRename(from, onRefreshed && target, result.value, onRefreshed);
    return result.value.outcome;
  } finally {
    release();
  }
}

/** A CLI rename is already published by this window's page host. Reuse the
 * same working-set and navigation refresh as a rename initiated here. */
export async function applyOwnerPageRename(rename: import("../interface/ipc.gen").OwnerPageRename): Promise<void> {
  await refreshAfterRename(rename.old, undefined, rename.report);
}

/** Model r6 O7: say how many sites the rename of `from` left as they were
 *  because they cannot spell their new name, and how many property keys it
 *  wrote in key spelling, with their files. A site may name a page under
 *  `from` (`A/x` in a rename of `A`), so the message names the rename, never
 *  a name per site. The backend's report is the one answer; nothing is
 *  re-derived here. One sticky toast per disposition, naming each file once. */
function reportSiteExceptions(from: string, report: RenameReport): void {
  const sites = report.site_exceptions ?? [];
  for (const [disposition, id] of [["unspellable", "graph-rewrite-unspellable-sites"], ["normalizedKey", "graph-rewrite-respelled-keys"]] as const) {
    const these = sites.filter((site) => site.disposition === disposition);
    if (!these.length) continue;
    const files = [...new Set(these.map((site) => site.path))].join(", ");
    pushToast(msg(id, { count: these.length, page: from, files }), "warn", { sticky: true });
  }
}

/** Take in the rename's config step (one answerer, `pages::commit_config`):
 *  it moved `:default-home` and `:favorites` (OG `rename-page-aux`) in its
 *  own transaction after the page operation. An own write raises no config
 *  event, so the window adopts the backend's answer; it computes nothing. */
function adoptConfigStep(page: string, step: Pick<RenameReport, "home_page" | "favorites" | "config_skipped">): void {
  if (step.config_skipped) pushToast(msg("graph-rewrite-config-skipped", { page, reason: step.config_skipped }), "warn", { sticky: true });
  const home = step.home_page;
  const meta = graphMeta();
  if (home && meta) setGraphMeta({ ...meta, default_home: home });
  if (step.favorites) favoritesPublished(step.favorites.names, step.favorites.page);
}

/** A title:: change renamed the page at `path` (formerly `old`). The backend
 *  moves config.edn's home and favorites to the new name and answers with
 *  them (FAV-RETITLE: the same Rust answerer as a rename); this window only
 *  adopts the answer. Idempotent: a repeat finds nothing left to move. */
export async function followPageIdentity(path: string, old: string): Promise<void> {
  const owner = bindingOwner();
  try {
    const result = await writeOwned(owner, backend().followPageIdentity(path, old));
    if (result.kind === "current") adoptConfigStep(old, result.value);
  } catch (error) {
    if (owner()) pushToast(msg("graph-rewrite-config-skipped", { page: old, reason: String(error) }), "warn", { sticky: true });
  }
}

/** `target`: the page the initiating dialog reopens under its new name (a CLI
 *  rename has no such control: every view of it follows instead). */
async function refreshAfterRename(from: string, target: PageLocation | undefined, report: RenameReport, onRefreshed?: (owner: Owner) => void): Promise<void> {
    reportSiteExceptions(from, report);
    if (report.outcome === "unchanged") return;
    // og 21a (master a8fd4230d): files mid-merge keep their old references.
    const skipped = report.skipped_conflicted_referrers ?? [];
    if (skipped.length) pushToast(msg("graph-rewrite-conflicted-referrers", { count: skipped.length, page: from, files: skipped.join(", ") }), "warn", { sticky: true });
    adoptConfigStep(from, report);
    const follow = followRename(report.renamed);
    releaseTitle(from); // it is the name now, or a later rename's
    const reloads = batch(() => {
      const pages = forgetRenamedPages(report);
      refreshRenamedNavigation?.(follow, target);
      onRefreshed?.(graphOwner());
      return pages;
    });
    await reloadRewrittenPages(reloads);
}

/** The rename's one answer for every view of a page (each pane's history,
 * closed tabs included, Recent, the sidebar): the backend's `renamed` map, old
 * name → the name it wrote, looked up by page identity and applied once. It
 * names reference-only namespace members too: the backend rewrote their
 * references. A page the map does not name stays, and so does a view pinned
 * to a file other than the one that moved; nothing is inferred from loaded
 * pages or name prefixes.
 * O(map) to build, O(1) per view. */
export function followRename(renamed: Readonly<RenameReport["renamed"]>): PageFollower {
  const byKey = new Map(renamed.map((page) => [pageIdentityKey(page.from), page]));
  return (view) => {
    const page = byKey.get(pageIdentityKey(view.name));
    if (!page || (view.path !== undefined && view.path !== page.path)) return null;
    return { name: page.to, pageKind: view.pageKind };
  };
}

/** Save every pending edit. The rename reads referring pages from disk, so an
 * edit that cannot be saved matters only on a page the rename would change:
 * the renamed page, a namespace child, or one whose unpublished text the
 * rename would rewrite (a reference that exists only in memory would be
 * missed). Whether it would is the backend's own rename answer
 * (`renameWouldChange`, one IPC per stuck page), never a frontend re-reading:
 * prose that merely contains the name does not count. Those refuse; for every
 * other stuck page the backend is handed the file its text was loaded from and
 * the host key it is held under, and leaves both alone: the host refuses, at
 * the rename's admission, to write the entry of such a key wherever its file
 * is then. Unknown host debt refuses; a graph switch during the ask answers
 * "stale". O(stuck pages' blocks) after the flush. */
async function unsavedPathsFor(from: string, to: string): Promise<{ paths: string[]; keys: string[] } | { unsaved: string; mentions: boolean } | "stale"> {
  const paths: string[] = [], keys: string[] = [];
  if (await flushAll()) return { paths, keys };
  const owner = bindingOwner();
  const renamed = pageIdentityKey(from);
  const rewritten = (name: string) => {
    const key = pageIdentityKey(name);
    return key === renamed || key.startsWith(`${renamed}/`);
  };
  const unpublished = await unpublishedPages();
  // The host could not say what it owes (stale binding, stopped host): any
  // page may be unsaved, so the rename refuses.
  if (!unpublished) return { unsaved: "a page", mentions: false };
  for (const { key, name } of unpublished) {
    // Host debt this window cannot read the text of: it may mention anything.
    if (!name) return { unsaved: key ?? "a page", mentions: false };
    if (rewritten(name)) return { unsaved: name, mentions: false };
    const texts = pageTexts(name);
    if (texts.length) {
      const answer = await readOwned(owner, backend().renameWouldChange(from, to, texts));
      if (answer.kind === "stale") return "stale";
      if (answer.value.some(Boolean)) return { unsaved: name, mentions: true };
    }
    const path = loadedPage(name)?.id;
    if (path) paths.push(path);
    if (key) keys.push(key);
  }
  return { paths, keys };
}

/** Everything a loaded page holds in memory: its header and every block. */
function pageTexts(name: string): RenameProbeText[] {
  const page = loadedPage(name);
  if (!page) return [];
  const org = page.format === "org";
  const texts: RenameProbeText[] = page.preBlock ? [{ raw: page.preBlock, org, preBlock: true }] : [];
  const visit = (id: string) => {
    const node = doc.byId[id];
    if (!node) return;
    texts.push({ raw: node.raw, org, preBlock: false });
    node.children.forEach(visit);
  };
  page.roots.forEach(visit);
  return texts;
}

/** The backend rewrote files through its self-write guard, which suppresses the
 * watcher, so each loaded touched page is stale. A renamed page, its file moved,
 * merge-trashed or kept, leaves the working set under its old name; the caller opens
 * the new one. Rewritten pages are returned for reload. Their undo is dropped either
 * way: replaying it would restore the pre-rename text. */
function forgetRenamedPages({ touched, renamed }: RenameReport): { name: string; path: string }[] {
  const reloads: { name: string; path: string }[] = [];
  const loadedByPath = new Map<string, (typeof doc.pages)[number]>();
  for (const page of doc.pages) {
    if (page.id !== undefined && !loadedByPath.has(page.id)) loadedByPath.set(page.id, page);
  }
  const named = new Set(renamed.map((page) => page.path));
  for (const page of touched) {
    const loaded = loadedByPath.get(page.path);
    if (!loaded) continue;
    if (page.moved || named.has(page.path)) {
      loadedByPath.delete(page.path);
      // A window may have typed again between the owner's admission and this
      // event. Keep such input under its old identity for guarded recovery.
      if (reloadDisposition(loaded.name) === "reload") forgetPage(loaded.name);
    }
    else {
      invalidateUndoForPage(loaded.name);
      reloads.push({ name: loaded.name, path: page.path });
    }
  }
  return reloads;
}

/** Reload each rewritten page from disk while it is still clean; one that
 * cannot be re-read is dropped from the working set instead. Edits are frozen,
 * so none was edited during the rename; a page edited anyway keeps its edit
 * and its guarded save meets the rewrite as an ordinary conflict. */
async function reloadRewrittenPages(pages: readonly { name: string; path: string }[]): Promise<void> {
  const owner = bindingOwner();
  await Promise.all(pages.map(async (page) => {
    const current = () => owner() && loadedPage(page.name)?.id === page.path;
    try {
      const result = await readOwned(owner, backend().getPageByPath(page.path));
      if (result.kind === "stale" || !current()) return;
      if (result.value) {
        reloadPageIfStillSafe(page.name, result.value);
        return;
      }
    } catch {
      // Fall through: a page that cannot be re-read must not stay stale.
    }
    // Unreadable or gone: drop the clean stale copy so the next view reads disk.
    if (current() && reloadDisposition(page.name) === "reload") forgetPage(page.name);
  }));
}
