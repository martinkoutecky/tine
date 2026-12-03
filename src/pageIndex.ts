import { reportUiFailure, reportUnreadableFiles } from "./uiFailure";
import { batch, createEffect, createMemo, createRoot, createSignal, getListener, getOwner, on, runWithOwner, untrack } from "solid-js";
import { ChangeKeyRegistry } from "./changeKeyRegistry";
import { InventoryOrder } from "./inventoryOrder";
import { backend } from "./backend";
import { graphOwner, latestOwner, readOwned } from "./owned";
import { graphEpoch, pageInventoryRev } from "./graphSession";
import { isQuickCaptureWindow } from "./windowRole";
import { pageIdentityKey } from "./pageIdentity";
import { linkTargetIn, ownerPath, type LinkDestination } from "./inventoryRows";
import { journalParts, journalTitle, parseJournalTitle } from "./journal";
import { hidden_from_all_pages } from "./render/wasm/lsdoc_wasm";
import type { PageEntry, PageInventory, PageInventoryDelta, PageInventoryEntry, PageKind, ResolvedPage } from "./types";

// The frontend's ONE name answerer: the latest `page_inventory` result, keyed by
// the backend's `tine_names::page_key`. It answers a name by looking up
// `pageIdentityKey(name)` and returning that entry's `target`. It decides no
// precedence, alias or collision itself: the store already did (an existing file
// beats a colliding alias, several alias owners are in path order, and names fold
// by `page_key`). All Pages and the namespace name list are views of the same
// data. No other frontend module may cache `page_inventory` or build a name map
// (`pageIndex.guard.test.ts`).
//
// Refresh economy: graph binding or native inventory-change signals cost one
// IPC per tick, and a burst while one is in flight costs one more. Text-only
// saves leave this answer alone (I-25). A change that only moved alias or
// reference-only names (typing inside `[[…]]`, an `alias::` edit) carries
// those entries and is patched in place with no IPC (`patchPageIndex`).

interface Held {
  generation: number;
  rev: bigint;
  entries: Map<string, PageInventoryEntry[]>;
  order: InventoryOrder;
  ordered?: PageInventoryEntry[];
  names?: string[];
  refs?: PageEntry[];
  refsCurrent?: boolean;
  /** The `existing` entries: the file list, which a patch never changes, so
   *  views of the files (All pages) keep their answer across patches. */
  files: PageInventoryEntry[];
  /** Page-kind and journal-kind entries by `key`. */
  pages: Map<string, PageInventoryEntry>;
  journals: Map<string, PageInventoryEntry>;
  /** Display name of every physical file id. */
  nameById: Map<string, string>;
}

const [held, setHeld] = createSignal<Held | null>(null);
// The unloaded answer does not need the parser's page-key function. Keep that
// startup gate reactive without subscribing keyed readers to full replacements.
const inventoryAvailable = createRoot(() => createMemo(() => held() !== null));
const namesChanged = new ChangeKeyRegistry();
const [orderedRevision, setOrderedRevision] = createSignal(0);
const [inventoryReset, setInventoryReset] = createSignal(0);

function nameAnswer(key: string): Held | null {
  // Full reads/reset replace the inventory; a delta advances only its names.
  inventoryReset();
  namesChanged.read(`name:${key}`);
  return untrack(held);
}

function orderedEntries(current: Held): PageInventoryEntry[] {
  orderedRevision();
  if (!current.ordered) {
    const entries: PageInventoryEntry[] = [];
    for (const key of current.order.keys()) entries.push(...current.entries.get(key)!);
    current.ordered = entries;
  }
  return current.ordered;
}
// Bumped by `resetPageIndex` (graph bind/switch, rename): every response to a
// request issued before it is dropped.
let generation = 0;
let queued = false;
let inFlight: string | null = null;
let again = false;
const refreshScope = {};

function build(inventory: PageInventory, rev: bigint): Held {
  const entries = new Map<string, PageInventoryEntry[]>();
  const pages = new Map<string, PageInventoryEntry>();
  const journals = new Map<string, PageInventoryEntry>();
  const nameById = new Map<string, string>();
  for (const entry of inventory.entries) {
    const bucket = entries.get(entry.key);
    if (bucket) bucket.push(entry);
    else entries.set(entry.key, [entry]);
    // Several entries share a key only for physical spelling twins (`Foo.md`
    // and `foo.md`); each is an `existing` target that the backend resolves to
    // the same page, so whichever is kept navigates identically.
    (entry.is_journal ? journals : pages).set(entry.key, entry);
    if (entry.target.kind === "existing") {
      for (const id of [entry.target.id, ...entry.target.others]) {
        if (!nameById.has(id)) nameById.set(id, entry.name);
      }
    }
  }
  const files = inventory.entries.filter((entry) => entry.target.kind === "existing");
  return { generation, rev, entries, order: new InventoryOrder([...entries.keys()], compareCodePoints), ordered: inventory.entries, files, pages, journals, nameById };
}

/** Rust's `str` order (UTF-8 bytes, i.e. code points), which the backend sorts
 *  the inventory by; JS `<` compares UTF-16 units and differs above U+FFFF. */
function compareCodePoints(left: string, right: string): number {
  if (left === right) return 0;
  const a = left[Symbol.iterator](), b = right[Symbol.iterator]();
  for (;;) {
    const x = a.next(), y = b.next();
    if (x.done || y.done) return x.done ? (y.done ? 0 : -1) : 1;
    if (x.value !== y.value) return x.value.codePointAt(0)! - y.value.codePointAt(0)!;
  }
}

/** The backend's inventory order: by key, then by name. */
function entryOrder(left: PageInventoryEntry, right: PageInventoryEntry): number {
  return compareCodePoints(left.key, right.key) || compareCodePoints(left.name, right.name);
}

/** Apply one publication's inventory delta to the held answer, as the next
 *  in-order change: the answer then equals a fresh `page_inventory` read at
 *  `rev`. Returns `null` when it cannot (nothing held yet, a rebind, or a read
 *  in flight or queued whose answer may predate or postdate this change): the
 *  caller refetches, as before. `aliases`: an alias entry was dropped or added.
 *  Only changed key buckets are visited. Ordered whole-inventory views are
 *  materialized on demand; keyed name readers never request them. No IPC. */
export function patchPageIndex(rev: bigint, delta: PageInventoryDelta): { aliases: boolean } | null {
  const current = untrack(held);
  if (!current || current.generation !== generation || inFlight !== null || queued) return null;
  // A read at or after `rev` already holds this change.
  if (rev <= current.rev) return { aliases: false };
  let aliases = delta.entries.some((entry) => entry.target.kind === "alias");
  const changed = new Set([...delta.keys, ...delta.entries.map(entry => entry.key)]);
  for (const key of delta.keys) {
    const kept = (current.entries.get(key) ?? []).filter(entry => {
      if (entry.target.kind === "existing") return true;
      aliases ||= entry.target.kind === "alias";
      const map = entry.is_journal ? current.journals : current.pages;
      if (map.get(key) === entry) map.delete(key);
      return false;
    });
    if (kept.length) current.entries.set(key, kept);
    else { current.entries.delete(key); current.order.delete(key); }
  }
  for (const entry of delta.entries) {
    let bucket = current.entries.get(entry.key);
    if (!bucket) {
      current.entries.set(entry.key, bucket = []);
      current.order.add(entry.key);
    }
    let low = 0, high = bucket.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (entryOrder(bucket[middle], entry) <= 0) low = middle + 1;
      else high = middle;
    }
    bucket.splice(low, 0, entry);
    const map = entry.is_journal ? current.journals : current.pages;
    const kept = map.get(entry.key);
    if (!kept || entryOrder(kept, entry) <= 0) map.set(entry.key, entry);
  }
  current.rev = rev;
  current.ordered = undefined;
  current.names = undefined;
  current.refsCurrent = false;
  batch(() => {
    for (const key of changed) namesChanged.advance(`name:${key}`);
    setOrderedRevision(n => n + 1);
  });
  return { aliases };
}

/** Fetch the inventory now and keep it unless a newer one is already held or
 *  the graph was rebound meanwhile. */
export async function refreshPageIndex(): Promise<void> {
  if (isQuickCaptureWindow()) return;
  const requested = generation;
  const owner = latestOwner(refreshScope, "inventory", graphOwner(() => requested === generation));
  let inventory: PageInventory;
  try {
    const result = await readOwned(owner, backend().pageInventory());
    if (result.kind === "stale") return;
    inventory = result.value;
  } catch (error) {
    if (owner()) reportUiFailure("page-inventory", error);
    return;
  }
  if (inventory.unreadable?.length) reportUnreadableFiles(inventory.unreadable);
  const rev = BigInt(inventory.rev);
  const current = held();
  if (current && current.generation === generation && rev < current.rev) return;
  const next = build(inventory, rev);
  batch(() => {
    setHeld(next);
    for (const key of new Set([...current?.entries.keys() ?? [], ...next.entries.keys()])) {
      if (JSON.stringify(current?.entries.get(key)) !== JSON.stringify(next.entries.get(key))) namesChanged.advance(`name:${key}`);
    }
    for (const path of new Set([...current?.nameById.keys() ?? [], ...next.nameById.keys()])) {
      if (current?.nameById.get(path) !== next.nameById.get(path)) namesChanged.advance(`path:${path}`);
    }
  });
}

function scheduleRefresh(): void {
  if (queued) return;
  queued = true;
  queueMicrotask(() => {
    queued = false;
    void signalled();
  });
}

/** One signal-driven fetch in flight per graph binding, plus at most one
 *  trailing fetch for the signals that arrived meanwhile (PERF-FIXES D2): a
 *  burst of publications (a rename's referrers) costs two inventory reads,
 *  not one per publication. A rebind or graph switch never waits behind the
 *  previous binding's read. */
async function signalled(): Promise<void> {
  const binding = `${generation}:${graphEpoch()}`;
  if (inFlight === binding) { again = true; return; }
  inFlight = binding;
  try {
    do {
      again = false;
      await refreshPageIndex();
    } while (again && inFlight === binding);
  } finally {
    if (inFlight === binding) inFlight = null;
  }
}

/** Forget the held inventory (graph bind/switch, rename). */
export function resetPageIndex(): void {
  generation++;
  batch(() => {
    namesChanged.clear();
    setHeld(null);
    setInventoryReset(n => n + 1);
  });
}

const views = createRoot(() => {
  // Keyed on the file list, which a patch leaves alone: All pages and the
  // views built on it do not recompute while names are typed.
  const files = createMemo(() => held()?.files);
  const allPages = createMemo(() => {
    const current = files();
    if (!current) return undefined;
    const rows: PageEntry[] = [];
    for (const entry of current) {
      if (entry.target.kind !== "existing") continue;
      // A duplicate-day journal lists only its canonical file (v0.6.5).
      const ids = entry.is_journal ? [entry.target.id] : [entry.target.id, ...entry.target.others];
      for (const path of ids) {
        rows.push({
          name: entry.name,
          kind: entry.is_journal ? "journal" : "page",
          date_key: entry.day,
          path,
        });
      }
    }
    return rows;
  });
  // Whole-answer work is lazy. Cache the result until the inventory changes.
  const allPageNames = () => {
    const current = held();
    if (!current) return [];
    orderedRevision();
    if (current.names) return current.names;
    // Physical display spellings win per page identity (`pageIdentityKey`,
    // the store's `page_key`); alias and reference-only names then fill gaps.
    const seen = new Set<string>();
    const names: string[] = [];
    const keys: string[] = [];
    const add = (name: string) => {
      const key = pageIdentityKey(name);
      if (!seen.has(key)) {
        seen.add(key);
        names.push(name);
        keys.push(key);
      }
    };
    for (const page of allPages() ?? []) add(page.name);
    for (const entry of orderedEntries(current)) {
      if (entry.target.kind !== "existing") add(entry.name);
    }
    keysOfNames.set(names, keys);
    return current.names = names;
  };
  // The reference-only pages All pages lists (D-20261102-CM4 CM-REFONLY):
  // the backend's absent entities (a live journal may carry a safe opening
  // spelling beside an ordinary same-title file), with
  // their supplied kind and day, less what OG's `get-all-pages`
  // drops (built-in pages, UUID names, drawings) by the Rust answer
  // (`hidden_from_all_pages`; CM step 2 batches 5 and 8). A patch that
  // leaves this list equal leaves All pages alone. O(entries).
  const computeReferenceOnlyPages = (): PageEntry[] => {
    const current = held();
    if (!current) return [];
    orderedRevision();
    if (current.refsCurrent) return current.refs!;
    const rows: PageEntry[] = [];
    for (const entry of orderedEntries(current)) {
      if (entry.target.kind !== "absent" || (entry.link && (!entry.is_journal || entry.link.kind !== "journal")) || hidden_from_all_pages(entry.name)) continue;
      rows.push({ name: entry.name, kind: entry.is_journal ? "journal" : "page", date_key: entry.day, path: "" });
    }
    current.refsCurrent = true;
    let refsAnswer = current.refs ?? [];
    if (rows.length !== refsAnswer.length || rows.some((row, at) => row.name !== refsAnswer[at].name || row.kind !== refsAnswer[at].kind || row.date_key !== refsAnswer[at].date_key)) refsAnswer = rows;
    return current.refs = refsAnswer;
  };
  // A tracked reader goes through one memo, so a patch that leaves the list
  // equal (row by row, also across a full refresh) does not wake it: All pages keeps its rows and
  // focus. The memo is made on the first tracked read, so a graph whose
  // views never ask for the list never computes it.
  const owner = getOwner();
  let shielded: (() => PageEntry[]) | undefined;
  const referenceOnlyPages = (): PageEntry[] => {
    if (!getListener()) return computeReferenceOnlyPages();
    shielded ??= runWithOwner(owner, () => createMemo(computeReferenceOnlyPages, [], {
      equals: (a, b) => a.length === b.length && a.every((row, at) => row.name === b[at].name && row.kind === b[at].kind && row.date_key === b[at].date_key),
    }))!;
    return shielded();
  };
  return { owner, allPages, allPageNames, referenceOnlyPages };
});

let observing = false;

/** Start one refresh observer for the window's page inventory. */
export function installPageIndex(): void {
  if (observing || isQuickCaptureWindow()) return;
  observing = true;
  runWithOwner(views.owner, () => createEffect(on([graphEpoch, pageInventoryRev], scheduleRefresh)));
}

/** The backend's answer for `name`, or `undefined` before the first load and
 *  for a name the inventory does not list (neither is a file or an alias). */
export function resolvedTarget(name: string, kind: PageKind = "page"): ResolvedPage | undefined {
  if (!inventoryAvailable()) return undefined;
  const key = pageIdentityKey(name);
  const current = nameAnswer(key);
  return (kind === "journal" ? current?.journals : current?.pages)?.get(key)?.target;
}

// The pure row readers in `inventoryRows.ts` apply to the held inventory.
export { ownerPath, type LinkDestination } from "./inventoryRows";

/** What `[[name]]` opens: `linkTargetIn` over the held inventory (the store's
 *  `WholeGraph::link_target`, carried as the entry's `link`; a name the
 *  inventory does not list answers as an absent page of the Rust-decided
 *  kind). O(1), no IPC. */
export function linkTarget(name: string): LinkDestination {
  return linkTargetIn(nameAnswer(pageIdentityKey(name)), name, () => journalPresentationRow(name));
}

/** Before its body read, where a pathless page route goes, from the held inventory: the row of the route's own name
 *  in its kind, else the row its written name hits (an alias, a file, or the day a date spelling shows). An alias
 *  opens its owner; a file row whose day differs from the written date's (Rust's key) is another day's file and gives
 *  no path. `undefined` before the first publication. O(1). */
export function routeDestination(name: string, kind: PageKind): { name: string; kind: PageKind; path?: string } | undefined {
  const typed = namespaceRow(name, kind);
  const row = typed ?? namespaceRow(name);
  if (!row) return undefined;
  const to = row.link ?? { name: row.name, kind: row.is_journal ? "journal" : "page" };
  // As Rust's named read: a journal-kind name that is no date reaches only a journal.
  if (!typed && kind === "journal" && to.kind !== "journal" && !journalParts(name)) return undefined;
  const day = row.target.kind === "existing" && row.day != null ? journalParts(name) : null;
  const path = day && day.key !== row.day ? undefined : ownerPath(row.target);
  return { name: to.name, kind: to.kind, ...(path ? { path } : {}) };
}

function journalPresentationRow(name: string): PageInventoryEntry | undefined {
  if (!/\d/.test(name)) return undefined;
  const day = parseJournalTitle(name);
  if (!day) return undefined;
  const key = pageIdentityKey(journalTitle(day));
  return nameAnswer(key)?.journals.get(key);
}

/** The inventory's typed namespace identity of `name`; with `kind`, only that
 *  kind's row, `null` when it is absent or alias-only. */
export function namespaceTarget(name: string, kind?: PageKind): LinkDestination | null {
  const entry = namespaceRow(name, kind);
  if (kind && (!entry || entry.namespace_excluded)) return null;
  return { name: entry?.name ?? name, kind: entry?.is_journal ? "journal" : "page" };
}

/** The row `namespaceTarget` reads for `name` (with `kind`, that kind's row):
 *  the namespace tree reads the store's `parent` candidate and `namespace_day`
 *  from it and derives nothing from the name. O(1). */
export function namespaceRow(name: string, kind?: PageKind): PageInventoryEntry | undefined {
  if (!inventoryAvailable()) return undefined;
  const key = pageIdentityKey(name);
  const answer = nameAnswer(key);
  return kind ? (kind === "journal" ? answer?.journals : answer?.pages)?.get(key)
    : answer?.pages.get(key) ?? answer?.journals.get(key) ?? journalPresentationRow(name);
}

/** Typed entity navigation preserves an absent day's safe opening spelling. */
export function entityOpening(name: string, kind: PageKind): LinkDestination {
  const answer = nameAnswer(pageIdentityKey(name));
  const entry = (kind === "journal" ? answer?.journals : answer?.pages)?.get(pageIdentityKey(name));
  return kind === "journal" && entry?.target.kind === "absent" && entry.link
    ? entry.link : { name, kind };
}

/** The written spelling addresses the page read. The inventory supplies the link's kind. */
export function writtenLinkTarget(name: string): { name: string; pageKind: PageKind } {
  return { name, pageKind: linkTargetIn(nameAnswer(pageIdentityKey(name)), name).kind };
}

/** A named external open may arrive before the first graph publication. */
export async function writtenExternalPageTarget(name: string): Promise<ReturnType<typeof writtenLinkTarget>> {
  if (!inventoryAvailable()) await refreshPageIndex();
  return writtenLinkTarget(name);
}

/** The page name navigation opens for `name`: the file's own name for
 *  `existing`, the alias's owner (the store's `link`) for `alias`, else `name`
 *  unchanged. */
export function navigationName(name: string): string {
  if (!inventoryAvailable()) return name;
  const key = pageIdentityKey(name);
  const answer = nameAnswer(key);
  const entry = answer?.pages.get(key) ?? answer?.journals.get(key);
  if (!entry) return linkTarget(name).name;
  const target = entry?.target;
  if (!target || target.kind === "absent") return name;
  if (target.kind === "alias" && entry?.link) return entry.link.name;
  const id = ownerPath(target);
  return (id === undefined ? undefined : pageNameForPath(id)) ?? name;
}

/** Physical owner's display name, using the inventory's existing identity map. */
export function pageNameForPath(path: string): string | undefined {
  inventoryReset();
  namesChanged.read(`path:${path}`);
  return untrack(held)?.nameById.get(path);
}

/** Every physical page and journal file (`undefined` until the first load). */
export function allPages(): PageEntry[] | undefined {
  return views.allPages();
}

/** The reference-only pages All pages lists, path `""` (they have no file). */
export function referenceOnlyPages(): PageEntry[] {
  return views.referenceOnlyPages();
}

/** Physical, alias and reference-only page names (`[]` until loaded). */
export function allPageNames(): string[] {
  return views.allPageNames();
}

/** Whether `name` is a namespace name, as the store answers it (Logseq's
 *  `namespace-page?`, `refs::is_namespace_name`; model round 10, S15): it
 *  contains `/` and its inventory entry carries no `not_namespace`. A name the
 *  inventory does not list (none loaded yet) counts by its `/` alone. `key` is
 *  `pageIdentityKey(name)` when the caller already has it. O(1). */
export function isNamespaceName(name: string, key?: string): boolean {
  if (!name.includes("/")) return false;
  if (!inventoryAvailable()) return true;
  const current = nameAnswer(key ?? pageIdentityKey(name));
  if (!current) return true;
  const k = key ?? pageIdentityKey(name);
  return !(current.pages.get(k) ?? current.journals.get(k))?.not_namespace;
}

/** The store's page-universe answer for namespace views. Alias completion
 *  and navigation continue to read the full inventory. O(1). */
export function isNamespacePage(name: string, key?: string): boolean {
  const current = nameAnswer(key ?? pageIdentityKey(name));
  const k = key ?? pageIdentityKey(name);
  return !(current?.pages.get(k) ?? current?.journals.get(k))?.namespace_excluded;
}

const keysOfNames = new WeakMap<readonly string[], readonly string[]>();

/** The page keys (`pageIdentityKey`) of an `allPageNames()` result, index for
 *  index, already computed by its dedup; undefined for any other array. Lets a
 *  view that nests names (the namespace tree) skip a second key call per name. */
export function allPageNameKeys(names: readonly string[]): readonly string[] | undefined {
  return keysOfNames.get(names);
}
