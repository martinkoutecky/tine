// Share identical query IPC work across split panes without turning results into
// another graph-lifetime cache. In-flight promises are strongly held; completed
// DTO objects are held weakly, so mounted consumers can share the same object but
// the GC may reclaim it once no view uses it.

const inFlight = new Map<string, Promise<object>>();
const resolved = new Map<string, WeakRef<object>>();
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
  key: string,
  load: () => Promise<T>,
): Promise<T> {
  const generation = enterScope(scope);
  const prior = resolved.get(key)?.deref() as T | undefined;
  if (prior) {
    const ref = resolved.get(key)!;
    resolved.delete(key);
    resolved.set(key, ref);
    return Promise.resolve(prior);
  }
  // Do not accumulate dead WeakRef keys over a long editing session.
  if (resolved.has(key)) resolved.delete(key);
  const running = inFlight.get(key) as Promise<T> | undefined;
  if (running) return running;

  const promise = load().then((value) => {
    if (generation === scopeGeneration) {
      resolved.set(key, new WeakRef(value));
      while (resolved.size > MAX_RESOLVED_KEYS) {
        const oldest = resolved.keys().next().value as string | undefined;
        if (oldest === undefined) break;
        resolved.delete(oldest);
      }
    }
    return value;
  });
  inFlight.set(key, promise);
  const clearFlight = () => {
    if (inFlight.get(key) === promise) inFlight.delete(key);
  };
  void promise.then(clearFlight, clearFlight);
  return promise;
}

export function resetSharedQueryResultsForTests(): void {
  currentScope = "";
  scopeGeneration++;
  inFlight.clear();
  resolved.clear();
}
