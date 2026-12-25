import { blockWritable, formatForBlock, node as docNode } from "../document";
import { calcSource, BUILTIN_HIDE } from "../text";
import {
  editorProjection,
  hasForeignSourceWithin, renderedRangeEndIsOwned,
} from "./spans";

export const RENDERED_BLOCK_ATTR = "data-rendered-block";
const instanceOwners = new WeakMap<Element, string>();
export function noteInstanceOwner(wrapper: Element, owner: string): void {
  instanceOwners.set(wrapper, owner);
}
/** The instance that draws this row, as `startEditing` names it. */
export function instanceOwnerOf(row: Element): string | undefined {
  const wrapper = row.querySelector(":scope > .block-main > .block-content-wrapper");
  return wrapper ? instanceOwners.get(wrapper) : undefined;
}

const locatedSelection = Symbol("located rendered selection");
type RenderedSourceRange = Readonly<{
  root: HTMLElement;
  blockId: string;
  raw: string;
  format: "md" | "org";
  start: number;
  end: number;
  direction: "forward" | "backward";
}>;
export type LocatedRenderedSelection = RenderedSourceRange & Readonly<{
  [locatedSelection]: "exact";
  hasSelectedText: boolean;
}>;
type RenderedSelectionHandoff = RenderedSourceRange & Readonly<{
  [locatedSelection]: "handoff";
  instanceOwner: string;
  /** Handoff within one code card uses body offsets and names its start in the block. */
  codeBodyStart?: number;
}>;

type ExactSelection = { mode?: "exact"; blockId?: string };
type HandoffSelection = { mode: "handoff"; editingBlockId: string | null };

function contentAt(node: Node): HTMLElement | null {
  const element = node.nodeType === Node.ELEMENT_NODE ? node as Element : node.parentElement;
  return element?.closest<HTMLElement>(`[${RENDERED_BLOCK_ATTR}]`) ?? null;
}

/** Containment alone also serves the toolbar's blur rule for read-only and code blocks. */
export function renderedSelectionRoot(selection: Selection | null): HTMLElement | null {
  if (!selection || selection.rangeCount !== 1 || selection.isCollapsed) return null;
  const range = selection.getRangeAt(0);
  const root = contentAt(range.startContainer);
  return root === contentAt(range.endContainer) ? root : null;
}

/** Two endpoints in one live block, in editor coordinates. Handoff may snap to
 * an authored construct's edge because the editor shows the range before a write.
 * Charge endpoint ancestry, leaf walks and the sum of mapped run lengths. */
export function locateRenderedSelection(selection: Selection | null, query?: ExactSelection): LocatedRenderedSelection | null;
export function locateRenderedSelection(selection: Selection | null, query: HandoffSelection): RenderedSelectionHandoff | null;
export function locateRenderedSelection(
  selection: Selection | null, query: ExactSelection | HandoffSelection = {},
): LocatedRenderedSelection | RenderedSelectionHandoff | null {
  const root = renderedSelectionRoot(selection);
  if (!root || !selection) return null;
  const blockId = root.getAttribute(RENDERED_BLOCK_ATTR)!;
  const snap = query.mode === "handoff";
  if (snap ? blockId === query.editingBlockId : query.blockId !== undefined && blockId !== query.blockId) return null;
  const instanceOwner = snap && root.parentElement ? instanceOwners.get(root.parentElement) : undefined;
  if (snap && instanceOwner === undefined) return null;
  const node = docNode(blockId);
  if (!node || !blockWritable(blockId)) return null;
  const range = selection.getRangeAt(0);
  const { startContainer, startOffset, endContainer, endOffset } = range;
  if (!renderedRangeEndIsOwned(root, startContainer, snap) || !renderedRangeEndIsOwned(root, endContainer, snap)) return null;
  const raw = node.raw;
  if (calcSource(raw) !== null) return null;
  const format = formatForBlock(blockId);
  const direction = selection.anchorNode === startContainer && selection.anchorOffset === startOffset ? "forward" : "backward";
  const endPoint = { startContainer: endContainer, startOffset: endOffset };
  const answer = { root, blockId, raw, format, direction } as const;
  const view = editorProjection(root, raw, BUILTIN_HIDE, format);
  if (instanceOwner === undefined) {
    const start = view.at(range, "start");
    const end = view.at(endPoint, "end");
    if (start === null || end === null || start >= end) return null;
    // The native string omits emoji drawn as images.
    const hasSelectedText = !!selection.toString().trim()
      || ((startContainer !== endContainer || startContainer.nodeType !== Node.TEXT_NODE)
        && !!range.cloneContents().querySelector("img.emoji"));
    return { ...answer, [locatedSelection]: "exact", start, end, hasSelectedText };
  }
  const handoff = { ...answer, [locatedSelection]: "handoff", instanceOwner } as const;
  const hit = codeCardOf(root, startContainer);
  const card = hit?.own && hit.card.contains(endContainer) && view.card(hit.card);
  if (card) {
    const start = card.offset(range), end = card.offset(endPoint);
    return start < end ? { ...handoff, start, end, codeBodyStart: card.bodyStart } : null;
  }
  const start = view.at(range, "handoff"), end = view.at(endPoint, "handoff");
  return start !== null && end !== null && start < end ? { ...handoff, start, end } : null;
}

/** The code card holding the point and whether it belongs to the host. */
function codeCardOf(contentRef: Element, node: Node): { card: Element; own: boolean } | null {
  const element = node.nodeType === Node.ELEMENT_NODE ? node as Element : node.parentElement;
  const card = element?.closest("pre.code-block");
  if (!card || !contentRef.contains(card)) return null;
  const parent = card.parentElement;
  return { card, own: !parent || !hasForeignSourceWithin(contentRef, parent) };
}

/** Where `root` draws a place of its source: the inverse of `pressedPlace`. Null for one it does not draw. */
export const drawnPoint = (root: HTMLElement, raw: string, fmt: "md" | "org", offset: number, edge: "start" | "end") =>
  editorProjection(root, raw, BUILTIN_HIDE, fmt).point(offset, edge);
