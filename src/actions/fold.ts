import { batch, createMemo, createRoot, createSelector, createSignal, getOwner, onCleanup, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import { clearOnBindingInvalidated } from "../binding";
import { graphEpoch } from "../graphSession";
import { blockPageReadOnly, formatForBlock, graphRewriteFrozen, node, openEditors, setEmbedRootFold, storedFold, withUndoUnit, writeFoldBatch, type OutlineScope } from "../document";
import { blockFoldState } from "../text/parse";
import { fileFold } from "../modeHooks";

declare const viewBrand: unique symbol;
declare const copyBrand: unique symbol;
export type FoldView = { readonly [viewBrand]: true };
export type FoldCopy = { readonly id: string; readonly [copyBrand]: true };
type CopyReader = ((id: string, page?: string) => FoldCopy) & {
  readOnly(id: string, page?: string): boolean;
};

type ResView = { kind: "result"; id: number; defaultFold: "open" | ((id: string, stored: boolean) => boolean); readOnlyFold?: (id: string) => boolean | undefined; written: Set<string> };
type RootView = { kind: "root"; rootId: () => string; own: ResView };
type ViewImpl = { kind: "file" } | { kind: "embed"; hostId: string; rootId: string } | ResView | RootView;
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

// What Find or Seen opened to show something: the copy reads open, its stored fold is untouched. Memory only.
// An opener is one session (one Find, one page's Seen): only it can end what it opened.
type Opener = object;
/** Holds what a session left open where the reader was, until it is folded by hand. */
const KEPT: Opener = {};
/** `text`: opened for a hit in the block's own folded text (GH #1135), so stopping there keeps it open. */
type Shown = { readonly id: string; readonly by: ReadonlySet<Opener>; readonly text?: boolean };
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
/** `readOnlyFold`: a fold this view has for a row of a read-only page that has none of its own in the session. */
export const resultView = (o: { defaultFold: ResView["defaultFold"]; readOnlyFold?(id: string): boolean | undefined; dispose?: () => void }) =>
  ({ kind: "result", id: ++nextViewId, defaultFold: o.defaultFold, readOnlyFold: o.readOnlyFold, written: new Set<string>() }) as unknown as FoldView;

/** The root views drawn now, by the surface that draws them. */
const rootViews = new Map<string, FoldView>();

/** A zoom's or a sidebar card's outline. Its view: the top block `rootId` starts open whatever its page says, and folds
 *  here only, in memory (GH #358, #1089); every other row keeps the file's fold. Its scope: traversals that follow
 *  that. The one fold belongs to the view, so it stays when the block is given a new key; `reset` forgets it, as the
 *  owner's end does. While it is drawn, `surface` names it (`openAbove`). */
export function rootOutline(rootId: () => string, surface: string): { view: FoldView; scope: OutlineScope; reset(): void } {
  const own = resultView({ defaultFold: "open" }), key = `v${(own as unknown as ResView).id}\0root`;
  const reset = () => { editShown((at, entry) => at === key ? null : entry); clearResultFolds(own); };
  const view = { kind: "root", rootId, own: own as unknown as ResView } as unknown as FoldView;
  if (getOwner()) {
    rootViews.set(surface, view);
    onCleanup(() => { untrack(reset); if (rootViews.get(surface) === view) rootViews.delete(surface); });
  }
  return { view, reset, scope: {
    get roots() { return [rootId()]; },
    get forceExpandedRoot() { return rootId(); },
    collapsed: (id, stored) => id === rootId() ? folded(copyIn(view, id), stored) : fileFold.drawn(id, stored),
    showChildOf: (id) => { if (id === rootId()) setFolds([copyIn(view, id)], false, "collapse"); },
  } };
}
/** The one row a zoom's or a card's view folds itself; undefined for a view that answers for all its rows. */
export const viewRoot = (view: FoldView): string | undefined => {
  const v = view as unknown as ViewImpl;
  return v.kind === "root" ? v.rootId() : undefined;
};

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
  if (v.kind === "root" && id === v.rootId()) return { id, home: "result", view: v.own, key: `v${v.own.id}\0root` } as unknown as FoldCopy;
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

// An embed host's fold is never shown open (`openAbove`): its key matches nothing.
const shownKey = (copy: FoldCopy): string => {
  const c = copy as unknown as CopyImpl;
  return c.home === "file" ? `f\0${c.id}` : c.home === "host" ? "" : c.key;
};

export function folded(copy: FoldCopy, stored?: boolean): boolean {
  return keptFold(copy, stored) && !isShown(shownKey(copy)); // an open row subscribes to nothing
}

/** The copy's fold leaving aside what Find or Seen opened: what it shows again once they end. */
function keptFold(copy: FoldCopy, stored?: boolean): boolean {
  const c = copy as unknown as CopyImpl;
  if (c.home === "ro") return (roEpoch() === graphEpoch() ? readSession(c.key) : undefined)
    ?? c.view?.readOnlyFold?.(c.id) ?? (c.hostId ? embedRootFold(c.hostId, stored ?? storedFold(c.id)) : stored ?? storedFold(c.id));
  if (c.home === "host") return embedRootFold(c.hostId, stored ?? storedFold(c.id));
  if (c.home !== "result") return stored ?? storedFold(c.id);
  // "open" does not read the block's text, so typing there re-runs nothing that only asks whether it is folded.
  return readSession(c.key) ?? (c.view.defaultFold === "open" ? false : c.view.defaultFold(c.id, stored ?? storedFold(c.id)));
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
  // `written` holds the tail of each key this view wrote (the block; "root" for a root view's one fold).
  const writeSessions = () => batch(() => { for (const { copy: s, value } of sessions) { if (s.home === "result") s.view.written.add(s.key.slice(s.key.indexOf("\0") + 1)); writeSession(s.key, value); } });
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

/** A block's ancestors, outermost first. */
export function ancestorsOf(id: string): string[] {
  const out: string[] = [];
  for (let at = node(id)?.parent; at; at = node(at)?.parent) out.push(at);
  return out.reverse();
}

const ROW = ".ls-block[data-block-id],.sheet-cell[data-block-id]";

/** The blocks whose fold would hide `el`: the rows drawn around its own row, and its block's ancestors
 *  (a cell's nested lines have no row around them). */
function addHolding(el: Element, into: Set<string>): void {
  const own = el.closest<HTMLElement>(ROW);
  if (!own) return;
  for (const id of ancestorsOf(own.dataset.blockId!)) into.add(id);
  for (let row = own.parentElement?.closest<HTMLElement>(ROW); row; row = row.parentElement?.closest<HTMLElement>(ROW)) into.add(row.dataset.blockId!);
}

// What the selection keeps open; the selection answers (it sits above this module).
let selectionHolds: () => readonly string[] = () => [];
export const registerFoldHold = (provider: () => readonly string[]): void => { selectionHolds = provider; };

/** The folds one session of Find or Seen opens to show a block: in memory only, no file write, no undo step. */
export function shownFolds() {
  const opener: Opener = {};
  return {
    /** Open the outline's own fold of each block above `id`; with `within`, from the root of that outline down, in
     *  the folds that `surface` draws, and nothing when `id` is under no root. A result's or an embed root's fold is
     *  another and stays. `text`: also `id`'s own fold, which hides the text to be shown (title folding, GH #1135). */
    openAbove(id: string, within?: { surface: string; roots: readonly string[] }, text?: boolean): void {
      untrack(() => {
        const roots = within?.roots, view = (within && rootViews.get(within.surface)) ?? null;
        const above = ancestorsOf(id);
        const from = roots ? [...above, id].findIndex((at) => roots.includes(at)) : 0;
        if (from < 0) return;
        for (const at of text ? [...above.slice(from), id] : above.slice(from)) {
          const copy = copyIn(view, at);
          if (!keptFold(copy)) continue;
          const key = shownKey(copy), was = shown().get(key);
          if (!was?.by.has(opener) || (text && at === id)) setShown(new Map(shown()).set(key, { id: at, by: new Set([...(was?.by ?? []), opener]), text: was?.text || (text && at === id) }));
        }
      });
    },
    /** What this session opened folds again, except where folding would hide the reader's place: block
     *  `stoppedAt` as drawn by `on`, an open editor, or a selection. Those stay open until folded by hand. */
    end(stoppedAt: string | null, on: Element | null = null): void {
      if (!untrack(shown).size) return;
      untrack(() => {
        const keep = new Set([...(stoppedAt ? ancestorsOf(stoppedAt) : []), ...selectionHolds()]);
        if (on) addHolding(on, keep);
        for (const editor of openEditors()) {
          for (const id of ancestorsOf(editor.blockId)) keep.add(id);
          addHolding(editor.element(), keep);
        }
        editShown((_key, entry) => {
          if (!entry.by.has(opener)) return entry;
          const rest = new Set(entry.by);
          rest.delete(opener);
          if (keep.has(entry.id) || (entry.text && entry.id === stoppedAt)) rest.add(KEPT);
          return rest.size ? { id: entry.id, by: rest, text: entry.text } : null;
        });
      });
    },
  };
}

fileFold.drawn = (id, stored) => stored && !isShown(`f\0${id}`);
fileFold.chosen = (ids) => {
  if (!untrack(shown).size) return;
  const set = new Set(ids);
  editShown((key, entry) => key === `f\0${entry.id}` && set.has(entry.id) ? null : entry);
};
