import { backend } from "./backend";
import { admitJournalDay, admitRead, carryUnfinished, ensurePageLoaded, flushPage, journalWorkingPage, reportPageLoadRefusal, pageByName, type AdmittedPage } from "./document";
import { msg } from "./i18n";
import { localDayKey, shiftJournalDay } from "./journal";
import { open } from "./navigation";
import { bindingOwner, ownedWhen, readOwned, type Owner } from "./owned";
import type { PageTarget } from "./routeTypes";
import { pushToast } from "./toasts";
import { carryKeepsContext, carryHeaderText } from "./ui";

/** Load the selected source without following a journal title or changing
 * the file selected by the page menu. A virtual day has nothing to carry. */
async function selectedSource(target: PageTarget, owner: Owner): Promise<AdmittedPage | null> {
  if (!target.path || target.proposed) return null;
  const result = await admitRead(ownedWhen(owner), () => backend().getPageByPath(target.path!), page =>
    page ? [journalWorkingPage(page).name] : [], page => {
    if (!page) return null;
    const input = journalWorkingPage({ ...page, day: target.day });
    const refusal = ensurePageLoaded(input, true);
    if (refusal) {
      reportPageLoadRefusal(refusal, "Nothing was carried.");
      return null;
    }
    return { name: input.name, file: page.id };
  });
  return result.kind === "current" ? result.value : null;
}

function stillHolds(target: AdmittedPage): boolean {
  const page = pageByName(target.name);
  return (page?.id ?? page?.proposalPath) === target.file;
}

/** Carry runs as one grouped host move. The selected receiver and sources
 * remain exact while their file revisions are admitted and flushed. */
async function carry(today: number, sources: readonly (number | PageTarget)[], owner: Owner): Promise<void> {
  try {
    const receiver = await admitJournalDay(today, owner);
    if (!receiver || !owner()) return;
    const admitted = await Promise.all(sources.map(source => typeof source === "number"
      ? admitJournalDay(source, owner, false)
      : selectedSource(source, owner)));
    const files = admitted.filter((source): source is AdmittedPage => source !== null);
    if (!owner() || !stillHolds(receiver) || files.some(source => !stillHolds(source))) return;
    const moved = carryUnfinished(receiver.name, files.map(source => source.name), carryKeepsContext(), carryHeaderText());
    if (!(await moved.persisted) || !owner()) return;
    if (!(await flushPage(receiver.name)) || !owner()) {
      if (owner()) pushToast(msg("carry-carry-couldn-t-be-saved-resolve-the-conflict"), "error");
      return;
    }
    open({ kind: "journals" }, "here", { inPlace: true });
    pushToast(msg("carry-result", { count: moved.moved }));
  } catch (error) {
    if (owner()) pushToast(msg("carry-could-not-carry-tasks", { error: String(error) }), "error");
  }
}

/** Select the latest earlier content day, then carry into the day captured
 * at initiation. One content-day inventory and up to two day reads. */
export async function carryPrevDay(): Promise<void> {
  const owner = bindingOwner();
  const today = localDayKey();
  try {
    const days = await readOwned(owner, backend().journalContentDays());
    if (days.kind === "stale") return;
    const prev = days.value.reduce((latest, day) => day < today ? Math.max(day, latest) : latest, 0);
    if (prev) await carry(today, [prev], owner);
    else pushToast(msg("carry-no-previous-day-with-content-to-carry-from"));
  } catch (error) {
    if (owner()) pushToast(msg("carry-could-not-read-journal-days-for-carry", { error: String(error) }), "error");
  }
}

/** Carry from a specific file (or selected day) to the current ordinal. */
export function carryDay(source: number | PageTarget): Promise<void> {
  const today = localDayKey();
  if (typeof source === "number" ? source === today : source.day === today) return Promise.resolve();
  return carry(today, [source], bindingOwner());
}

/** Select the preceding days in descending order before starting the reads. */
export function carryDaysBack(days: number): Promise<void> {
  const today = localDayKey();
  const sources: number[] = [];
  for (let i = 1; i <= days; i++) {
    sources.push(shiftJournalDay(today, -i));
  }
  return carry(today, sources, bindingOwner());
}
