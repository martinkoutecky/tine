import type { JSX } from "solid-js";
import { blockExternalId, pageByName } from "../document";
import { authored, fromRow } from "../names";
import { recordFacets } from "../sheet";
import type { FormulaEvalRow } from "../sheet";
import { SourceTaskCheckbox } from "../render/SourceTaskCheckbox";
import { open, whereOf } from "../navigation";

export function queryResultTarget(row: FormulaEvalRow) {
  return { uuid: row.dto ? authored(row.dto).external : blockExternalId(row.id) ?? row.id,
    page: row.page, pageKind: row.kind ?? pageByName(row.page)?.kind ?? "page",
    ...(row.path ? { path: row.path } : {}) };
}

export function openQueryResult(row: FormulaEvalRow, event: Pick<MouseEvent, "shiftKey" | "ctrlKey" | "metaKey" | "altKey" | "stopPropagation">): void {
  event.stopPropagation();
  const target = queryResultTarget(row);
  open(fromRow({ name: target.page, pageKind: target.pageKind, path: target.path, block: row.dto?.page_preamble ? undefined : target.uuid }),
    whereOf(event), { show: "in-page" });
}

export function QueryResultTask(props: { row: FormulaEvalRow }): JSX.Element {
  return <span onPointerDown={(event) => event.stopPropagation()}>
    <SourceTaskCheckbox marker={recordFacets(props.row)?.marker} target={() => queryResultTarget(props.row)} result={props.row} />
  </span>;
}
