/** Lazy graph-scoped All Pages metrics: one seeded map per metric
 * (seededMap.ts), shared by the panes, seeded while a pane holds it. */
import { batch, createEffect, createRoot, createSignal, onCleanup } from "solid-js";
import { backend } from "../interface";
import type { GraphAnswersChange } from "../graphAnswers";
import { graphEpoch } from "../graphSession";
import { graphOwner, readOwned } from "../owned";
import { observePageMetricsAnswers } from "../graphAnswers";
import { backlinkCountsByRow } from "./allPagesList";
import { reportUiFailure } from "../uiFailure";
import { seededMap, type Seed } from "../seededMap";

const shared = createRoot(() => {
  const [users, setUsers] = createSignal(0);
  function metric<T>(read: () => Promise<T>, seed: (value: T) => Seed<number>) {
    const [version, setVersion] = createSignal(0);
    const map = seededMap<number>(() => setVersion(n => n + 1), true);
    const load = async () => {
      const epoch = graphEpoch();
      try {
        const result = await readOwned(graphOwner(), read());
        if (result.kind !== "current") throw new Error("All Pages graph changed");
        return seed(result.value);
      } catch (error) {
        if (epoch === graphEpoch()) reportUiFailure("page-inventory", error);
      }
      return null;
    };
    return {
      read: () => { version(); return map.all(); },
      patch(rev: bigint, rows: readonly (readonly [string, number | null])[] | null) {
        if (map.patch(rev, rows) && users() > 0) void map.seed(load);
      },
      // A pane's mount retries a failed seed.
      seed: () => void map.seed(load, true),
      bind: map.bind,
    };
  }
  const modified = metric(() => backend().pageModified(), ({ rev, answer }) => ({ rev: BigInt(rev), rows: new Map(answer) }));
  const backlinks = metric(() => backend().pageBacklinkCounts(), ({ rev, answer }) => ({ rev: BigInt(rev), rows: backlinkCountsByRow(answer) }));
  observePageMetricsAnswers((change: GraphAnswersChange) => {
    const rev = BigInt(change.rev);
    batch(() => {
      modified.patch(rev, change.pageModified ?? []);
      backlinks.patch(rev, change.pageBacklinkCounts === undefined ? [] : change.pageBacklinkCounts);
    });
  });
  createEffect(() => {
    graphEpoch();
    modified.bind(); backlinks.bind();
    if (users() === 0) return;
    modified.seed();
    backlinks.seed();
  });
  return {
    retain() { setUsers(n => n + 1); onCleanup(() => setUsers(n => n - 1)); },
    modified: modified.read, backlinks: backlinks.read,
  };
});

/** Acquire the shared metrics for this pane's lifetime. A graph switch clears
 * both maps; ownership guards reject late answers from the previous graph. */
export function useAllPagesMetrics() {
  shared.retain();
  return shared;
}
