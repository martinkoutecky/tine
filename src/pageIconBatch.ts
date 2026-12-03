import { msg } from "./i18n";
import { batch as batchUpdates } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { backend } from "./backend";
import { graphOwner, readOwned } from "./owned";
import { graphEpoch } from "./graphSession";
import { changed, iconChangeKey } from "./changeKeys";
import { clearOnBindingInvalidated } from "./binding";
import { isQuickCaptureWindow } from "./windowRole";
import { loadedPage, pageByName, pageHeaderProperties } from "./document";
import { pushToast } from "./toasts";
import { PAGE_ICON_PROPERTIES } from "./pageIconImage";
import { linkTarget, type LinkDestination } from "./pageIndex";

// Inline page-icon lookups, made cheap for icon-heavy pages. Every icon property
// requested in the same microtask tick is coalesced into ONE page_icons IPC, each
// destination is fetched at most ONCE per icon-key revision, and a batch whose
// answers match what is shown does NOT touch the signal, so the common case (few/no
// icon pages, e.g. a 2000-block page of plain refs) costs one IPC and zero
// re-renders. A publication keeps the shown icons until their fresh answer lands
// (no flash of every icon on each save).
// A plain reactive read (not createResource-per-ref) keeps the per-reference cost
// to a signal read + object lookup for unloaded pages. Loaded pages use the
// reactive parser-owned header (O(header bytes), no IPC), including unsaved
// edits. Unloaded names refresh on matching property publications or full
// invalidations, in one batch per microtask.
let cacheRev = -1;
type IconRequest = { revision: string; name: string; path: string | undefined };
const [iconMap, setIconMap] = createStore<Record<string, string | undefined>>({});
const requested = new Map<string, IconRequest>();
let pending = new Map<string, IconRequest>();
let scheduled = false;
clearOnBindingInvalidated(() => { requested.clear(); pending.clear(); cacheRev = -1; setIconMap(reconcile({})); });

function ensureRev() {
  const epoch = graphEpoch();
  if (epoch !== cacheRev) {
    setIconMap(reconcile({})); // new graph: drop the previous graph's icons
    cacheRev = epoch;
    requested.clear();
    pending.clear();
  }
  return epoch;
}

function flush() {
  scheduled = false;
  if (!pending.size) return;
  const revisions = pending;
  pending = new Map();
  // Before the window's graph is bound (a sidebar ref restored at launch)
  // page_icons refuses with no-graph/missing-graph-binding: a transient state,
  // not a failure. The binding bumps graphEpoch, which re-requests them.
  if (backend().graphBindingGeneration() === 0) {
    for (const key of revisions.keys()) requested.delete(key);
    return;
  }
  const batchRev = cacheRev;
  const owner = graphOwner(() => graphEpoch() === batchRev);
  const names: string[] = [];
  const files: [string, string][] = [];
  for (const [key, { name, path }] of revisions) {
    if (path === undefined) names.push(name);
    else files.push([key, path]);
  }
  const icons = files.length ? backend().pageIcons(names, Object.fromEntries(files)) : backend().pageIcons(names);
  void readOwned(owner, icons)
    .then((result) => {
      if (result.kind === "stale") return;
      const map = result.value;
      // Publish only changed names. No dictionary copy or unrelated reader
      // notification when one icon arrives in a later scroll batch.
      batchUpdates(() => {
        for (const [key, request] of revisions) {
          if (requested.get(key) !== request || changed(iconChangeKey(request.name)) !== request.revision) continue;
          const value = map[request.path ? key : request.name];
          if (value !== iconMap[key]) setIconMap(key, value);
        }
      });
    })
    .catch(() => {
      if (!owner()) return;
      for (const [key, request] of revisions) if (requested.get(key) === request) requested.delete(key);
      pushToast(msg("page-icon-ui-could-not-load-page-icons-they-will-retry-when"), "error");
    });
}

/** Reactive: the referenced page's icon (`tine.icon::`, else `icon::`) or "". Reading it
 *  lazily enqueues a batched fetch; the value fills in once the batch resolves.
 *  A window granted no graph read (Quick Capture) shows no icon for an unloaded
 *  page and does not ask. */
export function pageIcon(name: string, target = linkTarget(name)): string {
  const { path } = target;
  const page = loadedIconPage(target);
  if (page) return loadedIconProperty(page)?.value ?? "";
  if (isQuickCaptureWindow()) return "";
  ensureRev();
  // Physical paths need distinct batch keys even when their display names match.
  const key = path ? `\0${path}` : name;
  const lookup = path ? target.name : name;
  const revision = changed(iconChangeKey(lookup));
  if (requested.get(key)?.revision !== revision) {
    const request = { revision, name: lookup, path };
    requested.set(key, request);
    pending.set(key, request);
    if (!scheduled) {
      scheduled = true;
      queueMicrotask(flush);
    }
  }
  return iconMap[key] ?? "";
}

function loadedIconPage(target: LinkDestination) {
  if (target.path) return loadedPage({ path: target.path });
  const page = pageByName(target.name);
  return page?.kind === target.kind && (page.kind === "page" || !page.id) ? page : undefined;
}

/** Loaded-page lookup, with the shared policy's property precedence
 *  (`tine.icon::`, then the OG-compatible `icon::`). */
export function readPageIconProperty(page: string | ReturnType<typeof pageByName>): string {
  return loadedIconProperty(typeof page === "string" ? pageByName(page) : page)?.value ?? "";
}

/** The first nonblank value of `property`, as the native index picks it
 *  (`page_icons.rs` `pre_block_icon`); repeats come only from outside edits. */
function loadedIconProperty(page: ReturnType<typeof pageByName>) {
  if (!page) return undefined;
  const properties = pageHeaderProperties(page);
  for (const property of PAGE_ICON_PROPERTIES) {
    for (const [candidate, value] of properties) {
      if (candidate.toLowerCase() === property && value.trim()) return { property, value: value.trim() };
    }
  }
  return undefined;
}

/** The property currently supplying a loaded page's icon (first nonblank in
 *  policy order), or "" when it has none. The menu edits this one in place so a
 *  page written for OG (`icon:: 🏁`) keeps a single, OG-visible property. */
export function pageIconPropertyInUse(name: string): string {
  return loadedIconProperty(pageByName(name))?.property ?? "";
}

/** Relative icon images resolve from the selected file. */
export function pageIconOwnerPath(name: string): string {
  const target = linkTarget(name);
  return target.path ?? loadedIconPage(target)?.id ?? "";
}

