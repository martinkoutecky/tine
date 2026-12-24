import { createEffect, onCleanup, untrack } from "solid-js";
import { graphConfig } from "../graphSession";
import { pageIdentityKey } from "../pageIdentity";
import { block_reference_names } from "../interface/wasm/lsdoc_wasm.js";
import { canIndentBlock, childIds, pageRoots, nextVisible, formatForBlock, node as docNode, pageEditable, threadRootOf } from "../document";
import { clearSelection, indentSelection, outdentSelection } from "./selection";
import { attachBlockSwipe, swipeDisabledByTags, type BlockSwipeAction } from "./blockSwipe";
import { selectAtPosition, type RowPosition } from "./embedRowHost";
import { dispatchFocusedEditorCommand, focusedEditorCommandBridge } from "./editorCommandBridge";
import { touchGestures } from "../inputCapability";
import type { Format } from "../text/ast";
import { openContextMenu } from "../ui";

/** A block's own refs for OG's `:mobile :gestures/disabled-in-block-with-tags`,
 *  case-folded: OG's `with-page-refs` joins headline tags, references, property
 *  keys, the task marker and the priority. That is the reference evidence's one
 *  answer (`reference_evidence/walk.rs`, compiled into wasm): one parse of `raw`
 *  plus one per property value or macro argument. */
export function swipeRefNames(raw: string, format: Format): string[] {
  return [...new Set(block_reference_names(raw, format === "org").map(pageIdentityKey))];
}

export interface BlockRowSwipeDeps {
  /** The block the row's position belongs to: a whole-block embed's root row
   *  stands for its host (D-20261030-EMB). */
  position(): RowPosition;
  /** The block whose editor this row mounts. */
  editorId: string;
  /** This drawn copy, as `startEditing` names it. */
  owner?: string;
  editing(): boolean;
  readOnly(id: string): boolean;
}

/** The block-row swipe for the current owner, following the input capability:
 *  attached while a touch input exists, detached (every listener and any cue
 *  removed) when it goes away, re-attached when it returns (D-20261018-W1: a
 *  touch laptop or convertible changes mode while the row stays mounted). One
 *  computation per row, as the former mount-time wiring was. */
export function followBlockSwipe(row: HTMLElement, deps: BlockRowSwipeDeps): void {
  createEffect(() => {
    if (!touchGestures()) return;
    untrack(() => onCleanup(wireBlockSwipe(row, deps)));
  });
}

/** Runs a block-row swipe through the commands the keyboard and the selection
 *  toolbar already use, so it is undoable and obeys the same refusals
 *  (read-only pages, first sibling, depth limit, scope roots). Indent/outdent
 *  while the block is being edited go through the focused editor's own
 *  `editor/indent` / `editor/outdent` (commit-then-move, caret kept); on a
 *  resting row the block is selected, moved by `indentSelection` /
 *  `outdentSelection` and deselected. The OG "action bar" is Tine's block
 *  context menu opened at the release point on the selected block.
 *
 *  Cue availability uses the existing document reads: previous sibling and
 *  the kernel's indent verb (canIndentBlock) for indent, parent/scope-root for
 *  outdent. The first revealed indent cue costs O(page blocks + visible scope);
 *  cached for that gesture.
 *  Returns the cleanup; a no-op without a touch input. */
export function wireBlockSwipe(row: HTMLElement, deps: BlockRowSwipeDeps): () => void {
  return attachBlockSwipe(row, {
    enabled: touchGestures(),
    // OG `:mobile :gestures/disabled-in-block-with-tags`, read at touchstart so
    // a config edit applies to the next touch. Refs come from the one lsdoc
    // parse of each ancestor block (never a regex over raw text).
    disabledByTags: (el) =>
      swipeDisabledByTags(
        el,
        graphConfig().mobile_gestures_disabled_in_block_with_tags.map(pageIdentityKey),
        (blockId) => {
          const block = docNode(blockId);
          if (!block) return [];
          return swipeRefNames(block.raw, formatForBlock(blockId));
        },
      ),
    editing: deps.editing,
    cueAllowed(action) {
      const { id, scope } = deps.position();
      if (deps.readOnly(id)) return false;
      const block = docNode(id);
      if (!block || !pageEditable(block.page)) return false;
      if (deps.editing() && focusedEditorCommandBridge()?.blockId !== deps.editorId) return false;
      if (action === "actions") return true;
      if (threadRootOf(id) !== null) return false;
      if (action === "outdent") return block.parent !== null && scope?.forceExpandedRoot !== block.parent;
      const siblings = block.parent === null ? pageRoots(block.page) : childIds(block.parent);
      const index = siblings.indexOf(id);
      if (index <= 0 || (scope && nextVisible(siblings[index - 1], scope) === null)) return false;
      return canIndentBlock(id);
    },
    run(action: BlockSwipeAction, x: number, y: number) {
      const position = deps.position();
      if (deps.readOnly(position.id)) return;
      if (deps.editing()) {
        if (focusedEditorCommandBridge()?.blockId !== deps.editorId) return;
        if (action === "indent") dispatchFocusedEditorCommand("editor/indent");
        else if (action === "outdent") dispatchFocusedEditorCommand("editor/outdent");
        // The action menu from an editing row opens on the same block; the
        // editor stays as it is (the menu is a transient layer above it).
        else openContextMenu(x, y, position.id, deps.owner);
        return;
      }
      if (action === "actions") {
        selectAtPosition(position);
        openContextMenu(x, y, position.id, deps.owner);
        return;
      }
      selectAtPosition(position);
      if (action === "indent") indentSelection();
      else outdentSelection();
      clearSelection();
    },
  });
}
