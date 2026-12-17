import { t } from "../i18n";
import { TableWrap } from "../render/TableWrap";
import { For, Match, Switch, type JSX } from "solid-js";
import { openPageContextMenu } from "../ui";
import { shouldOpenTextContextMenu } from "../contextMenuPolicy";
import { InlineText } from "../render";
import { linkAuxClick, linkMouseDown, open, whereOf } from "../navigation";
import { fromBlockRef as blockPageTarget } from "../names";
import { cellText, type Row } from "./queryMacroSupport";

/** The legacy `:table? true` list view of a query's block results (OG `query-table`): a
 *  plain sortable table of Content / Page / property columns. */
export function QueryLegacyTable(props: {
  cols: string[];
  rows: Row[];
  sortBy: (column: string) => void;
  arrow: (column: string) => string;
}): JSX.Element {
  return (
  <TableWrap>
  <table class="md-table query-table">
    <thead>
      <tr onClick={(e) => e.stopPropagation()}>
        <For each={props.cols}>
          {(c) => (
            <th onClick={() => props.sortBy(c)}>
              {c === "block" ? t("query-legacy-table-content") : c === "page" ? t("query-legacy-table-page") : c}{props.arrow(c)}
            </th>
          )}
        </For>
      </tr>
    </thead>
    <tbody>
      <For each={props.rows}>
        {(r) => (
          <tr>
            <For each={props.cols}>
              {(c) => (
                <Switch fallback={<td>{cellText(r, c)}</td>}>
                  <Match when={c === "block"}>
                    <td>
                      <InlineText text={r.text} format={r.format} />
                    </td>
                  </Match>
                  <Match when={c === "page"}>
                    <td
                      class="qt-page"
                      onClick={(e) => {
                        e.stopPropagation();
                        open(blockPageTarget({ page: r.page, pageKind: r.kind, path: r.path }), whereOf(e));
                      }}
                      onMouseDown={linkMouseDown}
                      onAuxClick={(e) => {
                        e.stopPropagation();
                        linkAuxClick(e, () => open(blockPageTarget({ page: r.page, pageKind: r.kind, path: r.path }), "background"));
                      }}
                      onContextMenu={(e) => {
                        if (!shouldOpenTextContextMenu(e.target)) return;
                        e.preventDefault();
                        e.stopPropagation();
                        openPageContextMenu(e.clientX, e.clientY, blockPageTarget({ page: r.page, pageKind: r.kind, path: r.path || undefined }));
                      }}
                    >
                      {r.page}
                    </td>
                  </Match>
                </Switch>
              )}
            </For>
          </tr>
        )}
      </For>
    </tbody>
  </table>
  </TableWrap>
  );
}
