import { backend } from "../backend";
import { admitRead, loadedPage, loadRoutedPage, pageLoadRefusalMessage, pinPageNearViewport } from "../document";
import { t } from "../i18n";
import { pageTargetMatchesLoaded } from "./router";
import { graphOwner, readOwned, type Owner } from "../owned";
import { ownerPath, refreshPageIndex, resolvedTarget } from "../pageIndex";
import { file, writtenProposal, type Route } from "../routeTypes";

/** Resolve the spelling at admission. One host read, plus
 * one proposal read only on a miss. Never follow a retitled path. */
export async function admitWrittenRoute(name: string, live: Owner,
  promote: (route: Extract<Route, { kind: "page" }>, admitted: boolean) => void,
  retry: (page: string, message: string) => void,
  claim?: (route: Extract<Route, { kind: "page" }>) => boolean) {
  const owner = graphOwner(live);
  const claimed = () => ownerPath(resolvedTarget(name));
  await admitRead(owner, async () => {
    const read = await readOwned(owner, backend().getPage(name));
    if (read.kind === "stale") return { page: null };
    const page = read.value;
    if (page) return { page };
    const fresh = await readOwned(owner, backend().writtenProposal(name));
    if (fresh.kind === "stale") return { page: null };
    const proposal = fresh.value && writtenProposal(fresh.value);
    // A stale alias owner would hide the new blank page.
    if (proposal && !proposal.path && owner() && claimed()) await refreshPageIndex();
    return { page, proposal };
  }, ({ page }) => page ? [name, page.name] : [name], ({ page, proposal }) => {
    if (!page) {
      if (!proposal || (!proposal.path && claimed())) throw new Error(t("written-open-unavailable"));
      const route = { kind: "page" as const, ...proposal };
      if (!claim || claim(route)) promote(route, false);
      return;
    }
    const selected = file(page.id, page.name, page.kind);
    const route = { kind: "page" as const, ...selected };
    if (claim && !claim(route)) return;
    // Eviction runs inside loadRoutedPage. Until promotion the pane may
    // pin only an alias. Protect its owner without suppressing reloads.
    const release = pinPageNearViewport(() => page.name);
    try {
      const refusal = loadRoutedPage(page);
      if (refusal) {
        const message = pageLoadRefusalMessage(refusal);
        retry(refusal.page, message);
        throw new Error(message);
      }
      if (!pageTargetMatchesLoaded(selected, loadedPage(page.name))) throw new Error(t("written-open-unavailable"));
      if (owner()) promote(route, true);
    } finally { release(); }
  });
}
