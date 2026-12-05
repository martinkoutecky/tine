import { backend } from "../backend";
import type { DayDestination } from "../dayDestination";
import { admitRead, pageByName, type PageLoadRefusal } from "../document";
import { t } from "../i18n";
import { loadJournalNavigation, readJournalTarget, takeJournalShowAdmission } from "../journalsNavigation";
import { pageTargetMatchesLoaded } from "../navigation";
import type { Owner } from "../owned";
import { isExactFileTarget, type ExactFileTarget, type PageTarget } from "../routeTypes";
import type { PageReadSource } from "../types";
import { refusedPageOpen, routeAdoptsRead, unavailablePhysicalPage, type PinnedPathRefusal } from "./pageLoadRecovery";

type JournalTarget = DayDestination | ExactFileTarget;

/** Whether the mounted surface delegates admission to the journal view loader. */
export function isJournalViewTarget(target: PageTarget): target is JournalTarget {
  return target.day !== undefined || (target.pageKind === "journal" && isExactFileTarget(target));
}

/** Bind a shown view to its day or its exact file. A day selects again on each
 * show, except when the same opening action hands off its admitted read. An
 * exact file reads by path, or binds the live block card's matching page.
 * Admission is bound to the showing surface
 * and to the working-set slots read, and a refusal leaves the holder in place. */
export function bindJournalView(target: JournalTarget, owner: Owner, view: {
  adopt(target: JournalTarget): void;
  refused(refusal: PageLoadRefusal): void;
  pathRefused?(reason: PinnedPathRefusal): void;
  useLoadedExact?: boolean;
}) {
  if (target.day !== undefined && takeJournalShowAdmission(target)) return;
  if (target.day === undefined && view.useLoadedExact && pageTargetMatchesLoaded(target, pageByName(target.name))) return;
  let source: PageReadSource | null = null;
  return admitRead(owner, async () => {
    if (target.day !== undefined) {
      const answer = await readJournalTarget(target, owner);
      if (!answer) return null;
      return { kind: "day" as const, ...answer };
    }
    const page = await backend().getPageByPath(target.path, value => { source = value; }).catch((error: unknown) => {
      view.pathRefused?.("unreadable");
      throw error;
    });
    return { kind: "file" as const, page, target };
  }, answer => [target.name, ...(answer?.page ? [answer.page.name] : [])], answer => {
    if (!answer) throw new Error(t("journal-selection-unavailable"));
    if (answer.kind === "file") {
      const { page, target: exact } = answer;
      const retitled = page?.id === exact.path && page.kind === exact.pageKind;
      if (!retitled && !routeAdoptsRead(exact, page) && refusedPageOpen("route", exact, page, source)) {
        view.pathRefused?.(page ? "mismatch" : "missing");
        throw new Error(unavailablePhysicalPage);
      }
      if (!page) return;
      const refusal = loadJournalNavigation(page);
      if (refusal) return view.refused(refusal);
      if (page.name !== exact.name || page.id !== exact.path || page.kind !== exact.pageKind) {
        view.adopt({ name: page.name, pageKind: page.kind, path: page.id });
      }
      return;
    }
    const refusal = loadJournalNavigation(answer.page);
    if (refusal) return view.refused(refusal);
    if (answer.target.name !== target.name || answer.target.path !== target.path || answer.target.proposed !== target.proposed) {
      view.adopt(answer.target);
    }
  });
}
