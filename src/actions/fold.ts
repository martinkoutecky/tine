import { batch, createMemo, createRoot, createSignal, getOwner, onCleanup } from "solid-js";
import { createStore } from "solid-js/store";
import { clearOnBindingInvalidated } from "../binding";
import { graphEpoch } from "../graphSession";
import { blockPageReadOnly, formatForBlock, graphRewriteFrozen, node, setEmbedRootFold, storedFold, withUndoUnit, writeFoldBatch } from "../document";
import { blockFoldState } from "../text/parse";

declare const viewBrand: unique symbol;
declare const copyBrand: unique symbol;
export type FoldView = { readonly [viewBrand]: true };
export type FoldCopy = { readonly id: string; readonly [copyBrand]: true };
type CopyReader = ((id: string, page?: string) => FoldCopy) & {
  readOnly(id: string, page?: string): boolean;
};

type ResView = { kind: "result"; id: number; defaultFold: (id: string, stored: boolean) => boolean; readOnlyFold?: (id: string) => boolean | undefined; written: Set<string> };
type ViewImpl = { kind: "file" } | { kind: "embed"; hostId: string; rootId: string } | ResView;
type CopyImpl =
  | { id: string; home: "ro"; key: string; hostId?: string; view?: ResView }
  | { id: string; home: "host"; hostId: string; page: string }
  | { id: string; home: "result"; view: ResView; key: string }
  | { id: string; home: "file"; page: string };

const [session, setSession] = createStore<Record<string, boolean>>({});
const [roEpoch, setRoEpoch] = createSignal(-1);
const sessionKeys = new Set<string>();
let lastEpoch = -1, nextViewId = 0;
clearOnBindingInvalidated(() => {
  if (sessionKeys.size) batch(() => { for (const k of sessionKeys) setSession(k, undefined as unknown as boolean); });
  sessionKeys.clear(); lastEpoch = -1; setRoEpoch(-1);
});

const readSession = (key: string): boolean | undefined => session[`${graphEpoch()}\0${key}`];
function writeSession(key: string, value: boolean | undefined): void {
  const ep = graphEpoch();
  if (ep !== lastEpoch) { for (const k of sessionKeys) setSession(k, undefined as unknown as boolean); sessionKeys.clear(); lastEpoch = ep; }
  const k = `${ep}\0${key}`;
  if (value === undefined) { if (sessionKeys.delete(k)) setSession(k, undefined as unknown as boolean); }
  else { sessionKeys.add(k); setSession(k, value); if (key.startsWith("ro\0")) setRoEpoch(ep); }
}

/** A whole-block embed root's fold: its host's `collapsed::` override, else the source's fold (GH #360). */
export function embedRootFold(hostId: string, sourceFold: boolean): boolean {
  const host = node(hostId);
  if (!host) return sourceFold;
  const fold = blockFoldState(host.raw, formatForBlock(hostId));
  return fold === "collapsed" || (fold !== "expanded" && sourceFold);
}

export const fileView = { kind: "file" } as unknown as FoldView;
export const embedView = (hostId: string, rootId: string) => ({ kind: "embed", hostId, rootId }) as unknown as FoldView;
/** `readOnlyFold`: a fold this view has for a row of a read-only page that has none of its own in the session. */
export const resultView = (o: { defaultFold(id: string, stored: boolean): boolean; readOnlyFold?(id: string): boolean | undefined; dispose?: () => void }) =>
  ({ kind: "result", id: ++nextViewId, defaultFold: o.defaultFold, readOnlyFold: o.readOnlyFold, written: new Set<string>() }) as unknown as FoldView;

export function clearResultFolds(view: FoldView, keep?: (id: string) => boolean): void {
  const v = view as unknown as ViewImpl;
  if (v.kind !== "result" || !v.written.size) return;
  batch(() => { for (const id of [...v.written]) if (!keep?.(id)) { v.written.delete(id); writeSession(`v${v.id}\0${id}`, undefined); } });
}

/** The rows of a result view whose fold the user chose, with that fold. */
export function resultFolds(view: FoldView): Map<string, boolean> {
  const v = view as unknown as ResView;
  return new Map([...v.written].map(id => [id, readSession(`v${v.id}\0${id}`)!]));
}

/** Give a row of a result view the fold chosen for it in an earlier view of the same list. */
export function restoreResultFold(view: FoldView, id: string, value: boolean): void {
  const v = view as unknown as ResView;
  v.written.add(id); writeSession(`v${v.id}\0${id}`, value);
}

function makeCopy(v: ViewImpl, id: string, page: string, ro: (id: string, page: string) => boolean): FoldCopy {
  if (ro(id, page)) return { id, home: "ro", key: `ro\0${page}\0${id}`, view: v.kind === "result" ? v : undefined } as unknown as FoldCopy;
  if (v.kind === "embed" && id === v.rootId) {
    const hp = node(v.hostId)?.page ?? "";
    return (ro(v.hostId, hp) ? { id, home: "ro", key: `ro\0${hp}\0${v.hostId}`, hostId: v.hostId } : { id, home: "host", hostId: v.hostId, page: hp }) as unknown as FoldCopy;
  }
  return (v.kind === "result" ? { id, home: "result", view: v, key: `v${v.id}\0${id}` } : { id, home: "file", page }) as unknown as FoldCopy;
}

const rowReadOnly = (id: string) => graphRewriteFrozen() || blockPageReadOnly(id);
export const copyIn = (view: FoldView | null, id: string): FoldCopy => makeCopy((view ?? fileView) as unknown as ViewImpl, id, node(id)?.page ?? "", rowReadOnly);
export function copiesIn(view: FoldView | null): CopyReader {
  const v = (view ?? fileView) as unknown as ViewImpl, owner = getOwner(), roByPage = new Map<string, { read: () => boolean | undefined; dispose?: () => void }>();
  if (owner) onCleanup(() => { for (const e of roByPage.values()) e.dispose?.(); roByPage.clear(); });
  const pageRo = (id: string, page: string) => {
    if (!page) return rowReadOnly(id);
    const e = roByPage.get(page), cached = e?.read();
    if (cached !== undefined) return cached;
    e?.dispose?.();
    if (!owner) { const r = blockPageReadOnly(id); roByPage.set(page, { read: () => r }); return r; }
    if (node(id)?.page !== page) return rowReadOnly(id);
    let dispose!: () => void;
    const read = createRoot((d) => { dispose = d; return createMemo(() => node(id)?.page === page ? rowReadOnly(id) : undefined); });
    roByPage.set(page, { read, dispose });
    return read()!;
  };
  const copyOf = ((id: string, page = node(id)?.page ?? "") => makeCopy(v, id, page, pageRo)) as CopyReader;
  copyOf.readOnly = (id: string, page = node(id)?.page ?? "") => pageRo(id, page);
  return copyOf;
}

export function folded(copy: FoldCopy, stored?: boolean): boolean {
  const c = copy as unknown as CopyImpl;
  if (c.home === "ro") return (roEpoch() === graphEpoch() ? readSession(c.key) : undefined)
    ?? c.view?.readOnlyFold?.(c.id) ?? (c.hostId ? embedRootFold(c.hostId, stored ?? storedFold(c.id)) : stored ?? storedFold(c.id));
  if (c.home === "host") return embedRootFold(c.hostId, stored ?? storedFold(c.id));
  return c.home === "result" ? readSession(c.key) ?? c.view.defaultFold(c.id, stored ?? storedFold(c.id)) : stored ?? storedFold(c.id);
}

export function setFolds(copies: readonly FoldCopy[], value: boolean, tag: string): boolean;
export function setFolds(changes: readonly (readonly [FoldCopy, boolean])[], tag: string): boolean;
export function setFolds(
  input: readonly FoldCopy[] | readonly (readonly [FoldCopy, boolean])[],
  valueOrTag: boolean | string,
  maybeTag?: string,
): boolean {
  if (graphRewriteFrozen()) return false;
  const uniform = typeof valueOrTag === "boolean", tag = uniform ? maybeTag! : valueOrTag;
  const fileOpen: string[] = [], fileClose: string[] = [], hosts: { hostId: string; page: string; value: boolean }[] = [];
  const sessions: { copy: Extract<CopyImpl, { home: "ro" | "result" }>; value: boolean }[] = [], seen = new Set<string>();
  for (const entry of input) {
    const raw = uniform ? (entry as FoldCopy) : (entry as readonly [FoldCopy, boolean])[0];
    const value = uniform ? valueOrTag : (entry as readonly [FoldCopy, boolean])[1];
    const c = raw as unknown as CopyImpl;
    const dedup = c.home === "host" ? `h:${c.hostId}` : c.home === "file" ? `f:${c.id}` : `s:${c.key}`;
    if (seen.has(dedup) || folded(raw) === value) continue;
    seen.add(dedup);
    if (c.home === "file") (value ? fileClose : fileOpen).push(c.id);
    else if (c.home === "host") hosts.push({ hostId: c.hostId, page: c.page, value });
    else sessions.push({ copy: c, value });
  }
  if (!fileOpen.length && !fileClose.length && !hosts.length && !sessions.length) return false;
  const pages = [...new Set([...fileOpen, ...fileClose].map(id => node(id)?.page).filter((p): p is string => !!p).concat(hosts.map(h => h.page).filter(Boolean)))];
  const writeSessions = () => batch(() => { for (const { copy: s, value } of sessions) { if (s.home === "result") s.view.written.add(s.id); writeSession(s.key, value); } });
  if (!pages.length) { writeSessions(); return true; }
  if (!hosts.length && !sessions.length && (!fileOpen.length || !fileClose.length)) {
    return writeFoldBatch(fileOpen.length ? fileOpen : fileClose, !fileOpen.length, tag);
  }
  if (hosts.length === 1 && !fileOpen.length && !fileClose.length && !sessions.length) { setEmbedRootFold(hosts[0].hostId, hosts[0].value); return true; }
  return withUndoUnit(tag, pages, () => {
    if (fileOpen.length) writeFoldBatch(fileOpen, false, tag);
    if (fileClose.length) writeFoldBatch(fileClose, true, tag);
    for (const h of hosts) setEmbedRootFold(h.hostId, h.value);
    if (sessions.length) writeSessions();
    return true;
  }) === true;
}
