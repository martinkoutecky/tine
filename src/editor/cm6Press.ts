// The press of the mouse on a block, in one drawing from its start to its end. Until the button is released the block
// stays drawn as it was pressed; then the markup at the caret or the selection shows. A press that opens the editor is
// this editor's press from the start (`openedByPress`), so both ends of a drag are read from the same drawing.
import { StateEffect, StateField, EditorSelection, findClusterBreak, type EditorState, type SelectionRange } from "@codemirror/state";
import { EditorView, ViewPlugin, type MouseSelectionStyle, type ViewUpdate } from "@codemirror/view";
import type { CaretPos } from "../document";
import { shortcutKey } from "../base/shortcutKey";
import { endTextDrag, movedPastOutlinePress } from "../actions";
import { drawnAt, drawnConstruct, drawnTop, pressedInPreview } from "./cm6PreviewWidget";

type Ranges = readonly { from: number; to: number }[];
/** While the button is down: where markup shows (none after a press that opened the editor), and the range the pointer
 *  has passed over. That range is only drawn: the selection stays a caret at the place pressed until the release. */
interface Press { shown: Ranges; range?: EditorSelection }
const hold = StateEffect.define<Press | null>();
/** An edit or a selection that is not the mouse's ends the press and drops the range. */
const held = StateField.define<Press | null>({
  create: () => null,
  update: (value, tr) => {
    for (const effect of tr.effects) if (effect.is(hold)) return effect.value;
    return tr.docChanged || tr.selection && !tr.isUserEvent("select.pointer") ? null : value;
  },
});

/** The ranges whose markup shows now. */
export const markupShownAt = (state: EditorState): Ranges => state.field(held)?.shown ?? state.selection.ranges;
/** The block is still drawn as it was before the press that opened this editor. */
export const drawnAsPressed = (state: EditorState): boolean => state.field(held)?.shown.length === 0;
export const pressIsDown = (state: EditorState): boolean => state.field(held, false) != null;
/** What the release will select. */
export const rangeUnderWay = (state: EditorState): SelectionRange => (state.field(held, false)?.range ?? state.selection).main;

/** The release: the range becomes the selection, the hold ends and the markup shows, in one step. */
export function release(view: EditorView): void {
  const press = view.state.field(held);
  if (!press) return;
  const selection = press.range ?? view.state.selection;
  view.dispatch({ selection, effects: hold.of(null), userEvent: "select.pointer", scrollIntoView: selection.main.empty });
}

type OpeningPress = Extract<CaretPos, { press: unknown }>;
/** The character at a point; `assoc`: the side of it the point is on. */
interface Place { pos: number; assoc?: -1 | 1 }

function placeAt(view: EditorView, x: number, y: number): Place {
  const hit = view.dom.ownerDocument.elementFromPoint?.(x, y);
  const inPreview = hit && view.contentDOM.contains(hit) && pressedInPreview(hit, x, y);
  return inPreview || view.posAndSideAtCoords({ x, y }, false);
}

/** What a menu or dictation deletes or breaks without a key, as the key that does the same. */
const typedAs: Record<string, string | undefined> = { deleteContentBackward: "Backspace", deleteContentForward: "Delete", insertParagraph: "Enter", insertLineBreak: "Enter" };

const press = ViewPlugin.fromClass(class {
  /** The single click a double or triple click began with. Its release may have moved the text since. */
  first: { place: Place; x: number; y: number } | undefined;
  /** The press that opened this editor and where it put the caret, read from the block that was pressed (render/pressedPlace.ts). */
  opening: { place: Place; moved: OpeningPress["moved"] } | undefined;
  constructor(readonly view: EditorView) {
    // Before CodeMirror's own handler, which selects at once, and before every block's.
    this.window.addEventListener("mousedown", this.down, true);
    this.window.addEventListener("mouseup", this.release);
    this.window.addEventListener("mousemove", this.release);
    // Before every other owner of keys: the key of an input method goes no further than the window.
    for (const type of ["keydown", "beforeinput", "compositionstart"]) this.window.addEventListener(type, this.drop, true);
  }
  /** Anything but the mouse: a key, a composed word, dictation. It needs a caret in real text, and a construct drawn
   *  whole has none, so the markup shows first. The browser has chosen the place of dictated text by then. */
  drop = (event: Event) => {
    const typed = event as KeyboardEvent;
    if (!pressIsDown(this.view.state) || !this.view.contentDOM.contains(event.target as Node) || ["Shift", "Control", "Alt", "Meta"].includes(typed.key)) return;
    // Copying takes what is highlighted: it is the release.
    if ((typed.ctrlKey || typed.metaKey) && shortcutKey(typed) === "c") return release(this.view);
    this.view.dispatch({ effects: hold.of(null) });
    const { data, inputType, isComposing } = event as InputEvent, key = typedAs[inputType];
    if (event.type !== "beforeinput" || !data && !key || isComposing || !event.cancelable) return;
    event.preventDefault();
    if (data) this.view.dispatch(this.view.state.replaceSelection(data), { userEvent: "input.type", scrollIntoView: true });
    else this.view.contentDOM.dispatchEvent(new (this.window as Window & typeof globalThis).KeyboardEvent("keydown", { key, shiftKey: inputType === "insertLineBreak", bubbles: true, cancelable: true }));
  };
  get window() { return this.view.dom.ownerDocument.defaultView!; }
  down = (event: MouseEvent) => {
    const { contentDOM } = this.view, own = contentDOM.contains(event.target as Node);
    if (event.button !== 0) return;
    if (!this.opening) release(this.view); // the one before was lost
    if (event.detail < 2) this.first = undefined;
    // The rest of a double or triple click is for the block that was clicked, wherever its text has gone. And nothing
    // that a construct draws sees the press: the editor gets it as a press on its own text.
    if (!own && this.first || own && drawnConstruct(event.target as Element)) {
      event.preventDefault();
      event.stopImmediatePropagation();
      pressAgain(this.view, event, event.detail);
      return;
    }
    if (own && !pressIsDown(this.view.state)) this.view.dispatch({ effects: hold.of({ shown: this.view.state.selection.ranges }) });
  };
  release = (event: MouseEvent) => {
    if (event.type === "mouseup" ? event.button === 0 : !(event.buttons & 1)) release(this.view);
  };
  /** While the button is down the selection is painted from the editor's state: the browser paints none inside a drawn construct. */
  update({ state, startState, docChanged }: ViewUpdate) {
    if (docChanged) this.first = undefined;
    if (state.field(held, false) === startState.field(held, false)) return;
    if (!pressIsDown(state)) { this.caret?.remove(); endTextDrag(); }
    this.paint(state);
  }
  /** Something was drawn again under the highlight (the colours of code that arrive). */
  docViewUpdate({ state }: EditorView) { if (pressIsDown(state)) this.paint(state); }
  paint(state: EditorState) {
    const { view } = this, win = this.window as any, { from, to, empty } = rangeUnderWay(state), down = pressIsDown(state) && !empty;
    view.contentDOM.classList.toggle("cm6-press-painted", down);
    if (!down) return this.unpaint();
    const a = drawnAt(view, from, "start"), b = drawnAt(view, to, "end"), all = view.dom.ownerDocument.createRange();
    all.setStart(a.node, a.offset); all.setEnd(b.node, b.offset);
    // One range for each line or construct: WebKitGTK paints none that runs from one into another.
    const ranges = [...view.contentDOM.children].filter(row => all.intersectsNode(row)).map(row => {
      const part = all.cloneRange();
      if (!row.contains(a.node)) part.setStart(row, 0);
      if (!row.contains(b.node)) part.setEnd(row, row.childNodes.length);
      return part;
    });
    if (!win.Highlight) return this.boxes(ranges);
    win.CSS.highlights.set("tine-press", new win.Highlight(...ranges));
  }
  /** An engine without CSS highlights (macOS before Safari 17.2, an old Android WebView). */
  boxes(ranges: Range[]) {
    const doc = this.view.dom.ownerDocument, home = this.view.dom.getBoundingClientRect();
    this.unpaint();
    const paint = (box: DOMRect) => {
      const el = this.view.dom.appendChild(doc.createElement("span"));
      el.className = "cm6-press-box";
      el.style.cssText = `left:${box.left - home.left}px;top:${box.top - home.top}px;width:${box.width}px;height:${box.height}px`;
    };
    for (const range of ranges) for (const walk = doc.createTreeWalker(range.commonAncestorContainer, 4), part = doc.createRange(); ;) {
      // Only the text, as a highlight does; a range's own boxes include those of the elements it holds.
      const node = walk.currentNode, owner = node.parentElement!;
      if (node.nodeType === 3 && range.intersectsNode(node) && !owner.closest(".katex-mathml") && getComputedStyle(owner).visibility !== "hidden") {
        part.selectNodeContents(node);
        if (node === range.startContainer) part.setStart(node, range.startOffset);
        if (node === range.endContainer) part.setEnd(node, range.endOffset);
        for (const box of part.getClientRects()) paint(box);
      }
      if (!walk.nextNode()) break;
    }
  }
  unpaint() { for (const el of [...this.view.dom.querySelectorAll(".cm6-press-box")]) el.remove(); (this.window as any).CSS?.highlights?.delete("tine-press"); }
  caret: HTMLElement | undefined;
  /** The browser draws no caret inside a construct that is not text; until the release this one stands there. */
  caretAt(x: number, y: number) {
    const doc = this.view.dom.ownerDocument as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null };
    const at = doc.caretRangeFromPoint?.(x, y), own = at?.getBoundingClientRect(), home = this.view.dom.getBoundingClientRect();
    let box = own && { left: own.left, top: own.top, height: own.height };
    // Before the first character of a wrapped row the browser puts it at the end of the row above.
    if (at && own!.bottom < y && at.startOffset < (at.startContainer as Text).length) {
      at.setEnd(at.startContainer, at.startOffset + 1);
      const { left, right, top, height } = [...at.getClientRects()].pop()!;
      box = { left: x - left < right - x ? left : right, top, height };
    }
    if (!box?.height) return;
    this.caret = this.view.dom.appendChild(doc.createElement("span"));
    this.caret.className = "cm6-held-caret";
    this.caret.style.cssText = `left:${box.left - home.left}px;top:${box.top - home.top}px;height:${box.height}px`;
  }
  destroy() {
    this.caret?.remove();
    if (pressIsDown(this.view.state)) { this.unpaint(); endTextDrag(); }
    this.window.removeEventListener("mousedown", this.down, true);
    this.window.removeEventListener("mouseup", this.release);
    this.window.removeEventListener("mousemove", this.release);
    for (const type of ["keydown", "beforeinput", "compositionstart"]) this.window.removeEventListener(type, this.drop, true);
  }
});

/** What a click of `clicks` selects at a place: nothing, the run of characters of one kind (a word, emoji, dots), the line. */
function unit({ state }: EditorView, { pos, assoc = 1 }: Place, clicks: number): SelectionRange {
  const line = state.doc.lineAt(pos), { text } = line, at = pos - line.from;
  if (clicks < 2 || !text) return EditorSelection.cursor(pos, assoc);
  if (clicks > 2) return EditorSelection.range(line.from, Math.min(line.to + 1, state.doc.length));
  const after = at < text.length && (assoc > 0 || !at), kindOf = state.charCategorizer(pos), next = (i: number, forward: boolean) => findClusterBreak(text, i, forward);
  let from = after ? at : next(at, false), to = after ? next(at, true) : at;
  const kind = kindOf(text.slice(from, to));
  while (from > 0 && kindOf(text.slice(next(from, false), from)) === kind) from = next(from, false);
  while (to < text.length && kindOf(text.slice(to, next(to, true))) === kind) to = next(to, true);
  return EditorSelection.range(line.from + from, line.from + to);
}

function select(view: EditorView, event: MouseEvent): MouseSelectionStyle | null {
  if (event.button !== 0) return null;
  const own = view.plugin(press)!, before = view.state.selection;
  /** The range under way changes; CodeMirror is told that the caret stays where it is. */
  const pass = (range: SelectionRange) => {
    const now = view.state.field(held);
    if (now && !(now.range ?? view.state.selection).main.eq(range, true)) view.dispatch({ effects: hold.of({ ...now, range: EditorSelection.create([range]) }) });
  };
  const first = event.detail > 1 ? own.first : undefined;
  const opening = own.opening, start = opening?.place ?? first?.place ?? placeAt(view, event.clientX, event.clientY);
  own.opening = undefined;
  if (view.dom.ownerDocument.elementFromPoint?.(event.clientX, event.clientY)?.closest(".cm6-preview")) own.caretAt(event.clientX, event.clientY);
  if (!first) own.first = { place: start, x: event.clientX, y: event.clientY };
  // A later click of the same place follows the character it named, wherever the first release has put it.
  const now = first && view.coordsAtPos(start.pos, 1), dx = now ? now.left - first.x : 0, dy = now ? (now.top + now.bottom) / 2 - first.y : 0;
  let over = false, slipped = false;
  /** Less than 4 px is a click. */
  const moved = (to: MouseEvent) => slipped ||= opening ? opening.moved(to) : movedPastOutlinePress(to, event.clientX, event.clientY);
  return {
    update({ state }) { over ||= !pressIsDown(state); },
    get(at, extend) {
      if (over) return view.state.selection;
      // The caret of an opening press can stand beside what the editor draws at the pointer: a click that slips is no drag.
      const end = at === event || !moved(at) ? start : placeAt(view, at.clientX + dx, at.clientY + dy);
      if (end.pos !== start.pos) own.caret?.remove();
      const from = unit(view, start, event.detail), to = unit(view, end, event.detail);
      pass(extend ? before.main.extend(to.from, to.to) : start.pos === end.pos ? from
        : start.pos < end.pos ? EditorSelection.range(from.from, to.to) : EditorSelection.range(from.to, to.from));
      return at === event ? EditorSelection.single(start.pos) : view.state.selection;
    },
  };
}

export const cm6Press = [held, press, EditorView.mouseSelectionStyle.of(select)];

/** `event` as a press on this editor's own text. */
function pressAgain(view: EditorView, { clientX, clientY, screenX, screenY, shiftKey, altKey, ctrlKey, metaKey }: MouseEvent, detail: number) {
  view.contentDOM.dispatchEvent(new (view.dom.ownerDocument.defaultView as Window & typeof globalThis).MouseEvent("mousedown",
    { bubbles: true, cancelable: true, button: 0, buttons: 1, clientX, clientY, detail, screenX, screenY, shiftKey, altKey, ctrlKey, metaKey }));
}

/** The press that opened this editor, now the editor's own: drawn as the block was, with the caret at the character
 *  under the pointer. It is a first click, also when the one before it was made elsewhere. False without a layout. */
export function openedByPress(view: EditorView, { press: event, offset, side, settle, moved, across }: OpeningPress, widgets: () => Ranges): boolean {
  if (!view.contentDOM.getBoundingClientRect().height) return false;
  view.dispatch({ effects: hold.of({ shown: [] }) });
  const pos = Math.min(offset ?? Infinity, view.state.doc.length);
  /** The top of that character as it is drawn now, also inside a drawn construct. */
  const top = () => {
    const inWidget = widgets().some(span => side > 0 ? span.from <= pos && pos < span.to : span.from < pos && pos <= span.to) && [...view.contentDOM.querySelectorAll(".cm6-preview")].reverse().find(el => view.posAtDOM(el) <= pos);
    return pos < view.state.doc.length ? drawnTop(view, inWidget || undefined, pos, side) : undefined;
  };
  // The same scroller in this drawing: a code body's is the editor's own, a card's or a table's is inside its widget.
  const place = () => {
    settle(top);
    if (!across) return;
    const under = view.dom.ownerDocument.elementFromPoint(event.clientX, event.clientY);
    for (let el = under && view.dom.contains(under) ? under : view.scrollDOM; el !== view.dom; el = el.parentElement!)
      if (el.scrollWidth > el.clientWidth) { el.scrollLeft = across; break; }
  };
  place();
  view.plugin(press)!.opening = { place: { pos, assoc: side }, moved };
  pressAgain(view, event, 1);
  // Again once the text above a code body is drawn too, still before anything is painted.
  queueMicrotask(() => { if (view.dom.isConnected) place(); });
  return true;
}
