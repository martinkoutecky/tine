import { journalClock } from "../journal";
import { open, whereOf, type Where } from "./open";
import { focusedRouter as current, openRouteInOtherPane, revealOpenJournalsFeed } from "./panes";
import { backend } from "../interface";
import { admitRead, journalWorkingPage, loadRoutedPage, pageLoadRefusalMessage } from "../document";
import { bindingOwner, latestOwner, ownedWhen, readOwned, type Owner } from "../owned";
import { reportUiFailure } from "../uiFailure";
import { captureTyping } from "../editorController";
import { t } from "../i18n";
import { fromRow } from "../names";
import { journalFeedDestination, selectedJournalDay, type DayDestination } from "./routeTypes";

/** Open a selected ordinal's exact file or proposal in the initiating pane. */
export async function openJournalDay(day: number, where: Exclude<Where, "sidebar">, router = current(), source?: string): Promise<void> {
  const revision = router.routeIntentRevision();
  const foreground = where === "here";
  const typing = foreground ? captureTyping() : undefined;
  const owner = latestOwner(router, foreground ? "foreground-open" : "journal-open",
    bindingOwner(() => router.routeIntentRevision() === revision && (!typing || typing())));
  try {
    const read = await admitRead(owner, () => backend().journalDay(day), answer => {
      const selected = selectedJournalDay(answer);
      return selected ? [selected.target.name] : [];
    }, answer => {
      const selected = selectedJournalDay(answer);
      if (!selected) throw new Error(t("journal-selection-unavailable"));
      const input = journalWorkingPage(selected.page, selected.target);
      const refusal = loadRoutedPage(input);
      if (refusal) throw new Error(pageLoadRefusalMessage(refusal));
      return selected.target;
    });
    if (read.kind === "stale") return;
    open(read.value, where, { router, source });
  } catch (error) {
    if (owner()) reportUiFailure("page-refresh", error);
  }
}

/** Reopen the held path. A proposal is admitted only for its original day/path. */
export async function readJournalTarget(target: DayDestination, owner: Owner) {
  const request = ownedWhen(owner);
  if (!target.proposed) {
    const result = await readOwned(request, backend().getPageByPath(target.path));
    const page = result.kind === "current" ? result.value : null;
    const observed = page?.day === target.day ? journalFeedDestination(page) : undefined;
    return page && observed ? journalWorkingPage(page, observed) : null;
  }
  const result = await readOwned(request, backend().journalDay(target.day));
  const current = result.kind === "current" ? selectedJournalDay(result.value) : null;
  return current?.target.path === target.path ? journalWorkingPage(current.page, current.target) : null;
}

/** Park today's journal in the right sidebar: OG's `:sidebar/open-today-page`
 *  and the Journals Shift-click. Nothing is written here; a day with no file
 *  yet gets one when it is first typed in, as in the Journals feed. */
export function openTodayInSidebar(): void {
  open(fromRow({ name: journalClock.title(), pageKind: "journal" }), "sidebar");
}

/** A click or middle-click on Journals (left sidebar, toolbar, toolbar overflow): the one answer for all three.
 *  Any Shift click opens today beside the current page (OG's Journals Shift-click), a plain click the feed here.
 *  Ctrl/Cmd, middle-click and Alt take the page-link destinations (navigation/index.ts, GH #1050): a feed some tab of
 *  this window already shows is brought forward instead; else Ctrl/Cmd and middle-click open it in a background tab,
 *  and Alt in the other pane, or here when the layout has no other pane. Logseq has no tabs or panes and treats these
 *  as a plain click. True when the feed is shown where the click was (a drawer then closes, as on a plain click). */
export function openJournalsFromClick(event: MouseEvent): boolean {
  const dest = whereOf(event, { anyShift: true });
  if (dest === "sidebar") {
    openTodayInSidebar();
    return false;
  }
  if (dest !== "here" && revealOpenJournalsFeed()) return true;
  if (dest === "background") {
    open({ kind: "journals" }, "background");
    return false;
  }
  if (dest === "pane" && openRouteInOtherPane({ kind: "journals" })) return false;
  open({ kind: "journals" });
  return true;
}
