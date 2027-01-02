// The row with the cursor stands still on the screen (or the box in which he has pressed a button last), or the topmost row if that one is not to be seen, whatever comes or
// goes above it (W5). Whoever is at the very top sees the beginning, and goes on seeing it: pages fill one after the other.
// Only what comes as a new beginning (`atTop`), such as the next day at midnight, moves nothing there either.
// CodeMirror holds the view only where its own estimate of heights was wrong.
import { type BlockInfo, BlockType, EditorView } from "@codemirror/view";
import type { Layout } from "./layout";
import { ours } from "./focus";
import { isHeld } from "./keys";
import { layoutOf } from "./layout";

/** The row in whose box he has pressed a button, until he does something elsewhere: what comes of it he expects there. */
const hands = new WeakMap<EditorView, { readonly section: number; readonly block: Layout["groups"][number]["block"]; readonly box: Element }>();
function handIn(view: EditorView, at: EventTarget | null): void {
  const box = at instanceof Element && at.closest("button") ? at.closest(".slot, .above") : null;
  const layout = layoutOf(view.state);
  const row = box ? layout.rowOfLine(view.state.doc.lineAt(view.posAtDOM(box)).number) : undefined;
  if (!box || row === undefined) return void hands.delete(view);
  const { section, block } = layout.groups[row]!;
  hands.set(view, { section, block, box });
}
/** Where that box begins on the screen. What it opens comes between it and the row, so not the row says where he pressed. */
function topOfHand(view: EditorView): number | undefined {
  const box = hands.get(view)?.box;
  const at = box?.isConnected ? box.getBoundingClientRect().top : undefined;
  return isOnScreen(view, at) ? at : undefined;
}

/** Where the first sign of a row is on the screen, in pixels. */
function top(view: EditorView, layout: Layout, row: number): number | undefined {
  return view.coordsAtPos(layout.start(view.state.doc, row), 1)?.top;
}

/** Where its line begins: of the first sign that depends on what it is, as a checkbox stands lower than a letter. */
function upperEdge(view: EditorView, layout: Layout, row: number): number | undefined {
  return top(view, layout, row) === undefined ? undefined : lineOf(view, layout, row)?.getBoundingClientRect().top;
}

function isOnScreen(view: EditorView, at: number | undefined): boolean {
  const { top: upper, bottom: lower } = view.scrollDOM.getBoundingClientRect();
  return at !== undefined && at >= upper && at < lower;
}

/** Opened at the top, with the cursor put further down by the program: nothing was pressed or scrolled since. */
const untouched = new WeakSet<EditorView>();
export const isOpened = (view: EditorView): void => void untouched.add(view);

/** The first of these rows that is on the screen; else the topmost one. */
function toHold(view: EditorView, layout: Layout, rows: readonly (number | undefined)[], atTop: boolean): number | undefined {
  const seen = rows.find((row) => row !== undefined && isOnScreen(view, top(view, layout, row)));
  if (seen !== undefined) return seen;
  if (view.scrollDOM.scrollTop <= 0 && !atTop) return undefined;
  return rowAtEdge(view, layout);
}

/** The row at the upper edge, by the heights that CodeMirror has of all lines. `posAtCoords` seeks the letter in what is drawn, and throws where
 *  that is not what CodeMirror takes for drawn: it stops measuring after some rounds, as with many lines in a very narrow split. */
function rowAtEdge(view: EditorView, layout: Layout): number | undefined {
  const line = view.lineBlockAtHeight(view.scrollDOM.getBoundingClientRect().top + 1 - view.documentTop);
  return layout.rowOfLine(view.state.doc.lineAt(line.from).number);
}

/**
 * Does `change`, which touches no row above `from`, without moving the first of `rows` that is on the screen. `cursor`: where that
 * then is, if the change moves it: it is to be seen all the same. `atTop`: also at the very top.
 */
export function heldStill(view: EditorView, rows: readonly (number | undefined)[], from: number, atTop: boolean, cursor: number | null, change: () => void): void {
  const before = layoutOf(view.state);
  const seesTheTop = untouched.has(view) && view.scrollDOM.scrollTop <= 0;
  const hand = hands.get(view);
  const pressed = topOfHand(view);
  const row = toHold(view, before, [hand && before.find(hand.section, hand.block), ...(seesTheTop ? [] : rows)], atTop);
  const old = row === undefined ? undefined : upperEdge(view, before, row);
  const line = row === undefined ? null : lineOf(view, before, row);
  const above = line && view.scrollDOM.getBoundingClientRect().top - line.getBoundingClientRect().top;
  change();
  const box = hand?.box;
  const goneBy = pressed !== undefined && box?.isConnected ? box.getBoundingClientRect().top - pressed : undefined;
  const held = row === undefined ? null : before.groups[row]!;
  const find = (): number | undefined => (held ? layoutOf(view.state).find(held.section, held.block) : undefined);
  const now = row === undefined || row < from ? undefined : find();
  if (goneBy) scrollBy(view.scrollDOM, goneBy, atTop);
  else if (goneBy === undefined && old !== undefined && now !== undefined) {
    const after = layoutOf(view.state);
    const moved = upperEdge(view, after, now);
    if (moved !== undefined && moved !== old) scrollBy(view.scrollDOM, moved - old, atTop);
    if (moved === undefined && above !== null) view.dispatch({ effects: EditorView.scrollIntoView(after.start(view.state.doc, now), { y: "start", yMargin: -above }), annotations: ours.of(true) });
  }
  if (cursor !== null && !isOnScreen(view, view.coordsAtPos(cursor)?.bottom)) view.dispatch({ effects: EditorView.scrollIntoView(cursor), annotations: ours.of(true) });
  // of rows that came or went above it CodeMirror knows the heights only when they are drawn
  else if (atTop || goneBy === 0 || goesOn(view)) return;
  else if (goneBy) bringBack(view, () => (box!.isConnected ? box!.getBoundingClientRect().top : undefined), view.scrollDOM.getBoundingClientRect().top - pressed!);
  else if (now !== undefined && now !== row && above !== null) bringTo(view, find, above);
}

/** `roomy`: also where too little stands below for that; then room is made there. Only for a new beginning: whatever else fills a
 *  short page, a picture say, leaves its title in sight. */
function scrollBy(box: HTMLElement, pixels: number, roomy: boolean): void {
  const wanted = box.scrollTop + pixels;
  box.scrollTop = wanted;
  if (!roomy || wanted - box.scrollTop < 1) return;
  box.style.setProperty(ROOM, `${wanted}px`);
  box.scrollTop = wanted;
}
/** So far one can scroll, however little there is; for the style sheet. */
const ROOM = "--room";
export const withoutRoom = (box: HTMLElement): void => void box.style.removeProperty(ROOM);

/** The topmost row on the screen, and how much of it is above the edge. */
export function topmost(view: EditorView): { readonly row: number; readonly above: number } | null {
  const layout = layoutOf(view.state);
  const row = rowAtEdge(view, layout);
  const line = row === undefined ? null : lineOf(view, layout, row);
  return row === undefined || !line ? null : { row, above: view.scrollDOM.getBoundingClientRect().top - line.getBoundingClientRect().top };
}

/** The first line of a row, or the box that stands instead of it, if it is drawn. */
function lineOf(view: EditorView, layout: Layout, row: number): Element | null {
  const start = layout.start(view.state.doc, row);
  const { node, offset } = view.domAtPos(start);
  if (node !== view.contentDOM) return (node instanceof Element ? node : node.parentElement)?.closest(".cm-line") ?? null;
  const { type } = view.lineBlockAt(start);
  const parts = Array.isArray(type) ? (type as readonly BlockInfo[]).map((part) => part.type) : [type];
  const isBox = parts.includes(BlockType.WidgetRange);
  let box = view.contentDOM.children.item(offset + (isBox ? parts.filter((part) => part === BlockType.WidgetBefore).length : 0));
  while (box && !isBox && !box.matches(".cm-line")) box = box.nextElementSibling; // the title above it
  return box;
}

/** So many times a row is brought to its place again: rows above it that are not drawn turn out higher or lower than was thought. */
const ROUNDS = 5;
/** What was last asked for in each view: it ends what was asked before, or both would add their pixels. */
const asked = new WeakMap<EditorView, number>();
/** Something else is to be brought to the eye from now on. Answers whether that is over: another thing was asked for, or his hand came. */
export function asks(view: EditorView): () => boolean {
  const mine = (asked.get(view) ?? 0) + 1;
  asked.set(view, mine);
  return () => asked.get(view) !== mine;
}
/** Where he turns the wheel or presses, nothing is brought any more: what he saw under the mouse is what he meant, and it stays there. */
export function handOn(view: EditorView): void {
  const { dom, scrollDOM } = view;
  // Whoever gives the page the keys, nothing moves. WebKit brings the cursor into sight although it is told not to, and CodeMirror brings a view that
  // stands at its very top back to where it was when it heard last of a scrolling: a menu used far from the cursor would throw one back to it.
  const { contentDOM } = view;
  contentDOM.focus = (options) => {
    const at = scrollDOM.scrollTop;
    HTMLElement.prototype.focus.call(contentDOM, options);
    if (scrollDOM.scrollTop !== at) scrollDOM.scrollTop = at;
  };
  dom.addEventListener("keydown", (e) => (hands.delete(view), isHeld(e) || untouched.delete(view)), true);
  dom.addEventListener("wheel", (e) => {
    if (e.ctrlKey || e.metaKey) return; // he makes it larger, and looks at the same
    untouched.delete(view);
    hands.delete(view);
    asks(view);
  }, { capture: true, passive: true });
  dom.addEventListener("pointerdown", (e) => {
    untouched.delete(view);
    asks(view);
    handIn(view, e.target);
    const line = e.target instanceof Element ? e.target.closest(".cm-line") : null;
    const was = line?.getBoundingClientRect().top;
    view.lineBlockAtHeight(0); // CodeMirror does now what it had kept for the next frame, also a way it was to scroll
    if (line?.isConnected) scrollDOM.scrollTop += line.getBoundingClientRect().top - was!;
  }, true);
}

/** The last row that was brought in each view, and how often it still will be. */
const ways = new WeakMap<EditorView, { rounds: number; readonly isOver: () => boolean; readonly again: () => void }>();
/** If a row is still on its way, that one counts, and not what stands there meanwhile: rows that have come can move it once more. */
function goesOn(view: EditorView): boolean {
  const way = ways.get(view);
  if (!way || way.isOver() || !way.rounds) return false;
  way.rounds = ROUNDS;
  return true;
}

/**
 * Brings a row to the upper edge with so many of its pixels above it. `row` is asked anew each time: news may come meanwhile.
 * `then` gets its line at the end.
 */
export function bringTo(view: EditorView, row: () => number | undefined, above: number | (() => number), then?: (line: Element) => void): void {
  const lineNow = (): Element | null => {
    const now = row();
    return now === undefined ? null : lineOf(view, layoutOf(view.state), now);
  };
  /** Where it begins on the screen; as long as it isn't drawn, where CodeMirror thinks it will. */
  const topNow = (): number | undefined => {
    const now = row();
    if (now === undefined) return undefined;
    const at = layoutOf(view.state).start(view.state.doc, now);
    const isDrawn = at >= view.viewport.from && at <= view.viewport.to;
    return isDrawn ? lineNow()?.getBoundingClientRect().top : view.documentTop + view.lineBlockAt(at).top;
  };
  bringBack(view, topNow, above, then && (() => [lineNow()].forEach((line) => line && then(line))));
}
/** The same with whatever `topNow` says the place of. */
function bringBack(view: EditorView, topNow: () => number | undefined, above: number | (() => number), then?: () => void): void {
  const isOver = asks(view);
  const way = { rounds: ROUNDS, isOver, again: () => bringBack(view, topNow, above, then) };
  ways.set(view, way);
  const correct = (): void =>
    view.requestMeasure({
      read: () => {
        const top = isOver() ? undefined : topNow();
        return top === undefined ? 0 : top - view.scrollDOM.getBoundingClientRect().top + (typeof above === "number" ? above : above());
      },
      write: (off) => {
        if (isOver()) return;
        if (Math.abs(off) >= 0.5) view.scrollDOM.scrollTop += off;
        if (--way.rounds) requestAnimationFrame(correct);
        else if (then) requestAnimationFrame(then);
      },
    });
  correct();
}

/**
 * All letters are about to get another size or font, or each line more or less room. What is answered is called once that is so:
 * then the cursor is brought to where it stands now in the height of the window; or the topmost row, with as much of it above the
 * edge, if the cursor is not to be seen. At the very top one goes on seeing the beginning.
 */
export function keepsInSight(view: EditorView): () => void {
  const way = ways.get(view);
  if (way && way.rounds && !way.isOver()) return way.again; // it is not yet where it was before the last time
  const { scrollDOM } = view;
  const edge = scrollDOM.getBoundingClientRect().top;
  const cursor = (): number | undefined => view.coordsAtPos(view.state.selection.main.head)?.top;
  const at = cursor();
  if (isOnScreen(view, at)) {
    const share = (at! - edge) / scrollDOM.clientHeight;
    const topNow = (): number => cursor() ?? view.documentTop + view.lineBlockAt(view.state.selection.main.head).top;
    return () => bringBack(view, topNow, () => -Math.min(share * scrollDOM.clientHeight, scrollDOM.clientHeight - view.defaultLineHeight));
  }
  const top = scrollDOM.scrollTop > 0 ? topmost(view) : null;
  if (!top) return () => undefined;
  const { section, block } = layoutOf(view.state).groups[top.row]!;
  const line = (): Element | null => {
    const row = layoutOf(view.state).find(section, block);
    return row === undefined ? null : lineOf(view, layoutOf(view.state), row);
  };
  const share = top.above / line()!.getBoundingClientRect().height;
  return () => bringTo(view, () => layoutOf(view.state).find(section, block), () => share * (line()?.getBoundingClientRect().height ?? 0));
}

/** The line is marked for a moment. Nothing of the page's own changes for it. */
export function shine(line: Element): void {
  line.animate([{ backgroundColor: "var(--highlight)" }, { backgroundColor: "transparent" }], { duration: 1500, easing: "ease-in" });
}

/** WebKitGTK goes on with the caret where it was if only the size, or the space round the text of its line, or what it stood in has changed. */
export function drawsCaretAnew({ contentDOM }: EditorView): void {
  const at = contentDOM.ownerDocument.getSelection();
  if (!at?.isCollapsed || !at.anchorNode || !contentDOM.contains(at.anchorNode)) return;
  const { anchorNode, anchorOffset } = at;
  at.removeAllRanges();
  at.collapse(anchorNode, anchorOffset);
}
