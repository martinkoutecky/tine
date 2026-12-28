import { propertyKeyNorm } from "../propertyKey";
import { BUILTIN_HIDE, type HidePolicy } from "../text";
import { blockRegions } from "../text/parse";
import type { Span } from "../text/ast";
import { claimedSpan, utf16ToUtf8ByteOffset, type Boundary } from "./shown";
import { RENDERED_BLOCK_ATTR } from "./renderedSelection";
import { beyondFinalGlyph, editorProjection, FOREIGN_SOURCE_ATTR, onLineOf, type LineBox } from "./spans";

type Edge = "start" | "end";
/** One drawn leaf: a run of text, an image, a formula, a rule, a break, an empty cell. */
interface Leaf { node: Node; readonly rects: DOMRect[] }
/** The source a leaf was drawn from, in bytes: character by character (`exact`), or as a whole, where only its two edges
 *  are places. `guessed`: the drawing does not say it, so it is what lies between its neighbours. */
interface Piece { lo: number; hi: number; guessed?: true; exact?: { at(point: Boundary, edge: Edge): number | null; point(offset: number, edge: Edge): { node: Node; offset: number } | null } }
type Press = Pick<MouseEvent, "clientX" | "clientY" | "target">;
/** A place that a press names, and the character it belongs to: the one after it (1) or before it (-1). */
interface Pressed { at: number; side: 1 | -1 }

const elementOf = (node: Node) => node.nodeType === 1 ? node as Element : node.parentElement!;
const outside = (at: number, from: number, to: number) => Math.max(from - at, at - to, 0);
const width = (boxes: readonly DOMRect[]) => boxes.reduce((sum, box) => sum + box.width, 0);
/** Attributes, not classes: a custom block (`#+BEGIN_name`) or HTML in the text can have any class. */
const CELL = "td, th, [role=gridcell], [role=columnheader]";
/** What KaTeX drew: the user's HTML can have its class, but no `math`. */
const isFormula = (el: Element) => el.matches(".katex") && !!el.querySelector(":scope > .katex-mathml > math");

/** `content` as the drawing of `raw`, asked both ways from one table of its pieces: which character a press names, and
 *  where a range that starts or ends at a character does so in the drawing. Offsets are those of the editor that opens on
 *  it; `from` is where the drawing begins when it draws a part of `raw`, and `to` where the body it draws ends. */
export function drawingOf(content: HTMLElement, raw: string, fmt: "md" | "org", hidden: HidePolicy = BUILTIN_HIDE, from = 0, to = raw.length) {
  const table = piecesOf(content, raw, fmt, hidden, from), pressed = (at: Press) => pressedPlace(content, table, at, to < raw.length ? table.view.visibleAt(utf16ToUtf8ByteOffset(raw, to)) : null);
  /** The character, the formula or the element that a place belongs to, and whether it runs from right to left. */
  const beside = ({ at, side }: Pressed) => {
    const { node, offset } = table.point(at, side > 0 ? "start" : "end"), first = side > 0 ? offset : offset - 1;
    const el = node.childNodes[first] as Element | undefined;
    if (el?.nodeType === 1) {
      const box = el.getBoundingClientRect(), back = isRtl(el.parentElement!);
      if (!el.matches(CELL)) return { box, back, text: isFormula(el) };
      const inset = parseFloat(getComputedStyle(el).paddingInlineStart) || 0; // an empty cell: both its places are where its text begins
      return { box: new DOMRect(back ? box.right - inset : box.left + inset, box.top, 0, box.height), back };
    }
    const drawn = characterAt(node, first), box = drawn?.boxes.pop();
    return box && { box, back: drawn!.back(box), text: true };
  };
  /** The top of the character or the formula that a place belongs to; none beside an image. */
  const top = (place: Pressed) => { const found = beside(place); return found?.text ? found.box.top : undefined; };
  /** Where a caret at a place stands. */
  const caret = (place: Pressed) => { const found = beside(place); return found && { left: place.side > 0 === found.back ? found.box.right : found.box.left, top: found.box.top, height: found.box.height }; };
  return { top, caret, point: table.point, pressed: (at: Press) => pressed(at)?.at ?? null, press: (at: Press) => { const place = pressed(at); return place && { ...place, top: top(place) }; } };
}

/** The table: each drawn leaf and the source it stands for. A leaf is read when it is asked for, and once. */
function piecesOf(content: HTMLElement, raw: string, fmt: "md" | "org", hidden: HidePolicy, from: number) {
  const view = editorProjection(content, raw, hidden, fmt, from), { bytes, byteOf, visibleAt } = view;
  const found: Leaf[] = [], walk = leavesOf(content);
  /** Leaf `i`; the drawing is read no further than that. */
  const leaf = (i: number): Leaf | undefined => { while (i >= found.length) { const { value } = walk.next(); if (!value) break; found.push(value); } return found[i]; };
  const leaves = () => { leaf(Infinity); return found; };
  const up = (from: Element | null, selector: string) => { const el = from?.closest(selector); return el && content.contains(el) ? el : null; };
  /** The whole drawing of another source that holds `el`, the element that carries this source's span for it, and the macro that drew it. */
  const foreignRoot = (el: Element) => { let root: Element | null = null; for (let at = up(el, `[${FOREIGN_SOURCE_ATTR}]`); at && at !== content; at = up(at.parentElement, `[${FOREIGN_SOURCE_ATTR}]`)) root = at; return root; };
  const claimOf = (el: Element) => up(foreignRoot(el) ?? el, "[data-so]"), cellOf = (el: Element) => up(foreignRoot(el) ?? el, CELL);
  const spanOf = (el: Element) => claimedSpan(el)!.span, macroOf = (el: Element) => up(foreignRoot(el) ?? el, "[data-macro]");
  /** Another block, page or file is drawn there. */
  const isForeign = (el: Element) => { const root = foreignRoot(el); return !!root && !root.hasAttribute("data-so") && !macroOf(el); };
  const cards = new Map<Element, ReturnType<typeof view.card>>();
  /** The code or the calculator that draws `el`. */
  const card = (el: Element) => {
    const host = foreignRoot(el) ? null : up(el, "pre, .calc-block");
    if (host && !cards.has(host)) cards.set(host, view.card(el));
    return host ? cards.get(host)! : null;
  };
  const line = (byte: number) => { const end = bytes().indexOf(10, byte); return end < 0 ? bytes().length : end; };

  /** What the drawing says of a leaf's source: null for nothing, "none" for another source's. */
  function said(i: number): Piece | "none" | null {
    const el = elementOf(leaf(i)!.node), claim = claimOf(el), whole = ([lo, hi]: Span | readonly [number, number]) => ({ lo, hi });
    const macro = macroOf(el);
    if (macro) return whole(macro.getAttribute("data-macro")!.split(",").map(Number) as Span);
    if (isForeign(el)) return "none";
    if (foreignRoot(el)) return whole(spanOf(claim!));
    const own = card(el);
    if (own) return { lo: byteOf(own.bodyStart), hi: byteOf(own.bodyStart + own.offset(null)),
      exact: { at: ({ startContainer, startOffset }) => own.bodyStart + own.offset({ startContainer, startOffset }), point: own.point } };
    if (claim && claimedSpan(claim)!.exact) return { ...whole(spanOf(claim)), exact: { at: (point, edge) => view.at(point, edge) ?? view.at(point, "click"), point: (offset, edge) => view.point(offset, edge, claim) } };
    const piece = named(el, claim, i);
    if (piece) return whole(piece);
    if (!claim || claim.querySelector("[data-so]")) return null;
    let [lo, hi] = spanOf(claim);
    while (hi > lo && bytes()[hi - 1] <= 32) hi--;
    return { lo, hi };
  }
  /** A property row, a header chip and an empty cell: the parser knows which text they were drawn from. */
  function named(el: Element, claim: Element | null, i: number): readonly [number, number] | null | undefined {
    const row = up(el, "[data-property]"), regions = () => blockRegions(raw, fmt);
    if (row) {
      const field = regions().properties.filter(p => propertyKeyNorm(p.key) === row.getAttribute("data-property")).pop();
      return field && (row.firstElementChild!.contains(el) ? field.key_range : row.lastElementChild!.contains(el) ? field.value_range : [field.key_range[1], field.value_range[0]]);
    }
    if (el.matches(CELL) && !el.firstChild) return emptyCell(el, i);
    if (claim) return null;
    const { header, planning } = regions(), chip = up(el, ".date-chip");
    return up(el, ".block-task-checkbox, .block-marker") ? header.marker_range : up(el, ".block-priority") ? header.priority_range
      : chip && planning.find(p => chip.classList.contains(p.kind.toLowerCase()))?.line;
  }
  /** Between which bars of its line an empty cell stands. The nearest leaf before it that names its source says where to
   *  count from; a guess does not, because guesses are made from cells. */
  function emptyCell(cell: Element, i: number): [number, number] | null {
    const row = cell.closest("tr"), table = claimOf(cell);
    if (!row || !table) return null;
    const rows = [...table.querySelectorAll("tr")], cells = [...row.children], nth = cells.indexOf(cell), [from, to] = spanOf(table), starts = [from];
    for (let at = line(from) + 1; at < to; at = line(at) + 1) starts.push(at);
    const ruled = starts.length - rows.length, index = rows.indexOf(row);
    if (ruled !== (row.parentElement!.tagName === "THEAD" || rows[0].parentElement!.tagName === "THEAD" ? 1 : 0)) return null;
    let at = starts[index && index + ruled], bars = nth + 1;
    for (let j = i - 1; j >= 0 && row.contains(leaf(j)!.node); j--) {
      const { node, rects } = leaf(j)!, other = cells.findIndex(cell => cell.contains(node)), near = node !== cells[other] && rects.length && ask(j);
      if (near && near !== "none") { at = near.hi; bars = nth - other; break; }
    }
    const end = line(at);
    while (bars--) { at = bytes().indexOf(124, at) + 1; if (!at || at > end) return null; }
    if (bytes()[at] === 32) at++;
    return [at, at];
  }
  const known = new Map<number, Piece | "none" | null>(), guesses = new Map<number, Piece>();
  const ask = (i: number) => { if (!known.has(i)) known.set(i, said(i)); return known.get(i)!; };
  /** The source of leaf `i`: what the drawing says, else what lies between its neighbours, within one line. */
  function piece(i: number): Piece | null {
    const own = ask(i);
    if (own) return own === "none" ? null : own;
    if (guesses.has(i)) return guesses.get(i)!;
    const { node } = leaf(i)!, claim = claimOf(elementOf(node));
    let [lo, hi] = claim ? spanOf(claim) : [0, bytes().length], alone = true;
    for (const step of [-1, 1]) for (let j = i + step; j >= 0 && leaf(j) && (!claim || claim.contains(leaf(j)!.node)); j += step) {
      const near = ask(j);
      if (!near || near === "none") continue;
      let { lo: a, hi: b } = near;
      // The neighbour's outermost construct that does not hold this leaf.
      for (let el = claimOf(elementOf(leaf(j)!.node)); el && !el.contains(node); el = claimOf(el.parentElement ?? content)) { a = Math.min(a, spanOf(el)[0]); b = Math.max(b, spanOf(el)[1]); }
      if (step < 0) lo = Math.max(lo, b); else hi = Math.min(hi, a);
      alone = false;
      break;
    }
    if (!alone) {
      while (lo < hi && bytes()[lo] === 10) lo++;
      hi = Math.max(lo, Math.min(hi, line(lo)));
    }
    const answer: Piece = { lo, hi, guessed: true };
    guesses.set(i, answer);
    return answer;
  }
  /** The leaves drawn from the same piece as leaf `i`, which has no places of its own inside. */
  function whole(i: number): Leaf[] {
    const own = piece(i)!, same = (j: number) => { const other = piece(j); return other && !other.exact && other.lo === own.lo && other.hi === own.hi; };
    // A space the view puts between two of them belongs to them.
    const reach = (step: 1 | -1) => { let end = i; for (let j = i + step; leaf(j) && (same(j) || !own.guessed && !ask(j)); j += step) if (same(j) && (leaf(j)!.node.nodeType !== 3 || leaf(j)!.node.textContent!.trim())) end = j; return end; };
    const end = reach(1);
    return found.slice(reach(-1), end + 1).filter(leaf => leaf.rects.length);
  }

  /** Where a range that starts or ends at `offset` starts or ends in the drawing: at the character before or after it.
   *  A place that is not drawn (hidden markup) is the nearest drawn edge on its line, in its cell; on another line only if
   *  its own draws nothing. */
  function point(offset: number, edge: Edge): { node: Node; offset: number } {
    const byte = byteOf(offset), start = bytes().subarray(0, byte).lastIndexOf(10) + 1, end = line(byte);
    let best = -1, side = edge, before = -1, after = -1, gap = -1;
    for (let i = 0; leaf(i); i++) {
      const own = piece(i), { node, rects } = leaf(i)!;
      if (!own || !rects.length || own.guessed && own.lo === own.hi) continue;
      const { lo, hi } = own;
      if (node.nodeName === "BR") { if (gap < 0 && lo <= byte && byte <= hi) gap = i; continue; }
      if (edge === "start" ? lo <= byte && byte < hi : lo < byte && byte <= hi) { if (best < 0 || !own.guessed) best = i; if (!own.guessed) break; }
      if (hi <= byte && (before < 0 || hi >= piece(before)!.hi)) before = i;
      if (lo >= byte && (after < 0 || lo < piece(after)!.lo)) after = i;
    }
    if (best < 0) {
      const last = before >= 0 && piece(before)!.hi >= start, first = after >= 0 && piece(after)!.lo <= end;
      if (last !== first) side = last ? "end" : "start";
      // Between two cells the bar tells whose place it is.
      else if (last && cellOf(elementOf(leaf(before)!.node)) !== cellOf(elementOf(leaf(after)!.node))) side = bytes().subarray(piece(before)!.hi, byte).includes(124) ? "start" : "end";
      else if (!last && gap >= 0) { best = gap; side = piece(gap)!.lo === byte ? "start" : "end"; }
      else if ((side === "end" ? before : after) < 0) side = side === "end" ? "start" : "end";
      if (best < 0) best = side === "end" ? before : after;
      if (best < 0) return { node: content, offset: edge === "start" ? 0 : content.childNodes.length };
    }
    const { exact } = piece(best)!, group = exact ? [leaf(best)!] : whole(best), at = exact && (exact.point(offset, side) ?? exact.point(visibleAt(side === "end" ? piece(best)!.hi : piece(best)!.lo), side));
    if (at) return at;
    const { node } = side === "start" ? group[0] : group[group.length - 1], [host, i] = boundary(node, side === "start" ? 0 : null);
    return { node: host, offset: i };
  }
  return { view, leaves, foreignRoot, isForeign, claimOf, cellOf, spanOf, card, piece, whole, point };
}

/** The one answer to "which character does this press name?", as an offset in the editor that opens on the drawing. The
 *  press may lie beside it. A press beside a line names that end of the line, in its cell; one below everything the end.
 *  What is drawn without a place of its own (a property's value, a macro's text) stands for the piece of source it was
 *  drawn from, and the press names the nearer edge of that piece. Null: it names none, because another block, page or
 *  file is drawn there. The caller fills in nothing.
 *  Reads the layout of the whole block once for each press. */
function pressedPlace(content: HTMLElement, table: ReturnType<typeof piecesOf>, { clientX: x, clientY: y, target }: Press, bodyEnd: number | null): Pressed | null {
  const { view, foreignRoot, isForeign, claimOf, cellOf, spanOf, card, piece } = table, { visibleAt } = view;
  // The text's own window: a workspace window is another document.
  const doc = content.ownerDocument as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null }, win = doc.defaultView!;
  const pressed = content.contains(target as Node) ? elementOf(target as Node) : content;
  const before = (at: number): Pressed => ({ at, side: 1 }), after = (at: number): Pressed => ({ at, side: -1 });
  const sided = (at: number, edge: Edge) => edge === "start" ? before(at) : after(at);
  if (isForeign(pressed)) return null;
  const hit = doc.caretRangeFromPoint?.(x, y), range = hit && content.contains(hit.startContainer) ? hit : null;

  // On the text itself nothing else has to be measured: every move of a drag asks this.
  const own = card(pressed);
  if (own && range && own.text.contains(pressed) && own.text.contains(range.startContainer)) {
    const named = boundaryAt(pressed, range, x, y);
    return sided(own.bodyStart + own.offset(named), own.computed?.(pressed) ?? named.edge);
  }
  const over = range && pressed !== content && elementOf(range.startContainer), claimed = over && !foreignRoot(over) && claimOf(over);
  if (claimed && claimedSpan(claimed)?.exact && claimed.contains(pressed)
    && [...claimed.getClientRects()].some(box => x > box.left && x < box.right && y >= box.top && y <= box.bottom)) {
    const named = boundaryAt(pressed, range!, x, y), at = view.at(named, named.edge) ?? view.at(named, "click");
    return at === null ? null : sided(at, named.edge);
  }

  const drawn = table.leaves().map((leaf, i) => ({ leaf, i })).filter(({ leaf }) => leaf.rects.length);
  // Beside the card that is all a finished block draws, a press names the nearer end of the source (code-wrapping.md).
  const only = own || !content.hasAttribute(RENDERED_BLOCK_ATTR) ? null : content.querySelector("pre, .calc-block"), edge = only?.getBoundingClientRect();
  if (edge?.height && card(only!) && drawn.every(({ leaf }) => only!.contains(leaf.node))) return y < (edge.top + edge.bottom) / 2 ? before(0) : after(view.buffer().length);
  // Code names a place of its body, also when it draws none.
  if (own && !drawn.some(({ leaf }) => own.text.contains(leaf.node))) return after(own.bodyStart + own.offset(range));
  if (!drawn.length) { // no layout (a test's document)
    const at = range && !foreignRoot(elementOf(range.startContainer)) ? view.at(range, "click") : null;
    return at === null ? null : before(at);
  }

  const style = (el: Element) => win.getComputedStyle(el), inline = (el: Element) => /^(inline|contents)/.test(style(el).display);
  const last = drawn[drawn.length - 1];
  const blockOf = (el: Element) => { while (el !== content && inline(el)) el = el.parentElement!; return el; };
  const rtlAt = (node: Node) => style(blockOf(elementOf(node))).direction === "rtl";
  // The box that was pressed: a cell, a list item, or everything.
  let box = blockOf(pressed);
  while (box !== content && !drawn.some(({ leaf }) => box.contains(leaf.node))) box = blockOf(box.parentElement!);
  if (box === content && y > content.getBoundingClientRect().bottom) return finalEnd(true);
  if (beyondFinalGlyph(drawn.flatMap(({ leaf }) => leaf.rects), x, y, rtlAt(last.leaf.node))) return lineEnd(last.i, last.leaf.rects[last.leaf.rects.length - 1]);

  const mine = drawn.flatMap(({ leaf, i }) => box.contains(leaf.node) ? leaf.rects.map(rect => ({ leaf, i, rect })) : []);
  const near = mine.reduce((a, b) => (outside(y, b.rect.top, b.rect.bottom) - outside(y, a.rect.top, a.rect.bottom) || outside(x, b.rect.left, b.rect.right) - outside(x, a.rect.left, a.rect.right)) < 0 ? b : a);
  const row = mine.filter(({ rect }) => onLineOf(rect, near.rect)), text = row.filter(({ leaf }) => leaf.node.nodeName !== "BR"), line = text.length ? text : row;
  const left = Math.min(...line.map(({ rect }) => rect.left)), right = Math.max(...line.map(({ rect }) => rect.right)), rtl = rtlAt(near.leaf.node);
  if (x < left || x > right) return x < left === rtl ? lineEnd(line[line.length - 1].i, near.rect) : lineStart(line[0].i, near.rect);

  const { leaf, i, rect } = line.reduce((a, b) => outside(x, b.rect.left, b.rect.right) < outside(x, a.rect.left, a.rect.right) ? b : a);
  const source = piece(i);
  if (!source) return null;
  const inX = Math.max(rect.left + 0.5, Math.min(rect.right - 0.5, x)), inY = Math.max(rect.top + 1, Math.min(rect.bottom - 1, y));
  const nearer = (part: number) => part <= 0.5 ? before(visibleAt(source.lo)) : after(visibleAt(source.hi));
  if (source.exact) {
    const hit = inX === x && inY === y ? range : doc.caretRangeFromPoint?.(inX, inY);
    const named = hit && leaf.node.parentNode!.contains(hit.startContainer) ? boundaryAt(leaf.node.nodeType === 3 ? pressed : leaf.node as Element, hit, inX, inY) : null, at = named && source.exact.at(named, named.edge);
    return at === null ? nearer(inX < (rect.left + rect.right) / 2 === rtl ? 1 : 0) : sided(at, named!.edge);
  }
  // The nearer edge of all that was drawn from the same piece, in reading order.
  const whole = table.whole(i).flatMap(other => other.rects);
  return nearer((width(whole.slice(0, whole.indexOf(rect))) + (rtl ? rect.right - inX : inX - rect.left)) / (width(whole) || 1));

  /** After the last line: the end of its code, whose closing fence is a line that is not drawn, else of the block.
   *  Below everything: the end of the block. Where the body is drawn only up to `bodyEnd`, the end is that, or the end
   *  of the property or date drawn after it. */
  function finalEnd(below = false): Pressed | null {
    const el = elementOf(last.leaf.node), code = below ? null : card(el);
    if (isForeign(el)) return null;
    if (code) return after(code.bodyStart + code.offset(null));
    const all = view.buffer().length, own = piece(last.i);
    if (bodyEnd === null) return after(all);
    const newline = own ? view.buffer().indexOf("\n", visibleAt(own.hi)) : bodyEnd;
    return after(Math.max(bodyEnd, newline < 0 ? all : newline));
  }
  function lineStart(i: number, rect: DOMRect): Pressed | null {
    const { node } = table.leaves()[i], source = piece(i);
    if (!source) return null;
    const at = textAt(node, rect, "start"), [startContainer, startOffset] = boundary(node, at ?? 0);
    let start = source.exact?.at({ startContainer, startOffset }, "start") ?? visibleAt(source.lo);
    if (at) {
      while (!card(elementOf(node)) && view.buffer()[start] === " ") start++; // the space the line was broken at
      return before(start);
    }
    // A line that begins with a link begins before its bracket.
    let lo = start;
    for (let el = elementOf(node); el !== content && inline(el) && !table.leaves().slice(0, i).some(leaf => el.contains(leaf.node)); el = el.parentElement!)
      if (el.hasAttribute("data-so") && !foreignRoot(el)) lo = Math.min(lo, visibleAt(spanOf(el)[0]));
    return before(lo);
  }
  function lineEnd(i: number, rect: DOMRect): Pressed | null {
    const { node } = table.leaves()[i], source = piece(i), shown = view.buffer(), cell = cellOf(elementOf(node));
    if (!source) return null;
    if (node.nodeName === "BR") return i === last.i ? finalEnd() : before(visibleAt(source.lo));
    const at = textAt(node, rect, "end"), [startContainer, startOffset] = boundary(node, at);
    let stop = source.exact?.at({ startContainer, startOffset }, "end") ?? visibleAt(source.hi);
    if (at === null || at === (node as Text).length) {
      // What is drawn next begins past the end of this line of the source, or of the cell: only markup is left before it.
      const next = drawn.find(({ i: j, leaf }) => j > i && leaf.node.nodeName !== "BR"), newline = shown.indexOf("\n", stop), end = newline < 0 ? shown.length : newline;
      if (cell && (!next || cellOf(elementOf(next.leaf.node)) !== cell)) {
        const bar = shown.indexOf("|", stop);
        let to = bar < 0 ? end : Math.min(bar, end);
        while (to > stop && shown[to - 1] === " ") to--;
        return after(to);
      }
      if (!next) return finalEnd();
      const following = piece(next.i);
      if (following && end < visibleAt(following.lo)) return after(end);
    }
    while (shown[stop] !== "\n" && shown[stop - 1] === " ") stop--; // the space the line was broken at
    return after(stop);
  }
}

const isRtl = (el: Element) => el.ownerDocument.defaultView!.getComputedStyle(el).direction === "rtl";
/** None in an old Android WebView: there a mark is a character of its own. */
const characters = Intl.Segmenter && new Intl.Segmenter();
/** Where a part of a text is drawn. WebKit adds an empty box where a line or a direction ends. */
function boxesIn(node: Node, from: number, to: number) {
  const range = node.ownerDocument!.createRange();
  range.setStart(node, from); range.setEnd(node, to);
  const all = [...range.getClientRects()].filter(box => box.height), wide = all.filter(box => box.width);
  return wide.length ? wide : all;
}
/** The character that holds code unit `i` of a text, as the browser drew it: its ends, its boxes, and whether it runs from
 *  right to left in one of them, which is where a caret before it stands: at the right edge. */
function characterAt(node: Node | null, i: number) {
  const data = node?.nodeType === 3 ? (node as Text).data : "";
  if (!node || i < 0 || i >= data.length) return undefined;
  const first = i && data.codePointAt(i - 1)! > 0xffff ? i - 1 : i, last = data.codePointAt(first)! > 0xffff ? first + 1 : first;
  // Asked at the first half of a pair, WebKit names the character before.
  const whole = characters?.segment(data).containing(last), start = whole?.index ?? first, end = whole ? start + whole.segment.length : last + 1;
  const back = (box: DOMRect) => {
    const beside = (from: number) => boxesIn(node, from, start).filter(at => !outside((box.top + box.bottom) / 2, at.top, at.bottom)), carets = beside(start);
    const [left, right] = [box.left, box.right].map(edge => Math.min(...carets.map(at => Math.abs(at.left - edge))));
    if (Math.abs(left - right) >= 1) return right < left;
    // Where two directions meet, the caret stands at the end of the character before as well: at the edge the two share.
    return (beside(Math.max(start - 1, 0)).pop()?.left ?? Infinity) < (box.left + box.right) / 2;
  };
  return { start, end, boxes: boxesIn(node, start, end), back };
}

/** The character or image drawn at a point, as the boundary at the half that was pressed. The browser names another one
 *  beside an image and where text of two directions meets. */
function boundaryAt(target: Element, { startContainer: node, startOffset: at }: Boundary, x: number, y: number): Boundary & { edge: Edge } {
  const half = (box: DOMRect, back: boolean): Edge => x > (box.left + box.right) / 2 === back ? "start" : "end";
  if (target.nodeName === "IMG") {
    const edge = half(target.getBoundingClientRect(), isRtl(target)), [startContainer, startOffset] = boundary(target, edge === "start" ? 0 : null);
    return { startContainer, startOffset, edge };
  }
  if (node.nodeType !== 3) return { startContainer: node, startOffset: at, edge: at ? "end" : "start" };
  const under = (box: DOMRect) => box.width && x >= box.left && x <= box.right && outside(y, box.top, box.bottom) < box.height / 2;
  const pressed = (node: Node | null, i: number): Boundary & { edge: Edge; off: number } | undefined => {
    const drawn = characterAt(node, i), box = drawn?.boxes.find(under);
    if (!node || !drawn || !box) return;
    const { start, end } = drawn, edge = half(box, drawn.back(box));
    return { startContainer: node, startOffset: edge === "start" ? start : end, edge, off: Math.abs(x - (box.left + box.right) / 2) / box.width };
  };
  // The characters on both sides, also in the next text of the same code. WebKit rounds the boxes of two neighbours into each other.
  const { length } = node as Text, walker = node.ownerDocument!.createTreeWalker(elementOf(node).closest("[data-so], pre") ?? node, 4);
  walker.currentNode = node;
  let found = [pressed(node, at), pressed(node, at - 1), at === length ? pressed(walker.nextNode(), 0) : undefined].reduce((a, b) => !a || b && b.off < a.off ? b : a);
  // Where two directions meet WebKit names the other end of the run: halve the text down to the character that lies there.
  const covers = (from: number, to: number) => boxesIn(node, from, to).some(under);
  if (!found && covers(0, length)) {
    let [lo, hi] = [0, length];
    while (hi - lo > 1) { const middle = lo + hi >> 1; if (covers(lo, middle)) hi = middle; else lo = middle; }
    found = pressed(node, lo);
  }
  return found ?? { startContainer: node, startOffset: at, edge: at ? "end" : "start" };
}

/** A place in a leaf: a character of its text, or a side of an element that has none. */
const boundary = (node: Node, at: number | null): [Node, number] => node.nodeType === 3 ? [node, at ?? (node as Text).length]
  : [node.parentNode!, [...node.parentNode!.childNodes].indexOf(node as ChildNode) + (at === 0 ? 0 : 1)];

/** The first or the last character of a text on one of its lines; null where the text itself begins or ends. */
function textAt(node: Node, line: LineBox, edge: Edge): number | null {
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
 *  line would own the last line: the text would seem to end at the full width (`{{img … right}}`). A code card's line
 *  numbers are out of the flow too. Buttons are no text either. A leaf's boxes are measured when they are asked for: none if it is not drawn.
 *  Empty without a layout. */
export const drawnLeaves = (root: Element): Leaf[] => [...leavesOf(root)];
function* leavesOf(root: Element): Generator<Leaf, undefined> {
  const doc = root.ownerDocument, range = doc.createRange();
  // jsdom has no line boxes and does not implement this at all.
  if (typeof range.getClientRects !== "function") return;
  function* walk(node: Node): Generator<Leaf, undefined> {
    if (node.nodeType === 1) {
      const el = node as Element, style = doc.defaultView?.getComputedStyle(el);
      // Positive tests: an environment without a stylesheet answers "" for everything.
      if (style?.float === "left" || style?.float === "right" || style?.position === "absolute" || style?.position === "fixed") return;
      if (el.tagName === "BUTTON") return;
      if (el.firstChild && el.nodeName !== "svg" && !isFormula(el)) { for (const child of el.childNodes) yield* walk(child); return; }
    } else if (node.nodeType !== 3) return;
    let rects: DOMRect[] | undefined;
    // KaTeX draws a formula in parts that a line can be broken between; each is as high as what it holds.
    const parts = node.nodeType === 1 && isFormula(node as Element) ? [...(node as Element).querySelectorAll(".base")] : [node];
    yield { node, get rects() { return rects ??= parts.flatMap(part => { range.selectNode(part); return part === node ? [...range.getClientRects()] : [(part as Element).getBoundingClientRect()]; }).filter(rect => rect.height); } };
  }
  for (const child of root.childNodes) yield* walk(child);
}
