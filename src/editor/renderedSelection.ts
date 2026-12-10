import { blockWritable, node as docNode, pageByName, setRaw } from "../document";
import type { LocatedRenderedSelection } from "../render";
import { renderedPointFromEditorOffset } from "../render/spans";
import { BUILTIN_HIDE, joinProps, splitProps, type Edit } from "../text";
import { SELECTION_ACTIONS, type SelectionAction } from "./selectionActions";

/** The editor's selection actions that finish without typing. "Link" leaves a
 *  caret inside `(...)` for the URL, which needs the editor, so it stays there. */
export const renderedSelectionActions: readonly SelectionAction[] = SELECTION_ACTIONS.filter((action) => action.id !== "link");

/** Apply `action` to the target's block text through the normal edit intent.
 *  Returns the resulting editor-visible selection, or null when nothing was
 *  written: the block changed since the selection was read (another surface,
 *  an external reload), it is no longer writable, or the action is a no-op. */
export function applyRenderedSelectionAction(target: LocatedRenderedSelection, action: SelectionAction): Edit | null {
  const node = docNode(target.blockId);
  if (!node || node.raw !== target.raw || !blockWritable(target.blockId)) return null;
  const { visible, hidden } = splitProps(node.raw, BUILTIN_HIDE, target.format);
  const edit = action.apply(visible, target.start, target.end, target.format, target.direction);
  if (edit.text === visible) return null;
  const next = joinProps(edit.text, hidden, target.format, node.raw);
  if (next === node.raw) return null;
  setRaw(target.blockId, next);
  return edit;
}

/** Select editor range [start, end) in a rendered block's content. False when
 *  either end has no byte-exact rendered position (e.g. it now sits inside a
 *  page link); the caller then drops the selection. */
export function selectRenderedRange(root: HTMLElement, blockId: string, start: number, end: number, direction: "forward" | "backward" | "none" | undefined): boolean {
  const node = docNode(blockId);
  if (!node || !root.isConnected || start >= end) return false;
  const format = pageByName(node.page)?.format === "org" ? "org" : "md";
  const from = renderedPointFromEditorOffset(root, node.raw, BUILTIN_HIDE, format, start, "start");
  const to = renderedPointFromEditorOffset(root, node.raw, BUILTIN_HIDE, format, end, "end");
  const selection = root.ownerDocument.getSelection();
  if (!from || !to || !selection) return false;
  if (direction === "backward") selection.setBaseAndExtent(to.node, to.offset, from.node, from.offset);
  else selection.setBaseAndExtent(from.node, from.offset, to.node, to.offset);
  return true;
}
