/** A graph-sized answer the window holds (block-reference counts, All Pages
 * metrics): one seed read stamped with the publication revision it was read
 * at, patched by publication rows. A row applies when its revision is newer
 * than the seed's and than that row's last patch; a landing seed keeps the
 * rows patched after it. A lazy map takes rows only while the answer is wanted
 * (a seed was asked for in this graph); an eager one always does. A failed seed is not read again in this graph
 * unless a caller asks (`retry`) or the map must reseed. Per-row revisions stay O(live rows): past
 * 2 x live + 64, or on a full invalidation (null rows), `patch` answers true
 * and the map takes no rows until it is seeded again. A graph switch clears it. */
import { batch } from "solid-js";
import { graphEpoch } from "../graphSession";

export type Seed<V> = { rev: bigint; rows: Map<string, V> };

export function seededMap<V>(changed: (key: string | null) => void, lazy: boolean) {
  let epoch = graphEpoch(), values = new Map<string, V>(), seedRev = -1n, invalidRev = -1n;
  let wanted = !lazy, seeded = false, failed = false, seeding: Promise<boolean> | null = null;
  const revs = new Map<string, bigint>();
  const bind = () => {
    if (epoch === graphEpoch()) return;
    epoch = graphEpoch(); values = new Map(); revs.clear();
    seedRev = invalidRev = -1n; wanted = !lazy; seeded = failed = false; seeding = null;
    changed(null);
  };
  const due = () => { wanted = !lazy; seeded = failed = false; seeding = null; return true; };
  const reading = () => seeding !== null && !failed;
  return {
    get: (key: string) => values.get(key),
    all: () => values as ReadonlyMap<string, V>,
    seeded: () => { bind(); return seeded; },
    /** Clear the map if the graph changed since it last looked. */
    bind,
    /** Apply a publication's rows; true when the map must be seeded again. O(rows). */
    patch(rev: bigint, rows: Iterable<readonly [string, V | null]> | null): boolean {
      bind();
      if (!wanted) return false;
      if (rows === null) {
        if (reading()) { if (rev > invalidRev) invalidRev = rev; return false; }
        return rev > seedRev && due();
      }
      if (rev <= seedRev) return false;
      batch(() => {
        for (const [key, value] of rows) {
          if (rev <= (revs.get(key) ?? seedRev)) continue;
          revs.set(key, rev);
          if (value === null ? values.delete(key) : values.get(key) !== value && !!values.set(key, value)) changed(key);
        }
      });
      return !reading() && revs.size > 2 * values.size + 64 && due();
    },
    /** `true` when seeded; else the one seed read of this graph, shared by its
     * callers. `load` answers null when no seed is available (it reports its
     * own failure); the promise then answers false, and later calls get that
     * answer again unless `retry` asks for a new read. */
    seed(load: () => Promise<Seed<V> | null>, retry = false): true | Promise<boolean> {
      bind();
      if (seeded) return true;
      if (seeding && !(retry && failed)) return seeding;
      wanted = true; failed = false; invalidRev = -1n;
      const binding = epoch;
      const current = () => binding === graphEpoch();
      const run = async () => {
        let result = await load();
        // A full invalidation newer than the answer: read again.
        while (result && current() && invalidRev > result.rev) result = await load();
        if (!result || !current()) return false;
        const { rev, rows } = result;
        batch(() => {
          for (const [key, at] of revs) {
            if (at <= rev) revs.delete(key);
            else if (values.has(key)) rows.set(key, values.get(key)!);
            else rows.delete(key);
          }
          values = rows; seedRev = rev; seeded = true;
          changed(null);
        });
        return true;
      };
      return seeding = run().then((ok) => {
        if (current()) { if (ok) seeding = null; else failed = true; }
        return ok;
      });
    },
  };
}
