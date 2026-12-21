import { createSignal } from "solid-js";

/** Frontend invalidation, not a backend revision or persisted identity. */
const [epoch, setResultsEpoch] = createSignal(0);
const [rerun, setResultsRerun] = createSignal(0);
export const resultsEpoch = epoch;
export const resultsRerun = rerun;
const [pending, setPending] = createSignal(0);
/** "own-work": the user's own saves and their publication. They delay reruns
 * (no adoption until settled) but cannot replace a result block, so they do not
 * block result actions. "hold" (default): held external changes, conflicts,
 * deferred reloads, transfers; actions wait until the user resolves them. */
type GateKind = "own-work" | "hold";
const gates: { gate: () => boolean; kind: GateKind }[] = [];
let generation = 0;
export function installResultsPendingGate(gate: () => boolean, kind: GateKind = "hold"): void { gates.push({ gate, kind }); }
export function resultsSettled(): boolean { return pending() === 0 && !gates.some(({ gate }) => gate()); }
export function advanceResultsEpoch(force = false): void {
  setResultsEpoch(value => value + 1);
  if (force) setResultsRerun(value => value + 1);
}

/** Arrival AND completion invalidate: a read during hydration is unusable. */
export function beginResultsChange(): () => void {
  const owner = generation;
  setPending(value => value + 1);
  advanceResultsEpoch();
  let done = false;
  return () => {
    if (done || owner !== generation) return;
    done = true;
    advanceResultsEpoch();
    setPending(value => value - 1);
  };
}
/** Called by the existing document binding lifecycle, without making this
 * low-level signal module import the graph/backend/document cycle. */
export function resetResultsEpoch(): void { generation++; advanceResultsEpoch(true); setPending(0); }

export interface ResultsTicket { epoch: number; settled: boolean }
export function captureResultsTicket(): ResultsTicket { return { epoch: resultsEpoch(), settled: resultsSettled() }; }
export function resultsTicketCurrent(ticket: ResultsTicket | undefined): boolean {
  return !!ticket?.settled && ticket.epoch === resultsEpoch() && resultsSettled();
}
/** Acting on an adopted answer needs only that no result change arrived since
 * (every replacement advances the epoch on arrival) and nothing is held for
 * the user to resolve. Requiring settled here refused every result action for
 * ~1 s after the user's own save. */
export function resultsTicketActionable(ticket: ResultsTicket | undefined): boolean {
  return !!ticket?.settled && ticket.epoch === resultsEpoch() && resultsActionable();
}
/** No result change in flight and nothing held for the user; own save work allowed. */
export function resultsActionable(): boolean {
  return pending() === 0 && !gates.some(({ gate, kind }) => kind === "hold" && gate());
}
const provenance = new WeakMap<object, ResultsTicket>();
const rebuildProvenance = new WeakMap<object, number>();
export function resultTicket(result: object): ResultsTicket | undefined { return provenance.get(result); }
export function rebuildEpochOf(result: object): number | undefined { return rebuildProvenance.get(result); }

function visitObjects(value: unknown, visit: (item: object) => boolean): void {
  if (!value || typeof value !== "object" || !visit(value)) return;
  for (const child of Object.values(value)) visitObjects(child, visit);
}

/** Stamp every result object with the rebuild epoch active when fetched, so
 * backlinks and queries fetched before an index rebuild cannot act after it. */
export function stampRebuildEpoch<T>(value: T, rebuildEpoch: number): void {
  visitObjects(value, (item) => {
    if (rebuildProvenance.get(item) === rebuildEpoch) return false;
    rebuildProvenance.set(item, rebuildEpoch);
    return true;
  });
}

/** Stamp only adopted frontend answers, recursively including result subtrees.
 * Weak ownership keeps IPC DTOs and persisted query syntax unchanged. */
export function adoptResults<T>(value: T, ticket: ResultsTicket): T | undefined {
  if (!resultsTicketCurrent(ticket)) return undefined;
  visitObjects(value, (item) => {
    if (provenance.get(item)?.epoch === ticket.epoch) return false;
    provenance.set(item, ticket);
    return true;
  });
  return value;
}
