import { localDayKey } from "./journal";
import { current, open, whereOf, openRouteInOtherPane, revealOpenJournalsFeed, type Where } from "./navigation";
import { backend } from "./backend";
import { admitRead, journalWorkingPage, pageFromJournalDay, loadRoutedPage, pageLoadRefusalMessage, toLoadablePage } from "./document";
import { bindingOwner, latestOwner, ownedWhen, readOwned, type Owner } from "./owned";
import { reportUiFailure } from "./uiFailure";
import { t } from "./i18n";
import type { PageTarget } from "./routeTypes";

/** Open a selected ordinal's exact file or proposal in the initiating pane. */
export async function openJournalDay(day: number, where: Where = "here", router = current()): Promise<void> {
  const revision = router.routeIntentRevision();
  const owner = latestOwner(router, "journal-open", bindingOwner(() => router.routeIntentRevision() === revision));
  try {
    const read = await admitRead(owner, () => backend().journalDay(day), answer => {
      const page = pageFromJournalDay(answer);
      return page ? [journalWorkingPage(page).name] : [];
    }, answer => {
      const page = pageFromJournalDay(answer);
      if (!page) throw new Error(t("journal-selection-unavailable"));
      const input = journalWorkingPage(page, answer.journal.proposed);
      const refusal = loadRoutedPage(toLoadablePage(input, input.name));
      if (refusal) throw new Error(pageLoadRefusalMessage(refusal));
      return { name: page.name, pageKind: page.kind, path: page.id, day, proposed: answer.journal.proposed };
    });
    if (read.kind === "stale") return;
    open(read.value, where, { router });
  } catch (error) {
    if (owner()) reportUiFailure("page-refresh", error);
  }
}

/** Reopen the held path. A proposal is admitted only for its original day/path. */
export async function readJournalTarget(target: PageTarget, owner: Owner) {
  if (!target.path || target.day === undefined) return null;
  const request = ownedWhen(owner);
  if (!target.proposed) {
    const result = await readOwned(request, backend().getPageByPath(target.path));
    const page = result.kind === "current" ? result.value : null;
    return page ? { ...page, day: page.day ?? target.day } : null;
  }
  const result = await readOwned(request, backend().journalDay(target.day));
  const current = result.kind === "current" ? pageFromJournalDay(result.value) : null;
  return current?.id === target.path ? current : null;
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
