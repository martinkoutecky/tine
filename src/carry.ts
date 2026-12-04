import { backend } from "./backend";
import { admitJournalDay, admitRead, carryUnfinished, ensurePageLoaded, flushPage, journalAdmissionCurrent, reportPageLoadRefusal } from "./document";
import { msg } from "./i18n";
import { localDayKey, shiftJournalDay } from "./journal";
import { open } from "./navigation";
import { bindingOwner, ownedWhen, readOwned, type Owner } from "./owned";
import type { PageTarget } from "./routeTypes";
import { pushToast } from "./toasts";
import { carryKeepsContext, carryHeaderText } from "./ui";

type CarryFile = { name: string; file: string | null; revision: string | null };

/** Load the selected source without following a journal title or changing
 * the file selected by the page menu. A virtual day has nothing to carry. */
async function selectedSource(target: PageTarget, owner: Owner): Promise<CarryFile | null> {
  if (!target.path || target.proposed) return null;
  const result = await admitRead(ownedWhen(owner), () => backend().getPageByPath(target.path!), page =>
    page ? [page.name] : [], page => {
    if (!page || page.id !== target.path || (target.day !== undefined && page.day !== target.day)) return null;
    const refusal = ensurePageLoaded(page, true);
    if (refusal) {
      reportPageLoadRefusal(refusal, "Nothing was carried.");
      return null;
    }
    return { name: page.name, file: page.id, revision: page.rev ?? null };
  });
  return result.kind === "current" ? result.value : null;
}

/** Carry runs as one grouped host move. The selected receiver and sources
 * remain exact while their file revisions are admitted and flushed. */
async function carry(today: number, sources: readonly (number | PageTarget)[], owner: Owner): Promise<void> {
  try {
    const receiver = await admitJournalDay(today, owner);
    if (!receiver || !owner()) return;
    const admitted = await Promise.all(sources.map<Promise<CarryFile | null>>(source => typeof source === "number"
      ? admitJournalDay(source, owner, false)
      : selectedSource(source, owner)));
    const files = admitted.filter((source): source is CarryFile => source !== null);
    if (!owner() || !journalAdmissionCurrent(receiver) || files.some(source => !journalAdmissionCurrent(source))) return;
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
