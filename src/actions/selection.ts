import { ancestorsOf, copyIn, folded as copyFolded, registerFoldHold } from "./fold";
import { msg } from "../i18n";
import { onNavigationNotice, revealOutlineBlock } from "../navigation/leaf";
import { heldBlocks, installEditEffects, blockIsGridView, blockIsOpaqueSheetView, blockSubtreeMarkdown, commentsFirst, changeTitle, deleteRoots, depthsOf, indentRoots, mergeBlocks, moveRoots, node, outdentRoots, registerSelectedRootsProvider, selectionOrder, type HeadingState, type OutlineScope, activeSurface, editingId, endEdit, endEditForSurface } from "../document";
import { nextMarker } from "../text";
import { workflow } from "../taskWorkflow";
import { batch, createSignal, createRoot, createMemo, createComputed, getOwner, onCleanup, onMount, runWithOwner, untrack, type Accessor } from "solid-js";
import { ChangeKeyRegistry } from "../changeKeyRegistry";
import { checkEditorFocus } from "./editorFocus";
import { cellSel, writeCellSel, type SheetSel } from "./cellSelection";
import { captureBinding, clearOnBindingInvalidated } from "../binding";
import { copyStripCollapsed } from "../prefs/state";
import { pushToast } from "../toasts";
import { activeWindow, queryAllWindows, requestFrame, useOwnerWindow } from "../windowRealm";

// An edit that starts: the cell selection yields (unless the owner starts with `sheet:`), then the block selection.
installEditEffects(checkEditorFocus, owner => owner?.startsWith("sheet:") ? clearSelection() : retireSelection());
// I-20: selected ids and cells name blocks of the bound graph; a same-id block in the next
// graph must not inherit the selection (Delete would remove it).
clearOnBindingInvalidated(retireSelection);
// Eviction keeps the pages of selected blocks loaded.
registerSelectedRootsProvider(selectionHold);
// A fold opened only to show something stays where folding it again would hide what is selected: the
// blocks selected in their own right (what lies inside one is hidden with it) and the sheet of selected cells.
registerFoldHold(() => {
  const sheet = untrack(cellSel)?.gridId;
  return [...topSelected().flatMap(ancestorsOf), ...(sheet ? [...ancestorsOf(sheet), sheet] : [])];
});
onNavigationNotice(notice => {
  if (notice.kind === "pane-focus-changed") retireSelection();
  // The pane scrolls back to today: the edit is saved as when the view is left.
  if (notice.kind === "feed-top") endEditForSurface("page-navigation", paneSurface(notice.paneId));
});

let activeSelectionScope: OutlineScope | null = null;
/** `embed` watches, under the caller's Solid owner, for the text that shows it to leave its host, then calls `end`. */
type SelectionSurface = { document: Document; route: unknown; parent?: SelectionSurface; embed?: (end: () => void) => void };
let cellPlace: SelectionSurface | undefined;
const [cellOrigin, setCellOrigin] = createSignal<SelectionSurface>();
// The outer place of the selected cells. It watches the enclosing embeds for as long as the selection
// lasts, even while the sheet is folded or scrolled out; a read inside a batch installs the watches there.
const cellHome = createRoot(() => createMemo(() => {
  let place = cellOrigin();
  for (; place?.parent; place = place.parent) place.embed?.(clearCellSelection);
  return place;
}));
// Ifods deliberately retires selection on every route change; Logseq comparison is in the receipt.
const selectionSurfaces = new Map<string, SelectionSurface>();
let selectedSurfaces: Set<SelectionSurface> | undefined;
// The surface key the current selection was started in: a selection the owner makes
// itself (the survivor of a delete) stays in it, never in a surface since unmounted.
let selectedSurfaceKey: string | undefined;

/** Blocks belong to their rendered occurrence. A cell belongs to the outer place
 * and route. Withdraw it during cleanup, returning it only after synchronous
 * render effects have registered an equivalent place. O(1) plus notifications.
 * Call under the component's Solid owner; `parent` is its enclosing SurfaceContext key. */
export function ownSelectionSurface<T>(surface: string, route?: () => T, parent?: string, options?: { equals?: (a: T, b: T) => boolean; embed?: SelectionSurface["embed"] }): void {
  const { document } = useOwnerWindow();
  createComputed(() => {
    const owner: SelectionSurface = { document, route: route?.(), parent: parent ? selectionSurfaces.get(parent) : undefined, embed: options?.embed };
    selectionSurfaces.set(surface, owner);
    onCleanup(() => {
      if (selectionSurfaces.get(surface) === owner) selectionSurfaces.delete(surface);
      if (selectedSurfaces?.has(owner)) clearSelection();
      if (cellPlace !== owner) return;
      const saved = untrack(cellSel);
      writeCellSel(null);
      createRoot(() => onMount(() => {
        if (cellPlace !== owner) return;
        const next = selectionSurfaces.get(surface);
        if (!next || !(options?.equals ?? Object.is)(owner.route as T, next.route as T)) return clearCellSelection();
        cellPlace = next;
        writeCellSel(saved);
      }));
    });
  });
}

export function selectionScope(): OutlineScope | null { return activeSelectionScope; }

// ---------------------------------------------------------------------------
// Multi-block selection (Escape from editing; Shift+Arrows extend) + ops
// ---------------------------------------------------------------------------

const [selAnchor, setSelAnchor] = createSignal<string | null>(null);
const [selFocus, setSelFocus] = createSignal<string | null>(null);
/** One selection gesture; each makes a fresh object. `whole`: the interval is
 * the whole outline (GH #793), which endpoint ids cannot say when a query lists
 * a row twice; `blank` over frozen roots (a pending Cut knows its own gesture),
 * else the ladder's top. `held`: the roots it chose, noted once the outline
 * first changes under it. From then on it selects those roots or nothing;
 * `ended`: nothing any more. Both change in place: the object names the gesture. `may`: whether a command may change
 * them, asked since the first of them was chosen. */
type Choice = { whole?: { blank: boolean }; held?: readonly string[]; ended?: boolean; may?: ReturnType<typeof heldBlocks> };
const [choice, setChoice] = createSignal<Choice>({});
/** The same selection, chosen further; `anew` when it begins with what is shown now. Called before the endpoints move:
 * the guard begins again with the extension when all that was chosen until now still stands. O(1) while nothing came in
 * from outside since, else O(selected roots). */
const choose = (anew: boolean, next: Choice = {}) => setChoice(({ may }) => ({ ...next, may: !anew && may && !may.standing(selectionHold, "tree") ? may : heldBlocks() }));
const [selectionView, setSelectionView] = createSignal<{ id: string; scope: OutlineScope | null; document: Document } | null>(null);

// View topology belongs to the selection, not its moving endpoints. Rebuild
// only when the view/tree changes; keypresses use its index and subtree ends.
let topologyGeneration = 0;
const selectionTopology = createRoot(() => createMemo(() => {
  const view = selectionView();
  const order = view ? selectionOrder(view.id, view.scope) : [];
  const index = new Map<string, number>();
  for (let at = 0; at < order.length; at++) index.set(order[at], at);
  const end = order.map((_, at) => at);
  const previous: number[] = [];
  const stack: number[] = [];
  const stacked = new Map<string, number>();
  const depths = depthsOf(order);
  for (let at = 0; at < order.length; at++) {
    let ancestor: number | undefined;
    for (let parent = node(order[at])?.parent; parent; parent = node(parent)?.parent) {
      ancestor = stacked.get(parent);
      if (ancestor !== undefined) break;
    }
    while (stack.length > (ancestor ?? -1) + 1) {
      const popped = stack.pop()!;
      end[popped] = at - 1;
      stacked.delete(order[popped]);
    }
    stacked.set(order[at], stack.length);
    stack.push(at);
    let prev = at - 1;
    while (prev >= 0 && depths[prev] > depths[at]) {
      const parent = node(order[prev])?.parent;
      const parentAt = parent ? index.get(parent) : undefined;
      if (parentAt === undefined) break;
      prev = parentAt;
    }
    previous.push(prev);
  }
  for (const at of stack) end[at] = order.length - 1;
  return { order, index, end, previous, generation: ++topologyGeneration, duplicates: index.size !== order.length };
}));

function nestedGridRoot(id: string, index: ReadonlyMap<string, number>, scope: OutlineScope | null): boolean {
  if (!blockIsGridView(id)) return false;
  for (let p = node(id)?.parent; p; p = node(p)?.parent) {
    if (!index.has(p)) continue;
    const folded = scope?.collapsed?.(p, !!node(p)?.collapsed) ?? (p !== scope?.forceExpandedRoot && copyFolded(copyIn(null, p)));
    return !folded && blockIsOpaqueSheetView(p);
  }
  return false;
}

// An ordinary outline selection is one interval in visible preorder.
// Keep that interval, rather than enumerating its old contents on every key.
// Repeated query rows need an explicit union of their subtrees; distinct query
// rows use the same interval and ancestor membership as an ordinary outline.
type SelectionState = { choice: Choice; topology: ReturnType<typeof selectionTopology>; lo: number; hi: number;
  exact: { roots: string[]; rootSet: Set<string> } | null };
const selectionState = createRoot(() => createMemo((last?: SelectionState) => {
  const now = selectionInterval();
  // A new gesture chooses from what is shown now: nothing to compare, per key or drag step.
  if (last && last.choice === now.choice && last.topology !== now.topology) now.choice.held ??= heldBy(last);
  const { held, ended } = now.choice;
  if (!held) return now;
  if (!ended) {
    const roots = selectionRoots(now)!;
    if (sameIds(roots, held)) return now;
    const chosen = new Set(held), shown = held.filter(id => !ancestorIn(id, chosen));
    if (sameIds(roots, shown)) return now;
    // While a held row is away (a refresh), nothing is selected, and the selection returns with
    // the old rows. With every held row here, a newcomer or a new order ends it.
    now.choice.ended = shown.every(id => now.topology.index.has(id));
  }
  return { ...now, lo: 0, hi: -1, exact: null };
}));
const heldBy = (state: SelectionState) => { const roots = selectionRoots(state)!; return roots.length ? roots : undefined; };
function ancestorIn(id: string, roots: ReadonlySet<string>): boolean {
  for (let p = node(id)?.parent; p; p = node(p)?.parent) if (roots.has(p)) return true;
  return false;
}

function selectionInterval(): SelectionState {
  const a = selAnchor();
  const f = selFocus();
  const gesture = choice();
  const topology = selectionTopology();
  const { order, index, end, duplicates } = topology;
  const i = a ? index.get(a) : undefined;
  const j = f ? index.get(f) : undefined;
  let lo = 0, hi = -1;
  if (gesture.whole) hi = order.length - 1;
  else if (i !== undefined && j !== undefined) {
    lo = Math.min(i, j);
    let last = order[Math.max(i, j)];
    // An endpoint can be inside a parent the range already selected. Complete
    // that outermost selected parent too, in either direction (GH #262/#941).
    for (let parent = node(last)?.parent; parent; parent = node(parent)?.parent) {
      const at = index.get(parent);
      if (at === undefined || at < Math.min(i, j) || at > Math.max(i, j)) break;
      last = parent;
    }
    hi = end[index.get(last)!];
  } else if (a !== null && a === f && nestedGridRoot(a, index, selectionView()?.scope ?? null)) {
    // A nested grid sits inside an opaque sheet, so page/outline order stops at its
    // enclosing sheet; carry it as a real root of the snapshot in O(1) cached reads.
    return { choice: gesture, topology, lo, hi, exact: { roots: [a], rootSet: new Set([a]) } };
  }
  if (!duplicates) return { choice: gesture, topology, lo, hi, exact: null };
  // O(view rows in range): keep the selected roots only. Membership is an
  // ancestor walk and the descendant list is materialized on demand, so an
  // endpoint step never pays for folded subtrees.
  const roots: string[] = [];
  const rootSet = new Set<string>();
  for (let at = lo; at <= hi; at = end[at] + 1) {
    if (node(order[at]) && !rootSet.has(order[at])) { rootSet.add(order[at]); roots.push(order[at]); }
  }
  // Query rows may list a child before its (folded) parent: keep only roots no
  // selected ancestor already carries, so each block is emitted once.
  if (roots.some((id) => ancestorIn(id, rootSet))) {
    const kept = roots.filter((id) => !ancestorIn(id, rootSet));
    rootSet.clear();
    for (const id of kept) rootSet.add(id);
    roots.splice(0, roots.length, ...kept);
  }
  return { choice: gesture, topology, lo, hi, exact: { roots, rootSet } };
}

/** Subtree ids of `roots` in display preorder; stops and returns null once more
 *  than `limit` ids would be listed, so callers can bound their work. */
function subtreeIds(roots: readonly string[], limit = Infinity): string[] | null {
  const ids: string[] = [];
  const stack = [...roots].reverse();
  while (stack.length) {
    const id = stack.pop()!;
    if (!node(id)) continue;
    // Check the bound before touching the children: O(limit), never O(width).
    if (ids.push(id) + stack.length + node(id).children.length > limit) return null;
    const children = commentsFirst(node(id).children);
    for (let at = children.length - 1; at >= 0; at--) stack.push(children[at]);
  }
  return ids;
}

const selectionSnapshot = createRoot(() => createMemo(() => {
  const state = selectionState();
  const owner = getOwner();
  let ids: Accessor<string[]> | undefined, roots: string[] | undefined;
  const selectedRoots = () => roots ??= selectionRoots(state)!;
  return {
    ids: () => (ids ??= runWithOwner(owner, () => createMemo(() => subtreeIds(selectedRoots())!))!)(),
    roots: selectedRoots,
  };
}));

function selectionRoots(state: ReturnType<typeof selectionState>, limit = Infinity, lo = state.lo, hi = state.hi): string[] | null {
  if (state.exact) return state.exact.roots.length > limit ? null : state.exact.roots;
  const roots: string[] = [];
  for (let at = lo; at <= hi; at = state.topology.end[at] + 1) {
    const id = state.topology.order[at];
    let covered = false;
    // A query can put a selected ancestor after its child. The ancestor
    // carries that child once, regardless of their display positions.
    for (let parent = node(id)?.parent; parent; parent = node(parent)?.parent) {
      const parentAt = state.topology.index.get(parent);
      if (parentAt !== undefined && parentAt >= lo && parentAt <= hi) { covered = true; break; }
    }
    if (covered) continue;
    if (roots.length === limit) return null;
    roots.push(id);
  }
  return roots;
}

/** Selected IDs in display preorder, including every selected parent's hidden
 * descendants. O(1) cached read; O(selected blocks) to materialize after an
 * endpoint change; an already materialized closure follows selected subtree
 * edits. Every selection operation consumes this same closure. */
export function selectedIds(): string[] { return selectionSnapshot().ids(); }
/** The lone selected subtree root, or null. O(1) cached read; materializing
 * changed roots costs O(selected roots), independently of descendant count. */
export function singleSelectedId(): string | null {
  const roots = selectionSnapshot().roots();
  return roots.length === 1 ? roots[0] : null;
}
const selectedMembership = new ChangeKeyRegistry();
function membership(state: ReturnType<typeof selectionState> | null, id: string): boolean {
  // No selection: answer in O(1) and read no ancestry, so ordinary rendering
  // neither walks nor subscribes to every row's parents.
  if (!state || (state.exact ? state.exact.rootSet.size === 0 : state.hi < state.lo)) return false;
  if (state.exact) {
    for (let p: string | null | undefined = id; p; p = node(p)?.parent) if (state.exact.rootSet.has(p)) return true;
    return false;
  }
  for (let p: string | null | undefined = id; p; p = node(p)?.parent) {
    const at = state.topology.index.get(p);
    if (at !== undefined && at >= state.lo && at <= state.hi) return true;
  }
  return false;
}
createRoot(() => {
  let previous: ReturnType<typeof selectionState> | null = null;
  createComputed(() => {
    const next = selectionState();
    // Notify only keys someone reads: walk the changed members or the registered
    // keys, whichever is fewer, so extending past a folded parent never pays for
    // its hidden descendants (advance() on an unread key is a no-op anyway).
    const prev = previous;
    const interval = prev && !prev.exact && !next.exact && prev.topology === next.topology;
    // O(1) visible intervals; enumerate source descendants only up to the reader count.
    const ranges: [number, number][] = interval ? [
      [prev.lo, Math.min(prev.hi, next.lo - 1)], [Math.max(prev.lo, next.hi + 1), prev.hi],
      [next.lo, Math.min(next.hi, prev.lo - 1)], [Math.max(next.lo, prev.hi + 1), next.hi]] : [];
    // Otherwise list both member sets, but give up (and walk the registered keys)
    // once that exceeds the registry: O(min(changed members, read keys)).
    const listed = (state: ReturnType<typeof selectionState> | null) => {
      const roots = state ? selectionRoots(state, selectedMembership.size) : [];
      return roots && subtreeIds(roots, selectedMembership.size);
    };
    let changedIds: Set<string> | null = new Set();
    if (interval) for (const [lo, hi] of ranges) {
      const roots = selectionRoots(next, selectedMembership.size, lo, hi);
      const ids = roots && subtreeIds(roots, selectedMembership.size);
      if (!ids || ids.length + changedIds.size > selectedMembership.size) { changedIds = null; break; }
      for (const id of ids) changedIds.add(id);
    }
    const prevIds = interval ? [] : listed(prev);
    const nextIds = interval || !prevIds ? [] : listed(next);
    batch(() => {
      if (!changedIds || !prevIds || !nextIds) {
        for (const id of [...selectedMembership.keys()]) {
          if (membership(prev, id) !== membership(next, id)) selectedMembership.advance(id);
        }
      } else if (interval) {
        for (const id of changedIds) if (membership(prev, id) !== membership(next, id)) selectedMembership.advance(id);
      } else {
        for (const id of prevIds) if (!membership(next, id)) selectedMembership.advance(id);
        for (const id of nextIds) if (!membership(prev, id)) selectedMembership.advance(id);
      }
    });
    previous = next;
  });
});
export function isSelected(id: string): boolean {
  selectedMembership.read(id);
  // Parent changes must update mounted descendants even when a tree mutation
  // already changed their old ancestry before the membership diff runs.
  return membership(untrack(selectionState), id);
}
// Hierarchical Ctrl/Cmd+A (GH #262): the ancestor whose visible subtree the
// current select-all sequence covers. Any other selection mutation resets it.
let selectAllHead: string | null = null;
// Remember crossed subtree boundaries so reversal can restore a nested anchor
// after an upward step selected its parent. Entries are indices in this topology.
let keyboardPath: number[] = [];
let keyboardTopology: number | null = null;

export function selectBlock(id: string, scope: OutlineScope | null = null, surface = activeSurface() ?? "main") {
  const owner = selectionSurfaces.get(surface);
  endEdit("select-block");
  clearCellSelection();
  if (owner && selectionSurfaces.get(surface) !== owner) return;
  selectedSurfaces = owner ? new Set() : undefined;
  selectedSurfaceKey = owner ? surface : undefined;
  for (let selected = owner; selected; selected = selected.parent) selectedSurfaces!.add(selected);
  activeSelectionScope = scope;
  selectAllHead = null;
  keyboardPath = [];
  keyboardTopology = null;
  batch(() => {
    setSelectionView({ id, scope, document: owner?.document ?? activeWindow().document });
    setSelAnchor(id);
    setSelFocus(id);
    choose(true, { held: [id] });
  });
}

/** A rendered outline and its selection lifetime. */
export interface OutlineSelectionTarget {
  scope: OutlineScope;
  surface: string;
}
export function clearSelection() {
  selectedSurfaces = undefined;
  selectedSurfaceKey = undefined;
  batch(() => { setSelAnchor(null); setSelFocus(null); setSelectionView(null); setChoice({}); });
  activeSelectionScope = null;
  selectAllHead = null;
  keyboardPath = [];
  keyboardTopology = null;
}
function retireSelection() { clearSelection(); clearCellSelection(); }
/** Input in another window than the selection's ends it before that window reads it. O(1). */
export function enterSelectionDocument(document: Document): void {
  const home = untrack(selectionView)?.document ?? cellPlace?.document;
  if (home && home !== document) retireSelection();
}
/** What the user chose: also while a row of it is away, and after a newcomer ended it (`canExtendSelection`). */
function selectionHold(): readonly string[] { return choice().held ?? topSelected(); }
export function clearCellSelection() {
  cellPlace = setCellOrigin(undefined);
  writeCellSel(null);
}

/** Installs a cell selection; the block selection and the edit yield first. It ends once an enclosing embed's
 * text leaves its host, and outlives any other change of that host (its fold, its colour, text beside the embed). */
export function selectCells(sel: SheetSel): void {
  const owner = selectionSurfaces.get(sel.surfaceId);
  clearSelection();
  endEdit("select-block");
  if (owner && selectionSurfaces.get(sel.surfaceId) !== owner) return;
  if (untrack(cellSel)?.surfaceId !== sel.surfaceId) {
    setCellOrigin(owner ?? { document: activeWindow().document, route: undefined });
    cellPlace = untrack(cellHome);
  }
  writeCellSel(sel);
}
/** Extend the current block selection's focus to `id` (mouse-drag / shift-click).
 *  Starts a fresh selection anchored at `id` if none is active. */
export function extendSelectionTo(id: string, scope: OutlineScope | null = activeSelectionScope) {
  clearCellSelection();
  const anew = selAnchor() === null;
  if (anew) {
    activeSelectionScope = scope;
    setSelectionView({ id, scope, document: activeWindow().document });
    setSelAnchor(id);
  }
  if (scope !== activeSelectionScope || !selectionTopology().index.has(id)) return;
  selectAllHead = null;
  keyboardPath = [];
  batch(() => { choose(anew); setSelFocus(id); });
}
export function hasSelection(): boolean { return topSelected().length > 0; }
/** Whether Shift+arrow and Shift+click have a row to extend from: the selection's, also after a newcomer ended it. O(1). */
export function canExtendSelection(): boolean { return hasSelection() || selectionTopology().index.has(selAnchor()!); }
/** The gesture that made the current selection: a new object for each, the same one through an outside change. O(1). */
export const selectionGesture = (): object => choice();
/** Selected subtrees or just their roots, falling back to `pointer` when given, else to a live edit. */
export function commandTargetIds(top = false, pointer?: string): string[] {
  const selected = top ? topSelected() : selectedIds();
  if (selected.length) return selected;
  if (pointer !== undefined) return [pointer];
  const editing = editingId();
  return editing && node(editing) ? [editing] : [];
}
/** What a command writes to: the chosen blocks alone, or them and what stands under them. */
export type Reach = Parameters<ReturnType<typeof heldBlocks>>[1];
/** Whether a command may change the selection: what the user chose still stands, as far down as it writes. If not,
 * the selection ends, after the notice. True with nothing selected. O(selected roots). */
export function selectionStands(reach: Reach): boolean {
  const { may } = choice(), ids = topSelected();
  if (!ids.length || may!(ids, reach)) return true;
  clearSelection();
  return false;
}
/** `commandTargetIds` for a command that writes; null, after the notice, when another program changed what it would
 * write to since the user chose it. */
export function writeTargetIds(top: false, reach: "tree", pointer?: string): string[] | null;
export function writeTargetIds(top: true, reach: Reach, pointer?: string): string[] | null;
export function writeTargetIds(top: boolean, reach: Reach, pointer?: string): string[] | null {
  return selectionStands(reach) ? commandTargetIds(top, pointer) : null;
}
/** What a drag from the bullet of `id` takes, the selection or `id` alone; asked at the drop: null, after the notice, when
 * another program changed one of them since it was chosen. */
export function dragTargets(id: string): () => string[] | null {
  const selected = topSelected(), ids = selected.length ? [...selected] : [id], may = selected.length ? choice().may! : heldBlocks();
  return () => may(ids, "block") ? ids : (clearSelection(), null);
}
/** A menu acts on the whole multi-selection only when opened on a member. */
export function menuTargetIds(id: string): string[] {
  const selected = selectedIds();
  return selected.length > 1 && selected.includes(id) ? selected : [id];
}
/** The blank-space Ctrl/Cmd+A gesture that made the selection, or null. O(1). */
export function blankOutlineSelection(): object | null { const { whole } = choice(); return whole?.blank ? whole : null; }
/** Retire only the gesture that started the pending Cut. O(1). */
export function releaseBlankSelection(gesture: object | null): void {
  if (gesture && gesture === blankOutlineSelection()) clearSelection();
}
/** Capture the current selection. The returned check answers whether a pending
 * Cut still owns it: the same blank gesture (none for an ordinary one) and the
 * same blocks. O(selected) per call. */
export function selectionClaim(): () => boolean {
  const gesture = blankOutlineSelection(), ids = JSON.stringify(selectedIds());
  return () => blankOutlineSelection() === gesture && JSON.stringify(selectedIds()) === ids;
}
export function moveSelection(dir: 1 | -1, extend: boolean) {
  const topology = selectionTopology();
  const { order, index, end, previous } = topology;
  // The end that moves; its row can have gone in an outside change.
  const f = [selFocus(), selAnchor()].find(id => index.has(id!));
  if (!f) return;
  const i = index.get(f)!;
  // Both directions are sibling-subtree steps. Logseq's
  // select-block-up-down/get-next-block-non-collapsed-skip supplies the downward
  // skip; upward promotion also avoids stopping inside the preceding subtree.
  if (keyboardTopology !== topology.generation || keyboardPath.at(-1) !== i) keyboardPath = [i];
  keyboardTopology = topology.generation;
  const prior = keyboardPath.at(-2);
  const reversing = extend && prior !== undefined && Math.sign(i - prior) !== dir;
  // Downward, skip the subtree of the outermost selected ancestor of the focus
  // too (Logseq get-next-block-non-collapsed-skip): Shift+click into a selected
  // parent, then Shift+Down, continues after that parent.
  let skip = i;
  if (extend && !reversing && dir > 0) {
    const a = selAnchor();
    const ai = a ? index.get(a) ?? i : i;
    const lo = Math.min(i, ai), hi = Math.max(i, ai);
    // Only an ancestor inside the selected range counts: query rows may list a
    // folded parent after its child, and that parent is not selected.
    for (let p = node(f)?.parent; p; p = node(p)?.parent) {
      const at = index.get(p);
      if (at === undefined || at < lo || at > hi) break;
      skip = at;
    }
  }
  const ni = reversing ? prior : !extend ? i + dir : dir > 0 ? end[skip] + 1 : previous[i];
  if (ni < 0 || ni >= order.length) return;
  if (!extend) keyboardPath = [];
  else if (reversing) keyboardPath.pop();
  else keyboardPath.push(ni);
  const next = order[ni];
  selectAllHead = null;
  batch(() => {
    choose(!extend);
    setSelFocus(next);
    if (!extend) setSelAnchor(next);
  });
  scrollBlockRowIntoView(next);
}

/** Ctrl/Cmd+A while editing a block, with the block's text already fully
 *  selected: escalate to a block selection covering the block's whole source
 *  subtree, and mark it the head of the hierarchy ladder (GH #262). */
export function selectBlockSubtree(id: string, scope: OutlineScope | null = null, surface?: string) {
  selectBlock(id, scope, surface);
  selectAllHead = id;
}

/** Repeated Ctrl/Cmd+A in block-selection mode: widen the selection one
 *  ancestor level at a time — subtree, parent subtree, …, the whole visible
 *  outline, where it stays (idempotent) — or start the ladder at the current
 *  selection's anchor when no select-all sequence is in progress (GH #262).
 *  With a target (blank-space Ctrl/Cmd+A, GH #793), select that outline whole;
 *  returns false when it has no live rows. */
export function expandBlockSelection(target?: OutlineSelectionTarget): boolean | undefined {
  if (target) {
    // Read the live roots once: a later result refresh must not change what Delete removes.
    const scope = frozenScope(target.scope, [...target.scope.roots]);
    const id = scope.roots.find(id => !!node(id));
    if (!id) return false;
    selectBlock(id, scope, target.surface);
    selectWhole(true);
    return true;
  }
  if (blankOutlineSelection()) return;
  keyboardPath = [];
  const a = selAnchor();
  const f = selFocus();
  if (!a || !f) return;
  const { order, index, end } = selectionTopology();
  // Whole-outline selection is the top of the ladder: a press keeps a live marker
  // and renews an expired one over the current rows. A page body keeps Beta's test.
  if (choice().whole) {
    if (!hasSelection() && order.length) selectWhole();
    return;
  }
  if (order.length < 2) return;
  const { lo, hi } = selectionState();
  if (activeSelectionScope ? lo === 0 && hi === order.length - 1 : a === order[0] && end[index.get(f)!] === order.length - 1) {
    if (activeSelectionScope) selectWhole();
    return;
  }
  let head = selectAllHead;
  if (head === null || !index.has(head)) head = a;
  const idx = index.get(head);
  if (idx === undefined) return;
  // A head whose subtree is fully inside the current selection (exactly or
  // because the user extended past it) is covered: climb from there.
  if (a === head && end[index.get(f)!] >= end[idx]) {
    // This subtree is already fully selected: climb to its parent, or to the
    // whole outline when the head is already a root (within the active scope).
    const parent = node(head)?.parent ?? null;
    if (parent !== null && index.has(parent)) {
      head = parent;
    } else {
      selectAllHead = null;
      selectWhole();
      return;
    }
  }
  batch(() => { choose(false); setSelAnchor(head); setSelFocus(head); });
  selectAllHead = head;
}

const frozenScope = (scope: OutlineScope, roots: string[]): OutlineScope => Object.create(scope, { roots: { value: roots } });
function sameIds(a: readonly string[], b: readonly string[]) { return a === b || (a.length === b.length && a.every((id, at) => id === b[at])); }
/** The whole outline; at the ladder's top a page body (no scope) keeps Beta's endpoints. */
function selectWhole(blank = false) {
  const { order } = selectionTopology();
  const whole = activeSelectionScope ? { blank } : undefined, anew = !hasSelection();
  batch(() => { choose(anew, { whole }); setSelAnchor(order[0]); setSelFocus(order[order.length - 1]); });
}

/** Cycle every non-empty block in the active selection as one document
 * transaction. Each block advances from its own current marker, so a mixed
 * selection stays mixed (plain -> open, open -> active, active -> done). The
 * operation is all-or-nothing across read-only pages and preserves the visual
 * selection for repeated cycling. */
export function cycleSelectionTasks(): boolean {
  const tasks = selectedIds().filter((id) => !!node(id)?.raw.trim());
  return selectionStands("tree") && changeTitle(tasks, ({ marker }) => ({ marker: nextMarker(marker, workflow()) }));
}

/** Keep the active end of a keyboard selection on screen: as the user holds
 *  Arrow / Shift+Arrow past the top or bottom edge, reveal the newly-focused
 *  block. Targets the block's own row (`.block-main`), not the whole `.ls-block`
 *  (which spans its children and could be taller than the viewport), and uses
 *  `block: "nearest"` so it's a no-op while the row is already visible — it only
 *  scrolls when the row crosses an edge, and never recenters mid-page. Run on the
 *  next frame so the focus class is on the DOM before we measure. */
function scrollBlockRowIntoView(id: string) {
  // No-op under the test/headless runtime (no rAF/DOM); only the real webview scrolls.
  if (typeof requestAnimationFrame !== "function" || typeof document === "undefined") return;
  requestFrame(undefined, () => {
    const sel = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(id) : id;
    revealOutlineBlock(id);
    const row = activeWindow().document.querySelector(`.ls-block[data-block-id="${sel}"] > .block-main`)
      ?? queryAllWindows(`.ls-block[data-block-id="${sel}"] > .block-main`);
    row?.scrollIntoView({ block: "nearest" });
  });
}

/** Selected subtree roots. O(1) cached read; O(selected roots) to materialize
 * after an endpoint/tree change, without enumerating their descendants. */
export function topSelected(): string[] { return selectionSnapshot().roots(); }

function selectionRemovalSurvivor(order: readonly string[], first: number, lastEnd: number): string | null {
  for (let i = lastEnd + 1; i < order.length; i++) if (node(order[i])) return order[i];
  for (let i = first - 1; i >= 0; i--) if (node(order[i])) return order[i];
  return null;
}

export function indentSelection() {
  if (selectionStands("block")) indentRoots(topSelected(), activeSelectionScope);
}

export function outdentSelection() {
  if (selectionStands("block")) outdentRoots(topSelected(), activeSelectionScope);
}

export function deleteSelection() {
  // A blank-space selection ends with any removal attempt and leaves no survivor.
  const blank = blankOutlineSelection();
  const scope = activeSelectionScope, surface = selectedSurfaceKey;
  if (!selectionStands("tree")) return;
  const roots = topSelected(), ids = roots.filter((id) => node(id));
  const { order, index, end } = selectionTopology();
  const first = roots[0] ? index.get(roots[0]) : undefined;
  const lastIdx = roots.length ? index.get(roots.at(-1)!) : undefined;
  const lastEnd = lastIdx !== undefined ? end[lastIdx] : undefined;
  if (blank) clearSelection();
  if (!ids.length) return;
  const notice = deleteRoots(ids);
  if (!notice) return;
  const survivor = !blank && first !== undefined && lastEnd !== undefined ? selectionRemovalSurvivor(order, first, lastEnd) : null;
  if (survivor) selectBlock(survivor, scope, surface);
  else clearSelection();
  notice.show();
}

/** GH #764: merge the selected blocks into the first one. Their texts follow in
 *  source preorder, including folded descendants, one line break between them;
 *  the first block keeps its place, its identity and its properties. One
 *  kernel verb (`merge_many`), one undo step, the ordinary save path. The kernel
 *  refuses, changing nothing, when a merged block's referenced `id::` would be
 *  lost (the first block already has one, or an earlier merged block's moved
 *  there), across pages, past the depth cap, and on a read-only page. A caller
 *  vets what a merge must not swallow (queries, embeds, sheets, highlights).
 *  Returns whether anything merged; the merged block stays selected. */
export function mergeSelection(): boolean {
  const ids = selectedIds().filter((id) => node(id));
  if (ids.length < 2) {
    pushToast(msg("selection-merge-needs-two-blocks"), "warn");
    return false;
  }
  const scope = activeSelectionScope;
  const surface = selectedSurfaceKey;
  // A result list orders blocks by the query, not by the outline.
  if (scope?.navOnly) {
    pushToast(msg("selection-merge-not-in-results"), "warn");
    return false;
  }
  const merged = selectionStands("tree") && mergeBlocks(ids);
  if (!merged) return false;
  selectBlock(merged.survivor, scope, surface);
  merged.show();
  return true;
}

/** Public clipboard text for the selected roots, including folded descendants.
 * O(selected subtree bytes). Identity is stripped; collapsed:: follows its preference. */
export function selectionMarkdown(): string {
  const stripCollapsed = copyStripCollapsed();
  return topSelected()
    .map((id) => blockSubtreeMarkdown(id, 0, true, stripCollapsed))
    .join("\n");
}

/** Apply a context heading command to `commandTargetIds(false, pointerId)`: the active selection wins even
 * when the pointer is outside it (GH #240). A mixed writable/read-only selection is an exact no-op. */
export function setSelectionHeading(pointerId: string, state: HeadingState): boolean {
  const ids = writeTargetIds(false, "tree", pointerId);
  return !!ids && changeTitle(ids, { heading: state });
}

/** Move every top-level selected block up/down by one slot, preserving the
 *  selection; at a day boundary the whole group crosses into the adjacent day. */
export async function moveSelectionItems(dir: 1 | -1) {
  const binding = captureBinding();
  if (selectionStands("block")) await moveRoots(binding, topSelected(), dir); // document order: ids[0] topmost, last bottommost
}

/** The selection surface key of a pane's outline. */
export function paneSurface(paneId: string): string {
  return paneId === "main" ? "main" : `pane:${paneId}`;
}

/** The pane id of a pane's outline surface key, or null for non-pane surfaces. */
export function surfacePane(key: string | null | undefined): string | null {
  return key === "main" ? "main" : key?.startsWith("pane:") ? key.slice(5) : null;
}
