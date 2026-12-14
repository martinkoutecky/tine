// Share identical query IPC work across split panes without turning results into
// another graph-lifetime cache. In-flight promises are strongly held; completed
// DTO objects are held weakly, so mounted consumers can share the same object but
// the GC may reclaim it once no view uses it.

import { clearOnBindingInvalidated } from "../binding";
import { advanceChangeKey, answerCurrent, maxRev, tick, type Stamp } from "../changeKeys";
import { graphOwner } from "../owned";
import type { Served } from "../types";

const inFlight = new Map<string, { at: Stamp; promise: Promise<Served<object>> }>();
const resolved = new Map<string, { at: Stamp; value: WeakRef<Served<object>> }>();
const MAX_RESOLVED_KEYS = 128;
let currentScope = "";
let scopeGeneration = 0;

function enterScope(scope: string): number {
  if (scope !== currentScope) {
    currentScope = scope;
    scopeGeneration++;
    inFlight.clear();
    resolved.clear();
  }
  return scopeGeneration;
}

export function sharedQueryResult<T extends object>(
  scope: string,
  question: string,
  floor: bigint,
  load: () => Promise<Served<T>>,
  argumentsKey = "",
): Promise<Served<T>> {
  const generation = enterScope(scope);
  const owner = graphOwner(), started = tick();
  const key = `${question}\0${started}\0${argumentsKey}`;
  const ref = resolved.get(key);
  const prior = ref?.value.deref() as Served<T> | undefined;
  if (prior && answerCurrent(ref!.at, floor)) {
    resolved.delete(key);
    resolved.set(key, ref!);
    return Promise.resolve(prior);
  }
  // Do not accumulate dead WeakRef keys over a long editing session.
  if (!prior) resolved.delete(key);
  const running = inFlight.get(key);
  if (running && answerCurrent(running.at, floor)) return running.promise as Promise<Served<T>>;

  const promise = load().then((value) => {
    const at = { rev: BigInt(value.rev), tick: started };
    const previous = resolved.get(key);
    if (generation === scopeGeneration && owner() && answerCurrent(at, maxRev(floor, previous?.at.rev ?? 0n))) {
      resolved.set(key, { at, value: new WeakRef(value) });
      while (resolved.size > MAX_RESOLVED_KEYS) {
        const oldest = resolved.keys().next().value as string | undefined;
        if (oldest === undefined) break;
        resolved.delete(oldest);
      }
      if (at.rev > (previous?.at.rev ?? 0n)) advanceChangeKey(`answer:${question}`, at.rev);
    }
    return value;
  });
  inFlight.set(key, { at: { rev: floor, tick: started }, promise });
  const clearFlight = () => {
    if (inFlight.get(key)?.promise === promise) inFlight.delete(key);
  };
  void promise.then(clearFlight, clearFlight);
  return promise;
}

export function resetSharedQueryResultsForTests(): void {
  enterScope("");
}
clearOnBindingInvalidated(resetSharedQueryResultsForTests);
