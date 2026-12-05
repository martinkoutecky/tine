import { msg, t } from "./i18n";
/** External navigation over the existing backend, graph-switch and pane route
 * doors. Scans only on explicit opening and never writes; Copy link (which may
 * stamp identity) lives in components/blockLinkCopy.ts with the other reference creators.
 * A stale graph binding cancels outstanding resolution/copy. Errors are shown,
 * with no creation or current-graph fallback. Native queue installation returns
 * an idempotent disposer and drains again after subscription (cold/warm race). */
import { ownedWhen, readOwned, writeOwned, readOwnedResource } from "./owned";
import { backend, isTauri } from "./backend";
import { captureBinding, stillBound } from "./binding";
import { loadGraphPath } from "./graph";
import { graphMeta } from "./graphSession";
import { focusedPaneId, current as currentRouter, open } from "./navigation";
import { pushToast } from "./toasts";
import { parseTineLink, parseAppRoute, type AppRoute } from "./deepLinks";
import { loadedPageByPath, reportPageLoadRefusal } from "./document";
import { admitJournalNavigation, openAdmittedJournalDay } from "./journalsNavigation";
import { hasTextCaret, paneSurface } from "./actions";
import { localDayKey } from "./journal";
import { openSwitcher } from "./ui";
import { platformKind } from "./nativeChrome";
import { activeElement, nextFrame } from "./windowRealm";
import { focusPageTrailing } from "./components/pageTrailing";
import { ownerPath, resolvedTarget, refreshPageIndex } from "./pageIndex";
import { chooseLinkGraph } from "./components/DeepLinkGraphChoice";

export interface LinkTarget {
  root: string;
  displayRoot?: string;
  graphId?: string | null;
  name?: string | null;
  pageKind?: "page" | "journal" | null;
  path?: string | null;
  block?: string | null;
  error?: string | null;
}
export type LinkDelivery = { kind: "url"; url: string } | { kind: "target"; target: LinkTarget };

/** Resolve one URL and open its existing destination in the focused pane.
 * O(known graph paths/pages/blocks), native scans off the UI thread. A copy
 * choice is saved in existing device settings and reused only while present. */
export async function openTineLink(delivery: LinkDelivery, alive: () => boolean = () => true): Promise<void> {
  const binding = captureBinding();
  const current = () => alive() && stillBound(binding);
  const owner = ownedWhen(current);
  try {
    const api = backend();
    let target: LinkTarget;
    const app = delivery.kind === "url" ? parseAppRoute(delivery.url) : null;
    if (app) return await openAppRoute(app, current);
    if (delivery.kind === "url") {
      const request = parseTineLink(delivery.url);
      if (!api.tineLinks?.scanKnownGraphs) throw new Error("External links are available in the Tine app");
      const scanned = await readOwned(owner, api.tineLinks.scanKnownGraphs(request));
      if (scanned.kind === "stale") return;
      const candidates = scanned.value;
      if (!candidates.length) throw new Error("Tine link target not found in any known graph");
      target = candidates[0];
      if (candidates.length > 1) {
        const commonId = candidates[0].graphId;
        const graphId = commonId && candidates.every((candidate) => candidate.graphId === commonId) ? commonId : undefined;
        const key = `tine-link-choice:${request.graph ?? graphId ?? request.block}`;
        const remembered = await readOwned(owner, api.getAppString(key, ""));
        if (remembered.kind === "stale") return;
        const match = candidates.find((candidate) => candidate.root === remembered.value);
        if (match) target = match;
        else {
          const chosen = await chooseLinkGraph(candidates);
          if (!chosen || !current()) return;
          target = chosen;
          await writeOwned(owner, api.setAppString(key, target.root));
          if (!current()) return;
        }
      }
    } else target = delivery.target;
    if (target.error) throw new Error(target.error);
    if ((target.name || target.block) && !target.path)
      throw new Error("Tine link target not found in the chosen graph copy");
    const handoff = await writeOwned(owner, api.tineLinks?.handoff(target) ?? Promise.resolve(false));
    if (handoff.kind === "stale" || handoff.value) return;
    if (!current()) return;
    if (graphMeta()?.root !== target.root) {
      const result = await loadGraphPath(target.root);
      if (!alive() || (result.kind !== "loaded" && result.kind !== "already_current")) return;
    }
    // Resolve once more in the bound graph: deletion/move during selection or
    // opening must not route to a virtual missing page that typing could create.
    if (!target.name) return;
    const destinationBinding = captureBinding();
    const owned = () => alive() && stillBound(destinationBinding);
    const destinationOwner = ownedWhen(owned);
    const read = await readOwned(destinationOwner, target.path ? api.getPageByPath(target.path) : Promise.resolve(null));
    if (read.kind === "stale") return;
    const page = read.value;
    if (!page) throw new Error("The Tine link page no longer exists");
    if (target.block) {
      const blocks = await readOwned(destinationOwner, api.resolveBlocks([target.block]));
      if (blocks.kind === "stale") return;
      const found = blocks.value[0];
      if (!found || found.page !== page.name) throw new Error("The Tine link block moved or no longer exists; open the link again");
    }
    open({ name: page.name, pageKind: page.kind, path: page.id, block: target.block ?? undefined }, "tab");
  } catch (error) {
    if (alive()) pushToast(msg("deep-link-navigation-couldn-t-open-tine-link", { error: String(error) }), "error");
  }
}

/** Open a current-graph route (ADR 0073) in the focused pane. Never creates
 * a page: an unknown page name is an error, and today's journal stays the
 * usual phantom day until the user types. O(1) backend reads. */
async function openAppRoute(app: AppRoute, current: () => boolean): Promise<void> {
  if (!graphMeta()) throw new Error("open a graph first");
  const owner = ownedWhen(current);
  const router = currentRouter();
  if (app.route === "search") {
    openSwitcher(app.query ? { prefill: app.query } : undefined);
    await showKeyboardForFocusedInput(current);
    return;
  }
  if (app.route === "page") {
    // The one frontend name answerer (pageIndex.ts); a cold launch waits for it.
    const fileId = () => (["page", "journal"] as const).map((kind) => resolvedTarget(app.page, kind))
      .map((target) => ownerPath(target))
      .find((id) => !!id);
    if (!fileId()) await refreshPageIndex();
    if (!current()) return;
    const id = fileId();
    const read = id ? await readOwned(owner, backend().getPageByPath(id)) : null;
    if (read?.kind === "stale") return;
    if (!read?.value) throw new Error(`the page "${app.page}" doesn't exist in the open graph`);
    open({ name: read.value.name, pageKind: read.value.kind, path: read.value.id }, "tab", { router });
    return;
  }
  const pane = focusedPaneId();
  const revision = router.routeIntentRevision();
  const capture = app.route === "capture";
  const selected = await admitJournalNavigation(localDayKey(),
    ownedWhen(() => current() && router.routeIntentRevision() === revision), capture);
  if (selected.kind === "stale" || !current() || router.routeIntentRevision() !== revision) return;
  const admitted = selected.value;
  if (admitted.kind === "unavailable") throw new Error(t("journal-selection-unavailable"));
  if (admitted.kind === "refused") {
    reportPageLoadRefusal(admitted.refusal, capture ? "Nothing was opened for writing." : undefined);
    return;
  }
  openAdmittedJournalDay(admitted.target, "here", router);
  if (!capture) return;
  // Quick capture: the same "continue writing below" as the page's trailing
  // target, in the pane that shows the journal.
  if (focusPageTrailing(loadedPageByPath(admitted.target.path), paneSurface(pane), true)) {
    const opened = router.routeIntentRevision();
    await showKeyboardForFocusedInput(() => current() && router.routeIntentRevision() === opened);
  }
}

const ROUTE_FOCUS_FRAMES = 60;

/** A route's focus is script-made, so Android leaves the keyboard down until
 * the user taps the input. Ask the host for it once the routed input holds
 * focus (it is focused after a render: wait at most ~1 s of frames). */
async function showKeyboardForFocusedInput(current: () => boolean): Promise<void> {
  const show = backend().tineLinks?.showKeyboard;
  if (platformKind !== "android" || !show) return;
  for (let frame = 0; frame < ROUTE_FOCUS_FRAMES && !hasTextCaret(activeElement()); frame++) {
    await nextFrame();
  }
  if (!current() || !hasTextCaret(activeElement())) return;
  try { await show(); }
  catch { console.warn("[tine] couldn't show the keyboard"); }
}

export async function installTineLinks(alive: () => boolean): Promise<() => void> {
  if (!isTauri() || !backend().tineLinks?.take) return () => {};
  let disposed = false;
  let serial = Promise.resolve();
  const owner = ownedWhen(() => !disposed && alive());
  const drain = () => {
    serial = serial.then(async () => {
      if (disposed || !alive()) return;
      const pending = await readOwned(owner, backend().tineLinks!.take());
      if (pending.kind === "stale") return;
      for (const delivery of pending.value) {
        if (disposed || !alive()) break;
        await openTineLink(delivery, () => !disposed && alive());
      }
    }).catch((error) => { if (!disposed && alive()) pushToast(msg("deep-link-navigation-couldn-t-receive-tine-link", { error: String(error) }), "error"); });
  };
  let unlisten: () => void;
  try {
    const registration = await readOwnedResource(owner, backend().tineLinks!.subscribe(drain), (stop) => stop());
    if (registration.kind === "stale") return () => {};
    unlisten = registration.value;
  }
  catch (error) {
    if (alive()) pushToast(msg("deep-link-navigation-couldn-t-listen-for-tine-links", { error: String(error) }), "error");
    return () => {};
  }
  if (!alive()) { unlisten(); return () => {}; }
  drain();
  return () => { disposed = true; unlisten(); };
}
