// The round trip: every drawn character pressed on either half names a place, and that place is drawn at the same edge of
// the same character; the blank beside a line, near the text and at the far end, names that end of the line or cell.
// `read` runs in the page and reads the drawing with its own eyes, not with the code under test.
import { sleep } from "./press-browsers.mjs";

/** `across`: how far everything that scrolls sideways is scrolled, as a part of its reach. */
function read([id, format, across]) {
  const { content, raw, press, point } = window.T.drawing(id, format), wrapper = content.closest(".block-content-wrapper").getBoundingClientRect();
  const wrong = {}, note = (kind, ...seen) => { (wrong[kind] ??= []).push(seen); };
  const show = at => at === null || at === undefined ? "none" : `${raw.slice(Math.max(0, at - 8), at)}¦${raw.slice(at, at + 8)}`;
  for (const el of content.querySelectorAll("*")) if (el.scrollWidth > el.clientWidth + 1) el.scrollLeft = (el.scrollWidth - el.clientWidth) * across;
  const hebrew = /[\u0590-\u05ff]/, range = document.createRange(), skipped = ".katex-mathml, button, style, .code-gutter";
  /** Drawn from a piece of the source that has no places inside. */
  const pieceOf = el => el.closest("[data-macro]") ?? el.closest(".katex") ?? el.closest(".prop-key, .prop-value, .date-chip, .block-priority, .macro-blocks, .macro")
    ?? el.closest(".callout-title") ?? (el.closest(".block-task-checkbox, .block-marker") ? "marker" : null) ?? el.closest("[data-so]:not([data-se]):not(.callout, .md-list, .md-table, .md-quote, .heading-text, .v2-table-container, .footnote-def)") ?? el;
  /** A space goes the way of its paragraph; no case puts one between two directions the other way. */
  const back = (node, i) => hebrew.test(node.data[i]) || node.data[i] === " " && getComputedStyle(node.parentElement).direction === "rtl" && hebrew.test(node.data[i - 1] ?? node.data[i + 1]);
  const items = [], walk = node => {
    if (node.nodeType === 1) {
      if (node.matches(skipped) || ["left", "right"].includes(getComputedStyle(node).float)) return;
      if (node.matches("img, hr, svg, .block-task-checkbox, .block-checkbox")) {
        const box = node.getBoundingClientRect(), foreign = node.closest(".query-block");
        if (box.height && !foreign) items.push({ node, box, exact: node.matches(".emoji") && !!node.closest("[data-se]"), piece: pieceOf(node), text: "" });
        return;
      }
      node.childNodes.forEach(walk);
      return;
    }
    if (node.nodeType !== 3) return;
    const el = node.parentElement, result = el.closest(".calc-lineno, .calc-out"), exact = !result && !!(el.closest("[data-se]") ?? el.closest(".code-text, .calc-in"));
    const none = !!el.closest(".query-block"), style = getComputedStyle(el).textTransform;
    for (let i = 0, size; i < node.length; i += size) {
      size = node.data.codePointAt(i) > 0xffff ? 2 : 1;
      range.setStart(node, i); range.setEnd(node, i + size);
      const box = [...range.getClientRects()].filter(b => b.width > 1.5 && b.height)[0];
      if (box && (exact || none || result || node.data[i].trim())) items.push({ node, i, size, box, text: node.data.slice(i, i + size), exact, none, result, style, rtl: back(node, i), piece: exact || none ? null : pieceOf(el) });
    }
  };
  content.childNodes.forEach(walk);
  const seen = ({ node, box }) => { for (let el = node.parentElement; el && el !== content; el = el.parentElement) if (/auto|scroll/.test(getComputedStyle(el).overflowX)) { const home = el.getBoundingClientRect(); return box.left >= home.left + el.clientLeft && box.right <= home.left + el.clientLeft + el.clientWidth; } return true; };
  const covered = (x, y) => !!document.elementFromPoint(x, y)?.closest("button"); // a copy button that shows under the pointer
  const at = (x, y) => press({ clientX: x, clientY: y, target: document.elementFromPoint(x, y) ?? content });
  /** Where a boundary is drawn: beside the character or the element before or after it. */
  const spot = ({ node, offset }, edge) => {
    if (node.nodeType !== 3) { const el = node.childNodes[edge === "start" ? offset : offset - 1]; if (!el) return null; range.selectNode(el); const box = range.getBoundingClientRect(); return { x: edge === "start" ? box.left : box.right, y: box.top + box.height / 2 }; }
    const i = edge === "start" ? offset : offset - 1;
    if (i < 0 || i >= node.length) return null;
    const from = edge === "end" && i && node.data.charCodeAt(i) >> 10 === 0x37 ? i - 1 : i;
    range.setStart(node, from); range.setEnd(node, from + (node.data.codePointAt(from) > 0xffff ? 2 : 1));
    const box = [...range.getClientRects()].filter(b => b.width).at(-1);
    return box && { x: edge === "start" === back(node, from) ? box.right : box.left, y: box.top + box.height / 2 };
  };
  const edgeOf = ({ box, rtl }, edge) => ({ x: (edge === "start") === !!rtl ? box.right : box.left, y: box.top + box.height / 2 });
  const same = (a, b) => !!a && Math.abs(a.x - b.x) <= 1.6 && Math.abs(a.y - b.y) <= 9;
  const groups = new Map();
  for (const item of items) if (item.piece) groups.set(item.piece, [...groups.get(item.piece) ?? [], item]);
  const formulaOf = ({ node }) => (node.nodeType === 3 ? node.parentElement : node).closest(".katex");
  /** Which end of what one macro drew on one line is nearer; null in its middle, and when it drew more lines. */
  const nearer = (item, x) => {
    if (!item.piece?.matches?.("[data-macro]")) return null;
    const boxes = groups.get(item.piece).map(item => formulaOf(item)?.getBoundingClientRect() ?? item.box), left = Math.min(...boxes.map(b => b.left)), right = Math.max(...boxes.map(b => b.right)), part = (x - left) / (right - left);
    if (Math.max(...boxes.map(b => b.top)) > Math.min(...boxes.map(b => b.bottom)) || Math.abs(part - 0.5) < 0.05) return null;
    return part < 0.5 === (getComputedStyle(item.piece).direction === "ltr") ? "start" : "end";
  };
  /** The edges of what `item` belongs to. A formula is a box; the first and the last of its characters are elsewhere in it. */
  const atEdge = (where, item, edge) => {
    if (item.exact) return same(spot(where, edge), edgeOf(item, edge));
    const group = groups.get(item.piece), end = edge === "start" ? group[0] : group.at(-1);
    return formulaOf(end) ? formulaOf(end).contains(where.node) || !!formulaOf(end).closest("[data-so], [data-macro]").contains(where.node) : same(spot(where, edge), edgeOf(end, edge));
  };
  const kindOf = item => item.exact ? "text" : item.piece === "marker" ? "marker" : (item.piece.className || item.piece.tagName).split?.(" ")[0] ?? "piece";
  let tried = 0;
  const places = [];
  for (const item of items) {
    if (!seen(item)) continue;
    const { box, rtl, none, result } = item, y = box.top + box.height / 2;
    for (const half of ["start", "end"]) {
      const x = (half === "start") === !!rtl ? box.right - box.width / 5 : box.left + box.width / 5;
      if (covered(x, y)) continue;
      tried++;
      const named = at(x, y);
      if (none) { if (named) note("names a place in what another source draws", item.text, show(named.at)); continue; }
      if (!named) { note(`${result ? "result" : kindOf(item)}: names none`, item.text); continue; }
      // A space beside a formula or an image is as well the one side as the other of the same place.
      const edge = item.exact && !item.text.trim() ? half : named.side > 0 ? "start" : "end", where = point(named.at, edge);
      if (result) { // computed: it stands beside its line, whose nearer end it names
        const line = result.closest(".calc-lineno") ? result.nextElementSibling : result.previousElementSibling;
        if (!line.contains(where.node) || edge !== (line === result.nextElementSibling ? "start" : "end")) note("result: not its line", item.text, show(named.at));
      } else if (item.exact ? edge !== half : item === groups.get(item.piece)[0] && half === "start" && edge !== "start" && groups.get(item.piece).length > 1) note(`${kindOf(item)}: the other side`, item.text, half, show(named.at));
      else if (!item.exact && (nearer(item, x) ?? edge) !== edge) note(`${kindOf(item)}: the farther end`, item.text, half, show(named.at));
      else if (!atEdge(where, item, edge)) note(`${kindOf(item)}: drawn elsewhere`, item.text, half, show(named.at), spot(where, edge), edgeOf(item, edge));
    }
  }
  // Lines, each in its cell: the characters that share most of their height.
  const lines = [];
  let lead;
  for (const item of items) {
    if (item.none || item.result) continue;
    const el = item.node.nodeType === 3 ? item.node.parentElement : item.node, cell = el.closest("td, th, .v2-table-cell"), home = cell ?? el.closest("li") ?? content;
    const formula = item.piece?.matches?.(".katex") ? item.piece.getBoundingClientRect() : null, box = formula ?? item.box;
    const line = lines.find(line => line.home === home && 2 * (Math.min(line.bottom, box.bottom) - Math.max(line.top, box.top)) > Math.min(line.bottom - line.top, box.bottom - box.top));
    // A space at either end of a line may be the one it was broken at: the place is before or after it.
    if (line && item.text && !item.text.trim()) { line.space = item; line.left = Math.min(line.left, box.left); line.right = Math.max(line.right, box.right); }
    else if (line) { line.last = item; line.left = Math.min(line.left, box.left); line.right = Math.max(line.right, box.right); }
    else if (item.text && !item.text.trim()) lead = { home, box };
    else lines.push({ home, cell, first: item, last: item, left: lead?.home === home && Math.abs(lead.box.top - box.top) < 4 ? Math.min(lead.box.left, box.left) : box.left, right: box.right, top: box.top, bottom: box.bottom });
  }
  for (const { home, cell, first, last, left, right, top, bottom } of lines) {
    const outer = cell?.getBoundingClientRect() ?? wrapper, rtl = getComputedStyle(home).direction === "rtl", y = (top + bottom) / 2;
    const scroller = first.node.parentElement.closest("pre code, .table-wrap, .md-table-wrap");
    for (const side of ["left", "right"]) for (const far of [false, true]) {
      const x = side === "left" ? far ? outer.left + 2 : Math.max(outer.left + 2, left - 4) : far ? outer.right - 2 : Math.min(outer.right - 2, right + 4);
      if (side === "left" ? x >= left : x <= right) continue;
      const box = scroller?.getBoundingClientRect();
      if (covered(x, y)) continue;
      if (box && cell && (x < box.left || x > box.right)) continue; // scrolled out of sight
      tried++;
      const edge = (side === "left") === rtl ? "end" : "start", named = at(x, y), item = edge === "start" ? first : last, name = `${far ? "far " : ""}${side} of ${cell ? "a cell" : "a line"}`;
      if (!named) { note(`${name}: names none`, item.text); continue; }
      const rest = edge === "start" ? "" : raw.slice(named.at), where = spot(point(named.at, edge), edge), drawn = edgeOf(item, edge);
      // Spaces the line ends or begins with, and the end of a block whose date is drawn after its last line.
      if (where && /^\s*$/.test(raw.slice(...(edge === "end" ? [named.at - 1, named.at] : [named.at, named.at + 1]))) || edge === "end" && !rest && last.piece?.matches?.(".date-chip")) continue;
      if ((named.side > 0 ? "start" : "end") !== edge) note(`${name}: the other side`, item.text, show(named.at));
      else if (!atEdge(point(named.at, edge), item, edge)) note(`${name}: another place`, item.text, show(named.at), where, drawn);
    }
    const plain = item => item.exact && item.node.nodeType === 3 && !item.node.parentElement.closest("a, .page-ref, .tag, .block-ref, .calc-block");
    if (plain(first) && plain(last) && seen(first) && seen(last)) places.push({ first: { ...edgeOf(first, "start"), rtl: !!first.rtl }, last: { ...edgeOf(last, "end"), char: last.text, rtl: !!last.rtl, width: last.box.width }, far: rtl ? outer.left + 2 : outer.right - 2,
      text: items.filter(item => { const y1 = item.box.top + item.box.height / 2; return !item.none && !item.result && y1 > top && y1 < bottom && (!cell || cell.contains(item.node)); }).map(item => item.text).join(""), cell: !!cell });
  }
  return { tried, places, wrong: Object.fromEntries(Object.entries(wrong).map(([kind, all]) => [kind, [all.length, all[0], all.at(-1)]])) };
}

export const roundTrip = (p, id, format = "md", across = 0) => p.eval(read, [id, format, across]);

const letters = text => (text ?? "").replace(/[^\p{L}\p{N}]/gu, "");
/** The first, a middle and the last line of the block with the real mouse: a click and a double click on the last letter,
 *  and a drag over the line that ends in the blank at its far end. What is painted is the line. */
export async function mouseTrip(p, id, format, painting) {
  const wrong = [], count = (await roundTrip(p, id, format)).places.length;
  /** Line `n` as it is drawn with nothing open: the last press may have left the row where it was. */
  const line = async n => { await p.eval(() => window.T.close()); await sleep(20); await p.settled(); return (await roundTrip(p, id, format)).places[n]; };
  for (const n of new Set([0, count >> 1, count - 1])) {
    if (!count) break;
    const { last } = await line(n), inside = { x: last.rtl ? last.x + last.width / 4 : last.x - last.width / 4, y: last.y };
    const { head } = await p.drag(inside);
    await p.up();
    const click = await p.state();
    if (click.text || click.head !== head) wrong.push(["click", last.char, head, click.head, click.text]);
    if (/[\p{L}\p{N}]/u.test(last.char)) {
      const { last } = await line(n);
      await p.drag({ x: last.rtl ? last.x + last.width / 4 : last.x - last.width / 4, y: last.y }, null, { clicks: 2 });
      const { text } = await p.state();
      await p.up(2);
      if (!text?.endsWith(last.char) || !/^[\p{L}\p{N}_]+$/u.test(text)) wrong.push(["double click", last.char, text]);
    }
    const { first, far, text } = await line(n);
    // CodeMirror names the edge of a run at the end of a line of two directions.
    if (/[\u0590-\u05ff]/.test(text) && /[a-z]/i.test(text)) continue;
    await p.drag({ x: first.x + (first.rtl ? -1 : 1), y: first.y }, { x: far, y: first.y });
    const { text: held, painted } = await painting(p);
    await p.up();
    const end = await p.state();
    if (letters(painted) !== letters(text) || end.text !== held) wrong.push(["drag", text, held, painted, end.text]);
  }
  return { ok: !wrong.length, seen: wrong };
}
