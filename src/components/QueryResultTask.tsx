import type { JSX } from "solid-js";
import { blockExternalId, pageByName } from "../document";
import { blockDtoExternalId } from "../blockIdentity";
import { recordFacets } from "../sheet/tableFields";
import type { FormulaEvalRow } from "../sheet/formulaEval";
import { SourceTaskCheckbox } from "./SourceTaskCheckbox";
import { open, whereOf } from "../navigation";
import { filePage, writtenPage } from "../routeTypes";

export function queryResultTarget(row: FormulaEvalRow) {
  return { uuid: row.dto ? blockDtoExternalId(row.dto) : blockExternalId(row.id) ?? row.id,
    page: row.page, pageKind: row.kind ?? pageByName(row.page)?.kind ?? "page",
    ...(row.path ? { path: row.path } : {}) };
}

export function openQueryResult(row: FormulaEvalRow, event: Pick<MouseEvent, "shiftKey" | "ctrlKey" | "metaKey" | "altKey" | "stopPropagation">): void {
  event.stopPropagation();
  const target = queryResultTarget(row);
  const page = target.path ? filePage(target.page, target.pageKind, target.path) : writtenPage(target.page);
  open(row.dto?.page_preamble ? page : { ...page, block: target.uuid },
    whereOf(event), { show: "in-page" });
}

export function QueryResultTask(props: { row: FormulaEvalRow }): JSX.Element {
  return <span onPointerDown={(event) => event.stopPropagation()}>
    <SourceTaskCheckbox marker={recordFacets(props.row)?.marker} target={() => queryResultTarget(props.row)} result={props.row} />
  </span>;
}
