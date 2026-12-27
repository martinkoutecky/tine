import { type Format, type PageKind } from "../../types";
import { bindPageClaims, doc, formatForBlock, loadedPage, setDoc } from "../model";
import { exactAuthoredId, exactClaims, sameBlockId } from "../../names";
import { captureBinding, bindingCurrent, clearOnBindingInvalidated } from "../../binding";
import { bindingOwner } from "../../owned";
import { admitRead } from "../readAdmission";
import { blockWritable } from "./properties";
import { isConflicted, markDirty, settleWithWitness } from "../host/wiring";
import { backend } from "../../interface";
import { ensurePageLoaded } from "../workingSet";
import { pageInstanceGeneration } from "../instance";
import { editBlock, type BlockIdentityFacts } from "../../text/parse";

export { existingBlockId } from "../../blockIdentity";
import { existingBlockId, isBlockRefUuid } from "../../blockIdentity";

/** The identity other blocks and persisted UI state must use for a loaded node.
 * A freshly-created node keeps its transient `b…` store key for the whole live
 * session even after Copy block ref writes a UUID property into `raw`; external
 * references must follow that property while render/edit paths keep the key. */
export function blockExternalId(id: string, facts?: BlockIdentityFacts): string | null {
  const node = doc.byId[id];
  if (!node) return null;
  return authoredBlockId(id, facts) ?? node.id;
}

/** The `id::` the loaded node's text carries, or null: a block with none has only
 * the runtime key, which changes at the next load and is no durable address.
 * No I/O; O(block bytes) when the parser facts are not already cached. */
export function authoredBlockId(id: string, facts?: BlockIdentityFacts): string | null {
  const node = doc.byId[id];
  return node ? existingBlockId(node.raw, formatForBlock(id), facts) : null;
}

/** What finds a block again after its page was loaded anew or Tine was started again: its `id::` wherever it
 * is, or for a block without one its text on that page. */
export type BlockAddress = { page: string; kind: PageKind } & ({ id: string } | { raw: string });

/** The loaded block `id`, held. A key alone does not say which block it is, since a load can give it to another one:
 * the block is the key with the load that gave it (`givenAt`), which moves and Undo keep.
 * `here`: true while it is that block, whatever was typed in it and whatever page Tine moved it to; false once it
 * was deleted, until Undo brings it back; undefined when its page was loaded anew without it or is not loaded, so
 * that only its address can find it. Ask it again after each change (it is reactive): it follows the block from page to page.
 * `address`: what finds it later, as it is now. O(1); an address costs O(block bytes) when its facts are not cached. */
export function holdBlock(id: string): { readonly id: string; here(): boolean | undefined; address(): BlockAddress | null } {
  const given = doc.byId[id]?.givenAt;
  let page = doc.byId[id]?.page, held = page === undefined ? null : pageInstanceGeneration(page);
  return {
    id,
    here() {
      const node = doc.byId[id];
      if (node && node.givenAt === given) { page = node.page; held = pageInstanceGeneration(page); return true; }
      return page !== undefined && held !== null && pageInstanceGeneration(page) === held ? false : undefined;
    },
    address() {
      const node = doc.byId[id], page = node && loadedPage(node.page);
      if (!page) return null;
      const authored = authoredBlockId(id);
      return { page: page.name, kind: page.kind, ...(authored === null ? { raw: node.raw } : { id: authored }) };
    },
  };
}

export interface LoadedBlockRef {
  uuid: string;
  page: string;
  pageKind: PageKind;
  path?: string;
  /** Sibling-index path from the page's top level to an ID-less block. Written
   * only into a saved session (see {@link blockPositionRef}) and consumed once,
   * on the first resolution after a restart ({@link settleBlockRef}); `uuid`
   * is then a stale locator that must not be trusted. */
  blockPos?: readonly number[];
}

/** The block at `pos` (sibling indices from the page's top level), or null. */
function blockAtPosition(roots: readonly string[], pos: readonly number[]): string | null {
  let siblings = roots;
  let id: string | null = null;
  for (const index of pos) {
    id = siblings[index] ?? null;
    if (id === null) return null;
    siblings = doc.byId[id]?.children ?? [];
  }
  return id;
}

/** The sibling-index path of `target` under `roots`, or null. O(page blocks). */
function positionOf(roots: readonly string[], target: string): number[] | null {
  const walk = (ids: readonly string[], prefix: number[]): number[] | null => {
    for (let i = 0; i < ids.length; i++) {
      if (ids[i] === target) return [...prefix, i];
      const found = walk(doc.byId[ids[i]]?.children ?? [], [...prefix, i]);
      if (found) return found;
    }
    return null;
  };
  return walk(roots, []);
}

/** Resolve a durable external UUID back to the current live store key. The page
 * descriptor is part of the identity. A unique authored `id` claimant wins; two
 * authored claimants are ambiguous and resolve to null. A runtime store key is
 * only a fallback locator for a block with no authored id, so a runtime key never
 * acts as a second identity (GH #373). `navigation` is for a route or sidebar
 * item that opened an ID-less block by its runtime key and must keep showing it
 * after a reference to it stamps an `id::` in the same session: there the key
 * stays a locator for a block on the ref's page even once it has an id.
 * `locator` is for a caller that read `ref.uuid` as a runtime key and nothing
 * else: only the live node under that key, on the ref's page, matches. */
export function resolveBlockRef(ref: LoadedBlockRef, opts: { navigation?: boolean; locator?: boolean } = {}): string | null {
  const owner = loadedPage(ref.page);
  if (
    !owner
    || owner.kind !== ref.pageKind
    || (ref.path !== undefined && owner.id !== ref.path)
  ) return null;

  if (opts.locator) {
    // The caller holds only a runtime key (a picker row for a block that had no
    // authored id): that key names the block it was read from, even when another
    // block's authored id happens to equal it (runtime keys are position-derived).
    const runtime = doc.byId[ref.uuid];
    return runtime && runtime.page === ref.page ? ref.uuid : null;
  }

  if (ref.blockPos) {
    // A restored, not-yet-settled ref: only the position names the block, and
    // only an ID-less block can have been saved by position.
    const id = blockAtPosition(owner.roots, ref.blockPos);
    const node = id ? doc.byId[id] : undefined;
    return id && node && node.page === ref.page && existingBlockId(node.raw, formatForBlock(id)) === null ? id : null;
  }

  const bound = bindPageClaims(ref.page, ref.pageKind, ref.path);
  if (!bound) return null;
  const claims = exactClaims(bound, exactAuthoredId(ref.uuid))();
  // A second authored claimant is ambiguous. Never guess, and never rewrite
  // either block merely because a route exposed the conflict.
  if (claims.kind === "one") return claims.block;
  if (claims.kind === "many") return null;

  const runtime = doc.byId[ref.uuid];
  if (!runtime || runtime.page !== ref.page) return null;
  return opts.navigation || existingBlockId(runtime.raw, formatForBlock(ref.uuid)) === null ? ref.uuid : null;
}

/** `raw` with a durable `id` property added in the page's on-disk format.
 *  Markdown appends an `id:: <uuid>` trailer. ORG inserts/extends a
 *  `:PROPERTIES:`/`:id:`/`:END:` drawer at OG's canonical position — right after
 *  the title line and any SCHEDULED/DEADLINE planning lines (mirroring OG's
 *  `insert-property`, util/property.cljs). Writing markdown `id::` into an org
 *  file would BOTH render as visible body text and not be read back as the
 *  block's id (GH #25) — org MUST use the drawer. The caller guarantees the
 *  block has no id yet (see {@link existingBlockId}). */
export function rawWithBlockId(raw: string, uuid: string, format: Format): string {
  return editBlock(raw, format, { kind: "property", key: "id", value: uuid });
}

/** `raw` with an org drawer property set/updated/removed. Operates ONLY on the
 *  first `:PROPERTIES:` drawer in the canonical head region (title, planning,
 *  drawer, body — the same placement rawWithBlockId uses); body text and code
 *  blocks are never scanned. Removing the last property removes the drawer. */
export function orgRawWithProperty(raw: string, key: string, value: string | null): string {
  return editBlock(raw, "org", { kind: "property", key, value });
}

/** Ensure a block has a persistent id (assigned lazily, like OG) AND that it's
 *  durably on disk, returning the uuid — or null if it couldn't be saved
 *  (conflict/error). Used to make `((uuid))` references: the caller must not put
 *  a ref on the clipboard until the id is actually written, or quitting /
 *  resolving a conflict with "use disk version" would leave the ref dangling. */
export async function ensureBlockId(id: string): Promise<string | null> {
  const binding = captureBinding();
  const node = doc.byId[id];
  if (!node || !blockWritable(id)) return null;
  const fmt = formatForBlock(id);
  // Any existing id is the block's durable id — match its value (not just a UUID
  // shape), case-INSENSITIVELY (Rust's property("id") is case-insensitive, so an
  // `ID::` / `:ID:` from another editor counts), so we never write a SECOND id
  // that Rust then ignores → dangling copied ref.
  const existing = existingBlockId(node.raw, fmt);
  const uuid = existing ?? crypto.randomUUID();
  if (!existing) {
    setDoc("byId", id, "raw", rawWithBlockId(node.raw, uuid, fmt));
    markDirty(node.page, "save-block");
  }
  // Even a pre-existing id may not be on disk yet (added in-memory, not flushed):
  // hand back the uuid only once the page's published bytes carry it (§8, Q2).
  const ok = await settleWithWitness(node.page, uuid);
  return ok && !isConflicted(node.page) && bindingCurrent(binding) ? uuid : null;
}

/** A live reference to a loaded block: its durable external UUID plus its exact
 * owner. The UUID can differ from the live store key until the page is reloaded. */
export function blockRef(id: string): LoadedBlockRef {
  const n = doc.byId[id];
  const owner = loadedPage(n.page);
  return {
    uuid: blockExternalId(id) ?? n.id,
    page: n.page,
    pageKind: owner?.kind ?? "page",
    ...(owner?.id ? { path: owner.id } : {}),
  };
}

/** Stamp exactly `committed`, flush, and return the stamped id once it is on
 * disk. A block that already carries a different id resolves null. */
async function stampBlockId(id: string, committed: string): Promise<string | null> {
  const binding = captureBinding();
  const node = doc.byId[id];
  if (!node || !blockWritable(id)) return null;
  const fmt = formatForBlock(id);
  const existing = existingBlockId(node.raw, fmt);
  if (existing && !sameBlockId(existing, committed)) return null;
  // GH #798: Tine's own `b<base36>-<n>` key is never an id:: in a file; a
  // reference to it cannot resolve in Logseq, nor in Tine after a restart.
  if (!existing && committed === id && !isBlockRefUuid(committed)) return null;
  const uuid = existing ?? committed;
  if (!existing) {
    setDoc("byId", id, "raw", rawWithBlockId(node.raw, uuid, fmt));
    markDirty(node.page, "save-block");
  }
  const ok = await settleWithWitness(node.page, uuid);
  return ok && !isConflicted(node.page) && bindingCurrent(binding) && doc.byId[id]?.page === node.page
    && existingBlockId(doc.byId[id].raw, fmt) === uuid ? uuid : null;
}

/** By key, how a session names a block whose page left memory while a tab was zoomed on it. */
const lastPlaces = new Map<string, Pick<LoadedBlockRef, "uuid" | "blockPos">>();
clearOnBindingInvalidated(() => lastPlaces.clear());
/** Page `ref.page` is about to leave memory: remember where `ref` stands. O(page blocks). */
export function keepPlace(ref: LoadedBlockRef): void {
  const { uuid, blockPos } = blockPositionRef(ref);
  if (uuid !== ref.uuid || blockPos) lastPlaces.set(ref.uuid, { uuid, blockPos });
  else lastPlaces.delete(ref.uuid); // the block went while the page was here
}

/** The ref a saved session should carry for `ref`: an ID-less block gains its
 * position path, because its runtime key is only a locator that a restart may
 * hand to a different block; an identified block is named by its `id::`, and an
 * unloaded or unresolvable target keeps its ref unchanged. Navigation never
 * writes an `id::` (OG writes one only when a reference is created); this is how
 * a zoomed route survives a restart without it. Cost: O(page blocks). */
export function blockPositionRef<T extends LoadedBlockRef>(ref: T): T {
  if (ref.blockPos) return ref;
  const id = resolveBlockRef(ref, { navigation: true });
  const node = id ? doc.byId[id] : undefined;
  const last = loadedPage(ref.page) ? undefined : lastPlaces.get(ref.uuid);
  if (!id || !node) return last ? { ...ref, ...last } : ref;
  const authored = existingBlockId(node.raw, formatForBlock(id));
  if (authored !== null) return authored === ref.uuid ? ref : { ...ref, uuid: authored };
  const owner = loadedPage(ref.page);
  const pos = owner ? positionOf(owner.roots, id) : null;
  return pos ? { ...ref, blockPos: pos } : ref;
}

/** A restored position ref once its block is found: the same ref carrying the
 * block's live identity instead of the position, so later edits that shift
 * siblings cannot move it. Null while the target is not (yet) resolvable. */
export function settleBlockRef(ref: LoadedBlockRef): LoadedBlockRef | null {
  if (!ref.blockPos) return ref;
  const id = resolveBlockRef(ref);
  if (!id) return null;
  const { blockPos: _pos, ...rest } = ref;
  return { ...rest, uuid: blockExternalId(id) ?? id };
}

/** Find the block that `externalId` names on `page` (exact `path` if given),
 * loading its page if needed; `uuid` is the caller's runtime locator and the
 * default `externalId`. Resolution goes through {@link resolveBlockRef}, so an
 * authored id wins and a runtime key is only a fallback for an ID-less block
 * (GH #373). Backend read errors reject; a missing, stale or unwritable
 * target resolves false. Without a callback, `externalId` is the ID an existing
 * reference already carries: it is stamped exactly, flushed, and true resolves
 * only when it reaches disk; a non-UUID runtime key is refused (GH #798).
 * With `insertReference`, the reference is not written yet: stamp the target's
 * ID, wait until its published bytes carry it (STEP3 §8, Q2), then call it with
 * that ID to edit the source and return its page name (null aborts). The ID is
 * the target's authored id when it has one, else `externalId` when the caller
 * read it as an authored id, else a fresh random UUID: when `externalId` is the
 * runtime locator `uuid` and the block has no id yet, that key is never
 * persisted (GH #373, GH #798; OG's block-on-chosen-handler writes the block's
 * random UUID). `intended` is the caller's editor intent, checked before
 * the stamp; `insertReference` checks it again and returns null once it expired
 * (Q-TS6), so an intent that expired during a lookup or a barrier stamps or
 * inserts nothing. A crash between the two leaves at most an unreferenced ID.
 * A failed barrier (conflict, save error) resolves false and leaves the source
 * unedited. Cost: one page lookup and one target save, possibly with other
 * pending edits on that page. */
export async function persistBlockRefTarget(
  uuid: string,
  page: string,
  kind: PageKind,
  path?: string,
  externalId: string = uuid,
  insertReference?: (stampedId: string) => string | null,
  intended: () => boolean = () => true,
): Promise<boolean> {
  const owner = bindingOwner();
  const ref: LoadedBlockRef = { uuid: externalId, page, pageKind: kind, ...(path ? { path } : {}) };
  // A pick whose only id is its runtime key names the block under that key.
  const locator = !!insertReference && externalId === uuid;
  if (!resolveBlockRef(ref, { locator })) {
    const result = await admitRead(owner, () => path
      ? backend().getPageByPath(path)
      : backend().getPage(page, kind), dto => [page, ...(dto ? [dto.name] : [])], dto => dto && ensurePageLoaded(dto, true));
    if (result.kind === "stale") return false;
    // A refused load leaves another file in the slot: nothing safe to stamp.
    if (result.value) return false;
  }
  // Re-check: a concurrent navigation may have loaded the page meanwhile, or the
  // cache may have been rebuilt (external change) and reassigned the block a new
  // uuid — in which case there's nothing safe to stamp.
  const id = resolveBlockRef(ref, { locator });
  if (!id || !owner() || !blockWritable(id)) return false;
  // Without a callback `externalId` is already committed as a reference, so it
  // is stamped exactly (a UUID-shaped runtime key included, GH #373).
  if (!insertReference) return sameBlockId(await stampBlockId(id, externalId), externalId);
  if (!intended()) return false;
  const target = doc.byId[id];
  const fmt = formatForBlock(id);
  const existing = existingBlockId(target.raw, fmt);
  const stableId = existing ?? (locator ? crypto.randomUUID() : externalId);
  if (!locator && !sameBlockId(stableId, externalId)) return false;
  if (!existing) {
    setDoc("byId", id, "raw", rawWithBlockId(target.raw, stableId, fmt));
    markDirty(target.page, "save-block");
  }
  // A reference may reach disk only after its target ID does (STEP3 §8, Q2):
  // the source is edited only once the target's published bytes carry the ID
  // and the live target still holds it. A failed barrier leaves the source as it was.
  if (!await settleWithWitness(target.page, stableId) || !owner() || doc.byId[id]?.page !== target.page
    || existingBlockId(doc.byId[id].raw, fmt) !== stableId) return false;
  return !!insertReference(stableId) && !!owner();
}
