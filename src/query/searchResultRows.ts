import { createEffect, untrack, type Accessor } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import type { QueryHit } from "../types";
import { bindingIdentity } from "../binding";
import { graphEpoch } from "../graphSession";
import { authored } from "../names";

/** Runtime ids may be positional after an external reparse. Prefer authored
 * identity; unchanged anonymous rows retain their content within the exact file. */
export function searchHitKey(hit: QueryHit): string {
  if (hit.entity === "page") return JSON.stringify(["page", hit.page.kind, hit.page.path ?? hit.page.name]);
  const authoredId = authored(hit.block).primary;
  return JSON.stringify(["block", hit.kind, hit.path ?? hit.page, authoredId !== null
    ? ["id", authoredId]
    : ["text", hit.block.raw, hit.block.breadcrumb ?? []]]);
}

function keyedHits(hits: QueryHit[]) {
  const occurrences = new Map<string, number>();
  return hits.map(hit => {
    const identity = searchHitKey(hit), occurrence = occurrences.get(identity) ?? 0;
    occurrences.set(identity, occurrence + 1);
    // Identical anonymous rows remain separate occurrences in answer order.
    return { key: `${occurrence}:${identity}`, hit };
  });
}

/** Reconcile bounded search answers by physical identity. Reactive row objects
 * survive new IPC DTOs, so unchanged rows keep DOM, focus and pointer targets.
 * A different question/binding always drops the old answer's row ownership. */
export function createSearchResultRows(
  hits: Accessor<QueryHit[]>, identity: Accessor<string>,
) {
  const [rows, setRows] = createStore<{ key: string; hit: QueryHit }[]>([]);
  let scope = "";
  createEffect(() => {
    const nextScope = `${bindingIdentity()}\0${graphEpoch()}\0${identity()}`;
    const next = keyedHits(hits()).map(({ key, hit }) => ({ key, hit: structuredClone(hit) }));
    untrack(() => {
      if (nextScope !== scope) setRows([]);
      scope = nextScope;
      setRows(reconcile(next, { key: "key" }));
    });
  });
  return () => rows.map(row => row.hit);
}
