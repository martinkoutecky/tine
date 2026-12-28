import { builtin_macro } from "../interface/wasm/lsdoc_wasm.js";
import { msg } from "../i18n";
import {
  blockHasFoldableBody,
  buildClipboardPayload,
  blockHasPageEmbed,
  blockHasQueryBody,
  blockIsGridView,
  graphRewriteFrozen,
  insertEmptyChildBlock,
  formatForBlock,
  insertOutlineAfter,
  insertOutlineBefore,
  loadedPage,
  pasteClipboardPayload,
  setCollapsed,
  withUndoUnit,
  blockProperty,
  blockWritable,
  setBlockProperty,
  node as docNode,
  type ClipboardPayloadSlot,
} from "../document";
import { collapseCommandRow, commandTargetIds, writeTargetIds, copiesIn, copyIn, embedView, folded, hasSelection, isViewRoot, mergeSelection, queryResultFolds, queryResultLists, selectedIds, setFolds, type FoldCopy, type FoldView } from "../actions";
import { openSwitcher } from "../ui";
import { current } from "../navigation";
import { editingId, editingSurface, endEdit, startEditing, isAnnotationBlock } from "../document";
import { graphMeta } from "../graphSession";
import { pushToast } from "../toasts";
import { copyBlockLink } from "../actions/blockLinkCopy";
import { activeElement, isElementTag, selectionOf } from "../windowRealm";
import { soleBlockMacro } from "../text/parse";
import { embedHostSource, selectionText } from "../render";

// ---------------------------------------------------------------------------
// Keyboard block commands (R2 B1). Each acts on the block selection when there
// is one (visible order), else on the block being edited, so a chord works from
// either mode. None has a default binding (OG binds none of them); each is a
// palette command and rebindable in Settings > Keyboard shortcuts.
// ---------------------------------------------------------------------------

/** GH #576: copy `((uuid))` for every selected block (or the edited block), the
 *  selection-mode twin of builtin Mod+C. Same door as the context menu's "Copy
 *  block refs": ids are saved first, several refs are Markdown bullets in
 *  visible order. */
export function copyTargetBlockRefs(): boolean {
  const ids = writeTargetIds(false, "tree");
  if (!ids) return false;
  if (!ids.length) {
    pushToast(msg("block-ref-actions-select-blocks-or-edit-one-to-copy-their"), "warn");
    return false;
  }
  void copyBlockLink(ids, "ref");
  return true;
}

const hasWritableAuthor = (id: string) => blockWritable(id) && blockProperty(id, "tine.author") !== null;

/** First writable authored target, or null when Remove author is unavailable.
 * Uses complete selected subtrees, else the editor; an explicit list is the
 * context menu's selection/pointer scope. O(target property bytes) worst case,
 * stopping at the first match; selection topology is owned by selectedIds(). */
export function removeAuthorTarget(ids?: readonly string[]): string | null {
  return (ids ?? commandTargetIds()).find(hasWritableAuthor) ?? null;
}

/** The one "Remove author" action, for the block context menu and its command:
 * leaves the editor and clears writable authored targets through the property
 * batch (one undo, one guarded save per changed page). With no such target
 * (the palette lists the command always, GH #918) it only says so: no write,
 * and the editor stays as it was. O(target/page bytes). */
export function removeAuthor(ids: readonly string[] | null = writeTargetIds(false, "tree")): void {
  if (!ids) return;
  const targets = ids.filter(hasWritableAuthor);
  if (!targets.length) {
    pushToast(msg("block-ref-actions-select-an-authored-block-to-remove"), "warn");
    return;
  }
  endEdit("select-block");
  setBlockProperty(targets, "tine.author", null);
}

function ancestorsIn(id: string, set: ReadonlySet<string>): boolean {
  for (let parent = docNode(id)?.parent ?? null; parent; parent = docNode(parent)?.parent ?? null) {
    if (set.has(parent)) return true;
  }
  return false;
}

/** GH #379: copy the target block(s), children included, directly beside them. Fresh
 *  ids (an `id::` already owned by a live block is never copied), one undo step.
 *  The caret follows the copy when a single block is being edited, so repeated
 *  presses stack duplicates. Returns the first inserted root above, or the last below. */
export async function duplicateTargetBlocks(side: "below" | "above" = "below"): Promise<string | null> {
  const roots = writeTargetIds(true, "block");
  if (!roots?.length) return null;
  const last = side === "above" ? roots[0] : roots[roots.length - 1];
  const wasEditing = !hasSelection() && editingId() === last;
  const payload = buildClipboardPayload(roots);
  if (!payload) {
    pushToast(msg("block-ref-actions-too-much-selected-to-duplicate"), "error");
    return null;
  }
  const lastNode = docNode(last)!;
  const emptyLeaf = lastNode.children.length === 0 && lastNode.raw.trim() === "";
  let created: string | null;
  if (side === "above" || emptyLeaf) {
    // A paste into an empty leaf REPLACES it, which would swallow the copy.
    created = (side === "above" ? insertOutlineBefore : insertOutlineAfter)(last, payload.blocks.map(function toOutline(b): { raw: string; children: ReturnType<typeof toOutline>[] } {
      return { raw: b.raw, children: b.children.map(toOutline) };
    }));
  } else {
    const slot: ClipboardPayloadSlot = { ...payload, op: "copy", generation: 0, graph: graphMeta()?.root ?? "", text: "" };
    created = await pasteClipboardPayload(last, slot);
  }
  if (created && wasEditing && docNode(created)) startEditing(created, docNode(created)!.raw.length, null, editingSurface());
  return created;
}

/** GH #634: append an empty child to the target block and edit it. Reaches
 *  places Enter+Tab cannot (an embedded block with no children: Enter makes a
 *  sibling outside the embed). A collapsed target opens so the child shows. */
export function insertChildIntoTarget(): string | null {
  const id = writeTargetIds(true, "block")?.at(-1);
  const n = id ? docNode(id) : undefined;
  if (!id || !n) return null;
  // A zoom or card root opens in its view; its file fold is the page's.
  const row = collapseCommandRow(id), viewRoot = row && isViewRoot(row.surface, row.id) ? row.surface : undefined;
  const child = withUndoUnit("insert-child-block", [n.page], () => {
    if (!viewRoot && docNode(id)!.collapsed) setCollapsed(id, false);
    return insertEmptyChildBlock(id, docNode(id)!.children.length);
  });
  if (child && viewRoot) setFolds([copyIn(viewRoot, id)], false, "collapse");
  if (!child) return null;
  startEditing(child, 0, null, editingSurface());
  return child;
}

/** GH #764: merge the selected blocks into the first one (palette and keymap
 *  only). Blocks whose meaning lives in their whole text or their children are
 *  refused whole, not flattened into a paragraph: a query, a page or block
 *  embed, a sheet and a PDF highlight. Everything else is the kernel's
 *  `merge_many` (`mergeSelection`). */
export function mergeSelectedBlocks(): boolean {
  const ids = selectedIds();
  for (const id of ids) {
    const n = docNode(id);
    if (!n) continue;
    const format = formatForBlock(id);
    if (blockHasQueryBody(id) || blockHasPageEmbed(id) || blockIsGridView(id)
      || builtin_macro(soleBlockMacro(n.raw, format)?.name ?? "") === "embed" || isAnnotationBlock(n.raw, format)) {
      pushToast(msg("selection-merge-special-blocks"), "warn");
      return false;
    }
  }
  return mergeSelection();
}

/** How the fold commands (GH #525 / #696 one level, GH #794 set depth) see the
 *  tree under their targets: which rows answer through a local surface (embed
 *  rows, query result groups), what counts as folded, and each block's visible
 *  children. GH #792: a query block's children are its result rows (and any
 *  outline children); the rows fold through their group's local surface, never
 *  the file. */
interface FoldWalk {
  /** The command targets (empty when the command falls back to the page's roots). */
  parents: string[];
  pageRoots: string[] | null;
  copyOf: (id: string) => FoldCopy;
  /** Whether the row has a body a fold hides. */
  foldable: (id: string) => boolean;
  children: (ids: string[]) => string[];
  /** GH #1004: the query hosts whose result lists the last `children()` call
   *  entered, and every one the walk entered. Transient, per command. */
  lastHosts: Set<string>;
  walkedHosts: Set<string>;
}

/** A block menu's own targets, and the drawn row it was opened on when no selection or caret names one. */
export interface FoldTargets { ids: readonly string[]; row?: { id: string; surface: FoldView } }

function foldWalk(pageFallback: boolean, given?: FoldTargets): FoldWalk | null {
  let parents = given ? [...given.ids] : writeTargetIds(true, "tree");
  if (!parents) return null;
  let pageRoots: string[] | null = null;
  if (!parents.length) {
    if (!pageFallback) return null;
    const route = current().route();
    pageRoots = route.kind === "page" ? [...(loadedPage(route.name)?.roots ?? [])] : null;
    if (!pageRoots) return null;
    parents = [];
  }
  const row = parents.length ? given?.row ?? collapseCommandRow(parents[0]) : undefined;
  // A zoom or card root answers for its own row only; its other rows are the file's.
  const viewRoot = row && isViewRoot(row.surface, row.id) ? row : undefined;
  const rootView = viewRoot ? undefined : row?.surface;
  // A selected whole-block embed host folds its visible root row (D-20261030-EMB).
  if (row) parents = parents.map((id, i) => i === 0 ? row.id : id);
  // Result rows answer to the group that shows them, and so do their descendants.
  const rowView = new Map<string, FoldView>();
  const viewOf = (id: string): FoldView | undefined => rowView.get(id) ?? rootView;
  // GH #1032: a whole-block embed host listed from an ordinary outline stands
  // as its source's root row, and answers through embedView as its arrow does.
  // A row some view answers for (a query result) keeps that view's answer.
  const embedSource = new Map<string, string>();
  const sourceOf = (id: string) => viewOf(id) ? undefined : embedSource.get(id);
  const standAsRoot = (id: string) => {
    const source = embedHostSource(id);
    if (source) embedSource.set(id, source);
  };
  const readers = new Map<FoldView | null, ReturnType<typeof copiesIn>>();
  const readerFor = (v: FoldView | null) => { let r = readers.get(v); if (!r) readers.set(v, r = copiesIn(v)); return r; };
  const copyOf = (id: string): FoldCopy => {
    const src = sourceOf(id);
    return src ? copyIn(embedView(id, src), src) : readerFor((id === viewRoot?.id ? viewRoot.surface : viewOf(id)) ?? null)(id);
  };
  const foldable = (id: string) => blockHasFoldableBody(sourceOf(id) ?? id);
  pageRoots?.forEach(standAsRoot);
  let lastHosts = new Set<string>();
  const walkedHosts = new Set<string>();
  const children = (ids: string[]) => {
    const out = new Set<string>();
    lastHosts = new Set();
    for (const id of ids) {
      if (queryResultLists(id)) { lastHosts.add(id); walkedHosts.add(id); }
      const own = rowView.get(id);
      for (const child of docNode(id)?.children ?? []) {
        if (own && !rowView.has(child)) rowView.set(child, own);
        if (!viewOf(child)) standAsRoot(child);
        out.add(child);
      }
      for (const group of queryResultFolds(id)) for (const row of group.roots()) {
        if (!docNode(row)) continue;
        if (!rowView.has(row)) rowView.set(row, group.surface);
        out.add(row);
      }
    }
    return [...out];
  };
  return { parents, pageRoots, copyOf, foldable, children, get lastHosts() { return lastHosts; }, walkedHosts };
}

/** GH #525 / #696: collapse immediate children; expand the first level with
 *  folded non-leaves, starting at the immediate children. The target opens so
 *  the result shows. Without a target, start at the page's top-level blocks. */
export function setTargetChildrenCollapsed(collapsed: boolean): boolean {
  const walk = foldWalk(true);
  if (!walk) return false;
  const { parents, pageRoots, copyOf, foldable, children } = walk;
  const isFolded = (id: string) => !!docNode(id) && foldable(id) && folded(copyOf(id));
  // GH #696: one level includes the targets themselves. Collapse folds the
  // children first and the targets once no child is left open; it never opens
  // a target. Expand opens a folded target alone before reaching its children.
  let opened: string[] = [];
  let level: string[];
  // GH #1004: whether `level` is what the last `children()` call returned.
  let levelIsChildren = !collapsed;
  if (pageRoots) level = pageRoots;
  else if (collapsed) {
    const open = parents.filter((id) => foldable(id) && !folded(copyOf(id)));
    const kids = children(open);
    levelIsChildren = kids.some((id) => foldable(id) && !folded(copyOf(id)));
    level = levelIsChildren ? kids : open;
  } else {
    opened = parents.filter(isFolded);
    level = opened.length ? [] : children(parents);
  }
  if (!collapsed && !opened.length) {
    // Breadth first: one press changes one depth across every target. Leaves
    // never stop the search; all changes still use the existing undo/save path.
    while (level.length && !level.some(isFolded)) level = children(level);
  }
  const touched = [...opened, ...level];
  if (!touched.some((id) => docNode(id)?.page)) return false;
  const target = opened.length ? false : collapsed;
  const tag = collapsed ? "collapse-children" : "expand-children";
  const copies = (opened.length ? opened : level).filter((id) => foldable(id) && folded(copyOf(id)) !== target).map(copyOf);
  const applied = copies.length ? setFolds(copies, target, tag) : !graphRewriteFrozen();
  // A press on another level (the query itself, or below its results) leaves the results as they are, drawn or not.
  if (applied && levelIsChildren) for (const host of walk.lastHosts) {
    for (const list of queryResultLists(host) ?? []) list.pressed(collapsed);
  }
  return true;
}

/** GH #1022 "Collapse (one level)": fold the deepest open level under the target blocks, the blocks themselves last,
 *  never their siblings; with none in play the deepest open level of the page (OG editor.cljs `collapse!`). Only rows
 *  that are drawn count, so not those under a fold; results not drawn yet follow the drawn ones. One undo step.
 *  Returns whether anything folded. O(loaded blocks under the targets). */
export function collapseDeepestLevel(given?: FoldTargets): boolean {
  const walk = foldWalk(true, given);
  if (!walk) return false;
  const { parents, pageRoots, copyOf, foldable, children } = walk;
  const set = new Set(parents), seen = new Set<string>();
  let level = pageRoots ?? parents.filter((id) => !ancestorsIn(id, set));
  let hosts: string[] = [], deepest: string[] = [], deepestHosts: string[] = [];
  while (level.length) {
    // A query can answer with a block above it, so a row is walked once.
    const open = level.filter((id) => !seen.has(id) && !!docNode(id) && foldable(id) && !folded(copyOf(id)));
    for (const id of level) seen.add(id);
    if (open.length) { deepest = open; deepestHosts = hosts; }
    level = children(open);
    hosts = [...walk.lastHosts];
  }
  if (!deepest.length || !setFolds(deepest.map(copyOf), true, "collapse-one-level")) return false;
  for (const host of deepestHosts) for (const list of queryResultLists(host) ?? []) list.pressed(true);
  return true;
}

/** GH #794: show each target down to `depth`. The target is level 0; levels
 *  0 to depth-1 are opened and the blocks at level `depth` are folded, so depth
 *  0 folds the target and depth 2 shows children with their grandchildren folded.
 *  Levels below `depth` are hidden by the fold above them and are left alone,
 *  expanded or not. Only blocks whose state differs are written, in one undo
 *  step through the same door as the one-level commands (#696). Result rows of
 *  a query and block embeds fold through their own surfaces, as there. A
 *  descendant that is not loaded has no children to walk and is skipped.
 *  Returns whether anything changed; nothing selected or edited is a no-op. */
export function setTargetDepth(depth: number): boolean {
  const walk = foldWalk(false);
  if (!walk) return false;
  const { parents, copyOf, foldable, children } = walk;
  // A selection holds a block and its visible descendants: depth is relative to
  // the topmost selected blocks, so a nested selected block is not a second root.
  const set = new Set(parents);
  let level = parents.filter((id) => !ancestorsIn(id, set));
  const openIds: string[] = [], closeIds: string[] = [];
  const visit = (ids: string[], collapsed: boolean) => {
    for (const id of ids) {
      if (docNode(id) && foldable(id) && folded(copyOf(id)) !== collapsed) (collapsed ? closeIds : openIds).push(id);
    }
  };
  for (let n = 0; n < depth && level.length; n++) {
    visit(level, false);
    level = children(level);
  }
  visit(level, true);
  if (!openIds.length && !closeIds.length) return false;
  const applied = setFolds(
    [...openIds.map((id): [FoldCopy, boolean] => [copyOf(id), false]), ...closeIds.map((id): [FoldCopy, boolean] => [copyOf(id), true])],
    "set-depth",
  );
  if (applied) for (const host of walk.walkedHosts) for (const list of queryResultLists(host) ?? []) list.pressed(undefined);
  return true;
}

/** The Set depth commands' door: with no block selected or edited, say what they need. */
export function runSetDepth(depth: number): boolean {
  if (!commandTargetIds().length) {
    pushToast(msg("block-ref-actions-select-blocks-or-edit-one-to-set-depth"), "warn");
    return false;
  }
  return setTargetDepth(depth);
}

/** The text a "search for selection" command should look up: the focused block
 *  editor's selection, else the rendered text selection. */
export function selectedTextForSearch(): string {
  const active = activeElement();
  if (isElementTag(active, "textarea") || isElementTag(active, "input")) {
    const el = active as HTMLTextAreaElement;
    return el.value.slice(el.selectionStart ?? 0, el.selectionEnd ?? 0).trim();
  }
  return selectionText(selectionOf()).trim();
}

/** GH #633: open the search switcher with the selected text filled in (plain
 *  search when nothing is selected). */
export function searchSelectedText(): void {
  const text = selectedTextForSearch().replace(/\s+/g, " ");
  openSwitcher({ prefill: text });
}
