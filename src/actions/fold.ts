import { batch, createMemo, createSignal, getOwner, runWithOwner } from "solid-js";
import { createStore } from "solid-js/store";
import { clearOnBindingInvalidated } from "../binding";
import { graphEpoch } from "../graphSession";
import { blockPageReadOnly, formatForBlock, graphRewriteFrozen, node, setEmbedRootFold, storedFold, withUndoUnit, writeFoldBatch } from "../document";
import { blockFoldState } from "../render/parse";

declare const viewBrand: unique symbol;
declare const copyBrand: unique symbol;
export type FoldView = { readonly [viewBrand]: true };
export type FoldCopy = { readonly id: string; readonly readOnly: boolean; readonly [copyBrand]: true };
type CopyReader = ((id: string, page?: string) => FoldCopy) & { folded(id: string, page?: string, stored?: boolean): boolean };

type ResView = { kind: "result"; id: number; defaultFold: (id: string, stored: boolean) => boolean; written: Set<string> };
type ViewImpl = { kind: "file" } | { kind: "embed"; hostId: string; rootId: string } | ResView;
type CopyImpl =
  | { id: string; readOnly: boolean; home: "ro"; key: string; hostId?: string }
  | { id: string; readOnly: false; home: "host"; hostId: string; page: string }
  | { id: string; readOnly: false; home: "result"; view: ResView; key: string }
  | { id: string; readOnly: false; home: "file"; page: string };

const [session, setSession] = createStore<Record<string, boolean>>({});
const [roEpoch, setRoEpoch] = createSignal(-1);
const sessionKeys = new Set<string>();
let lastEpoch = -1, nextViewId = 0;
clearOnBindingInvalidated(() => {
  if (sessionKeys.size) batch(() => { for (const k of sessionKeys) setSession(k, undefined as unknown as boolean); });
  sessionKeys.clear(); lastEpoch = -1; setRoEpoch(-1);
});

const readSession = (key: string): boolean | undefined => session[`${graphEpoch()}\0${key}`];
const readRo = (page: string, id: string): boolean | undefined => roEpoch() === graphEpoch() ? readSession(`ro\0${page}\0${id}`) : undefined;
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
export const resultView = (o: { defaultFold(id: string, stored: boolean): boolean; dispose?: () => void }) =>
  ({ kind: "result", id: ++nextViewId, defaultFold: o.defaultFold, written: new Set<string>() }) as unknown as FoldView;

export function clearResultFolds(view: FoldView, keep?: (id: string) => boolean): void {
  const v = view as unknown as ViewImpl;
  if (v.kind !== "result" || !v.written.size) return;
  batch(() => { for (const id of [...v.written]) if (!keep?.(id)) { v.written.delete(id); writeSession(`v${v.id}\0${id}`, undefined); } });
}

function makeCopy(v: ViewImpl, id: string, page: string, ro: (id: string, page: string) => boolean): FoldCopy {
  if (ro(id, page)) return { id, readOnly: true, home: "ro", key: `ro\0${page}\0${id}` } as unknown as FoldCopy;
  if (v.kind === "embed" && id === v.rootId) {
    const hp = node(v.hostId)?.page ?? "";
    return (ro(v.hostId, hp) ? { id, readOnly: false, home: "ro", key: `ro\0${hp}\0${v.hostId}`, hostId: v.hostId } : { id, readOnly: false, home: "host", hostId: v.hostId, page: hp }) as unknown as FoldCopy;
  }
  return (v.kind === "result" ? { id, readOnly: false, home: "result", view: v, key: `v${v.id}\0${id}` } : { id, readOnly: false, home: "file", page }) as unknown as FoldCopy;
}

export const copyIn = (view: FoldView | null, id: string): FoldCopy => makeCopy((view ?? fileView) as unknown as ViewImpl, id, node(id)?.page ?? "", blockPageReadOnly);
export function copiesIn(view: FoldView | null): CopyReader {
  const v = (view ?? fileView) as unknown as ViewImpl, owner = getOwner(), roByPage = new Map<string, { id: string; read: () => boolean }>();
  const pageRo = (id: string, page: string) => {
    if (!page) return blockPageReadOnly(id);
    let e = roByPage.get(page);
    if (!e || (owner && !node(e.id))) roByPage.set(page, e = { id, read: owner ? runWithOwner(owner, () => createMemo(() => blockPageReadOnly(id)))! : ((r: boolean) => () => r)(blockPageReadOnly(id)) });
    return e.read();
  };
  const copyOf = ((id: string, page = node(id)?.page ?? "") => makeCopy(v, id, page, pageRo)) as CopyReader;
  copyOf.folded = (id: string, page = node(id)?.page ?? "", stored?: boolean) => {
    if (pageRo(id, page)) return readRo(page, id) ?? stored ?? storedFold(id);
    if (v.kind === "embed" && id === v.rootId) {
      const hp = node(v.hostId)?.page ?? "";
      return (pageRo(v.hostId, hp) ? readRo(hp, v.hostId) : undefined) ?? embedRootFold(v.hostId, stored ?? storedFold(id));
    }
    return v.kind === "result" ? readSession(`v${v.id}\0${id}`) ?? v.defaultFold(id, stored ?? storedFold(id)) : stored ?? storedFold(id);
  };
  return copyOf;
}

export function folded(copy: FoldCopy): boolean {
  const c = copy as unknown as CopyImpl;
  if (c.home === "ro") return (roEpoch() === graphEpoch() ? readSession(c.key) : undefined) ?? (c.hostId ? embedRootFold(c.hostId, storedFold(c.id)) : storedFold(c.id));
  if (c.home === "host") return embedRootFold(c.hostId, storedFold(c.id));
  return c.home === "result" ? readSession(c.key) ?? c.view.defaultFold(c.id, storedFold(c.id)) : storedFold(c.id);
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
