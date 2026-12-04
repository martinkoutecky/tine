import { batch, createEffect, createMemo, createSignal, untrack, type Accessor, type JSX } from "solid-js";
import { Rich } from "../i18n/Rich";
import { t, msg } from "../i18n";
import { changed, pageChangeKey } from "../changeKeys";
import { graphOwner, readOwned, type Owner } from "../owned";
import { backend } from "../backend";
import type { PageTarget, Route } from "../routeTypes";
import type { PageRead, PageReadSource } from "../types";
import { recordDiagnostic } from "../debug";
import { emptyPage, loadedPage, rekeyPageIdentityByPath } from "../document";
import { absentLinkIsJournal } from "../journal";
import { removePageTargetAcrossPanes } from "../navigation";
import { removeDeletedFileFromNavigation, renamePageInNavigation } from "../ui";

/** Create a placeholder only after an owned read confirms absence. Retire
 * obsolete journal names through the same navigation as deleted files. */
/** A pathless journal name the current title format does not read: it never holds an editable empty page. */
export function obsoleteJournalName(target: PageTarget): boolean {
  return !target.path && target.pageKind === "journal" && !absentLinkIsJournal(target.name);
}

export function pageForMissingTarget(target: PageTarget) {
  if (target.path) return;
  if (!obsoleteJournalName(target)) return emptyPage(target.name, target.pageKind);
  batch(() => {
    removePageTargetAcrossPanes(target);
    removeDeletedFileFromNavigation(target, { pathlessOnly: true });
  });
}

/** Compare the exact selection once. A refusal records which comparisons failed and
 *  the read's source, never its identity operands; a matching answer records nothing.
 *  With `seen`, a refusal whose facts equal the last recorded ones records nothing. */
export function refusedPageOpen(stage: "route" | "probe", r: Extract<Route, { kind: "page" }>, dto: PageRead | null, readSource: PageReadSource | null, seen?: { facts: string }): boolean {
  const pathMismatch = dto?.id !== r.path;
  const nameMismatch = dto?.name !== r.name;
  const kindMismatch = dto?.kind !== r.pageKind;
  if (!pathMismatch && !nameMismatch && !kindMismatch) return false;
  if (seen) {
    const facts = JSON.stringify([readSource, pathMismatch, nameMismatch, kindMismatch]);
    if (facts === seen.facts) return true;
    seen.facts = facts;
  }
  void recordDiagnostic("page_open_refused", { pageOpen: { stage, readSource, pathMismatch, nameMismatch, kindMismatch } });
  return true;
}

/** Whether a route opens a read under the read's identity instead of refusing it:
 * the same file in another case spelling, or the same file and name with the
 * store's kind (GH #863). A saved journal can reopen at the same path as an
 * ordinary page under its ordinary name. */
function routeAdoptsRead(r: PageTarget, dto: PageRead | null): boolean {
  const path = r.path;
  return !!(path && dto?.id && dto.id.toLowerCase() === path.toLowerCase()
    && (dto.id !== path || (dto.kind !== r.pageKind && (dto.name === r.name || r.pageKind === "journal"))));
}

/** Handle a changed identity from an exact-file read. A sidebar can admit the
 * read in the same batch so its updated card already has the body. Routed
 * panes rerun under the updated target. Work is bounded by the working set
 * and navigation state. Throws if an existing live copy cannot be rekeyed. */
export function adoptPinnedPageRead(
  target: PageTarget,
  dto: PageRead,
  rewrite: (from: PageTarget, to: PageTarget, changedName: boolean) => void,
  admit?: () => boolean,
): boolean {
  const changedName = !!target.path && dto.id === target.path && dto.kind === target.pageKind && dto.name !== target.name;
  if (!changedName && !routeAdoptsRead(target, dto)) return false;
  const next = { name: dto.name, pageKind: dto.kind, path: dto.id };
  batch(() => {
    if (changedName && !rekeyPageIdentityByPath(dto.id, dto.name) && loadedPage(target.name)?.id === dto.id) {
      throw new Error("The selected physical page has an active edit or conflicting identity.");
    }
    if (admit && !admit()) return;
    renamePageInNavigation(target, next);
    rewrite(target, next, changedName);
  });
  return true;
}

/** The refusal a routed page shows in place of its content when it could not be opened. */
export function PageLoadError(props: { error: string }): JSX.Element {
  return (
    <div class="page">
      <div class="page-load-error">
        <Rich message={msg("page-open-failed", { error: props.error })} />
        <div class="page-load-error-hint">{t("page-ui-tine-did-not-modify-the-file-try-reopening-or")}</div>
      </div>
    </div>
  );
}

/** Why a path-pinned route was refused: its exact file was absent, could not be read, or another page answered. */
export type PinnedPathRefusal = "missing" | "unreadable" | "mismatch";

/**
 * Recovery for a path-pinned page route refused because its exact file was
 * unavailable (GH #863): a sync delivery can briefly remove a file whose title
 * still shows in the feed. The route keeps that exact target and never
 * substitutes a same-name sibling; it retries the full load (with all its
 * identity and admission checks) when the page's publication changes, and,
 * while the file is missing, probes the exact path without touching the
 * refusal UI, from each completed probe after 3 s doubling to 60 s. A file
 * that exists but cannot be read keeps its read error shown and recovers the
 * same way: the first probe that reads it runs the full load again.
 *
 * `begin` starts a load attempt and returns its publication snapshot; `refuse`
 * records a refused attempt and returns the cancel for its probe, if any. The
 * caller owns cancellation (route/graph change, surface retirement, success);
 * `live` is the attempt's route predicate, bound to the current graph here.
 * Cost: one memo per mounted route; at most one exact-path read in flight.
 */
export function createPinnedPathRecovery(route: Accessor<Route>, retry: () => void) {
  const publication = createMemo(() => {
    const r = route();
    return r.kind === "page" && r.path ? changed(pageChangeKey(r.name)) : null;
  });
  const [refusedAt, setRefusedAt] = createSignal<string | null>(null);
  createEffect(() => {
    const at = refusedAt();
    if (at !== null && publication() !== at) retry();
  });
  return {
    begin(): string | null {
      setRefusedAt(null);
      return untrack(publication);
    },
    refuse(at: string | null, refusal: PinnedPathRefusal, r: Route, live: Owner): (() => void) | undefined {
      setRefusedAt(at);
      if (refusal === "mismatch" || r.kind !== "page" || !r.path || !live()) return undefined;
      const owner = graphOwner(live);
      const path = r.path;
      let delay = 3000;
      // The probe repeats while the route stays refused; it records only changed facts.
      const seen = { facts: "" };
      let cancel = () => {};
      const arm = () => {
        const timer = setTimeout(() => { void probe(); }, delay);
        cancel = () => clearTimeout(timer);
      };
      const probe = async () => {
        if (!owner()) return;
        let source: PageReadSource | null = null;
        try {
          const result = await readOwned(owner, backend().getPageByPath(path, value => { source = value; }));
          if (result.kind === "stale") return;
          const dto = result.value;
          if (refusal === "unreadable" || routeAdoptsRead(r, dto) || !refusedPageOpen("probe", r, dto, source, seen)) {
            retry();
            return;
          }
        } catch {
          // Keep the original refusal on a probe failure, with no toast or
          // flight event; a publication can still recover the route.
        }
        if (!owner()) return;
        delay = Math.min(delay * 2, 60_000);
        arm();
      };
      arm();
      return () => cancel();
    },
  };
}
