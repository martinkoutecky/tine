import { backend } from "./backend";
import { admitJournalDay, admitRead, admitSelectedJournalDay, carryUnfinished, ensurePageLoaded, flushPage, journalAdmissionCurrent, pageByName, pageInstanceGeneration, pinPageNearViewport, refuseConflictedMove, reportPageLoadRefusal } from "./document";
import type { DayDestination } from "./dayDestination";
import { msg } from "./i18n";
import { isJournalToday, localDayKey, shiftJournalDay } from "./journal";
import { open } from "./navigation";
import { bindingOwner, ownedWhen, readOwned, type Owner } from "./owned";
import { pushToast } from "./toasts";
import { carryKeepsContext, carryHeaderText } from "./ui";

type CarrySource = number | DayDestination | string;
type CarryFile = Parameters<typeof journalAdmissionCurrent>[0] | { name: string; generation: number | null };
const carryRefused = "Nothing was carried.";

/** Load the selected source without following a journal title or changing
 * the file selected by the page menu. A virtual day has nothing to carry. */
async function selectedSource(target: DayDestination, owner: Owner, receiver: string): Promise<CarryFile | null> {
  const { path } = target;
  if (target.proposed) return null;
  const result = await admitRead(ownedWhen(owner), () => backend().getPageByPath(path), page =>
    page ? [page.name] : [], page => page?.id === path && page.day === target.day
      ? admitSelectedJournalDay({ page, target }, carryRefused, receiver)
      : null);
  return result.kind === "current" ? result.value : null;
}

/** A journal without an ordinal still uses its named working-set slot. */
async function namedSource(name: string, owner: Owner, receiver: string): Promise<CarryFile | null> {
  if (name === receiver) return null;
  if (pageByName(name)) return { name, generation: pageInstanceGeneration(name) };
  const result = await admitRead(ownedWhen(owner), () => backend().getPage(name, "journal"), page =>
    page ? [name, page.name] : [name], page => {
    if (!page || page.name === receiver) return null;
    const refusal = ensurePageLoaded(page);
    if (refusal) {
      reportPageLoadRefusal(refusal, carryRefused);
      return null;
    }
    return pageByName(name) ? { name, generation: pageInstanceGeneration(name) } : null;
  });
  return result.kind === "current" ? result.value : null;
}

/** Carry runs as one grouped host move with the selected receiver and the
 * sources that still hold their admitted slots. */
async function carry(today: number, sources: readonly CarrySource[], owner: Owner, skipMissing: boolean): Promise<void> {
  try {
    const receiver = await admitJournalDay(today, owner, carryRefused);
    if (!receiver || !owner()) return;
    // Admitting sources can fill the working set, even when Today is offscreen.
    const unpin = pinPageNearViewport(() => owner() ? receiver.name : null);
    const admitted = await Promise.all(sources.map(source => {
      if (typeof source === "number") return admitJournalDay(source, owner, carryRefused, receiver.name);
      if (typeof source === "string") return namedSource(source, owner, receiver.name);
      return selectedSource(source, owner, receiver.name);
    })).finally(unpin);
    if (!owner() || !journalAdmissionCurrent(receiver)) return;
    const files = admitted.filter((source): source is CarryFile => source !== null && ("generation" in source
      ? pageInstanceGeneration(source.name) === source.generation
      : journalAdmissionCurrent(source)));
    if (!skipMissing && files.length !== sources.length) return;
    const slots = files.map(source => source.name);
    if (refuseConflictedMove([receiver.name, ...slots])) return;
    const moved = carryUnfinished(receiver.name, slots, carryKeepsContext(), carryHeaderText());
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
    if (prev) await carry(today, [prev], owner, false);
    else pushToast(msg("carry-no-previous-day-with-content-to-carry-from"));
  } catch (error) {
    if (owner()) pushToast(msg("carry-could-not-read-journal-days-for-carry", { error: String(error) }), "error");
  }
}

/** Carry from a specific journal to the day fixed at initiation. */
export function carryDay(source: CarrySource): Promise<void> {
  const today = localDayKey();
  if (typeof source === "number" ? source === today : isJournalToday(typeof source === "string" ? { name: source } : source, today)) {
    return Promise.resolve();
  }
  return carry(today, [source], bindingOwner(), false);
}

/** Select the preceding days in descending order before starting the reads. */
export function carryDaysBack(days: number): Promise<void> {
  const today = localDayKey();
  const sources: number[] = [];
  for (let i = 1; i <= days; i++) {
    sources.push(shiftJournalDay(today, -i));
  }
  return carry(today, sources, bindingOwner(), true);
}
