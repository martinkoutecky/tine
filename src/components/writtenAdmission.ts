import { backend } from "../backend";
import { admitRead, loadedPage, loadRoutedPage, pageLoadRefusalMessage, pinPageNearViewport } from "../document";
import { t } from "../i18n";
import { pageTargetMatchesLoaded } from "../navigation";
import { graphOwner, readOwned, type Owner } from "../owned";
import { ownerPath, refreshPageIndex, resolvedTarget } from "../pageIndex";
import { file, writtenProposal, type Route } from "../routeTypes";

/** An unopened tab holds the spelling, not a file. One host read, plus
 * one proposal read only on a miss. Never follow a retitled path. */
export async function admitWrittenRoute(name: string, live: Owner,
  promote: (route: Extract<Route, { kind: "page" }>, admitted: boolean) => void,
  retry: (page: string) => void) {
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
      promote({ kind: "page", ...proposal }, false);
      return;
    }
    // Eviction runs inside loadRoutedPage. Until promotion the pane may
    // pin only an alias. Protect its owner without suppressing reloads.
    const release = pinPageNearViewport(() => page.name);
    try {
      const refusal = loadRoutedPage(page);
      if (refusal) {
        retry(refusal.page);
        throw new Error(pageLoadRefusalMessage(refusal));
      }
      const selected = file(page.id, page.name, page.kind);
      if (!pageTargetMatchesLoaded(selected, loadedPage(page.name))) throw new Error(t("written-open-unavailable"));
      if (owner()) promote({ kind: "page", ...selected }, true);
    } finally { release(); }
  });
}
