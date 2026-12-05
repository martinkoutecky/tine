import { Show, type JSX } from "solid-js";
import { captureBinding, stillBound } from "../binding";
import { appendToTodayJournal, node as docNode, pageByName, readPageProperty, setPageProperty, type FeedPage } from "../document";
import { startEditing } from "../editorController";
import { msg, t } from "../i18n";
import { retainJournalViewsAcrossAppend } from "../journalViewChanges";
import { current as currentRouter, open } from "../navigation";
import { isPublishedExport } from "../publishedBackend";
import { readOr } from "../resourceRead";
import { createTagTableAvailabilityResource, createTagTableResource } from "../tagTable";
import { tagRef } from "../tags";
import { pushToastUnique } from "../toasts";
import { reportUiFailure } from "../uiFailure";
import { ResourceFailure } from "./ResourceFailure";
import { SheetTable } from "./SheetTable";

const TAG_TABLE_PROP = "tine.tag-table";

export function tagTableEnabled(pageName: string): boolean {
  return readPageProperty(pageName, TAG_TABLE_PROP)?.toLowerCase() === "true";
}

export function TagTableToggle(props: { page: FeedPage }): JSX.Element {
  // A published export has no query engine behind `queryRun` and cannot save the
  // page property this button toggles, so it offers no toggle and asks nothing
  // (master GH #549).
  const live = !isPublishedExport();
  const [available] = createTagTableAvailabilityResource(() => props.page.name, () => live && props.page.kind === "page");
  const enabled = () => tagTableEnabled(props.page.name);
  const visible = () => live && props.page.kind === "page" && (enabled() || readOr(available, false, "tag table toggle"));
  return (
    <Show when={visible()}>
      <button
        class="tag-table-toggle"
        classList={{ active: enabled() }}
        title={enabled() ? t("page-ui-hide-tag-table") : t("page-ui-show-tagged-blocks-as-a-table")}
        onClick={() => setPageProperty(props.page.name, TAG_TABLE_PROP, enabled() ? null : "true")}
      >{t("page-ui-table")}</button>
    </Show>
  );
}

export function TagPageTable(props: { pageName: string }): JSX.Element {
  const [groupsResource, { refetch }] = createTagTableResource(() => props.pageName);
  // A rejected read (the query lifecycle reports its own failures as `error`, so this
  // is the unanticipated case) must not throw into render: readOr, and the
  // failure row because an empty table would claim "no tagged blocks".
  const answer = () => readOr(groupsResource, undefined, "tag table");
  const addRow = async () => {
    const binding = captureBinding();
    const router = currentRouter();
    const intent = router.routeIntentRevision();
    const restoreViews = retainJournalViewsAcrossAppend();
    let receipt: { id: string; path: string } | undefined;
    try {
      const ok = await appendToTodayJournal(`${tagRef(props.pageName)} `, (name, roots) => {
        const page = pageByName(name);
        const path = page?.id ?? page?.proposalPath;
        const id = roots.at(-1);
        if (id && path) receipt = { id, path };
      });
      if (!ok) {
        if (stillBound(binding)) pushToastUnique(msg("page-ui-could-not-add-journal-row"), "error");
        return;
      }
    } catch (error) {
      if (stillBound(binding)) reportUiFailure("page-refresh", error);
      return;
    }
    if (!receipt || !stillBound(binding) || router.routeIntentRevision() !== intent || currentRouter() !== router) return;
    const row = docNode(receipt.id);
    const page = row && pageByName(row.page);
    if (!row || page?.id !== receipt.path) return;
    const route = router.route();
    if (route.kind === "page" && route.day !== undefined && route.name === page.name && route.path !== receipt.path) {
      open({ name: page.name, pageKind: page.kind, path: receipt.path, block: row.id }, "here", {
        router, show: "in-page", onReveal: id => {
          const revealed = docNode(id);
          if (revealed) startEditing(id, revealed.raw.length);
        },
      });
    } else if (!restoreViews({ name: page.name, path: page.id })) {
      startEditing(row.id, row.raw.length);
    }
  };
  return (
    <div class="tag-page-table">
      <ResourceFailure of={groupsResource} what="the tag table" onRetry={() => void refetch()} />
      <Show when={!answer()?.error} fallback={<div role="alert">{t("page-ui-tag-table-couldn-t-load", { error: answer()?.error ?? "" })}</div>}>
        <SheetTable
          ownerId={`tag-page:${encodeURIComponent(props.pageName)}`}
          rowSource="query"
          groups={answer()?.groups ?? []}
          addRow={addRow}
          addRowLabel={t("page-ui-add-row", { value1: tagRef(props.pageName) })}
          schemaPage={props.pageName}
        />
      </Show>
    </div>
  );
}
