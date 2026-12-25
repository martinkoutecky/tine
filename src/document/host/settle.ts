// The one barrier capture (plan v3 §2, REVIEW-3b-plan2 S1): drain the scoped
// work, wait for the versions the host took to publish, and succeed only on a
// final synchronous proof that nothing new arrived.

import type { HostClient } from "./client";
import type { OwedPage, PublishedNeed } from "../../interface/ipc.gen";

export interface SettleOptions {
  /** Await tracked asset writes (destructive transitions, print, orphan scan). */
  assets?: boolean;
  /** Fail when a scoped page is conflicted (today's `flushAll`). */
  noConflict?: boolean;
  /** A block id the scoped pages' published bytes must contain (block refs, Q2). */
  witness?: string;
  /** The window is leaving this graph for another (tine#1041): the host's wait
   * is `departure`, which also passes a page no window has worked on whose exact draft
   * the next launch recovers. The host's yes covers that page's conflict too:
   * a window opens a recovered page by itself. Everything else is the same barrier. */
  departure?: boolean;
}

export type SettleScope = readonly string[] | "all";

/** Why a barrier failed: the host refused to publish these files (each needs the
 * user: a conflict, a save or index publication that keeps failing); it gave no
 * answer (a debt query, a failed wait call, a refusal naming no file); work kept
 * arriving for every round; or the window has no binding (a retired client, or
 * edits typed before any client bound). */
export type Unsettled =
  | { kind: "stuck"; files: readonly string[] }
  | { kind: "no-answer" }
  | { kind: "busy" }
  | { kind: "unbound" };

/** True only when the scope's local work is drained, every version the host took
 * from it (and every debt the host owes in it) has published, the asset writes
 * it waits for have finished, and none of that changed across the barrier.
 * Reaching the round bound with new work is false; an empty scope is true. */
export async function settle(client: HostClient, scope: SettleScope, options: SettleOptions = {}): Promise<boolean> {
  return await unsettled(client, scope, options) === null;
}

/** `settle`'s answer with its reason: null when settled, else why not. */
export async function unsettled(client: HostClient, scope: SettleScope, options: SettleOptions = {}): Promise<Unsettled | null> {
  // The host proves a witness only on a page it holds (§4.4): the barrier is
  // an operation targeting its pages, so it holds them open (B-Q2). Otherwise
  // the window's own publication answer may close a page nothing else holds
  // (a block-ref target stamped off-screen) before this wait reaches the host.
  // A closed page with no input has nothing to send or prove: not opened here.
  const holds = options.witness && scope !== "all"
    ? scope.filter((name) => client.isOpen(name) || client.busy(name)).map((name) => client.acquire(name))
    : [];
  try {
    return await rounds(client, scope, options);
  } finally {
    for (const release of holds) release();
  }
}

/** The window has no binding to settle through. */
export const UNBOUND: Unsettled = { kind: "unbound" };
const NO_ANSWER: Unsettled = { kind: "no-answer" };

async function rounds(client: HostClient, scope: SettleScope, options: SettleOptions): Promise<Unsettled | null> {
  // Today's `flushAll` bound (E96): four rounds.
  for (let round = 0; round < 4; round += 1) {
    // A retired client's binding ended: nothing it drains is this graph's (I-20).
    if (client.retired) return UNBOUND;
    if (options.assets) await Promise.all(client.assets.pending());
    // The work identity is taken after the asset wait, so references those
    // writes added are drained in this round; later work changes it.
    const names = scope === "all" ? client.names() : scope;
    const start = { clock: client.editClock, edits: client.editSeqs(names), assets: client.assets.started() };
    await client.drain(names);
    const paths = scope === "all" ? null : pathsOf(client, names);
    // What the host took from this window, read before the debt query: a close
    // answered meanwhile drops the client page, and the host's debt list then
    // names it instead.
    const taken = client.needs(names);
    const owed = await client.owed(paths);
    if (!owed) return NO_ANSWER;
    const needs = merge(taken, owed, options.witness);
    if (needs.length) {
      await client.saveNow(needs.map((need) => need.key));
      const published = options.departure ? await client.departure(needs) : await client.publication(needs);
      if (published !== true) return published.length ? { kind: "stuck", files: published } : client.retired ? UNBOUND : NO_ANSWER;
    }
    const after = await client.owed(paths);
    if (!after) return NO_ANSWER;
    // Final synchronous proof: nothing below awaits, so no edit, answer, asset
    // write or host debt can arrive between this check and the caller's next step.
    if (!client.retired && quiescent(client, scope, start, needs, after, options)) return null;
  }
  return client.retired ? UNBOUND : { kind: "busy" };
}

function pathsOf(client: HostClient, names: readonly string[]): string[] {
  return names.flatMap((name) => {
    const path = client.doc.facts(name)?.path;
    return path ? [path] : [];
  });
}

function merge(local: { key: string; version: number }[], owed: OwedPage[], witness?: string): PublishedNeed[] {
  const needs = new Map<string, PublishedNeed>();
  for (const { key, version } of [...local, ...owed]) {
    const known = needs.get(key);
    if (!known || known.version < version) needs.set(key, witness ? { key, version, witness } : { key, version });
  }
  return [...needs.values()];
}

function quiescent(
  client: HostClient,
  scope: SettleScope,
  start: { clock: number; edits: number[]; assets: number },
  needs: PublishedNeed[],
  after: OwedPage[],
  options: SettleOptions,
): boolean {
  const names = scope === "all" ? client.names() : scope;
  const proven = new Map(needs.map((need) => [need.key, need.version]));
  const covered = (key: string, version: number) => (proven.get(key) ?? -1) >= version;
  return (scope === "all" ? client.editClock === start.clock
    : client.editSeqs(names).every((seq, i) => seq === start.edits[i]))
    && names.every((name) => !client.busy(name)
      && !(options.noConflict && client.conflicted(name) && !(options.departure && proven.has(client.keyOf(name) ?? ""))))
    && client.needs(names).every((need) => covered(need.key, need.version))
    && after.every((owed) => covered(owed.key, owed.version))
    && (!options.assets || (client.assets.pending().length === 0 && client.assets.started() === start.assets));
}

/** Rename's drain (S6): attempt the All drain, then report every page whose
 * input is not published, whatever the barrier returned, so the caller's
 * selective mentions check always runs. `name` is null for a page only the host
 * holds (a recovered draft): the caller cannot read its text. Null when the
 * host's debt is unknown (no answer): the caller cannot prove anything. */
export async function unpublishedAfterDrain(client: HostClient):
  Promise<{ key: string | null; name: string | null; state: "unsent" | "owed"; conflict: boolean }[] | null> {
  await settle(client, "all", { assets: true });
  const owed = await client.owed(null);
  if (!owed) return null;
  const local = client.names().filter((name) => client.busy(name) || client.conflicted(name));
  const listed = new Set(local);
  return [
    ...local.map((name) => ({ key: client.keyOf(name), name, state: "unsent" as const, conflict: client.conflicted(name) })),
    ...owed.flatMap((entry) => {
      const name = client.nameOfKey(entry.key);
      if (name && listed.has(name)) return [];
      return [{ key: entry.key, name, state: "owed" as const, conflict: !!name && client.conflicted(name) }];
    }),
  ];
}
