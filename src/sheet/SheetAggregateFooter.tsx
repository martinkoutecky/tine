import { t } from "../i18n";
import { Show, createEffect, createMemo, onCleanup, type Accessor, type JSX } from "solid-js";
import { aggregate, AGGREGATE_FNS, AGGREGATE_LABELS, QUERY_AGGREGATE_FNS, type AggregateFn } from "./aggregate";
import type { FieldValue } from "./fields";
import type { AggFn } from "../interface/ipc.gen";
import { chosenColumn } from "./chosenCells";
import { setColumnAggregate } from "./mutations";
import { aggregateFooterPinned, setAggregateFooterPinned, toggleAggregateFooterPinned } from "./selection";
import type { SheetContainerOverlay } from "./SheetContainerOverlay";
import { openActionContextMenu, type ContextMenuAction } from "../ui";

export function SheetAggregateCornerToggle(props: {
  active: boolean;
  onClick: (e: MouseEvent) => void;
}): JSX.Element {
  return (
    <button
      type="button"
      class="sheet-aggregate-corner-toggle"
      classList={{ "sheet-aggregate-corner-toggle-active": props.active }}
      title={props.active ? t("sheet-aggregate-footer-hide-aggregate-footer") : t("sheet-aggregate-footer-show-aggregate-footer")}
      aria-pressed={props.active ? "true" : "false"}
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onClick={props.onClick}
    >
      Σ
    </button>
  );
}

/** The footer pin state and corner toggle every sheet face shares (the grid and
 *  the table both own one). A pinned footer is cleared the moment real
 *  aggregates make it redundant; a depth-0 sheet hands its toggle to the
 *  container overlay's corner and withdraws it on unmount, any other sheet
 *  renders the returned `footerToggle()` itself. */
export function useSheetFooterCorner(opts: {
  ownerId: Accessor<string>;
  hasAggregates: Accessor<boolean>;
  overlay: SheetContainerOverlay | null | undefined;
  hovering: Accessor<boolean>;
}) {
  const footerPinned = createMemo(() => aggregateFooterPinned(opts.ownerId()));
  const showFooter = createMemo(() => opts.hasAggregates() || footerPinned());
  const showFooterToggle = createMemo(() => !opts.hasAggregates() && (opts.hovering() || footerPinned()));
  const footerToggle = () => (
    <SheetAggregateCornerToggle
      active={footerPinned()}
      onClick={(e) => {
        e.preventDefault();
        e.stopPropagation();
        toggleAggregateFooterPinned(opts.ownerId());
      }}
    />
  );

  createEffect(() => {
    if (opts.hasAggregates() && footerPinned()) setAggregateFooterPinned(opts.ownerId(), false);
  });

  createEffect(() => {
    if (!opts.overlay) return;
    opts.overlay.setCorner(showFooterToggle() ? footerToggle() : null);
  });

  onCleanup(() => opts.overlay?.setCorner(null));

  return { footerPinned, showFooter, showFooterToggle, footerToggle };
}

/** The QUERY face's footer, which is a different property vocabulary living in
 *  the same cell (contract §4).
 *
 *  `tine.col-aggregates` is shared ground: the query reader understands
 *  count/sum/avg and an ORDERED list, the sheet footer understands seventeen
 *  names keyed into a `Map`. A query column may therefore never be offered the
 *  sheet's list — `avg` has no sheet implementation, and the other fourteen
 *  names have no query reader — so a query cell states its own choice, its own
 *  already-computed value, and its own writer. */
export interface QueryFooterCell {
  fn: AggFn | null;
  /** The value, computed by the caller through the ONE query summary. */
  text: string;
  set?: (fn: AggFn | null) => void;
}

const queryAggregateLabel = (fn: AggFn) => AGGREGATE_LABELS[fn === "avg" ? "average" : fn];

function aggregateMenuItem<T>(label: () => string, value: T, current: T, set: (value: T) => void): ContextMenuAction {
  return { get label() { return current === value ? `✓ ${label()}` : label(); }, run: () => set(value) };
}

export function SheetAggregateFooterCell(props: {
  ownerId: string;
  columnKey: string;
  fn: AggregateFn | null;
  values: readonly (FieldValue | string | null | undefined)[];
  showEmpty?: boolean;
  stickyLeft?: boolean;
  query?: QueryFooterCell;
}): JSX.Element {
  const stop = (e: Event) => e.stopPropagation();
  // The picker is an in-DOM portaled menu, NOT a native <select>: in
  // WebKitGTK a select's popup is a separate native window that steals
  // focus, so the select blurs (and any blur-teardown kills the popup)
  // the instant it opens.
  const openMenu = (e: MouseEvent) => {
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const query = props.query;
    if (query) {
      if (!query.set) return;
      const item = (label: () => string, value: AggFn | null) => aggregateMenuItem(label, value, query.fn ?? null, (value) => query.set?.(value));
      openActionContextMenu(rect.left, rect.bottom + 4, [
        item(() => t("sheet-aggregate-none"), null),
        ...QUERY_AGGREGATE_FNS.map(fn => item(() => queryAggregateLabel(fn), fn)),
      ]);
      return;
    }
    // A grid's column is a number, which follows its cells while the menu is open; a table's is its field.
    const key = props.columnKey, column = /^\d+$/.test(key) ? chosenColumn(props.ownerId, Number(key)) : null;
    const set = (value: AggregateFn | null) => {
      const now = column ? column.take() : key;
      if (now !== null) setColumnAggregate(props.ownerId, `${now}`, value);
    };
    const item = (label: () => string, value: AggregateFn | null) => aggregateMenuItem(label, value, props.fn ?? null, set);
    openActionContextMenu(rect.left, rect.bottom + 4, [
      item(() => t("sheet-aggregate-none"), null),
      ...AGGREGATE_FNS.map((fn) => item(() => AGGREGATE_LABELS[fn], fn)),
    ]);
  };
  const activeFn = () => (props.query ? props.query.fn : props.fn);
  const activeLabel = () => {
    const query = props.query;
    if (query) return query.fn ? queryAggregateLabel(query.fn) : "";
    return props.fn ? AGGREGATE_LABELS[props.fn] : "";
  };

  return (
    <div
      class="sheet-cell sheet-footer-cell"
      classList={{ "sheet-sticky-left": !!props.stickyLeft }}
      onPointerDown={stop}
      onMouseDown={stop}
      onClick={stop}
    >
      <Show
        when={activeFn()}
        fallback={
          <Show when={props.showEmpty && (!props.query || props.query.set)}>
            <button class="sheet-aggregate-add" title={t("sheet-aggregate-footer-add-aggregate")} onClick={openMenu}>
              Σ
            </button>
          </Show>
        }
      >
        {(fn) => (
          <Show when={!props.query || props.query.set} fallback={<span class="sheet-aggregate-value">{props.query?.text}</span>}><button
            class="sheet-aggregate-value"
            title={t("sheet-aggregate-footer-change-aggregate", { active_label: String(activeLabel()) })}
            onClick={openMenu}
          >
            {props.query ? props.query.text : aggregate(fn() as AggregateFn, props.values)}
          </button></Show>
        )}
      </Show>
    </div>
  );
}
