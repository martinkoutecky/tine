import { localDayKey } from "./journal";
import { current, open, whereOf, openRouteInOtherPane, revealOpenJournalsFeed, type PaneRouter, type Where } from "./navigation";
import { backend } from "./backend";
import { admitRead, endCleanEditOnPage, flushPage, journalWorkingPage, loadRoutedPage, loadedPageByPath, pageByName, pageLoadRefusalMessage, rekeyPageIdentityByPath, toLoadablePage, whenPageReplaceable } from "./document";
import { bindingOwner, latestOwner, ownedWhen, readOwned, type Owner } from "./owned";
import { reportUiFailure } from "./uiFailure";
import { t } from "./i18n";
import { journalFeedDestination, selectedJournalDay, type DayDestination } from "./dayDestination";
import { createEffect, createSignal, createUniqueId, onCleanup } from "solid-js";
import { heldExternalChangeFor } from "./conflictPolicy";
import { observeJournalViewChanges } from "./journalViewChanges";
import type { PageTarget } from "./routeTypes";
import { graphEpoch } from "./graphSession";

/** Select and admit a day's file or proposal with one owned body read. */
export async function admitJournalNavigation(day: number, owner: Owner, forWrite = false) {
  const admit = () => admitRead(ownedWhen(owner), () => backend().journalDay(day),
    answer => answer.page ? [answer.page.name] : [], answer => {
      const selected = selectedJournalDay(answer);
      if (!selected) return { kind: "unavailable" } as const;
      const { target } = selected;
      const slot = pageByName(target.name);
      const closingEditor = !!slot && (slot.id ?? slot.proposalPath) !== target.path && endCleanEditOnPage(slot.name);
      const refusal = loadJournalNavigation(journalWorkingPage(selected.page, target), forWrite);
      return refusal ? { kind: "refused", refusal, target, closingEditor } as const
        : { kind: "admitted", target: selected.target } as const;
    });
  const result = await admit();
  if (result.kind === "current" && result.value.kind === "refused" && result.value.closingEditor
      && owner() && await flushPage(result.value.refusal.page) && owner()) return admit();
  return result;
}

/** Open a selected ordinal's exact file or proposal in the initiating pane. */
export async function openJournalDay(day: number, where: Where = "here", router = current(), source?: string): Promise<void> {
  const revision = router.routeIntentRevision();
  const owner = latestOwner(router, "journal-open", bindingOwner(() => router.routeIntentRevision() === revision));
  try {
    const read = await admitJournalNavigation(day, owner);
    if (read.kind === "stale" || !owner()) return;
    const admitted = read.value;
    if (admitted.kind === "unavailable") throw new Error(t("journal-selection-unavailable"));
    if (admitted.kind === "refused" && !admitted.closingEditor) throw new Error(pageLoadRefusalMessage(admitted.refusal));
    if (admitted.kind === "admitted") openAdmittedJournalDay(admitted.target, where, router, source);
    else open(admitted.target, where, { router, source });
  } catch (error) {
    if (owner()) reportUiFailure("page-refresh", error);
  }
}

const immediateShow = Symbol("immediate journal show");
type ShowingDay = DayDestination & { [immediateShow]?: { available: boolean } };

/** Hand one already admitted day to the view mounted in this turn by `show`.
 * A later show always reads again, including background tabs. */
export function showAdmittedJournalDay(target: DayDestination, show: (target: DayDestination) => void): void {
  const receipt = { available: true };
  const showing: ShowingDay = { ...target, [immediateShow]: receipt };
  try { show(showing); }
  finally { queueMicrotask(() => { receipt.available = false; }); }
}

/** Open a day whose current answer already occupies the working set. */
export function openAdmittedJournalDay(target: DayDestination, where: Where, router: PaneRouter, source?: string): void {
  showAdmittedJournalDay(target, shown => open(shown, where, { router, source }));
}

/** Take the admission for this immediate show, if the slot still holds it. */
export function takeJournalShowAdmission(target: ShowingDay): boolean {
  const receipt = target[immediateShow];
  if (!receipt?.available) return false;
  receipt.available = false;
  const page = pageByName(target.name);
  return page?.day === target.day && (page.id ?? page.proposalPath) === target.path;
}

/** Resolve the ordinal again whenever a day view needs a fresh read. */
export async function readJournalTarget(target: DayDestination, owner: Owner) {
  const result = await readOwned(ownedWhen(owner), backend().journalDay(target.day));
  const current = result.kind === "current" ? selectedJournalDay(result.value) : null;
  if (!current) return null;
  return { page: journalWorkingPage(current.page, current.target), target: current.target };
}

/** Restore a retained feed row's selected address with one body read. Feed
 * publications replace the row's handle when its claimant changes. */
export async function readJournalFeedBody(target: DayDestination, owner: Owner) {
  if (target.proposed) {
    const answer = await readJournalTarget(target, owner);
    return answer?.target.path === target.path ? answer.page : null;
  }
  const result = await readOwned(ownedWhen(owner), backend().getPageByPath(target.path));
  const page = result.kind === "current" ? result.value : null;
  const observed = page?.day === target.day ? journalFeedDestination(page) : undefined;
  return page && observed ? journalWorkingPage(page, observed) : null;
}

/** Admit a selected day to the same title slot as ordinary routes. A file
 * retitled by a format change takes its save baseline and editor with it. */
export function loadJournalNavigation(page: ReturnType<typeof journalWorkingPage>, forWrite = false) {
  const held = page.id ? loadedPageByPath(page.id) : undefined;
  if (held?.id && held.name !== page.name && !rekeyPageIdentityByPath(held.id, page.name, "replace-clean-slot")) {
    return { page: held.name, holder: held.id, requested: page.id ?? null, reason: "unsaved-work" } as const;
  }
  return loadRoutedPage(toLoadablePage(page, page.name), forWrite);
}

/** A mounted journal view reopens through its usual admission on a related
 * publication. The edit gate and the view's lifetime own any deferred retry. */
export function journalViewRevision(target: () => PageTarget | null, enabled: () => boolean = () => true) {
  const [revision, advance] = createSignal(0);
  const key = `journal-view:${createUniqueId()}`;
  createEffect(() => {
    graphEpoch();
    const view = target();
    if (!enabled() || !view?.path || (view.day === undefined && view.pageKind !== "journal")) return;
    const path = view.path;
    let live = true;
    const owner = bindingOwner(() => live);
    let cancelRetry: (() => void) | undefined;
    const retry = (name?: string) => {
      cancelRetry?.();
      const reload = () => advance(value => value + 1);
      if (name) cancelRetry = whenPageReplaceable(name, key, reload, true);
      else reload();
    };
    const stop = observeJournalViewChanges({
      published(changes, days) {
        const pathChanged = changes.some(change => change.path === path
          && (view.day !== undefined || change.removed || change.created));
        const affected = pathChanged || (view.day !== undefined && days.has(view.day));
        if (!affected) return;
        const held = loadedPageByPath(path);
        const slot = pageByName(view.name);
        // Displacing a title's slot updates every body. A different file's
        // publication alone cannot make an evicted view take that slot back.
        if (!held && slot && !pathChanged) return;
        if (held && heldExternalChangeFor(held.name)) return;
        const closedEditor = held && view.day !== undefined && days.has(view.day) && endCleanEditOnPage(held.name);
        retry(closedEditor ? loadedPageByPath(path)?.name : held?.name);
      },
      keepAcrossAppend() {
        const held = pageByName(view.name);
        if ((held?.id ?? held?.proposalPath) !== path) return;
        return ({ name, path: written }) => {
          if (!owner() || name !== view.name || written === path || pageByName(name)?.id !== written) return false;
          retry(name);
          return true;
        };
      },
    });
    onCleanup(() => { live = false; stop(); cancelRetry?.(); });
  });
  return revision;
}

/** Park today's journal in the right sidebar: OG's `:sidebar/open-today-page`
 *  and the Journals Shift-click. Nothing is written here; a day with no file
 *  yet gets one when it is first typed in, as in the Journals feed. */
export function openTodayInSidebar(): void {
  void openJournalDay(localDayKey(), "sidebar");
}

/** A click or middle-click on Journals (left sidebar, toolbar, toolbar overflow): the one answer for all three.
 *  Shift opens today beside the current page (OG's Journals Shift-click), a plain click the feed here. Ctrl/Cmd,
 *  middle-click and Alt take the page-link destinations (navigation/index.ts, GH #1050): a feed some tab of this window
 *  already shows is brought forward instead; else Ctrl/Cmd and middle-click open it in a background tab, and Alt
 *  in the other pane, or here when the layout has no other pane. Logseq has no tabs or panes and treats these
 *  as a plain click. True when the feed is shown where the click was (a drawer then closes, as on a plain click). */
export function openJournalsFromClick(event: MouseEvent): boolean {
  if (event.shiftKey && event.button !== 1) {
    openTodayInSidebar();
    return false;
  }
  const dest = event.button === 1 ? "background" : whereOf(event);
  if (dest !== "here" && revealOpenJournalsFeed()) return true;
  if (dest === "background") {
    open({ kind: "journals" }, "background");
    return false;
  }
  if (dest === "pane" && openRouteInOtherPane({ kind: "journals" })) return false;
  open({ kind: "journals" });
  return true;
}
