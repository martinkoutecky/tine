import { For, onCleanup, untrack, useContext, type JSX } from "solid-js";
import { liveWriteTarget, node as docNode } from "../document";
import { msg, t } from "../i18n";
import { open } from "../navigation";
import { SurfaceContext } from "../render";
import { pushToast } from "../toasts";
import { openFormulaEditor, openSheetContextMenu, type CtxTarget } from "../ui";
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
type SheetState = NonNullable<ReturnType<SheetMenuTarget["read"]>>;

/** The sheet views on screen now. */
const drawn = new Set<{ place: string; ownerId: () => string; surface: SheetMenuTarget["surface"]; read: () => SheetState }>();

/** The right press on a sheet, to be made once by each view that shows one. Its menu asks at each click the view that
 *  shows that block in that way at that place then: a sheet drawn anew (a query's answer) is the same sheet. */
export function sheetMenuOpener(ownerId: () => string, surface: SheetMenuTarget["surface"], read: () => SheetState): (event: MouseEvent) => void {
  const view = { place: useContext(SurfaceContext), ownerId, surface, read };
  drawn.add(view);
  onCleanup(() => drawn.delete(view));
  return (event) => {
    const id = ownerId();
    if (!docNode(id)) return;
    event.preventDefault();
    event.stopPropagation();
    openSheetContextMenu(event.clientX, event.clientY, id, surface, () =>
      [...drawn].find((each) => each.place === view.place && each.surface === surface && each.ownerId() === id)?.read() ?? null);
  };
}

interface Row { id: string; label: string; run?: () => void; disabled?: boolean; active?: boolean; rows?: Row[] }
const SEP = { id: "sep", label: "" } satisfies Row;

/** The rows for the sheet as `now` describes it. A row only says what it does; it checks nothing. */
function sheetRows(menu: SheetMenuTarget, now: SheetState): Row[] {
  const fields = sheetFields(menu.ownerId);
  const formula = (mode: "add" | "filter") => () => openFormulaEditor({
    mode, ownerId: menu.ownerId, schemaPage: now.schemaPage, x: menu.x, y: menu.y,
    expr: mode === "add" ? "" : now.filter ?? "", formulas: now.formulas ?? [], fields: now.fields ?? formulaReferenceNames(fields),
  });
  const boardField = now.groupBy && isFieldId(now.groupBy) ? now.groupBy : null;
  const noGrouping = now.rowSource === "query" && now.groupBy === "";
  const grouped = noGrouping ? null : groupFieldForToken(now.groupBy);
  const groupRow = (field: FieldId): Row => ({
    id: `group:${field}`, label: `${field === grouped ? "✓ " : ""}${fieldLabel(field)}`, active: field === grouped,
    run: () => setBoardGroupBy(menu.ownerId, field),
  });
  const hierarchifyRows = fields.map((field): Row => ({ id: `hierarchify:${field}`, label: fieldLabel(field), run: () => hierarchify(menu.ownerId, field) }));

  return [
    { id: "open", label: t("context-menu-ui-open-as-full-page"), run: () => open(menu.ownerId) },
    SEP,
    ...(menu.surface === "table" || menu.surface === "board" ? [
      { id: "add-formula", label: t("context-menu-ui-add-formula"), run: formula("add") },
      { id: "edit-filter", label: t("context-menu-ui-edit-filter"), run: formula("filter") },
      SEP,
    ] : []),
    ...(menu.surface === "board" ? [
      { id: "group-by", label: t("context-menu-ui-group-by"), rows: [
        ...(now.groupFields ?? []).map(groupRow),
        ...(now.rowSource === "query" ? [{
          id: "no-grouping", label: t("context-menu-ui-no-grouping", { choice1: noGrouping ? "yes" : "no" }),
          active: noGrouping, run: () => setBoardGroupBy(menu.ownerId, ""),
        }] : []),
      ] },
      SEP,
    ] : []),
    ...(now.rowSource !== "children" ? [{ id: "no-structural", label: t("context-menu-ui-no-structural-actions"), disabled: true }] : [
      ...(menu.surface === "grid" ? [
        { id: "pipe-table", label: t("context-menu-ui-convert-to-pipe-table"), run: () => convertGridToPipeTable(menu.ownerId) },
        SEP,
      ] : []),
      ...(menu.surface === "board" && boardField
        ? [{ id: "hierarchify-columns", label: t("context-menu-ui-hierarchify-into-columns"), run: () => hierarchify(menu.ownerId, boardField) }]
        : []),
      hierarchifyRows.length
        ? { id: "hierarchify-by", label: t("context-menu-ui-hierarchify-by"), rows: hierarchifyRows }
        : { id: "hierarchify-by", label: t("context-menu-ui-hierarchify-by"), disabled: true },
      { id: "flatten", label: t("context-menu-ui-flatten"), disabled: !canFlatten(menu.ownerId), run: () => flatten(menu.ownerId) },
    ]),
  ];
}

export function SheetMenu(props: SheetMenuTarget & { close: () => void }): JSX.Element {
  const target = liveWriteTarget(untrack(() => props.ownerId), "tree");
  const rows = () => {
    const now = props.read();
    return now ? sheetRows(props, now) : [];
  };
  // The rows are the ones the menu opened with: a change made elsewhere moves none of them under the pointer.
  const opened = untrack(rows);
  // What a row does is looked up at the click, in the sheet as it is then.
  const choose = (id: string) => {
    if (target()) {
      const row = rows().flatMap((each) => each.rows ?? [each]).find((each) => each.id === id);
      if (row?.run && !row.disabled) row.run();
      else pushToast(msg("document-block-changed"), "error");
    }
    props.close();
  };
  const item = (row: Row) => row === SEP ? <div class="ctx-sep" />
    : row.rows ? (
      <div class="ctx-item ctx-submenu">
        <span>{row.label}</span>
        <div class="ctx-submenu-menu">
          <For each={row.rows}>{item}</For>
        </div>
      </div>
    ) : (
      <div
        class="ctx-item"
        classList={{ "ctx-active": !!row.active, "ctx-disabled": !!row.disabled }}
        onClick={() => { if (!row.disabled) choose(row.id); }}
      >{row.label}</div>
    );

  return <For each={opened}>{item}</For>;
}
