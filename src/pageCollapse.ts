import { feedNames, journalFeedTarget, loadedPageByPath, pageRoots, setCollapsedTrees } from "./document";
import { current as currentRouter, resolveRouteBlock } from "./navigation";
import { localDayKey } from "./journal";

function currentRoots(): string[] {
  const route = currentRouter().route();
  // OG falls back to date/today in the journal feed, rather than folding every
  // loaded historical day merely because it is visible in the same feed.
  if (route.kind === "journals") {
    const day = localDayKey();
    const slot = feedNames().find(name => journalFeedTarget(name)?.day === day);
    return slot ? [...pageRoots(slot)] : [];
  }
  if (route.kind !== "page") return [];
  // A zoomed block is the current outline, just as in OG's root-block walk.
  const zoom = resolveRouteBlock(route);
  if (zoom) return [zoom];
  return route.day !== undefined && route.path ? [...(loadedPageByPath(route.path)?.roots ?? [])] : [...pageRoots(route.name)];
}

export function setCurrentPageCollapsed(collapsed: boolean): void {
  setCollapsedTrees(currentRoots(), collapsed);
}

/** OG toggle-open!: any folded block => expand everything, otherwise fold. */
export function toggleCurrentPageCollapsed(): void {
  setCollapsedTrees(currentRoots());
}
