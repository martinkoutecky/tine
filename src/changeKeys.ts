/** Transport-only invalidation. Staging never starts a read: own publications
 * from this window drain at the post-publication/refresh-hold bump. The
 * foreign revision handler requests release of staged keys on arrival. */
import { PAGE_ICON_PROPERTIES } from "./graphConfigDefaults.gen";
import { batch, createSignal, untrack } from "solid-js";
import { ChangeKeyRegistry } from "./changeKeyRegistry";
import { clearOnBindingInvalidated } from "./binding";
import type { ChangeSummary } from "./changeSummary";
import { graphEpoch } from "./graphSession";
import { pageIdentityKey } from "./pageIdentity";
import { refreshReadsIdle } from "./interface";

export const [refreshEverything, setRefreshEverything] = createSignal(false);
const [tick, setTick] = createSignal(0);
const [fullFloor, setFullFloor] = createSignal(0n);
const maxRev = (a: bigint, b: bigint) => a > b ? a : b;
export type Stamp = { rev: bigint; tick: number };
export { tick };
export const answerCurrent = (at: Stamp, floor: bigint) => at.rev >= floor && at.tick === tick();
let fullFlushes = 0;
/** App-lifetime diagnostic count of conservative full flushes, excluding
 * binding resets. Observation only: every fallback still fires every key. */
export const fullChangeKeyFlushCount = (): number => fullFlushes;
const keys = new ChangeKeyRegistry();
export const changeKeyCount = () => keys.size;
export const changeKeyHasConsumers = (key: string) => keys.hasConsumers(key);
export const onChangeKeyReleased = (callback: (keys: readonly string[]) => void) => keys.onRelease(callback);
export const onChangeKeyAcquired = (callback: (key: string) => void) => keys.onAcquire(callback);
/** The newest revision released for `dependencies`, or `atLeast`. */
export function floor(dependencies: readonly string[], atLeast = 0n): bigint {
  ensureEpoch();
  return dependencies.reduce((rev, key) => maxRev(rev, keys.read(key).revision), maxRev(atLeast, fullFloor()));
}
export function due(dependencies: readonly string[], atLeast = 0n): bigint {
  const released = floor(dependencies, atLeast);
  return pendingFull || dependencies.some(key => pending.has(key)) ? maxRev(released, stagedRev) : released;
}
export const advanceChangeKey = (key: string, rev: bigint) => keys.advance(key, rev);
let epoch = -1;
let pending = new Set<string>();
let pendingFull = false;
let stagedRev = 0n;
let timer: ReturnType<typeof setTimeout> | undefined;
let serial = 0;
/** The trailing release waits at most this long for the previous refresh
 * round, so a read that never settles cannot stop refreshes (GH #746). */
export const REFRESH_HOLD_MAX_MS = 5000;
let ownBarrier: () => { wait: Promise<unknown>; current: () => boolean } | null = () => null;
let ownReleased = () => {};
let ownTimer: ReturnType<typeof setTimeout> | undefined;
let ownWaits = 0;
let ownRound: (() => void) | null = null;

/** Installed by the host: the wait for the own saves it took and whether the
 * client that asked is still bound (null: no host), and what follows an own
 * release. */
export function installOwnPublication(barrier: () => { wait: Promise<unknown>; current: () => boolean } | null, released: () => void): void {
  ownBarrier = barrier; ownReleased = released;
}

/** Runs `release` once no refresh read is in flight, or after
 * REFRESH_HOLD_MAX_MS. Returns its cancel. */
function afterRefreshRound(release: () => void): () => void {
  let done = false;
  const run = () => { if (done) return; done = true; clearTimeout(hold); release(); };
  const hold = setTimeout(run, REFRESH_HOLD_MAX_MS);
  void refreshReadsIdle().then(run);
  return () => { done = true; clearTimeout(hold); };
}

/** The host took an own save: keys are released 700 ms after the last one,
 * once its publication wait settles and the previous refresh round ends (one
 * round at a time; saves meanwhile join the one trailing release). */
export function noteOwnPublication(): void {
  if (ownTimer) clearTimeout(ownTimer);
  ownTimer = setTimeout(() => {
    ownTimer = undefined;
    ownWaits += 1;
    const asked = ownBarrier();
    if (!asked) { ownWaits -= 1; return; }
    void asked.wait.finally(() => {
      ownWaits -= 1;
      if (!asked.current() || ownRound) return;
      ownRound = afterRefreshRound(() => {
        ownRound = null;
        if (!asked.current()) return;
        flushChangeKeys(true);
        ownReleased();
      });
    });
  }, 700);
}

interface ReleaseObserver {
  /** The keys released, or null for all. */
  flushed?(affected: ReadonlySet<string> | null): void;
  /** The change keys of the shown answers with rows from `pages`. An outside
   * change to a page moves its outline stamp, so those answers are read again
   * even when no row of theirs changed; this window's own saves need not. */
  outside?(pages: ReadonlySet<string>): Iterable<string>;
}
const observers = new Set<ReleaseObserver>();
/** Returns its removal. */
export function observeReleases(observer: ReleaseObserver): () => void {
  observers.add(observer);
  return () => { observers.delete(observer); };
}

/** An outside change to `changed` (null: its summary is absent) releases
 * immediately when it has no summary or its publication key is still staged.
 * Repeated evidence can release still-staged keys without a full refresh. */
export function releaseOutsideChange(changed: readonly string[] | null, rev?: string): void {
  const pages = new Set(changed?.filter(name => pending.has(`page:${name}`)));
  if (pages.size) for (const observer of observers) for (const key of observer.outside?.(pages) ?? []) pending.add(key);
  if (!changed || pending.has("publication")) flushChangeKeys(!!changed, rev);
}

/** Read-only: derived membership waits for the coalesced own release. */
export function pendingDataRevision(): boolean {
  return ownTimer !== undefined || ownWaits > 0 || ownRound !== null;
}
export const pageChangeKey = (name: string) => `page:${pageIdentityKey(name)}`;

function reset(): void {
  if (timer) clearTimeout(timer);
  timer = undefined;
  serial++;
  stagedRev = 0n;
  pendingFull = false;
  keys.clear();
  setFullFloor(0n);
  setTick(n => n + 1);
}
clearOnBindingInvalidated(() => {
  pending.clear();
  batch(() => { epoch = -1; reset(); });
  if (ownTimer) clearTimeout(ownTimer);
  ownTimer = undefined;
  ownRound?.();
  ownRound = null;
});
function ensureEpoch(): number {
  const next = graphEpoch();
  if (epoch !== next) { epoch = next; pending.clear(); reset(); }
  return next;
}

/** Reactive revision for exactly one dependency. Unknown key kinds receive full
 * invalidations only. Reactive consumers own keys; imperative history is bounded. */
export function changed(key: string): string {
  const current = ensureEpoch();
  const { instance, revision } = keys.read(key);
  return `${current}:${tick()}:${fullFloor()}:${instance}:${revision}`;
}

/** One token for a dynamic set of dependencies. Adding a freshly shown member
 * at revision zero establishes its subscription without causing another read. */
export function changedAny(dependencies: readonly string[]): string {
  const current = ensureEpoch();
  let revision = 0n;
  for (const key of dependencies) {
    revision += keys.read(key).revision;
  }
  return `${current}:${tick()}:${fullFloor()}:${revision}`;
}

export function stageChangeKeys(change: ChangeSummary): void {
  ensureEpoch();
  stagedRev = BigInt(change.rev);
  // Broad consumers (All Pages metadata and lifecycle wakeups) explicitly
  // depend on publication; this does not turn precise readers into full ones.
  pending.add("publication");
  for (const key of ["days", "journals", "templates"] as const) {
    if (change[key] !== false) pending.add(key);
  }
  pendingFull ||= change.full || untrack(refreshEverything);
  for (const name of change.pages) pending.add(`page:${name}`);
  for (const id of change.blocks) pending.add(`block:${id}`);
  for (const name of change.linksTo) pending.add(`links:${name}`);
  for (const name of change.textTo ?? []) pending.add(`text:${name}`);
  for (const name of change.tagsTo ?? []) pending.add(`tags:${name}`);
  for (const name of change.tagTableTo ?? []) pending.add(`tagTable:${name}`);
  for (const name of change.tagTableMembershipTo ?? []) pending.add(`tagTableMembership:${name}`);
  for (const id of change.refsTo ?? []) pending.add(`refsTo:${id}`);
  for (const id of change.queryTo ?? []) pending.add(`query:${id}`);
  // Legacy hosts lack S2 evidence: retain conservative refreshes for just
  // these reader families rather than silently keeping their answers stale.
  for (const [field, prefix] of [[change.textTo, "text:"], [change.tagsTo, "tags:"], [change.tagTableTo, "tagTable:"], [change.tagTableMembershipTo, "tagTableMembership:"], [change.refsTo, "refsTo:"], [change.queryTo, "query:"]] as const) {
    if (!field) for (const key of keys.keys()) if (key.startsWith(prefix)) pending.add(key);
  }
  for (const [name, props] of Object.entries(change.props)) {
    for (const prop of props) pending.add(`prop:${prop}`);
    if (props.some(prop => PAGE_ICON_PROPERTIES.includes(prop))) pending.add(`icon:${name}`);
  }
  if (timer) clearTimeout(timer);
  const ticket = ++serial;
  timer = setTimeout(() => {
    timer = undefined;
    // An own release pending covers these keys.
    if (pendingDataRevision()) return;
    afterRefreshRound(() => { if (ticket === serial && !pendingDataRevision()) flushChangeKeys(true); });
  }, 700);
}

/** A caller without summary evidence must fire every key. The save/external
 * callers opt into staged evidence; an absent summary still falls back to full. */
export function flushChangeKeys(hasSummary = false, outsideRev?: string): void {
  ensureEpoch();
  const full = !hasSummary || !pending.size || pendingFull;
  const rev = hasSummary && pending.size ? stagedRev : outsideRev === undefined ? undefined : BigInt(outsideRev);
  const affected = pending;
  pending = new Set();
  stagedRev = 0n; pendingFull = false;
  if (timer) clearTimeout(timer);
  timer = undefined;
  serial++;
  batch(() => {
    for (const observer of observers) observer.flushed?.(full ? null : affected);
    if (full) {
      fullFlushes++;
      if (rev === undefined) setTick(n => n + 1);
      else setFullFloor(previous => maxRev(previous, rev));
    } else {
      for (const key of affected) keys.advance(key, rev!);
    }
  });
}
