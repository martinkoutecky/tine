import { localDayKey } from "./journal";
import { current, open, whereOf, openRouteInOtherPane, revealOpenJournalsFeed, type Where } from "./navigation";
import { backend } from "./backend";
import { admitRead, journalWorkingPage, loadRoutedPage, pageLoadRefusalMessage, toLoadablePage } from "./document";
import { bindingOwner, latestOwner, ownedWhen, readOwned, type Owner } from "./owned";
import { reportUiFailure } from "./uiFailure";
import { t } from "./i18n";
import { journalFeedDestination, reselectDay, selectedJournalDay, type DayDestination } from "./dayDestination";

/** Select and admit a day's file or proposal with one owned body read. */
export function admitJournalNavigation(day: number, owner: Owner, forWrite = false) {
  return admitRead(ownedWhen(owner), () => backend().journalDay(day),
    answer => answer.page ? [answer.page.name] : [], answer => {
      const selected = selectedJournalDay(answer);
      if (!selected) return { kind: "unavailable" } as const;
      const input = journalWorkingPage(selected.page, selected.target);
      const refusal = loadRoutedPage(toLoadablePage(input, input.name), forWrite);
      return refusal ? { kind: "refused", refusal } as const
        : { kind: "admitted", target: selected.target } as const;
    });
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
    if (admitted.kind === "refused") throw new Error(pageLoadRefusalMessage(admitted.refusal));
    open(admitted.target, where, { router, source });
  } catch (error) {
    if (owner()) reportUiFailure("page-refresh", error);
  }
}

/** Reselect a stored day, or read the held address of a live destination. */
export async function readJournalTarget(target: DayDestination, owner: Owner) {
  const request = ownedWhen(owner);
  if (!target[reselectDay] && !target.proposed) {
    const result = await readOwned(request, backend().getPageByPath(target.path));
    const page = result.kind === "current" ? result.value : null;
    const observed = page?.day === target.day ? journalFeedDestination(page) : undefined;
    return page && observed ? { page: journalWorkingPage(page, observed), target: observed } : null;
  }
  const result = await readOwned(request, backend().journalDay(target.day));
  const current = result.kind === "current" ? selectedJournalDay(result.value) : null;
  if (!current || (!target[reselectDay] && current.target.path !== target.path)) return null;
  return { page: journalWorkingPage(current.page, current.target), target: current.target };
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
