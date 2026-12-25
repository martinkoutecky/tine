import { createSignal } from "solid-js";

/** Frontend invalidation, not a backend revision or persisted identity. */
const [epoch, setResultsEpoch] = createSignal(0);
const [pending, setPending] = createSignal(0);
/** What delays adoption of a new answer: own saves and their publication, held
 * external changes, conflicts, deferred reloads and transfers. Whether a shown
 * row may act is not asked here (`resolveResultRow`). */
const gates: (() => boolean)[] = [];
let generation = 0;
export function installResultsPendingGate(gate: () => boolean): void { gates.push(gate); }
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

const adopted = new WeakMap<object, number>();

/** The page clock: it moves with every text a page takes from outside, and with every page let go. */
let clock = 0;
export const pageClock = (): number => clock;
export const advancePageClock = (): number => ++clock;
const rowsRead = new WeakMap<object, number>();
/** The page clock when the answer that holds this row was read; 0 of a row nobody noted. */
export const readAt = (row: object): number => rowsRead.get(row) ?? 0;

/** One document generation at read start; an answer is adopted only while it lasts. */
export class ResultsTicket {
  private readonly clock = pageClock();
  private constructor(readonly epoch: number, readonly settled: boolean) {}
  static readonly epoch = epoch;
  static settled(): boolean { return pending() === 0 && !gates.some(gate => gate()); }
  static capture(): ResultsTicket { return new ResultsTicket(epoch(), ResultsTicket.settled()); }
  current(): boolean { return this.settled && this.epoch === epoch() && ResultsTicket.settled(); }
  /** Whether no newer read of this adopted answer is due. */
  static current(result: object): boolean { return adopted.get(result) === epoch() && ResultsTicket.settled(); }

  /** Notes that the block rows of `answer` were read when this ticket was taken: `resolveResultRow` asks. O(answer). */
  read(answer: unknown): void {
    if (!answer || typeof answer !== "object") return;
    if ("raw" in answer) rowsRead.set(answer, this.clock);
    else for (const part of Object.values(answer)) this.read(part);
  }

  adopt<T>(value: T): T | undefined {
    if (!this.current()) return undefined;
    this.read(value);
    if (value && typeof value === "object") adopted.set(value, this.epoch);
    return value;
  }
}
