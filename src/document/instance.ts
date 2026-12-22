import { loadedPage } from "./model";
import { createSignal, untrack, type Signal } from "solid-js";
import { invalidatePageRead } from "./readAdmission";
import { clearOnBindingInvalidated } from "../binding";

// A generation identifies one exact loaded page instance. It is deliberately
// frontend-only and monotonic across resets: a later page with the same name and
// path must never satisfy a cut payload, an undo entry or a Concord review
// captured from an evicted/deleted/rebound instance (GH #305; R7).
let pageInstanceClock = 0;
export const pageInstanceGenerations = new Map<string, number>();
// A retained outline no longer publishes its reload by replacing the page
// object. Readers of that exact loaded page still observe its generation.
// Weak ownership follows the page object, with no graph-wide invalidation.
const instanceSignals = new WeakMap<object, Signal<number>>();

export function activatePageInstance(name: string): number {
  const generation = ++pageInstanceClock;
  pageInstanceGenerations.set(name, generation);
  const page = loadedPage(name);
  if (page) instanceSignals.get(page)?.[1](generation);
  return generation;
}

export function retirePageInstance(name: string): void {
  invalidatePageRead(name);
  ++pageInstanceClock;
  pageInstanceGenerations.delete(name);
}

/** The outlines page `name` descends from by this window's own edits: the one
 * installed, and one per save the host took. A result row may act on the page
 * when the stamp it was read under is here. Uncapped (an answer may stay shown
 * through any number of saves). Kept over an eviction: a reload of the last one
 * continues the descent. Not in the page object, which undo replaces. */
const outlines = new Map<string, Signal<Set<string | undefined>>>();
clearOnBindingInvalidated(() => outlines.clear());
const outline = (name: string) => {
  const held = outlines.get(name) ?? createSignal(new Set([undefined as string | undefined]), { equals: false });
  outlines.set(name, held);
  return held;
};

/** `stamp` is now the page's outline: `descends` from the shown one (this
 * window's save), else read from outside, which starts over unless it is the
 * outline last recorded. An own save without a stamp changes nothing; an
 * outside text without one leaves no stamped row to act. */
export function recordOutline(name: string, stamp: string | undefined, descends: boolean): void {
  if (stamp === undefined && descends) return;
  const [read, write] = outline(name), known = untrack(read);
  const kept = descends || [...known].pop() === stamp ? known : new Set<string | undefined>();
  // Re-added last: the newest outline is the one a reload may continue from.
  kept.delete(stamp);
  write(kept.add(stamp));
}

/** Whether loaded page `name` is, or descends from, the outline `stamp`. Reactive. */
export const outlineKnown = (name: string, stamp: string | undefined): boolean => outline(name)[0]().has(stamp);

/** Move an instance's generation to its new name (a title-identity rename keeps the instance). */
export function rekeyPageInstance(oldName: string, newName: string): void {
  const generation = pageInstanceGenerations.get(oldName);
  pageInstanceGenerations.delete(oldName);
  if (generation !== undefined) pageInstanceGenerations.set(newName, generation);
  const held = outlines.get(oldName);
  outlines.delete(oldName);
  if (held) outlines.set(newName, held);
}

/** Current exact loaded-page generation, or null when that page is absent. */
export function pageInstanceGeneration(name: string): number | null {
  const page = loadedPage(name);
  if (!page) return null;
  // Direct setDoc page seeding is supported by model tests and small embedded
  // surfaces; lazily bind it to the same invariant as loader-created pages.
  const generation = pageInstanceGenerations.get(name) ?? activatePageInstance(name);
  let signal = instanceSignals.get(page);
  if (!signal) { signal = createSignal(generation); instanceSignals.set(page, signal); }
  return signal[0]();
}
