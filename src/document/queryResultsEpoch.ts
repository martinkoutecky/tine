import { createSignal } from "solid-js";
import type { BlockDto } from "../types";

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
const places: (() => (() => void) | undefined)[] = [];
/** For whoever keeps a place in the outline (a row and a column) instead of a block: `before` runs before another text
 * takes a loaded page's place and answers what finds the place again after it. */
export const onTextReplaced = (before: () => (() => void) | undefined): void => { places.push(before); };
/** Puts another text in a loaded page's place. */
export function replaceText(install: () => void): void {
  const after = places.map(before => before());
  install();
  after.forEach(find => find?.());
}
/** An answer as the host gives it, with the page clock of its read in everything that holds block rows: a group, a page
 * and a block hit. */
type Read<T> = T extends { blocks: readonly BlockDto[] } | { entity: "block" } ? T & { readAt: number }
  : T extends object ? { [K in keyof T]: Read<T[K]> } : T;
/** Asks for an answer of block rows: the one place their read time is written, on a new group, page or hit around the
 * answer's own blocks. O(groups + hits). */
export async function answerRead<T>(ask: () => Promise<T>): Promise<Read<T>> {
  const readAt = pageClock();
  const note = (part: unknown): unknown => {
    if (!part || typeof part !== "object") return part;
    if (Array.isArray(part)) return part.map(note);
    if ("blocks" in part || "entity" in part && part.entity === "block") return { ...part, readAt };
    return Object.fromEntries(Object.entries(part).map(([key, value]) => [key, note(value)]));
  };
  return note(await ask()) as Read<T>;
}

/** One document generation at read start; an answer is adopted only while it lasts. */
export class ResultsTicket {
  private constructor(readonly epoch: number, readonly settled: boolean) {}
  static readonly epoch = epoch;
  static settled(): boolean { return pending() === 0 && !gates.some(gate => gate()); }
  static capture(): ResultsTicket { return new ResultsTicket(epoch(), ResultsTicket.settled()); }
  current(): boolean { return this.settled && this.epoch === epoch() && ResultsTicket.settled(); }
  /** Whether no newer read of this adopted answer is due. */
  static current(result: object): boolean { return adopted.get(result) === epoch() && ResultsTicket.settled(); }

  adopt<T>(value: T): T | undefined {
    if (!this.current()) return undefined;
    if (value && typeof value === "object") adopted.set(value, this.epoch);
    return value;
  }
}
