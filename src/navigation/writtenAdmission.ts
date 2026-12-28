import { backend } from "../interface";
import { admitRead, flushPage, followPageIdentity, loadedPage, loadRoutedPage, pageLoadRefusalMessage, pinPageNearViewport, oneCopy, writtenProposal } from "../document";
import { t } from "../i18n";
import { adoptsPathRead, fromFile, fromRow, matches, ownerFilePath } from "../names";
import { bindingOwner, graphOwner, readOwned, type Owner } from "../owned";
import { pageIdentityKey } from "../pageIdentity";
import { refreshPageIndex } from "../pageIndex";
import type { PageLocation, Route } from "./routeTypes";
import type { PageRead } from "../types";
import { followPagesInNavigation, renamePageInNavigation } from "../ui";
import { rewritePageTargetAcrossPanes } from "./panes";
import { rewritePagesAcrossPanes } from "./session";

/** Follow a `title::` identity change into config.edn home and favorites (FAV-RETITLE).
 *  Spelling adoption of the same page identity is browsing and never writes config (D11). */
export function followChangedIdentity(from: PageLocation, to: PageLocation): void {
  const path = to.path;
  if (!path || from.pageKind !== "page" || pageIdentityKey(from.name) === pageIdentityKey(to.name)) return;
  const owner = bindingOwner();
  // The core reads the new name from the file, so ask once the file holds it.
  // (From a microtask: the loaded page is renamed after the views of it.)
  queueMicrotask(async () => {
    await flushPage(to.name);
    if (owner()) await followPageIdentity(path, from.name);
  });
}

/** Every view of `from`'s file (pane, tab, Recent, sidebar) goes on showing it as
 *  `to`. A view with a path shows that file; one with only a name shows the file
 *  that is loaded under it. */
export function followFileInViews(from: PageLocation, to: PageLocation): void {
  const loaded = loadedPage(from.name)?.id === from.path;
  const follow = (page: PageLocation) => (page.path ? page.path === from.path
    : loaded && page.name === from.name && page.pageKind === from.pageKind)
    && (page.name !== to.name || page.path !== to.path || page.pageKind !== to.pageKind) ? to : null;
  followPagesInNavigation(follow);
  rewritePagesAcrossPanes(follow);
}

/** Follow a resolved page read whose identity differs from `target`: path case/kind
 *  adoption, exact-path retitle (with config follow; refused while the window has text the file cannot take), pathless
 *  kind correction (leaving pathed twins alone), or pathless case/alias adoption
 *  (views only, never rewriting config). Returns true when navigation state changed. */
export function adoptPageRead(target: PageLocation,
  dto: (Pick<PageRead, "name" | "kind"> & { readonly id?: string }) | null,
  onPathlessName?: (name: string) => void): boolean {
  if (!dto) return false;
  if (target.path && dto.id) {
    const retitle = dto.id === target.path && dto.kind === target.pageKind && dto.name !== target.name;
    if (adoptsPathRead({ kind: "page", ...fromRow(target) }, dto as PageRead) || retitle) {
      const refusal = retitle ? oneCopy({ id: dto.id, name: dto.name }) : null;
      if (refusal) throw new Error(pageLoadRefusalMessage(refusal));
      const from = fromFile(target.path, target.name, target.pageKind);
      const to = fromFile(dto.id, dto.name, dto.kind);
      followFileInViews(from, to);
      followChangedIdentity(from, to);
      return true;
    }
  }
  if (!target.path && dto.id && dto.name === target.name && dto.kind !== target.pageKind) {
    const to = { name: dto.name, pageKind: dto.kind };
    followPagesInNavigation((p) => !p.path && p.name === target.name && p.pageKind === target.pageKind ? to : null);
    rewritePageTargetAcrossPanes(fromRow(target), to);
    return true;
  }
  if (!target.path && target.pageKind === "page" && dto.name !== target.name) {
    renamePageInNavigation(target.name, dto.name);
    onPathlessName?.(dto.name);
    return true;
  }
  return false;
}

/** Resolve the spelling at admission. One host read, plus
 * one proposal read only on a miss. Never follow a retitled path. */
export async function admitWrittenRoute(name: string, live: Owner,
  promote: (route: Extract<Route, { kind: "page" }>, admitted: boolean) => void,
  retry: (page: string, message: string) => void,
  claim?: (route: Extract<Route, { kind: "page" }>) => boolean) {
  const owner = graphOwner(live);
  const claimed = () => ownerFilePath(name, "page");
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
    const selected = fromFile(page.id, page.name, page.kind);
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
      if (!matches(loadedPage(page.name), selected)) throw new Error(t("written-open-unavailable"));
      if (owner()) promote(route, true);
    } finally { release(); }
  });
}
