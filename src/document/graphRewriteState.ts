// The write gate is separate from the async intent so every edit can consult it
// without pulling backend, page-host, or router dependencies into its module.
import { createSignal, untrack } from "solid-js";
import { beginResultsChange } from "../queryResultsEpoch";
const [frozen, setFrozen] = createSignal(false);
let thawed: () => void = () => {};

/** Deferred reloads and waiters install their wakeup here; every owner that
 * releases the freeze (rename, graph open, backup restore, root recovery) runs it. */
export function onGraphRewriteThaw(run: () => void): void { thawed = run; }

export function graphRewriteFrozen(): boolean {
  return frozen();
}

export function tryFreezeGraphRewrite(): (() => void) | null {
  if (untrack(frozen)) return null;
  setFrozen(true);
  const finish = beginResultsChange();
  return () => { setFrozen(false); finish(); thawed(); };
}
