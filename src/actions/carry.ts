import { backend } from "../interface";
import { holdsDayDestination, journalFeedDestination, sameDayDestination, selectedJournalDay, type DayDestination } from "../navigation/leaf";
import { admitRead, admitSelectedJournalDay, carryUnfinished, ensurePageLoaded, flushPage, loadedJournalDestinations, pageByName, reportPageLoadRefusal } from "../document";
import { msg, t } from "../i18n";
import { journalClock, localDateFromDayKey, localDayKey } from "../journal";
import { open } from "../navigation";
import { bindingOwner, ownedWhen, readOwned, type Owner } from "../owned";
import { pushToast } from "../toasts";
import type { PageRead } from "../types";
import { carryHeaderText, carryKeepsContext } from "../ui";

const nothingCarried = () => t("carry-nothing-moved");

function admitDonor(page: PageRead, donor: DayDestination, receiver: DayDestination): DayDestination | undefined {
  // Keep the receiver's title slot intact so preflight can report the collision.
  if (donor.name === receiver.name) return donor;
  const refusal = ensurePageLoaded(page);
  if (!refusal) return donor;
  reportPageLoadRefusal(refusal, nothingCarried());
}

async function loadDonor(day: number, receiver: DayDestination, owner: Owner) {
  const read = await admitRead(ownedWhen(owner), () => backend().journalDay(day),
    answer => answer.page ? [answer.page.name] : [], answer => {
      const selected = selectedJournalDay(answer);
      return selected && !selected.target.proposed ? admitDonor(selected.page, selected.target, receiver) : undefined;
    });
  return read.kind === "current" ? read.value : undefined;
}

async function loadExactDonor(donor: DayDestination, receiver: DayDestination, owner: Owner) {
  const read = await admitRead(ownedWhen(owner), () => backend().getPageByPath(donor.path),
    page => page ? [page.name] : [], page => {
      const actual = page && journalFeedDestination(page);
      return page && actual && actual.day === donor.day ? admitDonor(page, actual, receiver) : undefined;
    });
  return read.kind === "current" ? read.value : undefined;
}

async function carryInto(day: number, owner: Owner,
  donorsFor: (receiver: DayDestination) => Promise<readonly (DayDestination | undefined)[]>): Promise<void> {
  try {
    let held: DayDestination | undefined;
    const admission = await admitRead(ownedWhen(owner), () => backend().journalDay(day), answer => {
      // Read admission may retry to get current bytes, keeping the first path.
      held ??= selectedJournalDay(answer)?.target;
      return answer.page ? [answer.page.name] : [];
    }, answer => {
      const selected = selectedJournalDay(answer);
      if (!selected || !held || !sameDayDestination(held, selected.target)) {
        if (!held) throw new Error(t("journal-selection-unavailable"));
        pushToast(msg("carry-receiver-unavailable", { page: held.name }), "error");
        return null;
      }
      return admitSelectedJournalDay(selected, nothingCarried());
    });
    if (admission.kind === "stale" || !owner()) {
      pushToast(msg("carry-cancelled"));
      return;
    }
    if (!admission.value) return;
    const receiver = admission.value.target;
    const donors = (await donorsFor(receiver)).filter((donor): donor is DayDestination => donor !== undefined);
    if (!owner()) {
      pushToast(msg("carry-cancelled"));
      return;
    }
    const { moved, persisted } = carryUnfinished(receiver, donors, carryKeepsContext(), carryHeaderText());
    // The host reports its own refusals, including a partially accepted move.
    if (!(await persisted) || !owner()) return;
    if (!(await flushPage(receiver.name)) || !owner()) {
      if (owner()) pushToast(msg("carry-carry-couldn-t-be-saved-resolve-the-conflict"), "error");
      return;
    }
    open({ kind: "journals" }, "here", { inPlace: true });
    pushToast(msg("carry-result", { count: moved }));
  } catch (error) {
    if (owner()) pushToast(msg("carry-could-not-carry-tasks", { error: String(error) }), "error");
  }
}

/** Carry from an exact journal file or proposal selected by the user. */
export async function carryDay(donor: DayDestination | undefined): Promise<void> {
  const day = localDayKey();
  if (!donor || donor.proposed || journalClock.isToday(donor.day, day)) {
    pushToast(msg("carry-result", { count: 0 }));
    return;
  }
  const owner = bindingOwner();
  await carryInto(day, owner, async receiver => [holdsDayDestination(pageByName(donor.name), donor)
    ? donor : await loadExactDonor(donor, receiver, owner)]);
}

/** Carry from the latest earlier journal with content. One inventory read and
 * linear selection, followed by admission of the receiver and donor. */
export async function carryPrevDay(): Promise<void> {
  const day = localDayKey();
  const owner = bindingOwner();
  let prev: number | undefined;
  try {
    const result = await readOwned(owner, backend().journalContentDays());
    if (result.kind === "stale") {
      pushToast(msg("carry-cancelled"));
      return;
    }
    for (const candidate of result.value) {
      if (candidate < day && (prev === undefined || candidate > prev)) prev = candidate;
    }
  } catch (error) {
    if (owner()) pushToast(msg("carry-could-not-read-journal-days-for-carry", { error: String(error) }), "error");
    return;
  }
  if (prev === undefined) {
    pushToast(msg("carry-no-previous-day-with-content-to-carry-from"));
    return;
  }
  const donorDay = prev;
  await carryInto(day, owner, async receiver => [loadedJournalDestinations().get(donorDay) ?? await loadDonor(donorDay, receiver, owner)]);
}

/** Carry from the preceding N calendar days, newest first. Cold days are read
 * in parallel. Work scales with N and the participating outlines. */
export async function carryDaysBack(days: number): Promise<void> {
  const day = localDayKey();
  const owner = bindingOwner();
  await carryInto(day, owner, receiver => {
    const warm = loadedJournalDestinations();
    const donors: (DayDestination | Promise<DayDestination | undefined>)[] = [];
    const base = localDateFromDayKey(day);
    for (let i = 1; i <= days; i++) {
      const date = new Date(base);
      date.setDate(base.getDate() - i);
      const donorDay = localDayKey(date);
      donors.push(warm.get(donorDay) ?? loadDonor(donorDay, receiver, owner));
    }
    return Promise.all(donors);
  });
}
