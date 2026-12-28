import { msg, type Msg } from "../i18n";
import { FeedPage, Node, doc, documentWriteCount, editPages, loadedPage, setDoc, hasLoadedIdentityCollision } from "./model";
import { capturePages, markDirty as addDirty, persistTransfer, transferInProgress } from "./host/wiring";
import { pageInstanceGeneration, pageInstanceGenerations } from "./instance";
import { sidebar } from "./sidebar";
import { clearOnBindingInvalidated } from "../binding";
import { type HistoryEditorContext, captureHistoryEditorContext, editingId, admitExit, prepareEditEntry, restoreHistoryEditorContext } from "./editorController";
import { unwrap } from "solid-js/store";
import { batch, createSignal, untrack } from "solid-js";
import { purgePageNodes } from "./convert";
import { notifyDocumentChange } from "./changeNotice";
import { pageWritable } from "./edits/properties";
import { graphRewriteFrozen } from "./graphRewriteState";
import { pushToast, pushToastUnique } from "../toasts";
import { applyOutlineChange, outlineChange } from "./kernel";

// ---------------------------------------------------------------------------
// Undo / redo (snapshot-based; which text changes share a step: `pushRawUndo`)
// ---------------------------------------------------------------------------

// Typing has an O(1) inverse; structural snapshots cost O(affected pages).
// `pages: null` means every loaded page.
interface SnapEntry {
  kind: "snap";
  /** After restoring the input tree of a reshape, replay its next typing step. */
  replay?: RawEntry;
  pages: string[] | null; // affected page names (null = whole working set)
  pageObjs: FeedPage[]; // snapshot of those pages' FeedPage objects
  nodes: Record<string, Node>; // snapshot of nodes living on those pages
  dirty: string[]; // pages to re-save on undo/redo
  context: HistoryContext;
  /** Page-instance generations this entry was recorded against (GH #305). */
  instances: Record<string, number>;
  /** Identity-bearing clipboard paste whose redo must fail on a live conflict. */
  preservedIds?: string[];
  /** This step cut blocks that a paste took, or is that paste: two halves of one move (`pairWithCut`).
   *  `lost`: the undone paste was dropped from Redo, so the cut is not redone. */
  move?: { half: "cut" | "paste"; pair: { lost?: true } };
  /** The `pushUndo` tag, so a caller can ask whether Undo would take back ITS change. */
  tag?: string;
}
interface RawEntry {
  kind: "raw";
  id: string;
  raw: string; // the block's text to restore
  page: string;
  /** A transient page-header node can legitimately disappear when its text is
   * deleted. Carry the structural shell on its normal O(1) typing undo entry so
   * Undo can restore it and Redo can remove it again without an extra step. */
  headerRoot?: Node;
  /** Present when Redo removes the header. Holds any mark displaced by Undo. */
  reexposeHeader?: string | null;
  context: HistoryContext;
  /** Page-instance generations this entry was recorded against (GH #305). */
  instances: Record<string, number>;
  preservedIds?: string[];
}
type UndoEntry = SnapEntry | RawEntry;
const tagOf = (entry: UndoEntry | undefined): string | null => (entry && "tag" in entry ? entry.tag ?? null : null);
const moveOf = (entry: UndoEntry) => (entry.kind === "snap" ? entry.move : undefined);
const undoStack: UndoEntry[] = [];
let redoStack: UndoEntry[] = [];
/** The pages whose steps were discarded from each stack, so that a press that finds none can say why. */
const undoDiscarded = new Set<string>(), redoDiscarded = new Set<string>();
clearOnBindingInvalidated(() => { undoDiscarded.clear(); redoDiscarded.clear(); });
let lastUndoTag: string | null = null;
/** A write that a running command may not do. Only the outermost `withUndoUnit` catches it. */
class RefusedWrite extends Error {
  constructor(readonly why: Msg | null) { super("write refused"); }
}
/** The pages the running command named; null outside a command. */
let command: ReadonlySet<string> | null = null;
/** The answer of a refused write: `false`, or inside a command the end of that command with `why` shown (null: told already). */
export function refuseWrite(why: Msg | null = msg("history-command-refused")): false {
  if (command) throw new RefusedWrite(why);
  return false;
}
/** Tell why nothing was changed; once while it shows. */
export const tellRefusal = (why: Msg, level: "error" | "info" = "error") => pushToastUnique(why, level);
const pageRefused = (page: string) => msg("history-command-page-refused", { page });
/** Whether a write may change page `name` now; a running command must also have named it. */
export const pageTakesWrite = (name: string): boolean =>
  (pageWritable(name) && (!command || command.has(name))) || refuseWrite(pageRefused(name));
/** Whether a write may change block `id` now. */
export const blockTakesWrite = (id: string): boolean => (doc.byId[id] ? pageTakesWrite(doc.byId[id].page) : refuseWrite());
let replaying = false;
/** True while undo or redo replays an entry and restores its context. An editor that this closes must not
 *  write its block: the write would be a new edit and clear the stack the action has just filled. */
export const historyReplaying = () => replaying;
// Bumped on every stack change so `undoTopTag` is reactive (query crossing notice).
const [historyRev, setHistoryRev] = createSignal(0);
const bumpHistory = () => setHistoryRev((n) => n + 1);

/** The tag of the entry the ordinary Undo would take back next, or null. */
export function undoTopTag(): string | null {
  historyRev();
  return tagOf(undoStack[historyIndex(undoStack)]);
}

/** The entry Undo or Redo would replay next: its identity says whose edit that is. */
export const historyStep = (direction: "undo" | "redo"): object | undefined => {
  const stack = direction === "undo" ? undoStack : redoStack;
  return stack[historyIndex(stack)];
};

// Session-scoped and global by default, matching OG's transient app-state flag
// at `src/main/frontend/state.cljs:304-306` (OG commit 6e7afa8eb).
let pageOnlyHistoryMode = false;

export function historyPageOnlyMode(): boolean {
  return pageOnlyHistoryMode;
}

export function toggleUndoRedoMode(): "Page only" | "Global" {
  pageOnlyHistoryMode = !pageOnlyHistoryMode;
  bumpHistory(); // the toggle changes which entry Undo would take back (undoTopTag)
  return pageOnlyHistoryMode ? "Page only" : "Global";
}

interface HistoryRouteContext {
  paneId: string;
  /** The page that pane shows, or null when its route is no page. */
  page: string | null;
  route: unknown;
}

let historyRouteContextAdapter: {
  capture: () => HistoryRouteContext | null;
  restore: (context: HistoryRouteContext) => boolean;
} = {
  capture: () => null,
  restore: () => false,
};

/** Router-owned adapter: keeps store.ts from adding a runtime import back to
 * router.ts (router already imports the store). */
export function installHistoryRouteContextAdapter(adapter: typeof historyRouteContextAdapter) {
  historyRouteContextAdapter = adapter;
}

interface HistoryContext {
  route: HistoryRouteContext | null;
  sidebar?: () => void;
  editor: HistoryEditorContext | null;
}

/** Capture UI state at the same pre-mutation boundary as the data inverse. OG
 * stores app state on each history entity and cursor state by transaction at
 * `src/main/frontend/modules/editor/undo_redo.cljs:261-272` and
 * `src/main/frontend/modules/outliner/datascript.cljc:152-162`
 * (OG commit 6e7afa8eb). */
function captureHistoryContext(): HistoryContext {
  return {
    route: historyRouteContextAdapter.capture(),
    sidebar: sidebar?.capture(),
    editor: captureHistoryEditorContext(),
  };
}

/** Discard all undo/redo history. Called on graph switch/reset so old-graph
 *  snapshots can't be replayed into a different graph. */
export function clearUndoHistory() {
  undoStack.length = 0;
  redoStack = [];
  lastUndoTag = null;
  bumpHistory();
  command = null;
}

/** Does an undo entry reference page `name`? A raw entry by its `page`; a snap
 *  entry by its declared scope (a `null` scope = whole working set, so it touches
 *  every page including this one). */
function entryTouchesPage(e: UndoEntry, name: string): boolean {
  if (e.kind === "raw") return e.page === name;
  return e.pages === null || e.pages.includes(name);
}

const pagesOf = (e: UndoEntry): readonly string[] => (e.kind === "raw" ? [e.page] : e.dirty);

/** The page owning the active editor wins over the focused pane's route. This is
 * OG's current/editing-page precedence at
 * `src/main/frontend/util/page.cljs:14-29` (OG commit 6e7afa8eb). */
function activeHistoryPage(): string | null {
  const id = editingId();
  const edited = id ? doc.byId[id] : undefined;
  if (edited) return edited.page;
  return historyRouteContextAdapter.capture()?.page ?? null;
}

/** The newest matching inverse. This transcribes OG's filtered stack selection at
 * `src/main/frontend/modules/editor/undo_redo.cljs:81-106,132-156`
 * (OG commit 6e7afa8eb). */
function historyIndex(stack: UndoEntry[]): number {
  const page = pageOnlyHistoryMode ? activeHistoryPage() : null;
  for (let i = stack.length - 1; i >= 0; i--) if (!page || entryTouchesPage(stack[i], page)) return i;
  return -1;
}

/** Drop undo/redo entries that reference `name`, with those that fall with them
 *  (`dropUnusable`). Called when a page's on-disk
 *  content is reloaded under us (external edit → new baseRev) or the page is
 *  forgotten/deleted: a snapshot taken before that reload is stale, and replaying
 *  it would mark the page dirty and let autosave overwrite the external version —
 *  or, for a forgotten/deleted page, resurrect the file. */
export function invalidateUndoForPage(name: string) {
  const touches = (e: UndoEntry) => entryTouchesPage(e, name);
  dropUnusable("undo", touches);
  dropUnusable("redo", touches);
}

/** Drop from one stack every step that can never be used, until none is left:
 *  - one that is `gone`, or recorded on a page instance that is gone;
 *  - a half that takes cut blocks off their page (the paste for Undo, the cut for Redo) when the
 *    half that puts them back is not in the stack. A cut whose undone paste gave way to a new edit
 *    is a plain deletion and stays;
 *  - the other half of a dropped half;
 *  - each step older than a dropped one that shares a page with it. A step restores its pages whole,
 *    as they were before every step above it, so it would take back the dropped step on that page only:
 *    a moved block would be on no page or on two.
 *  O(steps) when nothing is dropped, else once more for each round that drops some. */
function dropUnusable(direction: "undo" | "redo", gone: (e: UndoEntry) => boolean = () => false): void {
  const undoing = direction === "undo", stack = undoing ? undoStack : redoStack;
  const takesOff = (move: SnapEntry["move"]) => (move?.half === "paste") === undoing;
  const putBack = new Set(stack.map(moveOf).filter((move) => move && !takesOff(move)).map((move) => move!.pair));
  const dead = new Set<UndoEntry>(), pairs = new Set<object>();
  for (let before = -1; before < dead.size;) {
    before = dead.size;
    const touched = new Set<string>();
    for (let i = stack.length - 1; i >= 0; i--) {
      const e = stack[i], move = moveOf(e);
      if (!dead.has(e)) {
        const alone = move && takesOff(move) && !putBack.has(move.pair) && (undoing || move.pair.lost);
        if (!alone && !(move && pairs.has(move.pair)) && !gone(e) && !isStale(e) && ![...touched].some((name) => entryTouchesPage(e, name))) continue;
        dead.add(e);
        if (move) pairs.add(move.pair);
      }
      for (const name of pagesOf(e)) touched.add(name);
    }
  }
  if (!dead.size) return;
  for (const e of dead) {
    const move = moveOf(e);
    if (move && !undoing) move.pair.lost = true;
    for (const name of pagesOf(e)) (undoing ? undoDiscarded : redoDiscarded).add(name);
  }
  stack.splice(0, stack.length, ...stack.filter((e) => !dead.has(e)));
  lastUndoTag = null; // don't coalesce a later edit onto a now-dropped entry
  bumpHistory();
}

/** Before installing a reshape of our own submission, make the first inverse
 * in each direction restore the previous tree. Earlier raw entries can then
 * run against their original keys. The page stays the same instance: the blocks
 * the save did not split keep their keys. Never revive history from an eviction. */
export function reshapeHistory(name: string) {
  const instance = pageInstanceGeneration(name);
  for (const stack of [undoStack, redoStack]) {
    for (let i = stack.length - 1, protect = 1; i >= 0; i--) {
      const e = stack[i];
      if (e.instances[name] !== instance) continue;
      if (protect && e.kind === "raw") stack[i] = { ...snapEntry([name], e.preservedIds), context: e.context, replay: e };
      protect = 0;
    }
  }
  lastUndoTag = null;
}

/** The page-instance generations an entry is recorded against. An entry
 *  describes ONE loaded instance of each page: eviction keeps history, and a
 *  re-open installs a fresh instance holding what the file says NOW, so replaying
 *  the old entry would restore pre-eviction content and save it under a baseline
 *  the revision guard accepts. Stamping makes that staleness visible at replay,
 *  for every way an instance is swapped (evict, reload, rebind, forget). (GH #305) */
function captureInstances(names: readonly string[]): Record<string, number> {
  const instances: Record<string, number> = {};
  for (const name of names) {
    const generation = pageInstanceGeneration(name);
    if (generation !== null) instances[name] = generation;
  }
  return instances;
}

/** Peek, never the lazily-activating reader: minting a generation here would
 *  pass the check by inventing the identity it compares. */
function isStale(e: UndoEntry): boolean {
  return Object.keys(e.instances).some((name) => pageInstanceGenerations.get(name) !== e.instances[name]);
}

/** The page outside `e`'s own that now shows a block `e` would restore, or null.
 *  A block is on one page: replaying would take it from that page's tree, or
 *  type into a page `e` never saves. */
function heldElsewhere(e: UndoEntry): string | null {
  const byId = unwrap(doc.byId);
  for (const id of e.kind === "raw" ? [e.id] : Object.keys(e.nodes)) {
    const page = byId[id]?.page;
    if (page !== undefined && !entryTouchesPage(e, page)) return page;
  }
  return null;
}

/** The page where a newer step has to go first, or null. Page-only history can
 *  skip steps, but a step restores its pages as they were before it: over a
 *  newer step on one of them, or on the page its block went to (`elsewhere`),
 *  it would take that step's text away. The halves of a cut and paste go in order,
 *  also when their blocks are now on neither page. */
function waitsFor(e: UndoEntry, newer: readonly UndoEntry[], elsewhere: string | null): string | null {
  const pair = moveOf(e)?.pair;
  return newer.flatMap((later) => pagesOf(later).filter((page) =>
    page === elsewhere || entryTouchesPage(e, page) || pair && moveOf(later)?.pair === pair))[0] ?? null;
}

// Hand-rolled clones — Node/FeedPage are flat (primitives + a string[]), so a
// tailored copy is far cheaper than structuredClone (which probes types and
// walks for cycles). This runs on EVERY structural op (split/merge/indent/move/
// delete) for undo, so its cost is felt as general editor latency.
// Spread-based so a newly-added FeedPage/Node field can't be silently dropped from
// an undo snapshot (the trap that lost `path` — added for the #21 duplicate-day
// stray and read by pageToDto to pin the save to the exact file — so an undo/redo
// of a path-pinned page misrouted its next save to the canonical file). The only
// per-field work is deep-copying the one array each carries.
function cloneNode(n: Node): Node {
  return { ...n, children: n.children.slice() };
}
function clonePages(src: FeedPage[]): FeedPage[] {
  return src.map((p) => ({ ...p, roots: p.roots.slice() }));
}
function snapEntry(affected?: string[] | null, preservedIds?: readonly string[]): SnapEntry {
  const context = captureHistoryContext();
  // null/omitted → snapshot the whole working set (safe fallback). Otherwise just
  // the named pages: their FeedPage objects + every node living on them.
  const names = affected ?? doc.pages.map((p) => p.name);
  const nameSet = new Set(names);
  const byId = unwrap(doc.byId);
  const pages = unwrap(doc.pages);
  const nodes: Record<string, Node> = {};
  // Collect each affected page's nodes by walking its root subtrees — O(nodes on
  // those pages), NOT O(whole loaded working set). A consistent pre-op tree has
  // every node-with-page-P reachable from P's roots (same invariant
  // purgePageNodes relies on), so this captures exactly the by-page set without
  // sweeping byId as sidebars/old journal days/query results accumulate.
  const visit = (id: string) => {
    const n = byId[id];
    if (!n || nodes[id]) return;
    nodes[id] = cloneNode(n);
    for (const c of n.children) visit(c);
  };
  for (const p of pages) {
    if (nameSet.has(p.name)) for (const r of p.roots) visit(r);
  }
  const pageObjs = clonePages(pages.filter((p) => nameSet.has(p.name)));
  return {
    kind: "snap",
    pages: affected ?? null,
    pageObjs,
    nodes,
    dirty: names,
    context,
    instances: captureInstances(names),
    ...(preservedIds?.length ? { preservedIds: [...preservedIds] } : {}),
  };
}

/** Snapshot before a STRUCTURAL op. Pass the affected page name(s) so both the
 *  snapshot AND the undo re-save are scoped to just those pages; omit only when
 *  the op's page set isn't known (falls back to the whole working set — correct
 *  but O(loaded pages)). The affected set MUST include every page whose nodes the
 *  op changes, including a cross-page move's source AND destination, or undo
 *  would miss a page. `tag` resets the typing-coalesce marker. */
export function pushUndo(tag: string, affected?: string[], preservedIds?: readonly string[]) {
  if (command) {
    const other = affected?.find((page) => !command!.has(page));
    if (other !== undefined) refuseWrite(pageRefused(other));
    return;
  }
  recordUndo({ ...snapEntry(affected, preservedIds), tag }, tag);
}

function recordUndo(entry: UndoEntry, tag: string) {
  undoStack.push(entry);
  if (undoStack.length > 200) undoStack.shift();
  redoStack = [];
  redoDiscarded.clear();
  lastUndoTag = tag;
  bumpHistory();
}

/** The step just recorded pasted the block `key` of a cut: with the cut's step it moves blocks between pages.
 *  The cut's step may be gone already; the paste can then not be undone (`dropUnusable`). O(steps). */
export function pairWithCut(key: string): void {
  const paste = undoStack[undoStack.length - 1], pair = {};
  const cut = undoStack.slice(0, -1).reverse().find((e) => e.kind === "snap" && Object.hasOwn(e.nodes, key));
  if (paste.kind === "snap") paste.move = { half: "paste", pair };
  if (cut?.kind === "snap") cut.move = { half: "cut", pair };
}

export function captureTransferRollback(pages: string[]): () => void {
  const snapshot = snapEntry(pages);
  return () => { applyEntry(snapshot); pages.forEach(invalidateUndoForPage); };
}

/** A held Mod+Up/Down on a selection is one undo step (master 45279b9c9): a
 *  repeat within 400 ms of the previous one, and 3 s of the first, reuses the
 *  first nudge's snapshot while the entry is still the top of history, the
 *  ordered selection roots are the same, and every page is the same loaded
 *  instance. Anything else starts a new step. */
let moveBurst: { entry: UndoEntry; roots: string[]; startedAt: number; lastAt: number } | null = null;
const MOVE_BURST_IDLE_MS = 400, MOVE_BURST_MAX_MS = 3_000;

/** Record the undo step for one selection nudge over `pages`, continuing the
 *  current burst when it matches (see `moveBurst`). O(1) for a continued burst,
 *  otherwise `pushUndo`'s O(blocks of those pages). */
export function pushMoveSelectionUndo(roots: readonly string[], pages: string[]): void {
  const now = Date.now();
  const burst = moveBurst;
  if (burst && !command && !redoStack.length && undoStack[undoStack.length - 1] === burst.entry
      && burst.roots.length === roots.length && burst.roots.every((id, i) => id === roots[i])
      && now - burst.lastAt < MOVE_BURST_IDLE_MS && now - burst.startedAt < MOVE_BURST_MAX_MS
      && pages.every((name) => name in burst.entry.instances) && !isStale(burst.entry)) {
    burst.lastAt = now;
    return;
  }
  pushUndo("move-sel", pages);
  const entry = undoStack[undoStack.length - 1];
  moveBurst = entry && !command ? { entry, roots: [...roots], startedAt: now, lastAt: now } : null;
}

/** What a change of one block's text is to Undo. "typing" joins the typing just before it. "own" is a step by itself:
 *  text put in or taken out as a whole (paste, cut, drop), a title changed by a command. "join" finishes the change just
 *  before it, of either kind. "none" is no edit of the user's: no step, and Redo stays. Steps hold whole texts, so those
 *  around it stay right. */
type UndoStep = "typing" | "own" | "join" | "none";

/** Record an O(1) inverse patch for a single-block text edit, unless it joins the
 *  step before it (`UndoStep`), which then keeps the text from before both. */
export function pushRawUndo(id: string, prevRaw: string, step: UndoStep = "typing") {
  if (command || step === "none") return;
  const typing = `type:${id}`, own = `own:${id}`;
  if (step !== "own" && (lastUndoTag === typing || step === "join" && lastUndoTag === own)) return;
  const node = doc.byId[id];
  recordUndo({
    kind: "raw",
    id,
    raw: prevRaw,
    page: node.page,
    context: captureHistoryContext(),
    instances: captureInstances([node.page]),
    ...(node.originatedFromPageHeader && node.parent === null ? { headerRoot: cloneNode(node) } : {}),
  }, step === "own" ? own : typing);
}

/** From here on, the steps of the edit of `id` that begins now can be dropped as if it never was: false, and nothing is
 *  dropped, when another kind of step was made meanwhile, or the step before the edit left the history or was replaced:
 *  which steps are the edit's is then unknown. O(steps of that edit), O(steps) when the step before it left. */
export function captureRawSteps(id: string): () => boolean {
  const last = undoStack[undoStack.length - 1];
  return () => {
    const from = undoStack.lastIndexOf(last) + 1;
    if (last && !from) return false;
    const steps = undoStack.slice(from);
    if (!steps.every((e) => e.kind === "raw" && e.id === id)) return false;
    if (steps.length) { undoStack.length = from; lastUndoTag = null; bumpHistory(); }
    return true;
  };
}

/** Apply one entry and return its inverse (to push onto the opposite stack). */
function applyEntry(e: UndoEntry): UndoEntry {
  if (e.kind === "raw") {
    const node = doc.byId[e.id];
    const inverse: RawEntry = {
      kind: "raw",
      id: e.id,
      raw: node ? node.raw : "",
      page: e.page,
      context: captureHistoryContext(),
      instances: captureInstances([e.page]),
      ...(node?.originatedFromPageHeader && node.parent === null ? { headerRoot: cloneNode(node) } : {}),
      ...(e.preservedIds?.length ? { preservedIds: [...e.preservedIds] } : {}),
    };
    if (node) {
      if (e.reexposeHeader !== undefined && node.originatedFromPageHeader) {
        const change = outlineChange({ verb: "remove_page_header", key: e.id, successor: e.reexposeHeader }, [e.page]);
        if ("refused" in change) return inverse;
        applyOutlineChange(change);
      } else {
        setDoc("byId", e.id, "raw", e.raw);
      }
      addDirty(e.page, "save-block");
    } else if (e.headerRoot) {
      const { headerOpening, collapsed, loadedRaw, givenAt, underAt } = e.headerRoot;
      const change = outlineChange({ verb: "insert_page_start", page: e.page, key: e.id, raw: e.raw, header: true }, [e.page]);
      if ("refused" in change) return inverse;
      applyOutlineChange(change, (s) => Object.assign(s.byId[e.id], { headerOpening, collapsed, loadedRaw, givenAt, underAt }));
      inverse.reexposeHeader = change.pages[0].header?.[0] ?? null;
      addDirty(e.page, "save-block");
    }
    return inverse;
  }
  // Capture the CURRENT state of the same page scope as the inverse (for redo).
  const inverse = snapEntry(e.pages, e.preservedIds);
  if (e.move) inverse.move = e.move;
  if (e.pages === null) {
    // Whole-working-set snapshot (fallback): replace byId + pages wholesale so the
    // store is always internally consistent. (A page loaded AFTER the snapshot is
    // dropped cleanly rather than left with dangling roots — but every op that can
    // touch multiple pages now declares its scope, so this path is a last resort.)
    editPages(null, (s) => {
      const nodes: Record<string, Node> = {};
      for (const id in e.nodes) nodes[id] = cloneNode(e.nodes[id]);
      s.byId = nodes;
      s.pages = e.pageObjs.map((po) => clonePages([po])[0]);
    });
  } else {
    // Scoped restore: touch ONLY the affected pages, so pages loaded/edited
    // concurrently on OTHER pages are left intact.
    const scope = new Set(e.pages);
    editPages(e.pages, (s) => {
      // Drop the affected pages' CURRENT nodes (incl. ones the op added) by
      // walking their current root subtrees — O(affected page sizes), not a
      // full byId sweep. Then reinstate the snapshot. (Same root-walk
      // purgePageNodes uses for upsert/forget.)
      for (const name of scope) purgePageNodes(s, name);
      for (const id in e.nodes) s.byId[id] = cloneNode(e.nodes[id]);
      for (const po of e.pageObjs) {
        const restored = clonePages([po])[0];
        const i = s.pages.findIndex((p) => p.name === po.name);
        if (i >= 0) {
          // Page views key their lifetime by this object: restore its complete
          // snapshot in place so undo/redo never unmounts an open editor or
          // query sheet (master 7fcd4c98d).
          const current = s.pages[i];
          for (const key of Object.keys(current)) {
            if (!Object.hasOwn(restored, key)) Reflect.deleteProperty(current, key);
          }
          Object.assign(current, restored);
        } else s.pages.push(restored);
      }
    });
  }
  if (e.replay) applyEntry(e.replay);
  else if (e.dirty.length === 1) addDirty(e.dirty[0], "replace-page");
  notifyDocumentChange({ kind: "all-rows" });
  return inverse;
}

/** Run a synchronous command as one undo step over `pages`, O(their blocks) to snapshot: all of it happens or
 *  nothing does. A write refused inside it (`refuseWrite`) ends it: every page is put back, the user is told, and
 *  the answer is undefined; so is a page that cannot be edited. A nested command folds into the outer one, and its
 *  refusal or `false` ends that. A `false` from the outermost puts everything back too, for the caller to explain;
 *  any other error is rethrown. A command that means to skip blocks chooses them before it writes. */
export function withUndoUnit<T>(tag: string, pages: string[], fn: () => T & (T extends PromiseLike<unknown> ? never : unknown)): T | undefined {
  const refused = pages.find((page) => (command && !command.has(page)) || graphRewriteFrozen() || (loadedPage(page) && !pageWritable(page)));
  if (command) {
    if (refused !== undefined) refuseWrite(pageRefused(refused));
    const result = fn();
    return result === false ? refuseWrite() as T : result;
  }
  if (refused !== undefined) {
    tellRefusal(pageRefused(refused));
    return undefined;
  }

  const undoBefore = undoStack.slice();
  const redoBefore = redoStack.slice(), redoDiscardedBefore = [...redoDiscarded];
  const tagBefore = lastUndoTag;
  const writesBefore = documentWriteCount();
  pushUndo(tag, pages);
  command = new Set(pages);
  const rollback = () => {
    command = null;
    const entry = undoStack[undoStack.length - 1];
    if (documentWriteCount() !== writesBefore && entry) applyEntry(entry);
    undoStack.length = 0;
    undoStack.push(...undoBefore);
    redoStack = redoBefore;
    for (const page of redoDiscardedBefore) redoDiscarded.add(page);
    lastUndoTag = tagBefore;
    bumpHistory();
  };
  let result: T;
  try {
    result = fn();
  } catch (err) {
    rollback();
    if (!(err instanceof RefusedWrite)) throw err;
    if (err.why) tellRefusal(err.why);
    return;
  }
  // A unit that changed nothing is no step (as in Logseq: an empty transaction is not recorded).
  if (result === false || documentWriteCount() === writesBefore) rollback();
  command = null;
  return result;
}

function transferOrder(entry: UndoEntry, inverse: UndoEntry): (readonly [string, string])[] {
  if (entry.kind !== "snap" || inverse.kind !== "snap") return [];
  const transfers: (readonly [string, string])[] = [];
  for (const [id, next] of Object.entries(entry.nodes)) {
    const previous = inverse.nodes[id];
    if (!previous || previous.page === next.page) continue;
    transfers.push([previous.page, next.page]);
  }
  return transfers;
}

/** Undo the selected global or page-scoped entry, restore its UI context and
 *  schedule affected pages for save. O(blocks of those pages). Returns false if
 *  empty, a graph rewrite is frozen, or the entry can never be used (its page
 *  instance was evicted, reloaded, rebound or forgotten, say; `dropUnusable`):
 *  it is then dropped with an info toast instead of replayed (GH #305).
 *  The same toast answers a press that finds no step because they were dropped. */
export function undo(): boolean { return replay("undo"); }

/** Reapply the next edit unless its preserved identities now conflict. */
export function redo() { replay("redo"); }

function replay(direction: "undo" | "redo"): boolean {
  // A transfer in progress holds its pages' host text apart from the display.
  if (graphRewriteFrozen() || transferInProgress()) return false;
  const currentStack = () => (direction === "undo" ? undoStack : redoStack);
  const discarded = () => (direction === "undo" ? undoDiscarded : redoDiscarded);
  const tellDiscarded = () => pushToastUnique(msg("history-undo-history-for-this-page-was-discarded-the"), "info");
  const initialStack = currentStack();
  let i = historyIndex(initialStack);
  if (i < 0) {
    const page = pageOnlyHistoryMode ? activeHistoryPage() : null;
    if (page ? discarded().has(page) : discarded().size) tellDiscarded();
    return false;
  }
  const chosen = initialStack[i];
  const rev = untrack(historyRev);
  const exit = admitExit(direction);
  if (!exit) return false;
  if (chosen.context.editor && prepareEditEntry() !== "same") return false;
  const stack = currentStack();
  if (untrack(historyRev) !== rev || stack[i] !== chosen || historyIndex(stack) !== i) return false;
  dropUnusable(direction);
  i = stack.indexOf(chosen);
  if (i >= 0) {
    const elsewhere = heldElsewhere(chosen);
    if (direction === "redo" && elsewhere === null && chosen.preservedIds && hasLoadedIdentityCollision(chosen.preservedIds)) {
      // A later redo snapshot cannot remain valid without this one, including in
      // page-only mode where it may come from the middle of the global stack.
      dropUnusable("redo", () => true);
      pushToast(msg("history-redo-skipped-a-block-with-the-same-id"), "error");
      return false;
    }
    const page = waitsFor(chosen, stack.slice(i + 1), elsewhere);
    if (page !== null) { pushToast(msg("history-newer-step-on-another-page", { page, direction }), "info"); return false; }
    if (elsewhere !== null) { dropUnusable(direction, (e) => e === chosen); i = -1; }
  }
  // Silence would read as "undo did nothing", which is how this class of bug hides.
  if (i < 0) { tellDiscarded(); return false; }
  const entry = stack.splice(i, 1)[0];
  const before = entry.kind === "snap" && entry.dirty.length > 1 ? capturePages(entry.dirty) : null;
  replaying = true;
  try {
    const inverse = entry.kind === "snap" && entry.replay ? batch(() => applyEntry(entry)) : applyEntry(entry);
    if (before) void persistTransfer(before, "replace-page", transferOrder(entry, inverse));
    (direction === "undo" ? redoStack : undoStack).push(inverse);
    lastUndoTag = null;
    bumpHistory();
    exit();
    restoreEntryContext(entry.context);
  } finally { replaying = false; }
  return true;
}

/** Data replay and opposite-stack insertion are complete before this function is
 * reached. Each UI step is isolated and best-effort, so a missing pane, route,
 * sidebar surface, or block cannot undo/reorder the already-applied inverse.
 * OG's restore order and global-mode app-state gate are at
 * `src/main/frontend/handler/history.cljs:10-60` (OG commit 6e7afa8eb). */
function restoreEntryContext(context: HistoryContext) {
  if (!pageOnlyHistoryMode) {
    if (context.route) {
      try {
        historyRouteContextAdapter.restore(context.route);
      } catch {
        // Route restoration is best-effort; content replay has already completed.
      }
    }
    try {
      context.sidebar?.();
    } catch {
      // Sidebar restoration is best-effort; content replay has already completed.
    }
  }
  if (context.editor) {
    try {
      const node = doc.byId[context.editor.blockId];
      restoreHistoryEditorContext(context.editor, node ? node.raw.length : null);
    } catch {
      // Focus/caret restoration is best-effort; content replay has already completed.
    }
  }
}
