import { batch, createMemo, createRoot, createSelector, createSignal, getOwner, onCleanup, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import { clearOnBindingInvalidated } from "../binding";
import { graphEpoch } from "../graphSession";
import { blockPageReadOnly, formatForBlock, graphRewriteFrozen, node, setEmbedRootFold, storedFold, withUndoUnit, writeFoldBatch } from "../document";
import { blockFoldState } from "../text/parse";
import { fileFold } from "../modeHooks";
import { registeredWindows } from "../windowRealm";

declare const viewBrand: unique symbol;
declare const copyBrand: unique symbol;
export type FoldView = { readonly [viewBrand]: true };
export type FoldCopy = { readonly id: string; readonly [copyBrand]: true };
type CopyReader = ((id: string, page?: string) => FoldCopy) & {
  readOnly(id: string, page?: string): boolean;
};

type ResView = { kind: "result"; id: number; defaultFold: (id: string, stored: boolean) => boolean; written: Set<string> };
type ViewImpl = { kind: "file" } | { kind: "embed"; hostId: string; rootId: string } | ResView;
type CopyImpl =
  | { id: string; home: "ro"; key: string; hostId?: string }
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

// What Find or Seen opened to show something: the copy reads open, its stored fold is untouched. Memory only.
// An opener is one session (one Find, one page's Seen): only it can end what it opened.
type Opener = object;
/** Holds what a session left open where the reader was, until it is folded by hand. */
const KEPT: Opener = {};
type Shown = { readonly id: string; readonly by: ReadonlySet<Opener> };
const [shown, setShown] = createSignal<ReadonlyMap<string, Shown>>(new Map());
// Per-key subscriptions: a change re-runs only the rows whose own answer changed.
const isShown = createRoot(() => createSelector<ReadonlyMap<string, Shown>, string>(shown, (key, map) => map.has(key)));
clearOnBindingInvalidated(() => setShown(new Map()));
/** Replace or drop (null) entries; false when nothing changed. */
function editShown(edit: (key: string, entry: Shown) => Shown | null): boolean {
  const next = new Map(untrack(shown));
  let changed = false;
  for (const [key, entry] of next) {
    const to = edit(key, entry);
    if (to === entry) continue;
    changed = true;
    if (to) next.set(key, to); else next.delete(key);
  }
  if (changed) setShown(next);
  return changed;
}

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
export const resultView = (o: { defaultFold(id: string, stored: boolean): boolean; dispose?: () => void }) =>
  ({ kind: "result", id: ++nextViewId, defaultFold: o.defaultFold, written: new Set<string>() }) as unknown as FoldView;

export function clearResultFolds(view: FoldView, keep?: (id: string) => boolean): void {
  const v = view as unknown as ViewImpl;
  if (v.kind !== "result") return;
  editShown((key, entry) => key.startsWith(`v${v.id}\0`) && !keep?.(entry.id) ? null : entry);
  if (!v.written.size) return;
  batch(() => { for (const id of [...v.written]) if (!keep?.(id)) { v.written.delete(id); writeSession(`v${v.id}\0${id}`, undefined); } });
}

function makeCopy(v: ViewImpl, id: string, page: string, ro: (id: string, page: string) => boolean): FoldCopy {
  if (ro(id, page)) return { id, home: "ro", key: `ro\0${page}\0${id}` } as unknown as FoldCopy;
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

const shownKey = (copy: FoldCopy): string => {
  const c = copy as unknown as CopyImpl;
  return c.home === "host" ? `h\0${c.hostId}` : c.home === "file" ? `f\0${c.id}` : c.key;
};

export function folded(copy: FoldCopy, stored?: boolean): boolean {
  return keptFold(copy, stored) && !isShown(shownKey(copy)); // an open row subscribes to nothing
}

/** The copy's fold leaving aside what Find or Seen opened: what it shows again once they end. */
export function keptFold(copy: FoldCopy, stored?: boolean): boolean {
  const c = copy as unknown as CopyImpl;
  if (c.home === "ro") return (roEpoch() === graphEpoch() ? readSession(c.key) : undefined) ?? (c.hostId ? embedRootFold(c.hostId, stored ?? storedFold(c.id)) : stored ?? storedFold(c.id));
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
  // A choice by hand ends the showing: the value below is compared with, and written over, the kept fold.
  const chosen = new Set(input.map((entry) => shownKey(uniform ? (entry as FoldCopy) : (entry as readonly [FoldCopy, boolean])[0])));
  const forgot = editShown((key, entry) => chosen.has(key) ? null : entry);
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
  if (!fileOpen.length && !fileClose.length && !hosts.length && !sessions.length) return forgot;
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

// The drawn rows that have a fold, so Find and Seen can open the one above what they show.
type Row = { readonly el: Element; readonly copy: () => FoldCopy };
const rows = new Map<string, Set<Row>>();

/** A row registers its own copy for its component's lifetime. O(1). */
export function bindFoldRow(id: string, el: Element, copy: () => FoldCopy): void {
  const row = { el, copy };
  let set = rows.get(id);
  if (!set) rows.set(id, set = new Set());
  set.add(row);
  onCleanup(() => { set.delete(row); if (!set.size && rows.get(id) === set) rows.delete(id); });
}

const drawnCopies = (id: string, within: readonly Element[]): FoldCopy[] =>
  [...(rows.get(id) ?? [])].filter((row) => within.some((part) => part.contains(row.el))).map((row) => row.copy());

/** Is a row of `id` drawn in `within` folded, leaving aside what Find or Seen opened? */
export const drawnKeptFolded = (id: string, within: readonly Element[]): boolean => drawnCopies(id, within).some((c) => keptFold(c));

const ancestorsOf = (id: string): string[] => {
  const out: string[] = [];
  for (let at = node(id)?.parent; at; at = node(at)?.parent) out.push(at);
  return out.reverse();
};

// Where the reader is besides the block a session stopped on: an open editor and what is selected.
const HELD = 'textarea.block-editor,[data-block-editor="cm6"],.block-main.selected,.sheet-cell-line.selected,.sheet-cell-selected,.sheet-cell-in-range';
const ROW = ".ls-block[data-block-id],.sheet-cell[data-block-id]";

/** The blocks whose fold would hide `el`: the rows drawn around its own row, and its block's ancestors
 *  (a cell's nested lines have no row around them). */
function addHolding(el: Element, into: Set<string>): void {
  const own = el.closest<HTMLElement>(ROW);
  if (!own) return;
  for (const id of ancestorsOf(own.dataset.blockId!)) into.add(id);
  for (let row = own.parentElement?.closest<HTMLElement>(ROW); row; row = row.parentElement?.closest<HTMLElement>(ROW)) into.add(row.dataset.blockId!);
}

/** The folds one session of Find or Seen opens to show a block: in memory only, no file write, no undo step. */
export function shownFolds() {
  const opener: Opener = {};
  return {
    /** Open the folds of the rows drawn in `within` above block `id`, outermost first
     *  (a row drawn by an opened fold is reached in the same pass). */
    openAbove(id: string, within: readonly Element[]): void {
      untrack(() => {
        for (const ancestor of ancestorsOf(id)) for (const copy of drawnCopies(ancestor, within)) {
          if (!keptFold(copy)) continue;
          const key = shownKey(copy), was = shown().get(key);
          if (!was?.by.has(opener)) setShown(new Map(shown()).set(key, { id: ancestor, by: new Set([...(was?.by ?? []), opener]) }));
        }
      });
    },
    /** What this session opened folds again, except where folding would hide the reader's place: block
     *  `stoppedAt` as drawn by `on`, an open editor, or a selection. Those stay open until folded by hand. */
    end(stoppedAt: string | null, on: Element | null = null): void {
      if (!untrack(shown).size) return;
      untrack(() => {
        const keep = new Set(stoppedAt ? ancestorsOf(stoppedAt) : []);
        if (on) addHolding(on, keep);
        for (const win of registeredWindows()) for (const el of win.document.querySelectorAll(HELD)) addHolding(el, keep);
        editShown((_key, entry) => {
          if (!entry.by.has(opener)) return entry;
          const rest = new Set(entry.by);
          rest.delete(opener);
          if (keep.has(entry.id)) rest.add(KEPT);
          return rest.size ? { id: entry.id, by: rest } : null;
        });
      });
    },
  };
}

fileFold.drawn = (id, stored) => stored && !isShown(`f\0${id}`);
fileFold.chosen = (ids) => {
  if (!untrack(shown).size) return;
  const set = new Set(ids);
  editShown((_key, entry) => set.has(entry.id) ? null : entry);
};
