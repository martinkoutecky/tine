import { msg } from "../i18n";
import { applyGraphAnswers } from "../graphAnswers";
import { beginResultsChange } from "../queryResultsEpoch";
import { changeSummary } from "../changeSummary";
import { releaseOutsideChange } from "../changeKeys";
import { backend, type GraphChange, type GraphAnswersChange } from "../backend";
import { captureBinding, bindingCurrent } from "../binding";
import { installHeldExternalChangeApplier } from "../conflictPolicy";
import { pushToast } from "../toasts";
import { bindingOwner, latestOwner, readOwned } from "../owned";
import { reportUiFailure } from "../uiFailure";
import { bumpPageInventoryRev } from "../graphSession";
import { publishJournalViewChanges } from "../journalViewChanges";
import { toLoadablePage } from "./convert";
import { readLoadedPublicationPages, loadedPageByPath, pageByName } from "./model";
import { admitRead, invalidatePageRead, invalidatePageReadKey } from "./readAdmission";
import { graphRewriteFrozen } from "./graphRewriteState";
import { acceptHeldPush, hostHolds, isConflicted, windowWrotePublication } from "./host/wiring";
import { deferExternalReload, installDeferredReloadReplay } from "./deferredReload";
import { alwaysAskHolds, endCleanEditOnPage, forgetPage, rekeyPageIdentityByPath, reloadDisposition, reloadPageIfStillSafe, reportPageLoadRefusal, restoreTodayJournalInFeed } from "./workingSet";

/** Route and feed actions belong to the app; the document module owns the
 * decision to call them. The snapshot keeps one watcher event on one UI view. */
export interface ExternalChangeUi {
  pageOpen(name: string): boolean;
  journalsOpen: boolean;
  leaveRemovedPage(name: string, preserveJournalTarget?: true): void;
  restartJournalFeed(): void;
}

// A change declined below is recorded for replay; the replay re-enters
// `applyGraphChange`, so the disposition is re-decided with whatever state holds
// then (deferredReload.ts; GH #337).
installDeferredReloadReplay({
  ready: (page) => !graphRewriteFrozen() && reloadDisposition(page) === "reload",
  run: (change, own, ui) => void (own ? applyObservedChange(change, ui ?? captureExternalChangeUi?.(), true, true) : applyGraphChange(change))
    .catch(error => reportUiFailure("page-refresh", error)),
});

// "Always ask" (conflictPolicy.ts): Reload from disk re-enters this handler with
// the policy bypassed for that one change.
installHeldExternalChangeApplier((change) => void applyGraphChange(change, true));

let captureExternalChangeUi: (() => ExternalChangeUi) | null = null;
export function installExternalChangeUiHandler(capture: () => ExternalChangeUi): void {
  captureExternalChangeUi = capture;
}

function invalidateObservedRead(change: GraphChange): void {
  invalidatePageRead(change.name);
  const loadedName = change.path && loadedPageByPath(change.path)?.name;
  if (loadedName && loadedName !== change.name) invalidatePageRead(loadedName);
}

/** A logical removal can be absent while the selected file disappeared. */
function journalRemovals(answers: GraphAnswersChange | null | undefined): GraphChange[] {
  return (answers?.removedPaths ?? []).flatMap(path => {
    const page = loadedPageByPath(path);
    return page?.day === undefined ? [] : [{ path, name: page.name, kind: page.kind, created: false, removed: true }];
  });
}

async function applyForeignRevision(hasSummary: boolean, reload: () => Promise<void>, admit?: () => void): Promise<void> {
  const finish = beginResultsChange();
  try {
    admit?.();
    releaseOutsideChange(hasSummary);
    await reload();
  } finally { finish(); }
}

/** Apply an already-observed watcher change to frontend graph revisions and
 * loaded pages. Reload a safe loaded page, leave a page the host holds to its
 * mail (the host detects conflicts), defer a held one, or
 * notify route/feed UI about a removal. The watcher/backend has already
 * updated disk and its cache; this function does not persist the change.
 * Page reads may reject. Cost follows the affected page and current UI state. */
export async function applyGraphChange(c: GraphChange, bypassPolicy = false): Promise<void> {
  const binding = captureBinding();
  if (c.binding_generation !== undefined && c.binding_generation !== binding.backendGeneration) return;
  invalidateObservedRead(c);
  return applyForeignRevision(!!c.answers?.summary, async () => {
    if (c.created || c.removed) bumpPageInventoryRev();
    const ui = captureExternalChangeUi?.();
    const others = journalRemovals(c.answers);
    for (const change of others) {
      if (!bindingCurrent(binding)) return;
      invalidateObservedRead(change);
      await applyObservedChange(change, ui, bypassPolicy);
    }
    if (!bindingCurrent(binding)) return;
    await applyObservedChange(c, ui, bypassPolicy);
    if (bindingCurrent(binding)) publishJournalViewChanges([...others, c], c.answers?.journalDays);
  }, () => applyGraphAnswers(c.answers));
}

/** One checkout-sized watcher batch (`graph-changed-bulk`, over 32 pages;
 *  master 1229f32fb): revisions move once, only pages something loads, shows
 *  or holds are applied (each through the same per-page decision), the journal
 *  feed restarts at most once, and one summary toast replaces per-page work.
 *  Cost O(changes) plus one page read per loaded or shown page. */
export async function applyGraphChangesBulk(bulk: { changes: GraphChange[]; binding_generation?: number; answers?: GraphAnswersChange | null }): Promise<void> {
  const binding = captureBinding();
  if (bulk.binding_generation !== undefined && bulk.binding_generation !== binding.backendGeneration) return;
  const previous = changeSummary();
  applyGraphAnswers(bulk.answers);
  const changes = [...journalRemovals(bulk.answers), ...bulk.changes];
  if (!changes.length) {
    if (bulk.answers?.journalDays?.length) publishJournalViewChanges(changes, bulk.answers.journalDays);
    // Own writes already publish their changed name keys. Only loaded pages
    // need text; the host remains the delivery owner for pages it holds.
    if (previous === changeSummary()) return;
    const summary = bulk.answers?.summary;
    if (!summary) return;
    for (const key of summary.pages) invalidatePageReadKey(key);
    const reload = async () => {
      const ui = captureExternalChangeUi?.();
      const loaded = await readOwned(bindingOwner(), readLoadedPublicationPages(summary.pages));
      if (loaded.kind === "stale") return;
      for (const page of loaded.value) {
        if (!bindingCurrent(binding)) return;
        if (pageByName(page.name) !== page || hostHolds(page.name)) continue;
        await applyObservedChange({ name: page.name, kind: page.kind, path: page.id, created: false, removed: false }, ui, true, true);
      }
    };
    return windowWrotePublication(bulk.answers?.writerSession) ? reload() : applyForeignRevision(true, reload);
  }
  for (const change of changes) invalidateObservedRead(change);
  const hasSummary = !!bulk.answers?.summary || changes.some(change => !!change.answers?.summary);
  return applyForeignRevision(hasSummary, async () => {
    if (changes.some((c) => c.created || c.removed)) bumpPageInventoryRev();
    const ui = captureExternalChangeUi?.();
    let restart = false, conflicts = 0;
    const batchUi = ui && { ...ui, restartJournalFeed: () => { restart = true; } };
    for (const c of changes) {
      if (!bindingCurrent(binding)) return;
      const name = (c.path && loadedPageByPath(c.path)?.name) || c.name;
      // A page nothing loads or shows is refetched on navigation anyway.
      if (!c.removed && !ui?.pageOpen(c.name) && !pageByName(name) && reloadDisposition(name) === "reload") continue;
      await applyObservedChange(c, batchUi, false);
      if (isConflicted(name)) conflicts++;
    }
    if (!bindingCurrent(binding)) return;
    publishJournalViewChanges(changes, bulk.answers?.journalDays);
    if (restart || (ui?.journalsOpen && changes.some((c) => c.kind === "journal"))) ui?.restartJournalFeed();
    pushToast(msg("document-external-updates", { pages: changes.length, conflicts }), "info");
  }, () => { for (const change of changes) applyGraphAnswers(change.answers); });
}

async function applyObservedChange(c: GraphChange, ui: ExternalChangeUi | undefined, bypassPolicy: boolean, own = false): Promise<void> {
  if (own && graphRewriteFrozen()) {
    deferExternalReload(c.name, c, own, ui);
    return;
  }
  const restartJournalFeed = () => {
    if (!own && c.kind === "journal") ui?.restartJournalFeed();
  };
  const loadedName = own ? pageByName(c.name)?.name : c.path ? loadedPageByPath(c.path)?.name : undefined;
  const currentName = loadedName ?? c.name;
  const loaded = pageByName(currentName);
  if (own && c.path && loaded?.id !== c.path) return;
  // A publication for another file of a journal's title cannot take its slot.
  if (!own && c.path && !loadedName && loaded?.day !== undefined) {
    restartJournalFeed();
    return;
  }
  const removesJournal = c.removed && !!loadedName && loaded?.day !== undefined;
  const closingEditor = !!loadedName && loaded?.day !== undefined
    && (c.removed || currentName !== c.name) && endCleanEditOnPage(currentName);
  const owner = latestOwner(loaded ?? c, "publication", bindingOwner(() => pageByName(currentName) === loaded));
  // `c.path` names the loaded file only when `loadedName` was found by it.
  const disp = reloadDisposition(currentName, loadedName ? c.path : undefined);
  // A page the host holds for this window takes the change as host mail (its
  // text when clean, a conflict over input): nothing to reload here. "Reload
  // from disk" for a change held by "always ask" installs what the host holds;
  // a removal waits until the host lets go of the page.
  if (hostHolds(currentName)) {
    if (bypassPolicy) acceptHeldPush(currentName);
    else if (c.removed || closingEditor) deferExternalReload(currentName, c, own, ui);
    restartJournalFeed();
    return;
  }
  // Input not yet with the host ("conflict") or a hold ("skip"): replayed
  // once the page is replaceable.
  if (disp !== "reload") {
    deferExternalReload(currentName, c, own, ui);
    restartJournalFeed();
    return;
  }
  if (c.removed) {
    if (removesJournal) {
      forgetPage(currentName);
      ui?.leaveRemovedPage(c.name, true);
    } else ui?.leaveRemovedPage(c.name);
    if (c.kind === "journal" && ui?.journalsOpen) {
      // Another file holding today's name keeps it out of the feed (og J1);
      // the restart below retries once that holder is replaceable.
      const refused = await restoreTodayJournalInFeed(owner);
      if (refused && owner()) reportPageLoadRefusal(refused);
      restartJournalFeed();
    }
    return;
  }

  // "Always ask": reached only after the conflict/skip branches, so it turns
  // the one SILENT case (a loaded, clean page) into an asked one and changes
  // nothing that already asked or deferred.
  if (!bypassPolicy && alwaysAskHolds(currentName, null, c)) return;
  if (pageByName(currentName) || ui?.pageOpen(c.name)) {
    const exact = c.path && loadedName && (loaded?.day !== undefined || own || loadedName !== c.name) ? c.path : null;
    let disappeared = false;
    const result = await admitRead(owner, () => exact ? backend().getPageByPath(exact) : backend().getPage(c.name, c.kind), dto => [currentName, ...(dto ? [dto.name] : [])], dto => {
      if (own && graphRewriteFrozen()) { deferExternalReload(currentName, c, own, ui); return; }
      if (!dto) { disappeared = !!loaded?.id; return; }
      if (exact && dto.id !== exact) return;
      if (exact && dto.name !== currentName && !rekeyPageIdentityByPath(exact, dto.name)) return;
      if (!reloadPageIfStillSafe(dto.name, toLoadablePage(dto, dto.name))) deferExternalReload(currentName, c, own, ui);
    });
    if (result.kind === "stale") return;
    if (disappeared) {
      if (!owner()) return;
      // Retirement has a stricter gate than a same-file text replacement:
      // input or a draft acquired during the read must keep its loaded owner.
      if (reloadDisposition(currentName) !== "reload") {
        deferExternalReload(currentName, c, own, ui);
        return;
      }
      forgetPage(currentName);
      // A removed duplicate may leave a surviving day. Existing removal UI
      // leaves a path-pinned route and restarts the feed to resolve that day.
      return applyObservedChange({ ...c, name: currentName, removed: true }, ui, bypassPolicy);
    }
  }
  restartJournalFeed();
}
