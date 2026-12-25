import { For, Show, untrack, type JSX } from "solid-js";
import { node as docNode } from "../document";
import { msg, t } from "../i18n";
import { open } from "../navigation";
import { pushToast } from "../toasts";
import { openFormulaEditor, type CtxTarget } from "../ui";
import { boardGroupField as groupFieldForToken, formulaReferenceNames } from "./boardColumns";
import { convertGridToPipeTable } from "./conversions";
import { fieldIdsForBlocks, fieldLabel, isFieldId, type FieldId } from "./fields";
import { setBoardGroupBy } from "./mutations";
import { canFlatten, flatten, hierarchify } from "./restructure";

function sheetFields(ownerId: string): FieldId[] {
  return fieldIdsForBlocks(docNode(ownerId)?.children ?? []).filter(
    (field): field is FieldId => field === "state" || field === "priority" || field.startsWith("prop:")
  );
}

export type SheetMenuTarget = Extract<CtxTarget, { kind: "sheet" }> & { x: number; y: number };

export function SheetMenu(props: SheetMenuTarget & { close: () => void }): JSX.Element {
  // The menu keeps the rows it opened with, whatever changes in the sheet meanwhile; a click asks the sheet again.
  const opened = untrack(() => sheetFields(props.ownerId));
  const fields = () => opened;
  const formulaFields = () => props.fields ?? formulaReferenceNames(fields());
  const formulaActions = () => props.surface === "table" || props.surface === "board";
  const doHierarchify = (field: FieldId) => {
    hierarchify(props.ownerId, field);
    props.close();
  };
  const hierarchifyBy = (field: FieldId) => {
    if (sheetFields(props.ownerId).includes(field)) return doHierarchify(field);
    pushToast(msg("document-block-changed"), "error");
    props.close();
  };
  const doFlatten = () => {
    flatten(props.ownerId);
    props.close();
  };
  const boardField = () => (props.groupBy && isFieldId(props.groupBy) ? props.groupBy : null);
  const boardGroupField = () => groupFieldForToken(props.groupBy);
  const noGrouping = () => props.rowSource === "query" && props.groupBy === "";
  const doGroupBy = (field: FieldId | "") => {
    setBoardGroupBy(props.ownerId, field);
    props.close();
  };

  return (
    <>
      <div class="ctx-item" onClick={() => { open(props.ownerId); props.close(); }}>
        {t("context-menu-ui-open-as-full-page")}
      </div>
      <div class="ctx-sep" />
      <Show when={formulaActions()}>
        <div
          class="ctx-item"
          onClick={() => {
            openFormulaEditor({
              mode: "add", ownerId: props.ownerId, schemaPage: props.schemaPage,
              x: props.x, y: props.y, expr: "", formulas: props.formulas ?? [], fields: formulaFields(),
            });
            props.close();
          }}
        >{t("context-menu-ui-add-formula")}</div>
        <div
          class="ctx-item"
          onClick={() => {
            openFormulaEditor({
              mode: "filter", ownerId: props.ownerId, schemaPage: props.schemaPage,
              x: props.x, y: props.y, expr: props.filter ?? "", formulas: props.formulas ?? [], fields: formulaFields(),
            });
            props.close();
          }}
        >{t("context-menu-ui-edit-filter")}</div>
        <div class="ctx-sep" />
      </Show>
      <Show when={props.surface === "board"}>
        <div class="ctx-item ctx-submenu">
          <span>{t("context-menu-ui-group-by")}</span>
          <div class="ctx-submenu-menu">
            <For each={props.groupFields}>
              {(field) => (
                <div
                  class="ctx-item"
                  classList={{ "ctx-active": !noGrouping() && field === boardGroupField() }}
                  onClick={() => doGroupBy(field)}
                >
                  {!noGrouping() && field === boardGroupField() ? "✓ " : ""}
                  {fieldLabel(field)}
                </div>
              )}
            </For>
            <Show when={props.rowSource === "query"}>
              <div class="ctx-item" classList={{ "ctx-active": noGrouping() }} onClick={() => doGroupBy("")}>{t("context-menu-ui-no-grouping", { choice1: noGrouping() ? "yes" : "no" })}</div>
            </Show>
          </div>
        </div>
        <div class="ctx-sep" />
      </Show>
      <Show when={props.rowSource === "children"} fallback={<div class="ctx-item ctx-disabled">{t("context-menu-ui-no-structural-actions")}</div>}>
        <Show when={props.surface === "grid"}>
          <div class="ctx-item" onClick={() => { convertGridToPipeTable(props.ownerId); props.close(); }}>
            {t("context-menu-ui-convert-to-pipe-table")}
          </div>
          <div class="ctx-sep" />
        </Show>
        <Show when={props.surface === "board" && boardField()}>
          {(field) => (
            <div class="ctx-item" onClick={() => doHierarchify(field())}>{t("context-menu-ui-hierarchify-into-columns")}</div>
          )}
        </Show>
        <Show
          when={fields().length > 0}
          fallback={<div class="ctx-item ctx-disabled">{t("context-menu-ui-hierarchify-by")}</div>}
        >
          <div class="ctx-item ctx-submenu">
            <span>{t("context-menu-ui-hierarchify-by")}</span>
            <div class="ctx-submenu-menu">
              <For each={fields()}>
                {(field) => (
                  <div class="ctx-item" onClick={() => hierarchifyBy(field)}>
                    {fieldLabel(field)}
                  </div>
                )}
              </For>
            </div>
          </div>
        </Show>
        <div
          class="ctx-item"
          classList={{ "ctx-disabled": !canFlatten(props.ownerId) }}
          onClick={() => { if (canFlatten(props.ownerId)) doFlatten(); }}
        >{t("context-menu-ui-flatten")}</div>
      </Show>
    </>
  );
}
