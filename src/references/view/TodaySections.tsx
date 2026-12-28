// What shows under today's journal (OG page/today-queries, GH #605): the
// sections page when one is marked `tine.journal-sections:: true`, else
// config.edn `:default-queries` followed by the built-in agenda.
// Policy: src/journalSections.ts.
import { For, Match, Show, Switch, createResource, createSignal, type JSX } from "solid-js";
import { backend } from "../../interface";
import { bindingCurrent, captureBinding } from "../../binding";
import { graphConfig } from "../../graphSession";
import { changed, changedAny, pageChangeKey } from "../../changeKeys";
import { JOURNAL_SECTIONS_MARKER } from "../../graphConfigDefaults.gen";
import { markerChangeKeys } from "../../tineKeys";
import { bindingOwner, graphOwner, readOwned } from "../../owned";
import { errorFamily } from "../../errorFamily";
import { formatQueryMacro, hideKeys, splitProps } from "../../text";
import { readOr } from "../../interface";
import { agendaQuery, agendaTql } from "../../ui";
import { fromRow, guideNameFor } from "../../names";
import { open } from "../../navigation";
import { ensureGuidePagesLoaded } from "../../guide";
import { createPage } from "../../document";
import { pushToast } from "../../toasts";
import { t } from "../../i18n";
import { QueryMacro } from "../../query/QueryMacro";
import { BeginQuery } from "../../query/BeginQuery";
import { inspectBeginQuery } from "../../render/beginQuery";
import { detectMacro } from "../../render";
import { ResourceFailure } from "../../components/ResourceFailure";
import { DEFAULT_JOURNAL_SECTIONS_PAGE, locateSectionsPages, sectionItems, seedSectionsPage, type SectionItem } from "../../journalSections";
import type { Format } from "../../types";
import { blockFoldState, soleBlockMacro } from "../../text/parse";
import { createGraphResource } from "../../graphResource";
import { QueryLocationContext, queryBlockLocation } from "../../render/queryLocation";

const classify = (raw: string, format: Format): SectionItem["kind"] | null => {
  const macro = soleBlockMacro(raw, format);
  if (macro?.name === "upcoming" && macro.args.length === 0) return "upcoming";
  return detectMacro(raw, format)?.kind === "query" ? "query" : inspectBeginQuery(raw, format) ? "begin-query" : null;
};

/** The block on the sections page that holds the section's fold (GH #957). */
const foldSection = (item: SectionItem, page: string) => {
  const fold = blockFoldState(item.raw, item.format);
  return { id: item.id, page, folded: fold === "absent" ? undefined : fold === "collapsed" };
};

type Sections = { page: string; items: SectionItem[]; ambiguous: string[] } | null;

/** GH #834: a re-read (any full refresh re-reads the sections page) hands back
 * fresh item objects, and `<For>` keys by identity: every unchanged section
 * would unmount and drop its adopted answer, so `hideWhenEmpty` hid it until a
 * new answer landed and the page below shifted. Keep the previous object for
 * every item whose kind, text and format are unchanged. */
function reuseUnchanged(previous: Sections | undefined, next: Sections): Sections {
  if (!previous || !next) return next;
  const pool = [...previous.items];
  // A fold is not a change of the section: folding one must not mount it again.
  const text = (item: SectionItem) => splitProps(item.raw, hideKeys(["collapsed"]), item.format).visible;
  const items = next.items.map(item => {
    const at = pool.findIndex(old => old.id === item.id && old.kind === item.kind && old.format === item.format && text(old) === text(item));
    return at < 0 ? item : pool.splice(at, 1)[0];
  });
  const same = previous.page === next.page && items.length === previous.items.length
    && items.every((item, i) => item === previous.items[i])
    && previous.ambiguous.length === next.ambiguous.length
    && previous.ambiguous.every((name, i) => name === next.ambiguous[i]);
  return same ? previous : { ...next, items };
}

export function JournalSectionsHeader(): JSX.Element {
  const openGuide = async () => {
    const owner = graphOwner();
    try {
      await ensureGuidePagesLoaded();
      if (owner()) open(fromRow({ name: guideNameFor("Reference/Journals, tasks, and scheduling"), pageKind: "page" }), "sidebar");
    } catch (error) {
      if (owner()) pushToast(t("guide-couldn-t-open-the-guide", { error: String(error) }), "error");
    }
  };
  return <div class="journal-sections-header">
    <span>{t("journal-sections-explanation")}</span>{" "}
    <button type="button" onClick={() => void openGuide()}>{t("help-guide")}</button>
  </div>;
}

async function readSections(names: string[]): Promise<Sections> {
  if (names.length === 0) return null;
  const read = await readOwned(graphOwner(), backend().getPage(names[0], "page"));
  if (read.kind !== "current" || !read.value) return null;
  const format = read.value.format ?? "md";
  return { page: read.value.name, items: sectionItems(read.value.blocks, format, classify), ambiguous: names.slice(1) };
}

/** Create the sections page from the current config sections and open it.
 *  A page of the default name the user already has is never overwritten:
 *  the next free "Journal sections N" is taken (createPage refuses an existing
 *  file without a base revision). */
export async function customizeTodaySections(): Promise<void> {
  const binding = captureBinding();
  const owner = bindingOwner();
  const format: Format = graphConfig().preferred_format;
  const agenda = formatQueryMacro(agendaTql(), "tql");
  for (let n = 1; n < 100; n += 1) {
    const name = n === 1 ? DEFAULT_JOURNAL_SECTIONS_PAGE : `${DEFAULT_JOURNAL_SECTIONS_PAGE} ${n}`;
    try {
      const existing = await readOwned(owner, backend().getPage(name, "page"));
      if (existing.kind === "stale") return;
      if (existing.value) continue;
      await createPage(name, seedSectionsPage(name, format, agenda), { bindingGeneration: binding.backendGeneration });
    } catch (error) {
      if (bindingCurrent(binding) && errorFamily(error) === "conflict") continue;
      pushToast(t("journal-sections-create-failed", { page: name, error: String(error) }), "error");
      return;
    }
    if (bindingCurrent(binding)) open(fromRow({ name, pageKind: "page" }));
    return;
  }
}

export function TodaySections(props: { today: string; upcoming?: JSX.Element }): JSX.Element {
  const [pages, { refetch: refetchPages }] = createResource(() => changedAny(markerChangeKeys(JOURNAL_SECTIONS_MARKER)), locateSectionsPages);
  const [sections, { refetch }] = createGraphResource(() => {
    const names = readOr(pages, undefined, "sections pages");
    return names && { names, revision: names.map(name => changed(pageChangeKey(name))).join("\0") };
  }, async (source, info): Promise<Sections> => reuseUnchanged(info.value as Sections | undefined, await readSections(source.names)));
  const current = () => readOr(sections, null, "today sections");
  const [busy, setBusy] = createSignal(false);
  const customize = () => {
    if (busy()) return;
    setBusy(true);
    void customizeTodaySections().finally(() => setBusy(false));
  };
  return (
    <>
      <ResourceFailure of={pages} what="today's sections" onRetry={() => void refetchPages()} />
      <ResourceFailure of={sections} what="today's sections" onRetry={() => void refetch()} />
      <Show when={current()} fallback={
        // Resolve which sections own this journal before showing the fallback;
        // otherwise config results can flash before a sections page replaces them.
        // A settled fallback stays mounted through ordinary save refetches.
        <Show when={sections.state === "ready" || sections.state === "refreshing"}>
          <ConfigSections today={props.today} />
          <button class="today-sections-customize" type="button" disabled={busy()} onClick={customize}>
            {t("journal-sections-customize")}
          </button>
        </Show>
      }>
        {(found) => (
          <div class="today-queries today-sections" data-sections-page={found().page}>
            <Show when={found().ambiguous.length > 0}>
              <div class="config-diagnostic" role="status">
                {t("journal-sections-ambiguous", { page: found().page, others: found().ambiguous.join(", ") })}
              </div>
            </Show>
            <For each={found().items}>
              {(item) => <div class="default-journal-query"><QueryLocationContext.Provider value={queryBlockLocation(item.id)}>
                <Switch>
                  <Match when={item.kind === "upcoming"}>{props.upcoming}</Match>
                  <Match when={item.kind === "query" && detectMacro(item.raw, item.format)}>
                    {(macro) => <QueryMacro body={macro().inner} currentPage={props.today} hideWhenEmpty sourceOffset={macro().sourceExtent?.start}
                      section={foldSection(item, found().page)}
                      // View edits happen on the sections page; result blocks remain live.
                      hostRaw={{ raw: item.raw, format: item.format }} />}
                  </Match>
                  <Match when={item.kind === "begin-query" && inspectBeginQuery(item.raw, item.format)}>
                    {(match) => <BeginQuery match={match()} currentPage={props.today} hideWhenEmpty
                      section={foldSection(item, found().page)} />}
                  </Match>
                </Switch>
              </QueryLocationContext.Provider></div>}
            </For>
          </div>
        )}
      </Show>
    </>
  );
}

/** No sections page: config.edn's queries, then the agenda (unchanged). */
function ConfigSections(props: { today: string }): JSX.Element {
  return (
    <>
      <For each={graphConfig().journal_config_diagnostics}>
        {(message) => <div class="config-diagnostic" role="status">{t("journal-config-diagnostic", { message })}</div>}
      </For>
      <div class="today-queries">
        <For each={graphConfig().default_journal_queries}>
          {(query) => <div class="default-journal-query">
            <Show when={!query.error} fallback={<div class="query-error" role="alert">{t("journal-query-error", { title: query.title ?? t("journal-query-untitled"), error: query.error ?? "" })}</div>}>
              <QueryMacro body={query.body} title={query.title ?? undefined} currentPage={props.today} hideWhenEmpty configQuery />
            </Show>
          </div>}
        </For>
      </div>
      <Show when={!graphConfig().disable_scheduled_and_deadline_query}>
        <div class="agenda-block">
          <QueryMacro body={agendaQuery()} title={t("journal-agenda-title")} builtIn hideWhenEmpty />
        </div>
      </Show>
    </>
  );
}
