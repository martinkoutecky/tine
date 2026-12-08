import { t } from "../i18n";
import { FailureBoundary } from "../components/FailureBoundary";
/** GH #619 item 7: the results of the query AS THE SHEET NOW SHOWS IT, inside the sheet.
 *
 *  The sheet covers the block's own results, so without this a user editing conditions sees nothing
 *  change until the sheet closes. This pane runs the session's current query (including an unsaved
 *  text-pane draft) itself, so what it shows is what the sheet's conditions say, not what was last
 *  persisted. Unit cost: one `query_run` per settled edit (a 250 ms quiet window collapses a burst of
 *  edits to one), at most `PREVIEW_ROWS` rows rendered, no graph write. A superseded answer never
 *  lands (I-20: `latestOwner`), and an identical request shares its in-flight IPC with the block's own
 *  run (`sharedQueryResult`). */
import { For, Show, createEffect, createMemo, createSignal, onCleanup, untrack, type JSX } from "solid-js";
import { backend } from "../backend";
import { graphEpoch, graphMeta } from "../graphSession";
import { createQuerySubscription } from "../querySubscription";
import { graphOwner, latestOwner, readOwned } from "../owned";
import { sharedQueryResult } from "../queryResultCache";
import { readLatestOr } from "../resourceRead";
import { createAnswerDay } from "../journal";
import { authoredBlockExcerpt } from "../render/block";
import { sourceFormatForPage } from "../document";
import { bothFamilies } from "../queryTwin";
import { SearchResultRow } from "../references";
import type { ExecutionContext, PageRow, Query, ViewSettings } from "./index";
import type { RefGroup } from "../types";
import { captureResultsTicket, resultsEpoch, resultsSettled, resultsTicketCurrent } from "../queryResultsEpoch";
import { createGraphResource } from "../graphResource";

const errorText = (error: unknown): string => (error instanceof Error ? error.message : String(error));

/** Rows rendered in the preview; the count line still reports the full total. */
export const PREVIEW_ROWS = 25;
/** Quiet time before a changed query runs. */
export const PREVIEW_DEBOUNCE_MS = 250;

interface PreviewRequest {
  query: Query;
  view: ViewSettings;
  context?: ExecutionContext;
  both: boolean;
  key: string;
  question: string;
}
/** GH #619 item 9: what "Pages and blocks" adds to an answer — the per-family totals and cut-off flags. */
interface PreviewFamilies {
  pageTotal: number;
  blockTotal: number;
  pageMore: boolean;
  blockMore: boolean;
  pageNote: string | null;
  blockNote: string | null;
}
interface PreviewAnswer {
  key: string;
  anchor: "block" | "page";
  blocks: { page: string; breadcrumb: string[]; text: string }[];
  pages: PageRow[];
  total: number;
  diagnostics: string[];
  families: PreviewFamilies | null;
  /** The backend's `as_of_day`: set only for a day-relative query (card hB3Lv8). */
  asOfDay: number | null;
}

type PreviewBlock = PreviewAnswer["blocks"][number];
const previewBlocks = (groups: RefGroup[]): PreviewBlock[] => groups.flatMap((group) => {
  const format = sourceFormatForPage(group.page, group.kind, group.path, group.format);
  return group.blocks.map((block) => ({
    page: group.page,
    breadcrumb: block.breadcrumb ?? [],
    text: format ? [block.marker, authoredBlockExcerpt(block.raw, format)].filter(Boolean).join(" ") : block.raw,
  }));
});

function without(groups: RefGroup[], hostBlockId: string | undefined): RefGroup[] {
  if (!hostBlockId) return groups;
  return groups
    .map((group) => ({ ...group, blocks: group.blocks.filter((block) => block.id !== hostBlockId) }))
    .filter((group) => group.blocks.length > 0);
}

/** Unexpected render/resource failures stay within this preview; Retry remounts it. */
export function QueryLivePreview(props: {
  query: () => Query | undefined;
  view: () => ViewSettings;
  context?: () => ExecutionContext | undefined;
  /** The block the query is written in: never one of its own results. */
  hostBlockId?: string;
  /** "Pages and blocks" mode: show both families of the query, as the block itself does. */
  both?: () => boolean;
}): JSX.Element {
  return <FailureBoundary region="Query preview"><QueryLivePreviewContent {...props} /></FailureBoundary>;
}

function QueryLivePreviewContent(props: Parameters<typeof QueryLivePreview>[0]): JSX.Element {
  const answerDay = createAnswerDay();
  const context = () => ({ ...props.context?.(), day: answerDay.day() });
  const questionKey = () => JSON.stringify([props.query(), props.view(), context(), props.both?.() === true]);
  const subscription = createQuerySubscription(() => {
    const query = props.query();
    return !query ? undefined : props.both?.() ? { kind: "full" }
      : { kind: "query", query, context: context() };
  }, answerDay.day, () => [`ir-preview\0${questionKey()}`, `ir-twin\0preview\0${questionKey()}`]);
  const request = createMemo<PreviewRequest | undefined>(() => {
    const query = props.query();
    if (!query || !resultsSettled()) return undefined;
    const view = props.view();
    const both = props.both?.() === true;
    const question = questionKey();
    return { query, view, context: context(), both, question, key: JSON.stringify([question, resultsEpoch(), subscription.revision()]) };
  }, undefined, { equals: (a, b) => a?.key === b?.key });

  const [settled, setSettled] = createSignal<PreviewRequest | undefined>(untrack(request));
  createEffect(() => {
    const next = request();
    if (next?.key === untrack(settled)?.key) return;
    const timer = setTimeout(() => setSettled(next), PREVIEW_DEBOUNCE_MS);
    onCleanup(() => clearTimeout(timer));
  });

  const owners = {};
  const [answer] = createGraphResource(settled, async (req): Promise<PreviewAnswer | undefined> => {
    const owner = latestOwner(owners, "preview", graphOwner());
    const scope = `${graphMeta()?.root ?? ""}\0${graphEpoch()}`;
    if (!await subscription.ready()) return undefined;
    const floor = subscription.floor();
    const ticket = captureResultsTicket();
    if (!ticket.settled) return undefined;
    const landed = await readOwned(owner, sharedQueryResult(
      scope,
      `ir-preview\0${req.question}`, floor,
      () => backend().queryRun(req.query, req.view, req.context),
    ));
    if (landed.kind === "stale" || !resultsTicketCurrent(ticket)) return undefined;
    const result = landed.value.answer;
    const diagnostics = (result.diagnostics ?? []).filter((d) => !d.disabled).map((d) => d.message);
    const asOfDay = result.as_of_day ?? null;
    if (req.both) {
      const twin = await bothFamilies(owner, {
        scope, key: `preview\0${req.question}`, floor, query: req.query, view: req.view,
        context: req.context, own: landed.value, hostBlockId: props.hostBlockId,
      });
      if (!twin || !resultsTicketCurrent(ticket)) return undefined;
      const blocks = previewBlocks(twin.blockGroups);
      return {
        key: req.key, anchor: result.anchor, blocks, pages: twin.both.pages,
        total: twin.both.pageTotal + blocks.length, diagnostics,
        families: {
          pageTotal: twin.both.pageTotal, blockTotal: blocks.length,
          pageMore: twin.both.pageMore, blockMore: twin.both.blockMore,
          pageNote: twin.both.pageNote, blockNote: twin.both.blockNote,
        },
        asOfDay,
      };
    }
    if (result.anchor === "page") {
      return { key: req.key, anchor: "page", blocks: [], pages: result.pages, total: result.matched_total ?? result.pages.length, diagnostics, families: null, asOfDay };
    }
    const blocks = previewBlocks(without(result.groups, props.hostBlockId));
    return { key: req.key, anchor: "block", blocks, pages: [], total: blocks.length, diagnostics, families: null, asOfDay };
  });

  // The count and rows shown are always for the query the user last SETTLED on; while a newer one is
  // running the older rows stay (dimmed), so the pane does not flash empty on every keystroke.
  const shown = (): PreviewAnswer | undefined => readLatestOr(answer, undefined, "query preview");
  const pending = () => request()?.key !== shown()?.key;
  answerDay.follow(() => shown()?.asOfDay);

  return (
    <div class="qs-live" role="region" aria-label={t("query-query-live-preview-live-results")} aria-busy={pending() ? "true" : "false"}
      classList={{ "qs-live-pending": pending() }}>
      <Show when={answer.error === undefined} fallback={
        <p class="qs-live-count" role="alert">{t("query-preview-load-failed", { detail: errorText(answer.error) })}</p>}>
        <Show when={shown()} fallback={<p class="qs-live-count" role="status">{t("query-query-live-preview-running")}</p>}>
          {(current) => (
            <>
              <p class="qs-live-count" role="status">
                <Show when={current().families} fallback={<>
                  {t("query-preview-count", { kind: current().anchor, count: current().total })}
                  <Show when={current().total > PREVIEW_ROWS}>{t("query-preview-limit", { count: PREVIEW_ROWS })}</Show>
                </>}>
                  {(families) => <>
                    {t("query-preview-families", { pages: families().pageTotal, blocks: families().blockTotal })}
                    <Show when={families().pageTotal > PREVIEW_ROWS || families().blockTotal > PREVIEW_ROWS}>{t("query-preview-family-limit", { count: PREVIEW_ROWS })}</Show>
                  </>}
                </Show>
              </p>
              <Show when={current().diagnostics.length > 0}>
                <p class="qs-live-diagnostics" role="alert">{current().diagnostics.join(" · ")}</p>
              </Show>
              <Show when={current().total === 0 && current().diagnostics.length === 0}>
                <p class="qs-live-empty">{t("query-query-live-preview-nothing-matches-these-conditions")}</p>
              </Show>
              <ul class="qs-live-rows" aria-label={t("query-query-live-preview-live-results")}>
                <For each={current().pages.slice(0, PREVIEW_ROWS)}>{(row) => (
                  <li class="qs-live-row qs-live-page"><span class="switcher-kind">{t("query-query-live-preview-page")}</span> <span>{row.name}</span></li>
                )}</For>
                <For each={current().blocks.slice(0, PREVIEW_ROWS)}>{(row) => (
                  <li class="qs-live-row switcher-row block-result">
                    <SearchResultRow page={row.page} breadcrumb={row.breadcrumb} text={row.text} spans={[]} />
                  </li>
                )}</For>
              </ul>
              <Show when={current().families}>{(families) => <>
                <Show when={families().pageNote}>{(note) => <p class="qs-live-diagnostics" role="note">{t("query-preview-pages-note", { detail: note() })}</p>}</Show>
                <Show when={families().blockNote}>{(note) => <p class="qs-live-diagnostics" role="note">{t("query-preview-blocks-note", { detail: note() })}</p>}</Show>
                <Show when={families().pageMore}><p class="qs-live-more">{t("query-query-live-preview-more-pages-match-than-are-shown")}</p></Show>
                <Show when={families().blockMore}><p class="qs-live-more">{t("query-query-live-preview-more-blocks-match-than-are-shown")}</p></Show>
              </>}</Show>
            </>
          )}
        </Show>
      </Show>
    </div>
  );
}
