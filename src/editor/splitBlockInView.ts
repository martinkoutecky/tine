import { node, splitBlock, type OutlineScope, type PendingEdit, editingId } from "../document";
import { copyIn, isViewRoot, setFolds, type FoldView } from "../actions";
import type { HidePolicy } from "../text";

/** Enter's shared view policy for both editors. Splits after text in a result root insert a child
 * (OG editor.cljs outliner-insert-block!); a split that lands under a result row
 * is revealed in the local fold surface; zoom also keeps a head split inside its root. O(1) root checks plus
 * the existing page-sized split and local fold update; no additional IO.
 * `surface` is the editor's existing navigation scope, null on a primary view.
 * `occurrenceCollapsed` carries the active embed's fold. */
export function splitBlockInView(id: string, offset: number, scope: OutlineScope | null,
  surface: string | null, hidden: HidePolicy, pending: PendingEdit | undefined, collapse: FoldView | null,
  occurrenceCollapsed: boolean | undefined, editorText: string): void {
  const zoom = scope?.forceExpandedRoot === id;
  const result = !!scope?.splitAsChild?.(id);
  splitBlock(id, offset, zoom || result, zoom, surface, hidden, pending, occurrenceCollapsed, undefined, editorText);
  // A result group folds descendants locally (default disclosure), so a split that lands under any of its rows,
  // root or descendant, must be revealed there; so must a split that lands under a folded zoom or card root.
  if ((scope?.splitAsChild || isViewRoot(collapse, id)) && node(editingId() ?? "")?.parent === id && collapse) setFolds([copyIn(collapse, id)], false, "collapse");
}
