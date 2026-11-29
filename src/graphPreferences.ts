import type { Msg } from "./i18n";
/** Graph preferences. Writes apply immediately and serialize per key and graph
 * binding. A graph switch rejects queued writes with a toast; an in-flight
 * persist may finish. Failed active writes restore the last confirmed value.
 * Seeding never writes config. O(1) frontend work plus backend writes. */
import { backend } from "./backend";
import { graphMeta, setGraphMeta } from "./graphSession";
import { preferenceChangedElsewhere, writePreference, seedPreference } from "./preferenceWrites";
import { pushToast } from "./toasts";
import type { GraphMeta } from "./types";

const readers = new Map<string, () => unknown>();
let scope = "";

function currentScope(): string {
  return `${graphMeta()?.root ?? ""}\0${backend().graphBindingGeneration?.() ?? 0}`;
}

/** Seed an already tracked key in the current graph scope. No config write;
 * unknown keys and stale scopes do nothing. O(1). */
export function seedGraphSignal(key: string): void {
  if (currentScope() === scope) {
    const read = readers.get(key);
    if (read) seedPreference(read);
  }
}

/** Another writer changed this key's value while a write was pending: retire
 * the rollback of its pending writes and run `reload` once they settle. `bound`
 * is the scope predicate `writeGraphSignal` handed that write's persist; it is
 * checked again when `reload` would run, so another scope does nothing. O(1). */
export function graphSignalChangedElsewhere(key: string, bound: () => boolean, reload: () => void): void {
  const read = bound() ? readers.get(key) : undefined;
  if (read) preferenceChangedElsewhere(read, () => { if (bound()) reload(); });
}

/** Apply now and queue a graph-bound write. A graph switch rejects a queued
 * write with a toast but cannot cancel one in flight; active failures roll back.
 * Failure messages retain their catalog identity until rendered. `persist`
 * receives the write's scope predicate, for consequences of its reply.
 * Return does not confirm persistence. O(1) plus queued backend work. */
export function writeGraphSignal<T>(
  key: string, read: () => T, apply: (value: T) => void, value: T,
  persist: (value: T, bound: () => boolean) => Promise<unknown>, failure: Msg,
): void {
  const activeScope = currentScope();
  if (activeScope !== scope) { readers.clear(); scope = activeScope; }
  let scopedRead = readers.get(key) as (() => T) | undefined;
  if (!scopedRead) { scopedRead = () => read(); readers.set(key, scopedRead); }
  // A config reload may have published an external edit since the last write: roll back to that, not to the
  // last value this window wrote (seeding ignores keys with writes pending).
  seedPreference(scopedRead);
  const bound = () => currentScope() === activeScope;
  writePreference(scopedRead, (next) => { if (bound()) apply(next); }, value,
    (next) => bound()
      ? persist(next, bound)
      : Promise.reject(new Error("graph changed before preference write")),
    failure);
}

/** Change graph metadata; equal values do nothing. Without loaded metadata,
 * persist directly without a signal update or queue. Failures toast; return
 * does not confirm persistence. O(1) plus any backend write. */
export function changeGraphSetting<K extends keyof GraphMeta>(
  key: K, value: GraphMeta[K], persist: (value: GraphMeta[K]) => Promise<unknown>, failure: Msg,
): void {
  const meta = graphMeta();
  if (!meta) {
    void persist(value).catch(() => {
      pushToast(failure, "error");
    });
    return;
  }
  if (meta[key] === value) return;
  writeGraphSignal(`meta:${String(key)}`, () => graphMeta()?.[key] as GraphMeta[K], (next) => {
    const current = graphMeta();
    if (current) setGraphMeta({ ...current, [key]: next });
  }, value, persist, failure);
}
