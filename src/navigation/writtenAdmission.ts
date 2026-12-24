import { backend } from "../interface";
import { admitRead, followPageIdentity, loadedPage, loadRoutedPage, type PageFollower, pageLoadRefusalMessage, pinPageNearViewport, rekeyPageIdentityByPath, writtenProposal } from "../document";
import { t } from "../i18n";
import { adoptsPathRead, fromFile, fromRow, matches, ownerFilePath } from "../names";
import { graphOwner, readOwned, type Owner } from "../owned";
import { pageIdentityKey } from "../pageIdentity";
import { refreshPageIndex } from "../pageIndex";
import type { PageLocation, Route } from "./routeTypes";
import type { PageRead } from "../types";
import { followPagesInNavigation, renamePageInNavigation } from "../ui";
import { rewritePagesAcrossPanes, rewritePageTargetAcrossPanes } from "./panes";

/** Follow a `title::` identity change into config.edn home and favorites (FAV-RETITLE).
 *  Spelling adoption of the same page identity is browsing and never writes config (D11).
 *  With `block`, only that block of the page has a new key: every route and sidebar card that shows it follows. */
export function followChangedIdentity(from: PageLocation & { block?: string }, to: PageLocation & { block?: string }): void {
  if (from.block) {
    const follow: PageFollower = (page) => page.block === from.block ? { ...page, block: to.block } : null;
    followPagesInNavigation(follow);
    rewritePagesAcrossPanes(follow);
  } else if (to.path && from.pageKind === "page" && pageIdentityKey(from.name) !== pageIdentityKey(to.name))
    void followPageIdentity(to.path, from.name);
}

/** Follow a resolved page read whose identity differs from `target`: path case/kind
 *  adoption, exact-path retitle (with config follow and active-edit refusal), pathless
 *  kind correction (leaving pathed twins alone), or pathless case/alias adoption
 *  (views only, never rewriting config). Returns true when navigation state changed. */
export function adoptPageRead(target: PageLocation,
  dto: (Pick<PageRead, "name" | "kind"> & { readonly id?: string }) | null,
  onPathlessName?: (name: string) => void): boolean {
  if (!dto) return false;
  if (target.path && dto.id) {
    const retitle = dto.id === target.path && dto.kind === target.pageKind && dto.name !== target.name;
    if (adoptsPathRead({ kind: "page", ...fromRow(target) }, dto as PageRead) || retitle) {
      if (retitle && !rekeyPageIdentityByPath(dto.id, dto.name) && loadedPage(target.name)?.id === dto.id)
        throw new Error("The selected physical page has an active edit or conflicting identity.");
      const from = fromFile(target.path, target.name, target.pageKind);
      const to = fromFile(dto.id, dto.name, dto.kind);
      renamePageInNavigation(from, to);
      followChangedIdentity(from, to);
      rewritePageTargetAcrossPanes(from, to);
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
