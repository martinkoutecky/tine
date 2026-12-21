import { createSignal } from "solid-js";

/** Frontend invalidation, not a backend revision or persisted identity. */
const [epoch, setResultsEpoch] = createSignal(0);
const [pending, setPending] = createSignal(0);
/** "own-work": the user's own saves and their publication. They delay reruns
 * (no adoption until settled) but cannot replace a result block, so they do not
 * block result actions. "hold" (default): held external changes, conflicts,
 * deferred reloads, transfers; actions wait until the user resolves them. */
type GateKind = "own-work" | "hold";
const gates: { gate: () => boolean; kind: GateKind }[] = [];
let generation = 0;
export function installResultsPendingGate(gate: () => boolean, kind: GateKind = "hold"): void { gates.push({ gate, kind }); }
export function advanceResultsEpoch(): void { setResultsEpoch(value => value + 1); }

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
export function resetResultsEpoch(): void { generation++; advanceResultsEpoch(); setPending(0); }

const provenance = new WeakMap<object, ResultsTicket>();

/** One document generation at read start. Own publication delays adoption but permits actions.
 * Checks cost a generation comparison and the fixed set of pending gates. */
export class ResultsTicket {
  private constructor(readonly epoch: number, readonly settled: boolean) {}
  static readonly epoch = epoch;
  static settled(): boolean { return pending() === 0 && !gates.some(({ gate }) => gate()); }
  static actionable(): boolean { return pending() === 0 && !gates.some(({ gate, kind }) => kind === "hold" && gate()); }
  static capture(): ResultsTicket { return new ResultsTicket(epoch(), ResultsTicket.settled()); }
  private valid(): boolean { return this.settled && this.epoch === epoch(); }
  current(): boolean { return this.valid() && ResultsTicket.settled(); }
  static current(result: object): boolean { return provenance.get(result)?.current() ?? false; }
  static resultsTicketActionable(result: object): boolean {
    return !!provenance.get(result)?.valid() && ResultsTicket.actionable();
  }
  static inherit(from: object, copy: object): void { provenance.get(from)?.adopt(copy); }

  /** Stamp each object once per generation without changing the backend answer. */
  adopt<T>(value: T): T | undefined {
    if (!this.current()) return undefined;
    const visit = (item: unknown) => {
      if (!item || typeof item !== "object" || provenance.get(item)?.epoch === this.epoch) return;
      provenance.set(item, this);
      for (const child of Object.values(item)) visit(child);
    };
    visit(value);
    return value;
  }
}
