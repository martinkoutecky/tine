import { propertyKeyNorm } from "../propertyKey";
import { BUILTIN_HIDE, codeFences, type HidePolicy } from "../text";
import { blockRegions } from "../text/parse";
import type { Span } from "../text/ast";
import { claimedSpan } from "./shown";
import { beyondFinalGlyph, editorProjection, FOREIGN_SOURCE_ATTR, onLineOf, utf8ByteToUtf16Offset, type LineBox } from "./spans";

/** One drawn leaf (a run of text, an image, a rule, a break) and its boxes in document order. */
interface Leaf { node: Node; rects: DOMRect[] }
/** Where a leaf's text comes from, in the offsets the editor shows: character by character (`exact`), or as a whole. */
interface Source { lo: number; hi: number; exact?: (node: Node, offset: number) => number | null }
type Press = Pick<MouseEvent, "clientX" | "clientY" | "target">;

const elementOf = (node: Node) => node.nodeType === 1 ? node as Element : node.parentElement!;
const outside = (at: number, from: number, to: number) => Math.max(from - at, at - to, 0);
const width = (boxes: readonly DOMRect[]) => boxes.reduce((sum, box) => sum + box.width, 0);

/** `content` as the drawing of `raw`, asked both ways: which character a press names, and where a character is drawn
 *  (null for one that is not). Offsets are those of the editor that opens on it. */
export function drawingOf(content: HTMLElement, raw: string, fmt: "md" | "org", hidden: HidePolicy = BUILTIN_HIDE) {
  const view = editorProjection(content, raw, hidden, fmt);
  return { pressed: (press: Press) => pressedPlace(content, raw, fmt, view, press), point: view.point };
}

/** The one answer to "which character of `raw` does this press name?", as an offset in the editor that opens on it.
 *  `content` draws `raw`; the press may lie beside it. A press beside a line names that end of the line, one below
 *  everything the end. What is drawn without a place of its own (a property's value, a macro's text) stands for the piece
 *  of source it was drawn from, and the press names the nearer edge of that piece. Null: it names none, because
 *  another block, page or file is drawn there. The caller fills in nothing.
 *  Reads the layout of the whole block once for each press. */
function pressedPlace(content: HTMLElement, raw: string, fmt: "md" | "org", view: ReturnType<typeof editorProjection>, { clientX: x, clientY: y, target }: Press): number | null {
  // The text's own window: a workspace window is another document.
  const doc = content.ownerDocument as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null }, win = doc.defaultView!;
  const end = view.buffer().length;
  const pressed = content.contains(target as Node) ? elementOf(target as Node) : content;
  const up = (from: Element | null, selector: string) => { const el = from?.closest(selector); return el && content.contains(el) ? el : null; };
  /** The whole drawing of another source that holds `el`, and the element that carries this source's span for it. */
  const foreignRoot = (el: Element) => { let root: Element | null = null; for (let at = up(el, `[${FOREIGN_SOURCE_ATTR}]`); at && at !== content; at = up(at.parentElement, `[${FOREIGN_SOURCE_ATTR}]`)) root = at; return root; };
  const claimOf = (el: Element) => up(foreignRoot(el) ?? el, "[data-so]");
  if (foreignRoot(pressed) && !claimOf(pressed)) return null;
  const hit = doc.caretRangeFromPoint?.(x, y), range = hit && content.contains(hit.startContainer) ? hit : null;
  const card = (el: Element) => foreignRoot(el) ? null : view.card(el);

  // On the text itself nothing else has to be measured: every move of a drag asks this.
  const own = range && card(pressed);
  if (own && own.text.contains(pressed) && own.text.contains(range.startContainer)) return own.bodyStart + own.offset(range);
  const over = range && pressed !== content && elementOf(range.startContainer), claimed = over && !foreignRoot(over) && claimOf(over);
  if (claimed && claimedSpan(claimed)?.exact && claimed.contains(pressed)
    && [...claimed.getClientRects()].some(box => x > box.left && x < box.right && y >= box.top && y <= box.bottom)) return view.at(range!, "click");

  const leaves = drawnLeaves(content);
  if (!leaves.length) { // no layout (a test's document)
    const own = card(pressed);
    return own ? own.bodyStart + own.offset(range) : range && !foreignRoot(elementOf(range.startContainer)) ? view.at(range, "click") : null;
  }

  const edges = ([lo, hi]: Span | readonly [number, number]) => [lo, hi].map(byte => view.toVisible(utf8ByteToUtf16Offset(raw, byte)));
  const spanOf = (el: Element) => edges(claimedSpan(el)!.span);
  /** What a leaf says of its source by itself: null for nothing, "none" for another source's. */
  const said = (leaf: Leaf): Source | "none" | null => {
    const el = elementOf(leaf.node), claim = claimOf(el);
    if (foreignRoot(el)) return claim ? { lo: spanOf(claim)[0], hi: spanOf(claim)[1] } : "none";
    const own = card(el);
    if (own) return { lo: own.bodyStart, hi: own.bodyStart + own.offset(null), exact: (startContainer, startOffset) => own.bodyStart + own.offset({ startContainer, startOffset }) };
    if (claim && claimedSpan(claim)?.exact) return { lo: spanOf(claim)[0], hi: spanOf(claim)[1], exact: (startContainer, startOffset) => view.at({ startContainer, startOffset }, "click") };
    const sum = up(el, ".calc-block > div");
    if (sum && claim) {
      const cells = [...sum.parentElement!.children], row = Math.floor(cells.indexOf(sum) / 3), shown = view.buffer();
      const fence = codeFences(shown, fmt).find(f => f.start === spanOf(claim)[0]), lines = fence && shown.slice(fence.openEnd, fence.closeStart).split("\n");
      if (!fence || !lines || row >= lines.length) return { lo: spanOf(claim)[1], hi: spanOf(claim)[1] };
      const lo = lines.slice(0, row).reduce((at, line) => at + line.length + 1, fence.openEnd), hi = lo + lines[row].length;
      // The line's number stands for its start, the result for its end.
      return sum.classList.contains("calc-in") ? { lo, hi, exact: (node, at) => node.nodeType === 3 ? Math.min(lo + at, hi) : null } : sum.classList.contains("calc-out") ? { lo: hi, hi } : { lo, hi: lo };
    }
    const piece = pieceOf(el, claim);
    if (piece) return { lo: edges(piece)[0], hi: edges(piece)[1] };
    if (!claim || claim.querySelector("[data-so]")) return null;
    const [lo, hi] = spanOf(claim);
    return { lo, hi: lo + view.buffer().slice(lo, hi).trimEnd().length };
  };
  /** A property row and a header chip: the parser knows which text they were drawn from. */
  const pieceOf = (el: Element, claim: Element | null): readonly [number, number] | null | undefined => {
    if (up(el, ".macro-blocks")) return null;
    const row = up(el, ".block-property"), regions = () => blockRegions(raw, fmt);
    if (row) {
      const field = regions().properties.filter(p => propertyKeyNorm(p.key) === row.getAttribute("data-property")).pop();
      return field && (up(el, ".prop-key") ? field.key_range : up(el, ".prop-value") ? field.value_range : [field.value_range[0], field.value_range[0]]);
    }
    if (claim) return null;
    const { header, planning } = regions(), chip = up(el, ".date-chip");
    return up(el, ".block-task-checkbox, .block-marker") ? header.marker_range : up(el, ".block-priority") ? header.priority_range
      : chip && planning.find(p => chip.classList.contains(p.kind.toLowerCase()))?.line;
  };
  const known = new Map<number, Source | "none" | null>(), ask = (i: number) => { if (!known.has(i)) known.set(i, said(leaves[i])); return known.get(i)!; };
  /** The source of leaf `i`: what it says, else the source between its neighbours', within one line. */
  const sourceOf = (i: number): Source | null => {
    const own = ask(i);
    if (own) return own === "none" ? null : own;
    const claim = claimOf(elementOf(leaves[i].node));
    let [lo, hi] = claim ? spanOf(claim) : [0, end], alone = true;
    for (const step of [-1, 1]) for (let j = i + step; j >= 0 && j < leaves.length && (!claim || claim.contains(leaves[j].node)); j += step) {
      let near = ask(j);
      if (!near || near === "none") continue;
      // The neighbour's outermost construct that does not hold this leaf.
      for (let el = claimOf(elementOf(leaves[j].node)); el && !el.contains(leaves[i].node); el = claimOf(el.parentElement ?? content)) near = { lo: Math.min(near.lo, spanOf(el)[0]), hi: Math.max(near.hi, spanOf(el)[1]) };
      if (step < 0) lo = Math.max(lo, near.hi); else hi = Math.min(hi, near.lo);
      alone = false;
      break;
    }
    if (alone) return { lo, hi };
    const text = view.buffer().slice(lo, hi), from = lo + text.search(/[^\n]|$/), line = view.buffer().indexOf("\n", from);
    return { lo: from, hi: Math.max(from, line < 0 ? hi : Math.min(hi, line)) };
  };

  const style = (el: Element) => win.getComputedStyle(el), inline = (el: Element) => /^(inline|contents)/.test(style(el).display);
  const all = leaves.flatMap(leaf => leaf.rects), last = leaves[leaves.length - 1];
  const blockOf = (el: Element) => { while (el !== content && inline(el)) el = el.parentElement!; return el; };
  const rtlAt = (node: Node) => style(blockOf(elementOf(node))).direction === "rtl";
  // The box that was pressed: a cell, a list item, or everything.
  let box = blockOf(pressed);
  while (box !== content && !leaves.some(leaf => box.contains(leaf.node))) box = blockOf(box.parentElement!);
  if (box === content && y > content.getBoundingClientRect().bottom || beyondFinalGlyph(all, x, y, rtlAt(last.node))) return foreignRoot(elementOf(last.node)) && !claimOf(elementOf(last.node)) ? null : end;

  const mine = leaves.flatMap((leaf, i) => box.contains(leaf.node) ? leaf.rects.map(rect => ({ leaf, i, rect })) : []);
  const near = mine.reduce((a, b) => (outside(y, b.rect.top, b.rect.bottom) - outside(y, a.rect.top, a.rect.bottom) || outside(x, b.rect.left, b.rect.right) - outside(x, a.rect.left, a.rect.right)) < 0 ? b : a);
  const drawn = mine.filter(({ rect }) => onLineOf(rect, near.rect)), text = drawn.filter(({ leaf }) => leaf.node.nodeName !== "BR"), line = text.length ? text : drawn;
  const left = Math.min(...line.map(({ rect }) => rect.left)), right = Math.max(...line.map(({ rect }) => rect.right)), rtl = rtlAt(near.leaf.node);
  if (x < left || x > right) return x < left === rtl ? lineEnd() : lineStart();

  const { leaf, i, rect } = line.reduce((a, b) => outside(x, b.rect.left, b.rect.right) < outside(x, a.rect.left, a.rect.right) ? b : a);
  const source = sourceOf(i);
  if (!source) return null;
  const inX = Math.max(rect.left + 0.5, Math.min(rect.right - 0.5, x)), inY = Math.max(rect.top + 1, Math.min(rect.bottom - 1, y));
  if (source.exact) {
    const at = inX === x && inY === y ? range : doc.caretRangeFromPoint?.(inX, inY);
    const named = at && leaf.node.parentNode!.contains(at.startContainer) ? source.exact(at.startContainer, at.startOffset) : null;
    return named ?? (inX < (rect.left + rect.right) / 2 === rtl ? source.hi : source.lo);
  }
  // The nearer edge of all that was drawn from the same piece, in reading order; a formula is not drawn in one.
  const whole = leaves.filter((_, j) => { const other = j === i ? source : sourceOf(j); return other && !other.exact && other.lo === source.lo && other.hi === source.hi; }).flatMap(other => other.rects);
  const formula = up(elementOf(leaf.node), ".katex")?.getBoundingClientRect(), before = whole.slice(0, whole.indexOf(rect));
  const part = formula ? (rtl ? formula.right - inX : inX - formula.left) / formula.width : (width(before) + (rtl ? rect.right - inX : inX - rect.left)) / (width(whole) || 1);
  return part <= 0.5 ? source.lo : source.hi;

  function lineStart() {
    const { leaf: { node }, i } = line[0], source = sourceOf(i);
    if (!source) return null;
    const at = textAt(node, near.rect, "start");
    if (at) return source.exact?.(node, at) ?? source.lo;
    let start = source.exact?.(...boundary(node, 0)) ?? source.lo;
    // A line that begins with a link begins before its bracket.
    for (let el = elementOf(node); el !== content && inline(el) && !leaves.slice(0, i).some(leaf => el.contains(leaf.node)); el = el.parentElement!)
      if (el.hasAttribute("data-so") && !foreignRoot(el)) start = Math.min(start, spanOf(el)[0]);
    return start;
  }
  function lineEnd() {
    const { leaf: { node }, i } = line[line.length - 1], source = sourceOf(i), shown = view.buffer();
    if (!source) return null;
    if (node.nodeName === "BR") return source.lo;
    const at = textAt(node, near.rect, "end");
    let stop = source.exact?.(...boundary(node, at)) ?? source.hi;
    // What is drawn next begins on a later line of the source: only markup is left on this one.
    const next = at === null || at === (node as Text).length ? leaves.findIndex((leaf, j) => j > i && leaf.node.nodeName !== "BR") : i;
    if (next < 0) return end;
    const after = next === i ? null : sourceOf(next), newline = shown.indexOf("\n", stop);
    if (after && newline >= 0 && newline < after.lo) return newline;
    while (shown[stop] !== "\n" && shown[stop - 1] === " ") stop--; // the space the line was broken at
    return stop;
  }
}

/** A place in a leaf: a character of its text, or a side of an element that has none. */
const boundary = (node: Node, at: number | null): [Node, number] => node.nodeType === 3 ? [node, at ?? (node as Text).length]
  : [node.parentNode!, [...node.parentNode!.childNodes].indexOf(node as ChildNode) + (at === 0 ? 0 : 1)];

/** The first or the last character of a text on one of its lines; null where the text itself begins or ends. */
function textAt(node: Node, line: LineBox, edge: "start" | "end"): number | null {
  if (node.nodeType !== 3) return null;
  const { length } = node as Text, range = node.ownerDocument!.createRange(), middle = (line.top + line.bottom) / 2;
  let [lo, hi] = [0, length];
  while (lo < hi) {
    const at = edge === "start" ? lo + hi >> 1 : lo + hi + 1 >> 1;
    range.setStart(node, edge === "start" ? at : 0); range.setEnd(node, edge === "start" ? length : at);
    // WebKit adds an empty box at the end of the line before; only a line break has none but such a box.
    const { data } = node as Text, all = [...range.getClientRects()].filter(box => box.height), wide = all.filter(box => box.width);
    const boxes = wide.length && data[edge === "start" ? at : at - 1] !== "\n" ? wide : all, box = edge === "start" ? boxes[0] : boxes[boxes.length - 1];
    if (edge === "start") { if (!box || box.bottom > middle) hi = at; else lo = at + 1; }
    else if (!box || box.top < middle) lo = at; else hi = at - 1;
  }
  if (edge === "end" && (node as Text).data[lo - 1] === "\n") lo--;
  return lo;
}

/** What `root` draws in its flow, leaf by leaf. A float is drawn hard against the block's edge, and one taller than its
 *  line would own the last line: the text would seem to end at the full width (`{{img … right}}`). Buttons and a code
 *  card's line numbers are no text either. Empty without a layout. */
export function drawnLeaves(root: Element): Leaf[] {
  const doc = root.ownerDocument, range = doc.createRange(), out: Leaf[] = [];
  // jsdom has no line boxes and does not implement this at all.
  if (typeof range.getClientRects !== "function") return out;
  const walk = (node: Node) => {
    if (node.nodeType === 1) {
      const el = node as Element, style = doc.defaultView?.getComputedStyle(el);
      // Positive tests: an environment without a stylesheet answers "" for everything.
      if (style?.float === "left" || style?.float === "right" || style?.position === "absolute" || style?.position === "fixed") return;
      if (el.tagName === "BUTTON" || el.classList.contains("code-gutter")) return;
      if (el.firstChild) { el.childNodes.forEach(walk); return; }
    } else if (node.nodeType !== 3) return;
    range.selectNode(node);
    const rects = [...range.getClientRects()].filter(rect => rect.height);
    if (rects.length) out.push({ node, rects });
  };
  root.childNodes.forEach(walk);
  return out;
}
