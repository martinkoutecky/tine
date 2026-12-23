// GH #746 (related): whole-graph reads triggered by key releases
// (backlinks, unlinked refs, page icons, block refs, queries, journal views).
// The host runs each on its blocking pool and does not cancel a superseded one,
// so a refresh round that starts while the previous round's reads still run
// competes with them for CPU. The save-driven key release in changeKeys.ts waits
// here until none is in flight. Frontend-only bookkeeping: no IPC, no persisted
// state.

let inFlight = 0;
let generation = 0;
let idle: (() => void)[] = [];

function settled(owner: number): void {
  if (owner !== generation || --inFlight > 0) return;
  const waiters = idle;
  idle = [];
  for (const wake of waiters) wake();
}

/** Count `read` in flight until it settles, answered or failed. Returns `read`. */
export function trackRefreshRead<T>(read: Promise<T>): Promise<T> {
  const owner = generation;
  inFlight += 1;
  read.then(() => settled(owner), () => settled(owner));
  return read;
}

/** Resolves once no refresh read is in flight (at once when none is). */
export function refreshReadsIdle(): Promise<void> {
  return inFlight === 0 ? Promise.resolve() : new Promise((resolve) => { idle.push(resolve); });
}

export function refreshReadsInFlight(): number {
  return inFlight;
}

/** The binding ended (graph switch, restore): the old graph's reads no longer
 * hold anything; their late settlements are ignored. */
export function resetRefreshReads(): void {
  generation += 1;
  inFlight = 0;
  const waiters = idle;
  idle = [];
  for (const wake of waiters) wake();
}
