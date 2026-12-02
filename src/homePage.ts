import { msg } from "./i18n";
// Graph home page: the ONE answer to "which page is home" (I-12). OG reads
// config.edn `:default-home {:page "..."}` (state/get-default-home) and keeps it
// only while that page exists (container.cljs `get-default-home-if-valid`); the
// :home route then redirects there, else shows the Journals feed. `g h` and
// graph open without a saved session both land here. Nothing is ever created
// for a missing page.
import { backend } from "./backend";
import { graphMeta } from "./graphSession";
import { allPages, linkTarget, resolvedTarget } from "./pageIndex";
import { pageIdentityKey } from "./pageIdentity";
import { readOwned } from "./owned";
import { focusedSurfaceOwner } from "./focusedSurface";
import { current, open } from "./navigation";
import { pushToast } from "./toasts";

/** Configured home page name, trimmed (the backend keeps the config value
 *  untrimmed and drops only blank ones); null when none. O(1), no I/O. */
export function configuredHomePage(): string | null {
  return graphMeta()?.default_home?.trim() || null;
}

/** The page the sidebar's home entry shows INSTEAD of Journals: set only when the
 *  graph turned journals off (`:feature/enable-journals? false`) and its
 *  `:default-home` page exists (OG `container.cljs` `home-nav`: `(and page (not
 *  (enable-journals?)))`, `get-default-home-if-valid`). Journals stay on offer
 *  otherwise, so a graph with journals off and no valid home is not left with no
 *  way into them. While the page inventory has not loaded the page is taken as
 *  valid (no Journals flash on startup). O(1), no I/O. */
export function journalsReplacementHome(): string | null {
  if (graphMeta()?.enable_journals !== false) return null;
  const name = configuredHomePage();
  if (!name) return null;
  if (allPages() === undefined) return name;
  const link = linkTarget(name);
  if (link.path) return name;
  const target = resolvedTarget(link.name, link.kind);
  return target && target.kind !== "absent" ? name : null;
}

/** True when `routeName` names the home page `journalsReplacementHome` shows. */
export function isHomeRouteName(routeName: string, home: string): boolean {
  return pageIdentityKey(routeName) === pageIdentityKey(home);
}

/** What a home navigation did: `opened` the configured page; `unresolved` —
 *  none configured, the page no longer resolves, or its read failed (reported);
 *  `stale` — a graph rebind or a navigation of the focused route landed first. */
export type HomeOutcome = "opened" | "unresolved" | "stale";

/** Open the configured home page in place in the focused tab when it resolves
 *  and neither the graph binding, the focused pane/tab, nor that tab's route
 *  intent changed during the lookup. A name in the graph's journal title format
 *  resolves as that journal. "In place" matches master (GH #245/#276): it
 *  replaces the focused tab's route even when the tab is pinned (history keeps
 *  a Back entry). Graph open uses this only without a readable saved session;
 *  restored tabs retain their own routes (internal card 3x4). OG 0.10.9's
 *  container.cljs `main-content` resolves default-home on :home; Tine's multi-tab
 *  session restore is deliberately separate from that home navigation.
 *  Cost: one page read, which can wait for the backend's initial
 *  whole-graph parse — O(pages) — so on graph open the home page can land
 *  seconds after the landing on a large graph, or not at all if the user
 *  navigates first. Writes nothing to the graph (navigation schedules the
 *  usual session save). The name is read from `graphMeta` at call time, which
 *  follows an outside config.edn edit, a Settings choice and a rename of the
 *  home page without reopening the graph. */
export async function openConfiguredHomePage(): Promise<HomeOutcome> {
  const name = configuredHomePage();
  if (!name) return "unresolved";
  // Own the focused surface (router, active tab, route intent and route): an
  // A→B→A navigation or a focus move to another pane/tab showing an equal
  // route retires the read.
  const router = current();
  const owner = focusedSurfaceOwner();
  try {
    // A journal-titled home (OG resolves any page entity) opens that journal;
    // the classifier is the one `[[links]]` and favorites use.
    const link = linkTarget(name);
    const carriedPath = link.kind === "journal" || link.name !== name ? link.path : undefined;
    const read = await readOwned(owner, carriedPath ? backend().getPageByPath(carriedPath) : backend().getPage(link.name, link.kind));
    if (read.kind === "stale") return "stale";
    if (!read.value) return "unresolved";
    const path = carriedPath ?? (link.kind === "journal" && read.value.name !== link.name ? read.value.id : undefined);
    open({ name: read.value.name, pageKind: read.value.kind, ...(path ? { path } : {}) }, "here", { router, inPlace: true });
    return "opened";
  } catch (error) {
    if (!owner()) return "stale";
    pushToast(msg("home-page-couldn-t-open-the-home-page", { name: String(name), error: String(error) }), "error");
    return "unresolved";
  }
}

/** `g h`: the configured home page, else the Journals feed (OG's default home). */
export function goHome(): void {
  void openConfiguredHomePage().then((outcome) => {
    if (outcome === "unresolved") open({ kind: "journals" });
  });
}
