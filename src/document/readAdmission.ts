/** Read and synchronously install a working-set answer only while both its
 * caller and every returned page generation still apply. A superseded answer
 * gets one reread per observed invalidation while wanted; it never installs
 * older text. Owner retirement or a cancelled commit returns stale.
 * Optional scheduling checks at the actual commit, after the queue wait.
 * Cost: at most N+1 sequential reads for N relevant invalidations during the
 * admission; coalesced changes need only one reread. O(returned page names)
 * per comparison, O(1) retained retry state, no polling or graph walk.
 * An install may call the answer too early (`ReadAgain`): one more read follows.
 * Owned read/install failures reject. Generations are released on every exit. */
import { readOwned, type Owned, type Owner } from "../owned";
import { pageIdentityKey } from "../pageIdentity";
import { clearOnBindingInvalidated } from "../binding";
import { untrack } from "solid-js";
import { initParser, parserReady } from "../text/parse";

let clock = 0;
let readers = 0;
const generations = new Map<string, number>();
clearOnBindingInvalidated(() => generations.clear());

/** Earlier reads may no longer describe this page. O(1), no I/O or reactive
 * write. The last read completion or a retired binding clears the map. */
export function invalidatePageRead(name: string): void {
  if (readers) invalidatePageReadKey(pageIdentityKey(name));
  else ++clock;
}

/** A publication already carries Rust's key; its boundary normalization is
 * not idempotent. Share the generation update without normalizing it again. */
export function invalidatePageReadKey(key: string): void {
  const generation = ++clock;
  if (readers) generations.set(key, generation);
}

function capturePageRead() {
  const issued = clock;
  readers++;
  return {
    current: (names: readonly string[]) => names.every(name => (generations.get(pageIdentityKey(name)) ?? 0) <= issued),
    release() { if (--readers === 0) generations.clear(); },
  };
}

/** Thrown by the working set out of an install: the read calls a loaded file by
 * another name than the window does. `ready` resolves when a new read can tell
 * who is right; false when the window's text cannot reach the file. */
export class ReadAgain { constructor(readonly ready: () => Promise<boolean>) {} }
let installing: { reread: boolean; stuck: boolean } | null = null;
/** Whether the install running now can still throw `ReadAgain`: once, and again while `owed` text is on its way. */
export const canReadAgain = (owed: boolean): boolean => !!installing && !installing.stuck && (owed || !installing.reread);

export async function admitRead<T, R>(owner: Owner, read: () => Promise<T>, names: (value: T) => readonly string[], install: (value: T) => R & (R extends PromiseLike<unknown> ? never : unknown),
  schedule?: (commit: () => Owned<R>) => Promise<Owned<R> | undefined>): Promise<Owned<R>> {
  let started = clock;
  const turn = { reread: false, stuck: false };
  for (let attempt = 0; attempt <= clock - started && owner(); attempt++) {
    if (!untrack(parserReady)) {
      const initialized = await readOwned(owner, initParser());
      if (initialized.kind === "stale" || !owner()) return { kind: "stale" };
    }
    const generation = capturePageRead();
    try {
      const result = await readOwned(owner, read());
      if (result.kind === "stale") return result;
      let superseded = false, again: ReadAgain | undefined;
      const commit = (): Owned<R> => {
        if (!owner()) return { kind: "stale" };
        superseded = !generation.current(names(result.value));
        if (superseded) return { kind: "stale" };
        const outer = installing;
        installing = turn;
        try { return { kind: "current", value: install(result.value) }; }
        catch (error) {
          if (!(error instanceof ReadAgain)) throw error;
          again = error;
          return { kind: "stale" };
        } finally { installing = outer; }
      };
      const admitted = schedule ? await schedule(commit) ?? { kind: "stale" as const } : commit();
      if (again) {
        turn.reread = true;
        turn.stuck = !await again.ready();
        started--; // this read was not superseded: it does not spend an invalidation
        continue;
      }
      if (!superseded) return admitted;
      // Only a newer relevant generation can spend another read. Successful
      // reads must not exhaust a fixed retry cap and masquerade as retirement.
    } finally { generation.release(); }
  }
  return { kind: "stale" };
}
