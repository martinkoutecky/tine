import { blockWritable, formatForBlock, node as docNode } from "../document";
import { calcSource, BUILTIN_HIDE, type HidePolicy } from "../text";
import {
  clickBeyondRenderedEnd, editorProjection,
  hasForeignSourceWithin, nearestDrawn, renderedRangeEndIsOwned,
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

/** Where a press on a drawn block puts the caret, in the text its editor shows. `exact`: the press named this
 *  character. Otherwise it is only the nearest place known, and nothing may be selected from it. */
export interface PressedPlace { offset: number; exact: boolean }

/** The one answer to "which character does this press name?". `content` draws `raw`; the press may lie outside it.
 *  O(1) layout reads on text; the block's layout once where no character is under the press. */
export function pressedPlace(content: HTMLElement, raw: string, fmt: "md" | "org", e: MouseEvent, hidden: HidePolicy = BUILTIN_HIDE): PressedPlace {
  // The text's own window: a workspace window is another document.
  const d = content.ownerDocument as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null };
  const view = editorProjection(content, raw, hidden, fmt);
  const caretAt = (x: number, y: number) => {
    const range = d.caretRangeFromPoint?.(x, y);
    return range && content.contains(range.startContainer) ? range : null;
  };
  const range = caretAt(e.clientX, e.clientY), target = e.target as Node;
  const end = view.buffer().length;
  // GH #489/#510: highlight.js has no inline spans. Find the clicked card's
  // parser-owned fence, then map its rendered body to visible-raw coordinates.
  const hit = codeCardOf(content, target);
  const card = hit?.own && view.card(hit.card);
  if (card) return { offset: card.bodyStart + card.offset(range), exact: !!range && card.text.contains(range.startContainer) && card.text.contains(target) };
  // Another source's code card names none of this block's text: the click opens the block at its end, in source.
  if (hit?.own === false) return { offset: end, exact: false };
  // GH #465: a click in the empty run-out past the last glyph means "the end",
  // whatever the block ends with. Asked before the span map, because a trailing
  // construct with an invisible closing delimiter (`*italic*`) maps that click
  // to a legitimate-looking interior offset just before the delimiter.
  if (clickBeyondRenderedEnd(content, e.clientX, e.clientY)) return { offset: end, exact: false };
  const named = range && view.at(range, "click");
  if (content.contains(target) && named !== null) return { offset: named, exact: view.exact(range!, target) };
  const near = nearestDrawn(content, view.leaves, e.clientX, e.clientY);
  // Without layout only the pressed element is known.
  if (!near) return { offset: named ?? view.at({ startContainer: target, startOffset: 0 }, "click") ?? end, exact: false };
  if (typeof near === "string") return { offset: near === "start" ? 0 : end, exact: false };
  const beside = caretAt(near.x, near.y);
  return { offset: (beside && view.at(beside, "click")) ?? view.at({ startContainer: near.el, startOffset: 0 }, "click") ?? end, exact: false };
}
