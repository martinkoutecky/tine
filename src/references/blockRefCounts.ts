import { graphOwner, latestOwner, readOwned } from "../owned";
import { reportUiFailure } from "../uiFailure";
import { createEffect, createRoot } from "solid-js";
import { seededMap, type Seed } from "../seededMap";
import { ChangeKeyRegistry } from "../changeKeyRegistry";
import { backend } from "../interface";
import type { GraphAnswersChange } from "../graphAnswers";
import { graphEpoch } from "../graphSession";
import { blockExternalId } from "../document";
import { observeGraphAnswers } from "../graphAnswers";
import { installReferenceChangeCounter } from "../toasts";
import { isQuickCaptureWindow } from "../windowRole";

let applyCounts: (change: GraphAnswersChange) => void;
let captureCounts: (ids: readonly string[]) => number | Promise<number | null | undefined>;

// One seeded count map per graph (seededMap.ts); native publication deltas
// update only their targets. Reader-owned keys notify only those badges,
// without copying the graph-sized map (I-25).
const countsMap = createRoot(() => {
  const readers = new ChangeKeyRegistry();
  const counts = seededMap<number>((id) => {
    if (id !== null) readers.advance(id);
    else for (const key of readers.keys()) readers.advance(key);
  }, false);
  const scope = {};
  const load = async (): Promise<Seed<number> | null> => {
    if (isQuickCaptureWindow()) return null;
    const epoch = graphEpoch();
    try {
      const owner = latestOwner(scope, "counts", graphOwner(() => epoch === graphEpoch()));
      try {
        const result = await readOwned(owner, backend().getBlockRefCounts());
        if (result.kind !== "current") return null;
        return { rev: BigInt(result.value.rev), rows: new Map(Object.entries(result.value.answer)) };
      } catch (error) {
        if (owner()) reportUiFailure("block-counts", error);
      }
    } catch (error) {
      if (epoch === graphEpoch()) reportUiFailure("block-counts", error);
    }
    return null;
  };
  applyCounts = (change) => { if (counts.patch(BigInt(change.rev), Object.entries(change.blockRefCounts))) void counts.seed(load); };
  captureCounts = (ids) => {
    const sum = () => ids.reduce((n, id) => n + (counts.get(id) ?? 0), 0);
    if (counts.seeded() || ids.every((id) => counts.get(id) !== undefined)) return sum();
    // Share the ONE seed read when an edit gets there before it answers.
    // Never turn a missing cold entry into zero.
    const known = sum();
    return Promise.resolve(counts.seed(load)).then((ok) => ok ? sum() : known > 0 ? null : undefined);
  };
  createEffect(() => {
    if (isQuickCaptureWindow()) return;
    graphEpoch();
    void counts.seed(load);
  });
  return (id: string) => { readers.read(id); return counts.get(id) ?? 0; };
});

observeGraphAnswers((change) => applyCounts(change));

/** Number of blocks that reference block `id` in the current graph (0 if none /
 *  not yet loaded). Reactive: re-runs when the map (re)loads. */
export function blockRefCount(id: string): number {
  const externalId = blockExternalId(id) ?? id;
  return countsMap(externalId);
}

/** Capture counts by external identity BEFORE an edit removes/transfers it.
 * Warm reads are synchronous; cold reads share the initial graph count request.
 * null means a positive count is known but the total is unavailable; undefined
 * means no positive evidence is available. Neither is a fabricated zero. */
export function captureBlockReferenceCount(ids: readonly string[]): number | Promise<number | null | undefined> {
  if (!ids.length) return 0;
  return captureCounts([...new Set(ids)]);
}

installReferenceChangeCounter(captureBlockReferenceCount);
