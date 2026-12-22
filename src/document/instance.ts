import { loadedPage, node } from "./model";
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
 * when the stamp it was read under is here: the newest RECENT, far more than
 * the saves an answer stays shown through (own saves reread it when they
 * pause). Kept over an eviction: a reload of the last one continues the
 * descent. Not in the page object, which undo replaces. */
const RECENT = 4096;
interface Outlines { known: Set<string | undefined>; last: string | undefined }
const outlines = new Map<string, Signal<Outlines>>();
clearOnBindingInvalidated(() => outlines.clear());
const outline = (name: string) => {
  const held = outlines.get(name) ?? createSignal<Outlines>({ known: new Set([undefined]), last: undefined });
  outlines.set(name, held);
  return held;
};

/** `stamp` is now the page's outline: `descends` from the shown one (this
 * window's save), else read from outside, which starts over unless it is the
 * outline last recorded. An own save without a stamp changes nothing; an
 * outside text without one leaves no stamped row to act. Returns whether the
 * known outline continues. */
export function recordOutline(name: string, stamp: string | undefined, descends: boolean): boolean {
  if (stamp === undefined && descends) return true;
  const [read, write] = outline(name), { known, last } = untrack(read);
  const kept = descends || last === stamp ? known : new Set<string | undefined>();
  kept.delete(stamp); // an outline an undo came back to counts as new
  if (kept.add(stamp).size > RECENT) kept.delete(kept.values().next().value);
  write({ known: kept, last: stamp });
  return stamp !== undefined && kept === known;
}

/** What a held action was made on: the keys of its blocks, and how it takes their keys after an install. */
export interface Hold { ids: readonly string[]; advance: (change: OutlineChange) => void }

/** Which key each held block has after one install. A block kept under the
 * same known outline keeps its key. Otherwise its exact text must occur once in
 * both outlines of the same file. Anything else is null: no closest match.
 * It listens to the two walks an install makes for its row notice, so it adds
 * no walk, and O(held) memory until the install ends. */
export class OutlineChange {
  private constructor(private readonly keys: ReadonlyMap<string, string | null>) {}
  static readonly lost = new OutlineChange(new Map());

  /** The key now of one of the `held` ids; null when it is lost. */
  resolve(id: string): string | null {
    return this.keys.get(id) ?? null;
  }

  static before(name: string, held: readonly string[]) {
    const blocks = held.filter(id => node(id)).map(id => ({ id, block: node(id), raw: node(id).raw, here: node(id).page === name }));
    const texts = new Set(blocks.filter(({ here }) => here).map(({ raw }) => raw));
    const old = new Map<string, string | null>(), now = new Map<string, string | null>();
    const count = (seen: typeof old) => (id: string, raw: string) => {
      if (texts.has(raw)) seen.set(raw, seen.has(raw) ? null : id);
    };
    return {
      old: count(old),
      now: count(now),
      done(sameFile: boolean, continued: boolean) {
        return new OutlineChange(new Map(blocks.map(({ id, block, raw, here }) => {
          if (!here || (sameFile && continued && node(id) === block)) return [id, id];
          return [id, sameFile && old.get(raw) ? now.get(raw) ?? null : null];
        })));
      },
    };
  }
}

/** Whether loaded page `name` is, or descends from, the outline `stamp`. Reactive. */
export const outlineKnown = (name: string, stamp: string | undefined): boolean => outline(name)[0]().known.has(stamp);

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
