import { createSignal } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { backend } from "./interface";
import { dbg } from "./debug";
import { errorFamily, type ErrorFamily } from "./errorFamily";
import { graphOwner } from "./owned";
import { clearOnBindingInvalidated } from "./binding";
import { isQuickCaptureWindow } from "./windowRole";
import { reportUiFailure } from "./uiFailure";
import { mime_from_path } from "./interface/wasm/lsdoc_wasm";
import { isStaticIconImage } from "./staticImage";

// Cache of graph-asset blob URLs keyed by path relative to `assets/`. Without it
// every <img> mount (re-render, scroll back into view, or a second reference to
// the same image) re-reads the file over IPC and mints a fresh blob URL, then
// revokes it on unmount — pure churn on image-heavy pages. The cache holds one
// blob URL per asset for the lifetime of the open graph; it MUST be cleared on a
// graph switch (the URLs point at the old graph's bytes, and a new graph could
// reuse a filename). Stores the in-flight promise so concurrent mounts of the
// same asset share one read. Bound both count and retained backing bytes: Blob
// URLs keep their Blob alive even after every image unmounts.
interface CacheEntry {
  key: string;
  icon?: boolean;
  /** The read limit this entry's IPC read was issued with. */
  maxBytes: number;
  staticIcon?: boolean;
  url?: string;
  failure?: ErrorFamily;
  promise: Promise<string>;
  bytes: number;
  leases: number;
  evicted: boolean;
  cleanupQueued?: boolean;
}
export interface BlobLease { url: string; release: () => void; failure?: ErrorFamily; staticIcon?: boolean }
const cache = new Map<string, CacheEntry>();
// Entries evicted from the retained LRU while still displayed remain keyed here
// (but do not count toward the idle cache cap), so a repeated reference shares
// the same live Blob instead of rereading/duplicating it.
const liveEntries = new Map<string, CacheEntry>();
const assetNamesByUrl = new Map<string, string>();
clearOnBindingInvalidated(() => assetNamesByUrl.clear());

/** Only URLs minted for this graph qualify for native file copy. */
export function assetNameForBlobUrl(url: string): string | undefined {
  return assetNamesByUrl.get(url);
}
const MAX_CACHE_ENTRIES = 128;
const MAX_CACHE_BYTES = 128 * 1024 * 1024;
const MAX_IMAGE_BYTES = 32 * 1024 * 1024;
const MAX_ICON_BYTES = 1024 * 1024;
const [iconVersion, setIconVersion] = createSignal(0);
export const iconAssetVersion = iconVersion;
let cacheBytes = 0;
const MAX_ACTIVE_READS = 2;
let activeReads = 0;
const readQueue: (() => void)[] = [];

function startQueuedReads() {
  while (activeReads < MAX_ACTIVE_READS && readQueue.length) {
    activeReads++;
    readQueue.shift()!();
  }
}

function limitedRead<T>(task: () => Promise<T>): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    readQueue.push(() => {
      void task().then(resolve, reject).finally(() => {
        activeReads--;
        startQueuedReads();
      });
    });
    startQueuedReads();
  });
}

export function __assetCacheStatsForTests(): { entries: number; bytes: number } {
  return { entries: cache.size, bytes: cacheBytes };
}

function touch(key: string, entry: CacheEntry) {
  cache.delete(key);
  cache.set(key, entry);
}

/** A failed evicted read has no URL to revoke; failed revocation cannot alter
 * graph content and browser teardown reclaims the URL. Cost O(1). */
function ignoreEvictedAssetCleanupFailure(_error: unknown): void {}

function revokeEvictedUrl(promise: Promise<string>): void {
  void promise.then((url) => {
    assetNamesByUrl.delete(url);
    if (url) URL.revokeObjectURL(url);
  }).catch(ignoreEvictedAssetCleanupFailure);
}

function evictEntry(key: string, entry: CacheEntry, reusable = true) {
  if (cache.get(key) !== entry) return;
  cache.delete(key);
  cacheBytes = Math.max(0, cacheBytes - entry.bytes);
  entry.evicted = true;
  if (entry.leases > 0 && reusable) {
    liveEntries.set(key, entry);
  } else if (entry.leases === 0) {
    revokeEvictedUrl(entry.promise);
  }
}

function prune(protectedKey: string) {
  while (cache.size > MAX_CACHE_ENTRIES || cacheBytes > MAX_CACHE_BYTES) {
    // Pending entries contain no Blob bytes and represent active consumers. Do
    // not evict them merely because many images were requested at once; reads
    // are separately bounded by MAX_ACTIVE_READS.
    const oldest = [...cache.entries()].find(([key, entry]) => key !== protectedKey && entry.bytes > 0);
    if (!oldest) break;
    evictEntry(oldest[0], oldest[1]);
  }
}

/** How a failed read is presented. `graph` reads are the user's own assets: a
 * missing file is a normal state (the broken-image placeholder is its visible
 * form) but any other failure is reported. `device` reads are opt-in files
 * outside the graph whose refusal (setting off, moved file) is an expected state
 * that the placeholder already shows, so they are logged only. A window
 * granted no graph read (Quick Capture) does not ask: its graph assets answer
 * as unreadable (the "preview unavailable" placeholder), unreported. */
type ReadKind = "graph" | "device";

function cachedBlob(key: string, read: () => Promise<Uint8Array>, typePath: string, kind: ReadKind, maxBytes = MAX_IMAGE_BYTES): CacheEntry {
  if (kind === "graph" && isQuickCaptureWindow()) return { key, promise: Promise.resolve(""), bytes: 0, leases: 0, evicted: false, maxBytes, failure: "unknown" };
  const hit = cache.get(key);
  if (hit) {
    touch(key, hit);
    return hit;
  }
  const live = liveEntries.get(key);
  if (live) return live;
  const entry: CacheEntry = { key, promise: Promise.resolve(""), bytes: 0, leases: 0, evicted: false, maxBytes };
  const owner = graphOwner();
  // Publish identity before starting the limiter: its first two tasks begin
  // synchronously, and must see themselves in the cache.
  cache.set(key, entry);
  prune(key);
  entry.promise = limitedRead(async () => {
    try {
      // It may have been evicted while waiting behind earlier image reads. Do
      // not start an IPC allocation for a URL nobody is waiting to cache.
      if (cache.get(key) !== entry) return "";
      const bytes = await read();
      entry.staticIcon = isStaticIconImage(bytes);
      if (bytes.byteLength > maxBytes) {
        entry.failure = "asset-too-large";
        // Leave the cache like a thrown refusal does, so a caller with a larger
        // allowance reads afresh instead of inheriting this refusal.
        if (cache.get(key) === entry) cache.delete(key);
        return "";
      }
      if (!bytes.length) {
        entry.failure = "unknown";
        return "";
      }
      const url = URL.createObjectURL(new Blob([bytes as unknown as BlobPart], { type: mime_from_path(typePath) }));
      entry.url = url;
      if (kind === "graph" && owner()) assetNamesByUrl.set(url, key);
      if (cache.get(key) === entry) {
        entry.bytes = bytes.byteLength;
        cacheBytes += entry.bytes;
        prune(key);
      }
      return url;
    } catch (error) {
      entry.failure = errorFamily(error);
      if (cache.get(key) === entry) cache.delete(key);
      if (kind === "graph" && errorFamily(error) !== "not-found" && !(maxBytes === MAX_ICON_BYTES && errorFamily(error) === "asset-too-large") && owner()) reportUiFailure("asset-read", error);
      else dbg(`asset read failed (${kind}) ${key}: ${String(error)}`);
      return "";
    }
  });
  return entry;
}

function retain(entry: CacheEntry): () => void {
  entry.leases++;
  let released = false;
  const release = () => {
    if (released) return;
    released = true;
    entry.leases = Math.max(0, entry.leases - 1);
    if (entry.evicted && entry.leases === 0 && !entry.cleanupQueued) {
      // Solid can dispose the last instance immediately before remounting it
      // in another window. Keep the live lookup through that synchronous turn;
      // a new lease cancels cleanup without retaining idle blobs beyond it.
      entry.cleanupQueued = true;
      queueMicrotask(() => {
        entry.cleanupQueued = false;
        if (entry.leases !== 0) return;
        if (liveEntries.get(entry.key) === entry) liveEntries.delete(entry.key);
        revokeEvictedUrl(entry.promise);
      });
    }
  };
  return release;
}

async function acquire(entry: CacheEntry): Promise<BlobLease> {
  const release = retain(entry);
  const url = await entry.promise;
  if (!url) release();
  return { url, release, staticIcon: entry.staticIcon, ...(entry.failure ? { failure: entry.failure } : {}) };
}

/** Lease an already loaded graph asset synchronously, before a remounted
 * editor can measure/focus on a placeholder layout. O(1), no read or new URL.
 * Acquiring a lease (rather than peeking) also protects live evicted entries. */
export function acquireCachedAssetBlob(rel: string): BlobLease | undefined {
  const entry = cache.get(rel) ?? liveEntries.get(rel);
  if (!entry?.url) return;
  if (cache.get(rel) === entry) touch(rel, entry);
  return { url: entry.url, release: retain(entry), staticIcon: entry.staticIcon };
}

/** A blob URL for the asset at `rel` (relative to `assets/`), reading it over IPC
 *  at most once per open graph. Resolves to "" if the asset is missing/unreadable. */
export async function acquireAssetBlob(rel: string): Promise<BlobLease> {
  const read = () => cachedBlob(rel, () => backend().readAsset(rel, MAX_IMAGE_BYTES), rel, "graph");
  const entry = read();
  const lease = await acquire(entry);
  // A pending icon read (1 MiB limit) may have been joined; its refusal must
  // not cost a block image its own larger allowance. The failed entry has left
  // the cache, so this issues a fresh full-limit read.
  if (lease.failure === "asset-too-large" && entry.maxBytes < MAX_IMAGE_BYTES) return acquire(read());
  return lease;
}

/** Icons share the exact same entry/Blob as block images. Enforce the smaller
 * budget both at IPC (before allocation) and on pre-existing/pending entries. */
export async function acquireIconAssetBlob(rel: string): Promise<BlobLease> {
  const entry = cachedBlob(rel, () => backend().readAsset(rel, MAX_ICON_BYTES), rel, "graph", MAX_ICON_BYTES);
  entry.icon = true;
  const lease = await acquire(entry);
  if (entry.bytes > MAX_ICON_BYTES) {
    lease.release();
    return { url: "", release: () => {}, failure: "asset-too-large" };
  }
  return lease;
}

/** Asset identities can have symlink/case aliases. There are few icon images:
 * invalidate all of them on any assets event, then share their next reads. */
export function refreshIconAssets(): void {
  for (const [key, entry] of [...cache, ...liveEntries]) {
    if (entry.icon) invalidateAsset(key);
  }
  setIconVersion(version => version + 1);
}

/** A blob URL for an image at an ABSOLUTE local `path` outside the graph, read over
 *  the gated `read_local_image` IPC (raw-HTML `<img>` the user opted into). Cached
 *  under a `local:` key so repeat references share one read; resolves to "" if the
 *  opt-in is off or the file is missing/unreadable/too big. */
export function acquireLocalImageBlob(path: string): Promise<BlobLease> {
  const key = `local:${path}`;
  return acquire(cachedBlob(key, () => backend().readLocalImage(path), path, "device"));
}

/** Pre-populate the cache for `rel` from in-memory bytes (e.g. a just-pasted
 *  image) so it renders instantly, before the disk write completes — and so the
 *  inline loader never races readAsset against a not-yet-written file (which would
 *  cache an empty result). Revokes any prior URL for this rel. */
export function seedAssetBlob(rel: string, bytes: Uint8Array): string {
  const prior = cache.get(rel);
  if (prior) evictEntry(rel, prior, false);
  const livePrior = liveEntries.get(rel);
  if (livePrior) {
    liveEntries.delete(rel);
    livePrior.evicted = true;
    if (livePrior.leases === 0) {
      revokeEvictedUrl(livePrior.promise);
    }
  }
  const url = URL.createObjectURL(new Blob([bytes as unknown as BlobPart], { type: mime_from_path(rel) }));
  assetNamesByUrl.set(url, rel);
  if (bytes.byteLength > MAX_CACHE_BYTES) {
    // The caller already owns these bytes (paste/capture), so this is not a read
    // amplification path. Avoid graph-lifetime retention; revoke after the
    // mounted image has had ample time to consume the URL.
    setTimeout(() => { assetNamesByUrl.delete(url); URL.revokeObjectURL(url); }, 60_000);
    return url;
  }
  const entry: CacheEntry = {
    key: rel,
    maxBytes: MAX_IMAGE_BYTES,
    staticIcon: isStaticIconImage(bytes),
    url,
    promise: Promise.resolve(url),
    bytes: bytes.byteLength,
    leases: 0,
    evicted: false,
  };
  cache.set(rel, entry);
  cacheBytes += entry.bytes;
  prune(rel);
  return url;
}

/** Revoke every cached blob URL and empty the cache. Call on graph switch so the
 *  next graph's images aren't served stale blobs from the previous one. */
export function clearAssetBlobCache(): void {
  assetNamesByUrl.clear();
  for (const [key, entry] of [...cache.entries()]) evictEntry(key, entry, false);
  for (const entry of liveEntries.values()) entry.evicted = true;
  liveEntries.clear();
  cacheBytes = 0;
  setVersions(reconcile({}));
}

// Per-asset version counters (GH #38). An <img> served from a blob URL caches the
// bytes at creation, so after an EXTERNAL app overwrites the file we must both
// drop the cached blob AND change the reactive key a bound resource depends on —
// invalidating the cache alone won't re-run a resource keyed on an unchanged URL.
const [versions, setVersions] = createStore<Record<string, number>>({});

/** Reactive version for `rel` — fold into a resource's source key so a bump re-runs it. */
export function assetVersion(rel: string): number {
  return versions[rel] ?? 0;
}

/** Drop the cached blob for a single `rel` (revoke + delete), so the next read hits disk. */
export function invalidateAsset(rel: string): void {
  const prior = cache.get(rel);
  if (prior) evictEntry(rel, prior, false);
  const live = liveEntries.get(rel);
  if (live) {
    liveEntries.delete(rel);
    live.evicted = true;
    if (live.leases === 0) {
      revokeEvictedUrl(live.promise);
    }
  }
}

/** Invalidate `rel` AND bump its reactive version, forcing bound <img>s to re-read
 *  from disk. Use after an external editor overwrote the asset. */
export function refreshAsset(rel: string): void {
  invalidateAsset(rel);
  refreshIconAssets();
  setVersions(rel, (versions[rel] ?? 0) + 1);
}
