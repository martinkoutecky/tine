import { backend } from "../interface";
import { captureBinding } from "../binding";
import { authoredBlockId } from "../document";
import { editingId } from "../editorController";
import type { CurrentPage } from "../interface/ipc.gen";
import { ownedWhen, readOwned, readOwnedResource } from "../owned";
import { isBlockRefUuid } from "../blockIdentity";
import { blockLink, pageLink } from "./deepLinks";
import { focusedRouter as currentRouter } from "./panes";
import { routedPage } from "./open";
import { activeElement, activeWindowId } from "../windowRealm";

/** Snapshot the most recently focused graph window's active pane, whether or not
 * Tine has OS focus now (the asking script's app usually has it). O(route/URL bytes + DOM depth),
 * no graph I/O, mutation or rendering. The block link is the editing block's
 * authored `id::` only: a runtime key changes at the next load and would be a
 * link that silently stops resolving. Another pane's retained edit is not focus. */
export function currentPage(graphId: string): CurrentPage {
  const router = currentRouter(activeWindowId());
  const route = router.route();
  const page = routedPage(route);
  if (!page && route.kind !== "journals") return { kind: "no-current-page", reason: "not-page" };
  const element = activeElement();
  const block = element?.closest("[data-block-id]");
  const key = block?.getAttribute("data-block-id");
  const editing = key && key === editingId()
    && element?.closest("[data-pane-id]")?.getAttribute("data-pane-id") === router.paneId;
  const name = page ? page.name
    : editing ? element?.closest("[data-page-name]")?.getAttribute("data-page-name") : null;
  if (name) {
    const authored = editing && key ? authoredBlockId(key) : null;
    const block_url = authored && isBlockRefUuid(authored) ? blockLink(authored) : null;
    return { kind: "current-page", name, url: pageLink(name, graphId), block_url };
  }
  return { kind: "no-current-page", reason: "journals" };
}

/** One frontend answer per current binding request. Subscription belongs to
 * App's mount and is disposed even if registration completes after unmount. */
export function subscribeCurrentPage(): () => void {
  const api = backend().tineLinks;
  let alive = true;
  let stop = () => {};
  const owner = ownedWhen(() => alive);
  if (api?.onCurrentPageRequest) void readOwnedResource(owner, api.onCurrentPageRequest((request) => {
    if (!alive || request.binding_generation !== captureBinding().backendGeneration) return;
    if (api.currentPageAnswer) void readOwned(owner, api.currentPageAnswer(request.id, currentPage(request.graph_id), request.binding_generation))
      .catch(() => console.error("current page answer failed"));
  }), (dispose) => dispose()).then((result) => {
    if (result.kind === "current") {
      if (alive) stop = result.value;
      else result.value();
    }
  })
    .catch(() => console.error("current page subscription failed"));
  return () => { alive = false; stop(); };
}
