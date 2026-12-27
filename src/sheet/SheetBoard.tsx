import { ownSelectionSurface, sheetSurfaceKey, cellSel, cellOwner, cellIsSelected, dropSelection, focusOnMount, registerTransientLayer, setDragSelectionSuppressed, type CellSel, type SheetCellCtx } from "../actions";
import { t, msg } from "../i18n";
import { sheetSourceRows } from "./sheetRows";
import { QueryResultTask, openQueryResult } from "../query/ui";
import { displayLimitThrough, sheetCellMenu } from "./interactions";
import { clearOnBindingInvalidated } from "../binding";
import { liveWriteTarget } from "../document";
import { For, Show, createEffect, createMemo, createSignal, mapArray, onCleanup, onMount, untrack, useContext, type JSX } from "solid-js";
import { observeNear, unobserveNear } from "../lazyObserve";
import { blockPageReadOnly, formatForBlock, readPageProperty, readPageProperties, sourceFormatForPage, node as docNode, editingId, editingOwner } from "../document";
import { facetsOf } from "../text";
import { InlineText } from "../render";
import { BlockRenderBoundary } from "../render/BlockRenderBoundary";
import { SheetCellContext } from "./context";
import {
  addEmptyTagColumn,
  clearSelectedSheetInstance,
  clearEmptyTagColumns,
  emptyTagColumnsForBoard,
  pruneEmptyTagColumns,
  registerSheetViewAdapter,
  rebaseSelectedCell,
  rebaseSelectedRange,
  setCellSel,
  startCellEditing,
} from "./selection";
import {
  cycleField,
  fieldLabel,
  groupKeysForBlock,
  isFormulaField,
  writeTagDelta,
  writeFieldVisibly,
  type FieldId,
} from "./fields";
import { hasTagMember } from "../names";
import { fieldIdentity, parseFields, schemaByIdentity, sheetConfig, type FieldSpec } from "./config";
import { formulasOf, mergeFormulas } from "./formulaFields";
import { formulaReferenceNames, boardCardChips, boardGroupField, buildBoardColumns, type BoardColumn as BoardColumnOf } from "./boardColumns";
import { createRecordFieldsMemo, sameItems, recordFacets, rowRaw, tableFieldOrder } from "./tableFields";
import { createFormulaFilterMemo, formulaRowKey, liveFormulaClock, liveFormulaRowNode, type FormulaEvalRow } from "./formulaEval";
import { setBoardGroupBy } from "./mutations";
import { graphEpoch } from "../graphSession";
import { openDatePicker, workflow } from "../ui";
import { sheetMenuOpener } from "./SheetMenu";
import { pushToast } from "../toasts";
import { blockBackgroundColor } from "../blockColors";
import type { RefGroup } from "../types";
import { Editor } from "../editor/ClassicBlockEditor";
import { SurfaceContext } from "../render";
import { authoredBlockLine } from "../render/block";
import { isBareTagName } from "../tags";
import { hydrateVisibleQueryPages, SHEET_RENDER_PAGE } from "./queryHydration";

import { elementFromPointIn, windowOf } from "../windowRealm";
type RowRecord = FormulaEvalRow;

type BoardColumn = BoardColumnOf<RowRecord>;

interface BoardDragCoordinator {
  start(pointerId: number, cancel: () => void): void;
  owns(pointerId: number, cancel: () => void): boolean;
  finish(pointerId: number, cancel: () => void): void;
  targetAtPoint(x: number, y: number): { col: number; columnId: string } | null;
}

let activeBoardDrag: { board: symbol; pointerId: number; cancel: () => void } | null = null;

function boardColumnId(key: string | null): string {
  return JSON.stringify(key);
}

export const __sheetBoardTestHooks: {
  onGroupingRowWalk?: (rowId: string) => void;
  onPointIndexRow?: (rowId: string) => void;
} = {};

export function SheetBoard(props: {
  ownerId: string;
  rowSource: "children" | "query";
  groupBy?: string | null;
  groups?: readonly RefGroup[];
  schemaPage?: string;
  hostProperties?: readonly [string, string][];
}): JSX.Element {
  const surfaceId = useContext(SurfaceContext);
  ownSelectionSurface(sheetSurfaceKey(props.ownerId, surfaceId), undefined, surfaceId);
  /** A query's explicit "No grouping" (the engine's `Cleared`, `group_by === ""`):
   *  one column holding every result. An ordinary board has no such state. */
  const ungrouped = () => props.rowSource === "query" && props.groupBy === "";
  const childRows = createMemo(() => (docNode(props.ownerId)?.children ?? [])
    .map(id => ({ id, page: docNode(props.ownerId)?.page ?? "" })));
  const childFields = createRecordFieldsMemo(childRows, () => false);
  const [drag, setDrag] = createSignal<{ id: string; col: number; row: number; overCol: number | null } | null>(null);
  let boardElement: HTMLDivElement | undefined;
  const boardInstance = Symbol("sheet-board");
  const dragCoordinator: BoardDragCoordinator = {
    start(pointerId, cancel) {
      activeBoardDrag?.cancel();
      activeBoardDrag = { board: boardInstance, pointerId, cancel };
    },
    owns(pointerId, cancel) {
      return activeBoardDrag?.board === boardInstance && activeBoardDrag.pointerId === pointerId && activeBoardDrag.cancel === cancel;
    },
    finish(pointerId, cancel) {
      if (this.owns(pointerId, cancel)) activeBoardDrag = null;
    },
    targetAtPoint(x, y) {
      const column = (elementFromPointIn(boardElement, x, y) as HTMLElement | null)
        ?.closest(".sheet-board-column") as HTMLElement | null;
      if (!column || column.closest(".sheet-board") !== boardElement) return null;
      const col = Number(column.dataset.boardCol);
      const columnId = column.dataset.boardColumnId;
      return Number.isFinite(col) && columnId !== undefined ? { col, columnId } : null;
    },
  };
  onCleanup(() => {
    if (activeBoardDrag?.board === boardInstance) activeBoardDrag.cancel();
  });
  const [addingTag, setAddingTag] = createSignal(false);
  const [tagInputInvalid, setTagInputInvalid] = createSignal(false);
  const hostProperties = createMemo(() => {
    if (props.hostProperties) return props.hostProperties;
    const owner = docNode(props.ownerId);
    return owner ? facetsOf(owner.raw, formatForBlock(props.ownerId)).properties : [];
  });
  const config = createMemo(() => sheetConfig(hostProperties()));
  const schemaFields = createMemo<readonly FieldSpec[]>(() => {
    const own = config().fields;
    if (own.length > 0) return own;
    return props.schemaPage ? parseFields(readPageProperty(props.schemaPage, "tine.fields") ?? "") : [];
  });
  const pageFormulas = createMemo<ReadonlyMap<string, string>>(() => {
    if (!props.schemaPage) return new Map();
    return formulasOf(readPageProperties(props.schemaPage));
  });
  const blockFormulas = createMemo(() => formulasOf(hostProperties()));
  const formulas = createMemo(() => mergeFormulas(pageFormulas(), blockFormulas()));

  const allRows = createMemo<RowRecord[]>(() => sheetSourceRows(props.rowSource, props.ownerId, props.groups));
  const filterState = createFormulaFilterMemo({
    rows: allRows,
    formulas,
    filter: () => config().filter,
    ownerId: props.ownerId,
  });
  const rows = createMemo<RowRecord[]>(() => [...filterState().rows]);
  const filterError = () => filterState().error;
  const queryRowsVersion = createMemo(() => (props.rowSource === "query" ? props.groups : null));
  const [pendingEjection, setPendingEjection] =
    createSignal<{ id: string; groups: readonly RefGroup[] | undefined } | null>(null);

  createEffect(() => {
    const pending = pendingEjection();
    if (!pending) return;
    if (queryRowsVersion() === pending.groups) return;
    if (!allRows().some((row) => row.id === pending.id)) {
      pushToast(msg("sheet-sheet-board-moved-out-of-this-query-s-results"), "info");
    }
    setPendingEjection(null);
  });

  const observedFields = createRecordFieldsMemo(rows, () => props.rowSource === "query");
  const requestedGroup = createMemo(() => boardGroupField(props.groupBy));
  const groupingIdentity = createMemo(() => fieldIdentity(requestedGroup()));
  const schema = createMemo(() => schemaByIdentity(schemaFields()));
  const groupByOptions = createMemo(() => {
    const observed = observedFields().find((field) => fieldIdentity(field) === groupingIdentity());
    const options = tableFieldOrder(childFields().filter((field) => field.startsWith("prop:")), [observed ?? requestedGroup()], ["state", "priority", "tags"], []);
    return new Map([...options].map(([key, field]) => [key, schema().get(key)?.field ?? field]));
  });
  const groupBy = () => groupByOptions().get(groupingIdentity()) ?? requestedGroup();
  const clock = liveFormulaClock();
  const groupedRows = mapArray(rows, row => ({ row, keys: createMemo(() => groupKeysForBlock(row, groupBy(), {
    formulas: formulas(), now: clock,
  }, groupingIdentity()), undefined, { equals: sameItems }) }));
  const baseColumns = createMemo<BoardColumn[]>(() => {
    if (ungrouped()) return [{ key: null, label: t("sheet-sheet-board-all-results"), rows: rows() }];
    return buildBoardColumns(rows(), groupBy(), schemaFields(), {
      formulas: formulas(),
      workflow: workflow(),
      onRow: __sheetBoardTestHooks.onGroupingRowWalk,
      rowKeys: (() => {
        const keys = new Map(groupedRows().map(item => [item.row, item.keys()]));
        return row => keys.get(row)!;
      })(),
    });
  });
  const tagsOf = (cols: readonly BoardColumn[]) => cols.flatMap((col) => col.key ?? []);
  const columns = createMemo<BoardColumn[]>(() => {
    const cols = baseColumns();
    if (groupBy() !== "tags") return cols;
    const empty = emptyTagColumnsForBoard(props.ownerId, tagsOf(cols))
      .map((tag): BoardColumn => ({ key: tag, label: tag, rows: [] }));
    return [...cols, ...empty];
  });
  const dragVersion = createMemo(() => ({ groups: props.groups, groupBy: groupBy(), columns: columns() }));
  const pointIndex = createMemo(() => {
    const membership = new Map<string, { row: number; col: number }>();
    const first = new Map<string, { row: number; col: number }>();
    const rowOrder = new Map<string, number>();
    const byBlockId = new Map<string, { row: number; col: number; rowKey: string; columnId: string } | null>();
    rows().forEach((candidate, index) => rowOrder.set(formulaRowKey(candidate), index));
    columns().forEach((column, col) => {
      const columnId = boardColumnId(column.key);
      column.rows.forEach((candidate, row) => {
        __sheetBoardTestHooks.onPointIndexRow?.(candidate.id);
        const point = { row, col };
        const rowKey = formulaRowKey(candidate);
        membership.set(JSON.stringify([rowKey, columnId]), point);
        if (!first.has(rowKey)) first.set(rowKey, point);
        if (liveFormulaRowNode(candidate)) {
          if (byBlockId.has(candidate.id)) byBlockId.set(candidate.id, null);
          else byBlockId.set(candidate.id, { ...point, rowKey, columnId });
        }
      });
    });
    return { membership, first, rowOrder, byBlockId };
  });
  const pointForRowId = (rowId: string, preferredColumnId?: string) => {
    if (preferredColumnId !== undefined) {
      const point = pointIndex().membership.get(JSON.stringify([rowId, preferredColumnId]));
      if (point) return point;
      if (groupBy() === "tags") return null;
    }
    return pointIndex().first.get(rowId) ?? null;
  };
  createEffect(() => {
    const sel = cellSel(props.ownerId);
    if (!sel || sel.gridId !== props.ownerId || sel.surfaceId !== surfaceId) return;
    if (sel.kind === "cell" && sel.rowId) {
      const point = pointForRowId(sel.rowId, sel.columnId);
      if (point) rebaseSelectedCell(props.ownerId, surfaceId, sel.rowId, point, boardColumnId(columns()[point.col].key));
      else clearSelectedSheetInstance(props.ownerId, surfaceId);
    } else if (sel.kind === "range" && sel.anchorRowId && sel.focusRowId) {
      const anchor = pointForRowId(sel.anchorRowId, sel.anchorColumnId);
      const focus = pointForRowId(sel.focusRowId, sel.focusColumnId);
      if (anchor && focus) {
        rebaseSelectedRange(
          props.ownerId,
          surfaceId,
          sel.anchorRowId,
          anchor,
          sel.focusRowId,
          focus,
          boardColumnId(columns()[anchor.col].key),
          boardColumnId(columns()[focus.col].key)
        );
      } else clearSelectedSheetInstance(props.ownerId, surfaceId);
    }
  });
  const [renderLimit, setRenderLimit] = createSignal(SHEET_RENDER_PAGE);
  createEffect(() => {
    props.groups;
    setRenderLimit(SHEET_RENDER_PAGE);
  });
  const displayedRows = createMemo(() => rows().slice(0, renderLimit()));
  const displayedIds = createMemo(() => new Set(displayedRows().map(formulaRowKey)));
  const displayedColumns = createMemo(() => {
    const ids = displayedIds();
    return columns().map((column) => ({ ...column, rows: column.rows.filter((row) => ids.has(formulaRowKey(row))) }));
  });
  const ensureDisplayedThrough = (row: number) => {
    const limit = displayLimitThrough(row, displayedRows().length, rows().length, SHEET_RENDER_PAGE);
    if (limit !== null) setRenderLimit(limit);
  };
  createEffect(() => {
    const sel = cellSel(props.ownerId);
    if (!sel || sel.gridId !== props.ownerId || sel.surfaceId !== surfaceId) return;
    if (sel.kind === "cell" && sel.rowId) {
      const row = pointIndex().rowOrder.get(sel.rowId);
      if (row !== undefined) ensureDisplayedThrough(row);
    } else if (sel.kind === "range" && sel.anchorRowId && sel.focusRowId) {
      const anchor = pointIndex().rowOrder.get(sel.anchorRowId);
      const focus = pointIndex().rowOrder.get(sel.focusRowId);
      if (anchor !== undefined && focus !== undefined) ensureDisplayedThrough(Math.max(anchor, focus));
    }
  });
  createEffect(() => {
    if (groupBy() !== "tags") return;
    pruneEmptyTagColumns(props.ownerId, tagsOf(baseColumns()));
  });
  createEffect(() => {
    graphEpoch();
    untrack(() => clearEmptyTagColumns(props.ownerId));
  });
  const formulaHintFields = createMemo(() => formulaReferenceNames(tableFieldOrder(observedFields(), [groupBy()], schemaFields().map((spec) => spec.field), []).values()));
  const formulaEntries = () => [...formulas().entries()];

  const selected = (col: number, row: number) => cellIsSelected(props.ownerId, row, col, surfaceId);

  const noteQueryMove = (row: RowRecord) => {
    if (props.rowSource !== "query") return;
    setPendingEjection({ id: row.id, groups: props.groups });
  };

  const moveCard = (sel: CellSel, dir: "left" | "right"): boolean => {
    const cols = columns();
    if (sel.rowId && !displayedIds().has(sel.rowId)) return true;
    const point = sel.rowId ? pointForRowId(sel.rowId, sel.columnId) : { row: sel.row, col: sel.col };
    if (!point) return true;
    const from = cols[point.col];
    const row = sel.rowId ? from?.rows[point.row] : displayedColumns()[point.col]?.rows[point.row];
    if (!sel.rowId && !row) {
      clearSelectedSheetInstance(props.ownerId, surfaceId);
      return true;
    }
    const targetCol = dir === "left" ? point.col - 1 : point.col + 1;
    const target = cols[targetCol];
    if (isFormulaField(groupBy())) return true;
    if (!row || !target || !liveFormulaRowNode(row)) return true;
    if (moveRowToColumn(row, from.key, target.key, groupBy())) {
      noteQueryMove(row);
      const nextCols = columns();
      const nextCol = Math.max(0, nextCols.findIndex((c) => c.key === target.key));
      const nextRows = nextCols[nextCol]?.rows ?? [];
      setCellSel({
        gridId: props.ownerId,
        surfaceId,
        rowId: formulaRowKey(row),
        columnId: boardColumnId(nextCols[nextCol]?.key ?? null),
        col: nextCol,
        row: Math.max(0, nextRows.findIndex((r) => r.id === row.id)),
      });
    }
    return true;
  };

  onMount(() => {
    const dispose = registerSheetViewAdapter(props.ownerId, {
      bounds: () => ({ cols: columns().length, columnRows: (col) => displayedColumns()[col]?.rows.length ?? 0 }),
      rowIdAt: (row, col = 0) => {
        const candidate = displayedColumns()[col]?.rows[row];
        return candidate ? formulaRowKey(candidate) : null;
      },
      columnIdAt: (_row, col) => columns()[col] ? boardColumnId(columns()[col].key) : null,
      record: (rowId) => rows()[pointIndex().rowOrder.get(rowId) ?? -1],
      blockIdAt: (row, col, rowId, columnId) => {
        if (rowId) {
          if (!displayedIds().has(rowId)) return null;
          const point = pointForRowId(rowId, columnId);
          const candidate = point ? columns()[point.col]?.rows[point.row] : null;
          return candidate && liveFormulaRowNode(candidate) ? candidate.id : null;
        }
        const candidate = displayedColumns()[col]?.rows[row];
        return candidate && liveFormulaRowNode(candidate) ? candidate.id : null;
      },
      cellForBlock: (blockId) => {
        const match = pointIndex().byBlockId.get(blockId);
        return match && displayedIds().has(match.rowKey)
          ? { kind: "cell", gridId: props.ownerId, surfaceId, rowId: match.rowKey, columnId: match.columnId, row: match.row, col: match.col }
          : null;
      },
      activate: (sel) => {
        if (sel.rowId && !displayedIds().has(sel.rowId)) return true;
        const point = sel.rowId ? pointForRowId(sel.rowId, sel.columnId) : { row: sel.row, col: sel.col };
        const row = sel.rowId
          ? (point ? columns()[point.col]?.rows[point.row] : null)
          : displayedColumns()[sel.col]?.rows[sel.row];
        if (!row || !liveFormulaRowNode(row)) return true;
        return false;
      },
      overtype: () => true,
      moveWithMod: (sel, dir) => {
        if (dir === "left" || dir === "right") return moveCard(sel, dir);
        return true;
      },
    }, surfaceId);
    onCleanup(dispose);
  });

  const dropCard = (
    row: RowRecord,
    rowKey: string,
    sourceColumnId: string,
    targetColumnId: string | null,
    dragGroupBy: FieldId,
  ) => {
    if (dragGroupBy !== groupBy() || isFormulaField(groupBy()) || !displayedIds().has(rowKey)) return;
    const cols = columns();
    const sourcePoint = pointForRowId(rowKey, sourceColumnId);
    const source = sourcePoint ? cols[sourcePoint.col] : null;
    const target = targetColumnId === null
      ? null
      : cols.find((column) => boardColumnId(column.key) === targetColumnId) ?? null;
    const currentRow = sourcePoint ? source?.rows[sourcePoint.row] : null;
    if (!source || !target || sourceColumnId === targetColumnId ||
        boardColumnId(source.key) !== sourceColumnId || !currentRow ||
        formulaRowKey(currentRow) !== rowKey || formulaRowKey(row) !== rowKey ||
        !liveFormulaRowNode(currentRow)) return;
    if (moveRowToColumn(currentRow, source.key, target.key, groupBy())) noteQueryMove(currentRow);
  };

  const openSheetMenu = sheetMenuOpener(() => props.ownerId, "board", () => ({
    rowSource: props.rowSource,
    groupBy: ungrouped() ? "" : groupBy(),
    schemaPage: props.schemaPage,
    groupFields: [...groupByOptions().values()],
    fields: formulaHintFields(),
    formulas: formulaEntries(),
    filter: config().filter,
  }));

  /** Bring a standing column into view and select its first card, if it has one. */
  const showColumn = (col: number) => {
    const column = columns()[col];
    boardElement?.querySelector(`[data-board-col="${col}"]`)?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    if (column.rows[0]) setCellSel({ gridId: props.ownerId, surfaceId, rowId: formulaRowKey(column.rows[0]),
      columnId: boardColumnId(column.key), col, row: 0 });
  };

  const commitNewTagColumn = (value: string): boolean => {
    const tag = value.trim();
    const col = columns().findIndex((column) => column.key !== null && hasTagMember([column.key], tag));
    if (col >= 0) showColumn(col);
    else if (isBareTagName(tag)) addEmptyTagColumn(props.ownerId, tag);
    else {
      setTagInputInvalid(true);
      if (tag) pushToast(msg("sheet-sheet-board-invalid-tag-name"), "warn");
      return false;
    }
    setAddingTag(false);
    setTagInputInvalid(false);
    return true;
  };

  return (
    <div class="sheet-board-wrap">
      <Show when={props.rowSource !== "query" && !blockPageReadOnly(props.ownerId)}>
        <div class="sheet-board-toolbar">
          <span>{t("sheet-sheet-board-group-by")}</span>
          <select
            class="sheet-board-groupby"
            value={ungrouped() ? "" : groupBy()}
            aria-label={t("sheet-sheet-board-group-by")}
            onPointerDown={(e) => e.stopPropagation()}
            onMouseDown={(e) => e.stopPropagation()}
            onChange={(e) => setBoardGroupBy(props.ownerId, e.currentTarget.value as FieldId | "")}
          >
            <Show when={props.rowSource === "query"}>
              <option value="">{t("sheet-sheet-board-no-grouping")}</option>
            </Show>
                <For each={[...groupByOptions().values()]}>
              {(field) => <option value={field}>{fieldLabel(field)}</option>}
            </For>
          </select>
        </div>
      </Show>
      <Show when={columns().length > 0} fallback={<div class="sheet-board sheet-empty">{t("sheet-sheet-board-empty-board")}</div>}>
        <div
          ref={boardElement}
          class="sheet-board"
          classList={{ "sheet-filter-broken": !!filterError() }}
          data-sheet-grid-id={props.ownerId}
          data-sheet-surface-id={surfaceId}
          onContextMenu={openSheetMenu}
        >
          <Show when={filterError()}>
            {(err) => (
              <span class="sheet-filter-error" title={err()}>
                {t("sheet-sheet-table-filter-disabled")}</span>
            )}
          </Show>
          <For each={displayedColumns()}>
            {(col, colIndex) => (
              <section
                class="sheet-board-column"
                classList={{ "sheet-board-drop": drag()?.overCol === colIndex() }}
                data-board-col={colIndex()}
                data-board-column-id={boardColumnId(col.key)}
              >
                <header class="sheet-board-header">
                  <span>{col.label}</span>
                  <span class="sheet-board-count">{col.rows.length}</span>
                </header>
                <div class="sheet-board-cards">
                  <For each={col.rows}>
                    {(row, rowIndex) => (
                      <BoardCard
                        query={props.rowSource === "query"}
                        ownerId={props.ownerId}
                        surfaceId={surfaceId}
                        row={row}
                        groupBy={groupBy()}
                        columnId={boardColumnId(col.key)}
                        colIndex={colIndex()}
                        rowIndex={rowIndex()}
                        selected={selected(colIndex(), rowIndex())}
                        dragging={drag()?.id === row.id && drag()?.col === colIndex() && drag()?.row === rowIndex()}
                        canMove={!isFormulaField(groupBy()) && !ungrouped()}
                        dragVersion={dragVersion()}
                        dragCoordinator={dragCoordinator}
                        hydrate={props.rowSource === "query"
                          ? () => void hydrateVisibleQueryPages([row], props.groups)
                          : undefined}
                        setDrag={setDrag}
                        dropCard={dropCard}
                      />
                    )}
                  </For>
                </div>
              </section>
            )}
          </For>
          <Show when={groupBy() === "tags"}>
            <section class="sheet-board-column sheet-board-add-tag-column">
              <Show
                when={addingTag()}
                fallback={
                  <button
                    class="sheet-board-add-tag-ghost"
                    title={t("sheet-sheet-board-add-tag-column")}
                    onClick={(e) => {
                      e.stopPropagation();
                      setAddingTag(true);
                      setTagInputInvalid(false);
                    }}
                  >
                    <span class="sheet-ghost-plus">+</span>
                    <span>{t("sheet-sheet-board-new-tag")}</span>
                  </button>
                }
              >
                <input data-typed="none"
                  class="sheet-board-add-tag-input"
                  classList={{ "sheet-input-invalid": tagInputInvalid() }}
                  ref={(input) => focusOnMount(input)}
                  placeholder={t("sheet-sheet-board-new-tag-2")}
                  onPointerDown={(e) => e.stopPropagation()}
                  onMouseDown={(e) => e.stopPropagation()}
                  onInput={() => setTagInputInvalid(false)}
                  onKeyDown={(e) => {
                    e.stopPropagation();
                    if (e.key === "Enter") commitNewTagColumn(e.currentTarget.value);
                    else if (e.key === "Escape") {
                      setAddingTag(false);
                      setTagInputInvalid(false);
                    }
                  }}
                  onBlur={() => {
                    setAddingTag(false);
                    setTagInputInvalid(false);
                  }}
                />
              </Show>
            </section>
          </Show>
        </div>
      </Show>
      <Show when={displayedRows().length < rows().length}>
        <button
          class="sheet-add-row-ghost sheet-load-more"
          onClick={(e) => {
            e.stopPropagation();
            setRenderLimit((limit) => limit + SHEET_RENDER_PAGE);
          }}
        >
          {t("sheet-load-more", { kind: "cards", count: Math.min(SHEET_RENDER_PAGE, rows().length - displayedRows().length), shown: displayedRows().length, total: rows().length })}
        </button>
      </Show>
    </div>
  );
}




function moveRowToColumn(row: RowRecord, from: string | null, target: string | null, field: FieldId): boolean {
  if (isFormulaField(field)) return false;
  if (field !== "tags") return writeFieldVisibly(row.id, field, target ?? "");
  const tags = groupKeysForBlock(row, "tags").filter((key): key is string => key !== null);
  const moved = from === null ? target !== null && writeTagDelta(row.id, { add: target })
    : target === null ? tags.length === 1 && writeTagDelta(row.id, { remove: from })
    : writeTagDelta(row.id, { remove: from, add: target });
  if (!moved) pushToast(msg("sheet-tag-move-refused"), "error");
  return moved;
}

// Lazy-mount virtualization (P2): a board card's heavy content (title
// InlineText parse, chips, hover handle) is deferred until the card first comes
// near the viewport, mirroring the table (SheetTable.tsx) and the block-body
// pattern ([[tine-block-virtualization]]). The <article> shell, its data-row/col
// attrs, selection class and drag handlers stay mounted for EVERY card so
// selection / keyboard nav / drag hit-testing keep working off-screen.
// Render-once-keep: a card rendered once (latched by block id) renders eagerly
// forever. Module-level, shared across surfaces, bounded by the working set.
const renderedBoardCards = new Set<string>();
clearOnBindingInvalidated(() => renderedBoardCards.clear());

export function resetBoardCardVirtualizationForTests() {
  renderedBoardCards.clear();
}

function BoardCard(props: {
  query: boolean;
  ownerId: string;
  surfaceId: string;
  row: RowRecord;
  groupBy: FieldId;
  columnId: string;
  colIndex: number;
  rowIndex: number;
  selected: boolean;
  dragging: boolean;
  canMove: boolean;
  dragVersion: unknown;
  dragCoordinator: BoardDragCoordinator;
  hydrate?: () => void;
  setDrag: (v: { id: string; col: number; row: number; overCol: number | null } | null) => void;
  dropCard: (row: RowRecord, rowKey: string, sourceColumnId: string, targetColumnId: string | null, groupBy: FieldId) => void;
}): JSX.Element {
  const cell = (): SheetCellCtx => ({
    gridId: props.ownerId,
    surfaceId: props.surfaceId,
    rowId: formulaRowKey(props.row),
    columnId: props.columnId,
    row: props.rowIndex,
    col: props.colIndex,
  });
  const editing = () => editingId() === props.row.id && editingOwner() === cellOwner(cell());
  const sourceFormat = createMemo(() => sourceFormatForPage(props.row.page, props.row.kind, props.row.path, props.row.format) ?? null);
  const title = () => authoredBlockLine(rowRaw(props.row), sourceFormat());
  const [near, setNear] = createSignal(renderedBoardCards.has(props.row.id));
  const observeCard = (el: Element) => {
    if (near()) {
      props.hydrate?.();
      return;
    }
    observeNear(el, () => {
      renderedBoardCards.add(props.row.id);
      setNear(true);
      props.hydrate?.();
    });
    onCleanup(() => unobserveNear(el));
  };
  const bgColor = createMemo(() => {
    const f = recordFacets(props.row);
    return f ? blockBackgroundColor(f.properties) : undefined;
  });

  const select = () => setCellSel(cell());
  let suppressDragClick = false;
  let cancelActiveDrag: (() => void) | null = null;
  let observedDragVersion = props.dragVersion;
  createEffect(() => {
    const next = props.dragVersion;
    if (next === observedDragVersion) return;
    observedDragVersion = next;
    cancelActiveDrag?.();
  });
  onCleanup(() => cancelActiveDrag?.());

  const beginPointerDrag = (e: PointerEvent) => {
    suppressDragClick = false;
    if (!props.canMove) return;
    if (e.button !== 0 || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return;
    cancelActiveDrag?.();
    const card = e.currentTarget as HTMLElement;
    const dragWindow = windowOf(card); // the drag's own window (P1)
    if (typeof card.setPointerCapture === "function" && typeof e.pointerId === "number") {
      card.setPointerCapture(e.pointerId);
    }
    const startX = e.clientX;
    const startY = e.clientY;
    const pointerId = e.pointerId;
    let moved = false;
    let overCol: number | null = null;
    let targetColumnId: string | null = null;
    let ghost: HTMLElement | null = null;
    let finished = false;
    let unregisterTransient = () => {};
    const rowKey = formulaRowKey(props.row);
    const sourceColumnId = props.columnId;
    const dragGroupBy = props.groupBy;
    const dragState = () => ({ id: props.row.id, col: props.colIndex, row: props.rowIndex, overCol });
    const updateGhost = (ev: PointerEvent) => {
      if (ghost) ghost.style.transform = `translate(${Math.round(ev.clientX + 10)}px, ${Math.round(ev.clientY + 10)}px)`;
    };
    const createGhost = (ev: PointerEvent) => {
      const rect = card.getBoundingClientRect();
      ghost = card.cloneNode(true) as HTMLElement;
      ghost.classList.add("sheet-board-drag-ghost");
      ghost.classList.remove("sheet-cell-selected", "sheet-board-card-dragging");
      ghost.setAttribute("aria-hidden", "true");
      ghost.style.width = `${rect.width}px`;
      ghost.style.minHeight = `${rect.height}px`;
      dragWindow.document.body.appendChild(ghost);
      dragWindow.document.body.classList.add("sheet-board-dragging");
      updateGhost(ev);
      props.setDrag(dragState());
    };
    const cleanup = () => {
      if (moved) setDragSelectionSuppressed(false, card);
      ghost?.remove();
      ghost = null;
      if (!dragWindow.document.body.querySelector(".sheet-board-drag-ghost")) {
        dragWindow.document.body.classList.remove("sheet-board-dragging");
      }
      props.setDrag(null);
    };
    const removeListeners = () => {
      dragWindow.removeEventListener("pointermove", onMove, true);
      dragWindow.removeEventListener("pointerup", onUp, true);
      dragWindow.removeEventListener("pointercancel", onPointerCancel, true);
      dragWindow.removeEventListener("blur", onCancel);
      card.removeEventListener("lostpointercapture", onLostPointerCapture, true);
    };
    const onMove = (ev: PointerEvent) => {
      if (ev.pointerId !== pointerId || !props.dragCoordinator.owns(pointerId, onCancel)) return;
      if (!moved && Math.hypot(ev.clientX - startX, ev.clientY - startY) < 4) return;
      if (!moved) {
        moved = true;
        setDragSelectionSuppressed(true, card);
        suppressDragClick = true;
        createGhost(ev);
      } else updateGhost(ev);
      dropSelection(card);
      const target = props.dragCoordinator.targetAtPoint(ev.clientX, ev.clientY);
      const nextOverCol = target?.col ?? null;
      const nextTargetColumnId = target?.columnId ?? null;
      if (nextOverCol !== overCol || nextTargetColumnId !== targetColumnId) {
        overCol = nextOverCol;
        targetColumnId = nextTargetColumnId;
        props.setDrag(dragState());
      }
      ev.preventDefault();
    };
    const onUp = (ev: PointerEvent) => {
      if (ev.pointerId !== pointerId || !props.dragCoordinator.owns(pointerId, onCancel)) return;
      const releaseTarget = moved ? props.dragCoordinator.targetAtPoint(ev.clientX, ev.clientY) : null;
      if (moved) {
        finish();
        if (releaseTarget) {
          props.dropCard(props.row, rowKey, sourceColumnId, releaseTarget.columnId, dragGroupBy);
        }
        ev.preventDefault();
      } else {
        finish();
      }
    };
    const finish = () => {
      if (finished) return;
      finished = true;
      removeListeners();
      unregisterTransient();
      // Escape/blur/supersession can finish before the browser's natural
      // pointerup release. Drop capture after detaching lostpointercapture so a
      // canceled pointer cannot keep retargeting later gestures to this card.
      try {
        if (typeof card.hasPointerCapture === "function" &&
            typeof card.releasePointerCapture === "function" &&
            card.hasPointerCapture(pointerId)) {
          card.releasePointerCapture(pointerId);
        }
      } catch {
        // Capture may already have been revoked by the platform or element removal.
      }
      cancelActiveDrag = null;
      props.dragCoordinator.finish(pointerId, onCancel);
      cleanup();
    };
    const onCancel = () => finish();
    const onPointerCancel = (ev: PointerEvent) => {
      if (ev.pointerId !== pointerId || !props.dragCoordinator.owns(pointerId, onCancel)) return;
      onCancel();
    };
    const onLostPointerCapture = (ev: PointerEvent) => {
      if (ev.pointerId !== pointerId || !props.dragCoordinator.owns(pointerId, onCancel)) return;
      onCancel();
    };
    props.dragCoordinator.start(pointerId, onCancel);
    unregisterTransient = registerTransientLayer({
      id: "sheet-board-drag",
      root: () => card,
      trigger: () => card,
      dismiss: () => {
        if (finished || !props.dragCoordinator.owns(pointerId, onCancel)) return false;
        finish();
        return true;
      },
    });
    dragWindow.addEventListener("pointermove", onMove, true);
    dragWindow.addEventListener("pointerup", onUp, true);
    dragWindow.addEventListener("pointercancel", onPointerCancel, true);
    // Element blur follows a press outside an editor. Only leaving this window
    // cancels the gesture; blur does not bubble, so listen without capture.
    dragWindow.addEventListener("blur", onCancel);
    card.addEventListener("lostpointercapture", onLostPointerCapture, true);
    cancelActiveDrag = onCancel;
  };

  const onClick = (e: MouseEvent) => {
    e.stopPropagation();
    if (suppressDragClick) { suppressDragClick = false; return; }
    select();
    if (props.query) openQueryResult(props.row, e);
  };
  const onDoubleClick = (e: MouseEvent) => {
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    e.stopPropagation();
    select();
    if (liveFormulaRowNode(props.row)) startCellEditing(cell());
  };
  const onChipClick = (field: FieldId, e: MouseEvent) => {
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    e.stopPropagation();
    select();
    if (!liveFormulaRowNode(props.row)) return;
    if (field === "priority") cycleField(props.row.id, "priority");
    else if (field === "scheduled" || field === "deadline") {
      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      openDatePicker(props.row.id, field, rect.left, rect.bottom + 4, liveWriteTarget(props.row, "block"));
    }
  };
  const openCellMenu = (e: MouseEvent) => {
    if (!liveFormulaRowNode(props.row)) return;
    sheetCellMenu(e, select, props.row.id, props.surfaceId, undefined);
  };
  const openCellMenuFromHandle = (e: MouseEvent) => {
    if (!liveFormulaRowNode(props.row)) return;
    sheetCellMenu(e, select, props.row.id, props.surfaceId, undefined, true);
  };

  return (
    <article
      class="sheet-board-card"
      classList={{
        "sheet-cell-selected": props.selected,
        "sheet-board-card-dragging": props.dragging,
        "sheet-board-card-static": !props.canMove,
      }}
      data-sheet-grid-id={props.ownerId}
      data-sheet-surface-id={props.surfaceId}
      data-sheet-column-id={props.columnId}
      data-row={props.rowIndex}
      data-col={props.colIndex}
      data-block-id={props.row.id}
      onPointerDown={beginPointerDrag}
      onMouseDown={(e: MouseEvent) => {
        // The card lives inside the query block's content subtree; without this
        // the mousedown bubbles into that block's beginEditGesture and mouseup
        // starts an UNSCOPED edit of the {{query}} block, stomping the card's
        // scoped edit and clearing the cell selection (grid cells already stop
        // propagation in their own mousedown handler).
        e.stopPropagation();
      }}
      onClick={onClick}
      onDblClick={onDoubleClick}
      onContextMenu={openCellMenu}
      style={bgColor() ? { background: bgColor() } : undefined}
      ref={observeCard}
    >
      <Show when={near() && liveFormulaRowNode(props.row)}>
        <button
          class="sheet-cell-handle sheet-card-handle"
          title={t("sheet-sheet-board-card-menu")}
          onPointerDown={(e) => {
            e.preventDefault();
            e.stopPropagation();
          }}
          onMouseDown={(e) => {
            e.preventDefault();
            e.stopPropagation();
          }}
          onClick={openCellMenuFromHandle}
        >
          ⋮
        </button>
      </Show>
      <Show
        when={editing()}
        fallback={
          <BlockRenderBoundary raw={rowRaw(props.row)}>
          <Show
            when={near()}
            fallback={<div class="sheet-board-card-title sheet-cell-defer">{title()}</div>}
          >
            <div class="sheet-board-card-title">
              <Show when={props.query}><QueryResultTask row={props.row} /></Show>
              <InlineText text={title()} format={sourceFormat()} />
            </div>
            <CardChips row={props.row} groupBy={props.groupBy} onFieldClick={onChipClick} />
          </Show>
          </BlockRenderBoundary>
        }
      >
        <SheetCellContext.Provider value={cell()}>
          <SurfaceContext.Provider value={sheetSurfaceKey(props.ownerId, props.surfaceId)}>
            <Editor id={props.row.id} />
          </SurfaceContext.Provider>
        </SheetCellContext.Provider>
      </Show>
    </article>
  );
}

function CardChips(props: { row: RowRecord; groupBy: FieldId; onFieldClick: (field: FieldId, e: MouseEvent) => void }): JSX.Element {
  const chips = createMemo(() => boardCardChips(props.row, props.groupBy));
  const stopDoubleClick = (e: MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
  };
  return (
    <div class="sheet-board-card-chips">
      <Show when={chips().priority}>
        <span
          class="block-priority"
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => props.onFieldClick("priority", e)}
          onDblClick={stopDoubleClick}
        >
          {chips().priority}
        </span>
      </Show>
      <Show when={chips().scheduled}>
        <span
          class="date-chip scheduled"
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => props.onFieldClick("scheduled", e)}
          onDblClick={stopDoubleClick}
        >
          {chips().scheduled}
        </span>
      </Show>
      <Show when={chips().deadline}>
        <span
          class="date-chip deadline"
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => props.onFieldClick("deadline", e)}
          onDblClick={stopDoubleClick}
        >
          {chips().deadline}
        </span>
      </Show>
      <For each={chips().tags}>{(tag) => <span class="sheet-tag-chip">{tag}</span>}</For>
    </div>
  );
}
