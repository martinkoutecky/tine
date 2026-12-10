import { blockWritable, formatForBlock, node as docNode } from "../document";
import { calcSource } from "../editor/calc";
import { codeBodyProjection } from "../editor/codeFence";
import { BUILTIN_HIDE, codeFences, splitProps } from "../text";
import {
  FOREIGN_SOURCE_ATTR, clickBeyondRenderedEnd, codeCardOffsetFromRange, editorOffsetFromRenderedRange,
  exactEditorOffsetFromRenderedRange, renderedRangeEndIsOwned,
} from "./spans";

export const RENDERED_BLOCK_ATTR = "data-rendered-block";
const instanceOwners = new WeakMap<Element, string>();
export function noteInstanceOwner(wrapper: Element, owner: string): void {
  instanceOwners.set(wrapper, owner);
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
export type LocatedRenderedSelection = RenderedSourceRange & { readonly [locatedSelection]: "exact" };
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
 * Cost is linear in that block's text and DOM, plus endpoint ancestry. */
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
  if (instanceOwner === undefined) {
    const start = exactEditorOffsetFromRenderedRange(root, range, raw, BUILTIN_HIDE, format, "start");
    const end = exactEditorOffsetFromRenderedRange(root, endPoint, raw, BUILTIN_HIDE, format, "end");
    return start !== null && end !== null && start < end ? { ...answer, [locatedSelection]: "exact", start, end } : null;
  }
  const handoff = { ...answer, [locatedSelection]: "handoff", instanceOwner } as const;
  const { visible } = splitProps(raw, BUILTIN_HIDE, format);
  const card = codeCardBodyAt(root, visible, format, startContainer);
  if (card?.card.contains(endContainer)) {
    const start = card.offset(range), end = card.offset(endPoint);
    return start < end ? { ...handoff, start, end, codeBodyStart: card.bodyStart } : null;
  }
  const from = editorOffsetFromRenderedRange(root, range, raw, BUILTIN_HIDE, format);
  const to = editorOffsetFromRenderedRange(root, endPoint, raw, BUILTIN_HIDE, format);
  if (from === null || to === null) return null;
  const start = Math.min(from, visible.length), end = Math.min(to, visible.length);
  return start < end ? { ...handoff, start, end } : null;
}

/** The code card (`pre.code-block`) in `contentRef` holding `node`, or null, and whether the block renders it from
 *  its own source. A card an embed, a query's results, a block reference's target or a macro's expansion draws
 *  inside the block (under a {@link FOREIGN_SOURCE_ATTR} element) is another source's, never one of this block's
 *  fences. O(depth of `node`). */
function codeCardOf(contentRef: Element, node: Node): { card: Element; own: boolean } | null {
  const el = node.nodeType === Node.ELEMENT_NODE ? node as Element : node.parentElement;
  const card = el?.closest("pre.code-block");
  if (!card || !contentRef.contains(card)) return null;
  for (let up = card.parentElement; up && up !== contentRef; up = up.parentElement) {
    if (up.hasAttribute(FOREIGN_SOURCE_ATTR)) return { card, own: false };
  }
  return { card, own: true };
}

/** The ordinal of `card` among the block's own code cards, in document order. Foreign subtrees and card interiors
 *  are skipped whole, so the cost is the host's own elements before `card`, whatever the foreign sources draw. */
function ownCodeCardIndex(contentRef: Element, card: Element): number {
  let index = 0;
  const walk = (parent: Element): boolean => {
    for (let c = parent.firstElementChild; c; c = c.nextElementSibling) {
      if (c === card) return true;
      if (c.hasAttribute(FOREIGN_SOURCE_ATTR)) continue;
      if (c.tagName === "PRE" && c.classList.contains("code-block")) { index++; continue; }
      if (walk(c)) return true;
    }
    return false;
  };
  walk(contentRef);
  return index;
}

/** The block's own code card holding `target`, with its parser-owned fence: the card's body start in visible
 *  source, and `offset(point)`, a point in the card as a body click maps it (the body's end when the point cannot
 *  be mapped). The card chooses body mode even then. null when `target` is in none of the block's own cards, or
 *  the card has no parser-owned body (GH #489/#510).
 *  Cost: O(visible text) + O(the block's own elements before the card); foreign subtrees are never walked. */
function codeCardBodyAt(
  contentRef: Element,
  visible: string,
  fmt: "md" | "org",
  target: Node,
): { card: Element; bodyStart: number; offset: (point: Pick<Range, "startContainer" | "startOffset"> | null) => number } | null {
  const hit = codeCardOf(contentRef, target);
  if (!hit?.own) return null;
  const card = hit.card;
  const fence = codeFences(visible, fmt).filter(f => f.lang !== "calc")[ownCodeCardIndex(contentRef, card)];
  const projection = fence && codeBodyProjection(visible, fmt, fence.openEnd);
  if (!projection) return null;
  const length = projection.body.length;
  return {
    card,
    bodyStart: projection.open.length,
    offset: point => Math.min((point && codeCardOffsetFromRange(card, point)) ?? length, length),
  };
}

/** Click on rendered block content -> raw caret offset for the editor, placing
 *  the caret WHERE you clicked when lsdoc span data can map the rendered leaf
 *  back through source bytes and hidden props. Anything without trustworthy
 *  span data (chips, macro hosts, parser fallback) returns null and the caller
 *  keeps the old end-of-block behaviour. */
export function renderedClickOffset(contentRef: HTMLElement, raw: string, fmt: "md" | "org", e: MouseEvent): number | null {
  const d = document as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null };
  // GH #489/#510: highlight.js has no inline spans. Find the clicked card's
  // parser-owned fence, then map its rendered body to visible-raw coordinates.
  const visible = splitProps(raw, BUILTIN_HIDE, fmt).visible;
  const range = d.caretRangeFromPoint?.(e.clientX, e.clientY);
  const card = codeCardBodyAt(contentRef, visible, fmt, e.target as Node);
  if (card) return card.bodyStart + card.offset(range ?? null);
  // Another source's code card names none of this block's text: the click opens the block at its end, in source.
  if (codeCardOf(contentRef, e.target as Node)?.own === false) return visible.length;
  // An outside edge can resolve to a nearby code glyph; it still chooses source.
  if (range && codeCardOf(contentRef, range.startContainer)?.card.querySelector(":scope > code")?.contains(range.startContainer)) return visible.length;
  // GH #465: a click in the empty run-out past the last glyph means "the end",
  // whatever the block ends with. Asked before the span map, because a trailing
  // construct with an invisible closing delimiter (`*italic*`) maps that click
  // to a legitimate-looking interior offset just before the delimiter.
  if (clickBeyondRenderedEnd(contentRef, e.clientX, e.clientY)) return splitProps(raw, BUILTIN_HIDE, fmt).visible.length;
  if (!range) return null;
  return editorOffsetFromRenderedRange(contentRef, range, raw, BUILTIN_HIDE, fmt);
}
