// The press of the mouse on a block, in one drawing from its start to its end. Until the button is released the block
// stays drawn as it was pressed; then the markup at the caret or the selection shows. A press that opens the editor is
// this editor's press from the start (`openedByPress`), so both ends of a drag are read from the same drawing.
import { StateEffect, StateField, EditorSelection, findClusterBreak, type EditorState, type SelectionRange } from "@codemirror/state";
import { EditorView, ViewPlugin, type MouseSelectionStyle, type ViewUpdate } from "@codemirror/view";
import type { CaretPos } from "../document";
import { imeOwnsKey, shortcutKey } from "../base/shortcutKey";
import { editorKey } from "../actions";
import { isMac } from "../nativeChrome";
import type { PreviewSpan } from "./cm6Preview";
import { drawnAt, drawnConstruct, pressedInPreview } from "./cm6PreviewWidget";

type Ranges = readonly { from: number; to: number }[];
const hold = StateEffect.define<Ranges | null>();
/** While the button is down: where markup shows. None after a press that opened the editor. An edit or a selection that
 *  is not the mouse's ends it, so no later key acts on markup nobody sees. */
const held = StateField.define<Ranges | null>({
  create: () => null,
  update: (value, tr) => {
    for (const effect of tr.effects) if (effect.is(hold)) return effect.value;
    return tr.docChanged || tr.selection && !tr.isUserEvent("select.pointer") ? null : value;
  },
});

/** The ranges whose markup shows now. */
export const markupShownAt = (state: EditorState): Ranges => state.field(held) ?? state.selection.ranges;
/** The block is still drawn as it was before the press that opened this editor. */
export const drawnAsPressed = (state: EditorState): boolean => state.field(held)?.length === 0;
export const pressIsDown = (state: EditorState): boolean => state.field(held, false) != null;

/** Whether `event` replaces the selection: a character, a line break, a deletion, cut or paste. `command`: the one Tine
 *  binds to it, which acts on the caret or keeps the selected text. */
function replacesSelection(event: KeyboardEvent, command: string | null): boolean {
  if (imeOwnsKey(event) || ["Enter", "Backspace", "Delete", "Dead"].includes(event.key)) return command === null;
  if (command !== null) return false;
  if (event.key.length > 1) return event.key === "Insert" && event.shiftKey;
  // AltGr types, and Windows reports it as Ctrl+Alt; Option types on a Mac, where Ctrl has the Emacs deletions.
  if (event.getModifierState("AltGraph")) return true;
  if (event.ctrlKey || event.metaKey) return (isMac && event.ctrlKey ? "dhko" : "xv").includes(shortcutKey(event));
  return isMac || !event.altKey;
}

/** A key while the button is down. A selection that begins or ends inside a construct and goes on past it can hold
 *  markup the drawing hides: a link's address. No key replaces that unseen: this one shows the markup, and the next one
 *  acts. True when it did. A word being composed cannot wait, so it goes to the caret. */
export function keyShowsMarkup(view: EditorView, event: KeyboardEvent, { spans, concealed }: { spans: readonly PreviewSpan[]; concealed: readonly PreviewSpan[] | null }): boolean {
  const { state } = view, { from, to, head } = state.selection.main;
  if (!pressIsDown(state) || from === to || !concealed?.length || !replacesSelection(event, editorKey(event).command)) return false;
  // What a concealed construct draws hides the markup of all that is inside it, but not brackets the view draws too.
  const hides = spans.some(span => (from > span.from
    ? from < span.to && to >= span.to && span.text?.to !== span.to
    : to > span.from && to < span.to && span.text?.from !== span.from)
    && !span.text?.look?.()?.brackets && concealed.some(whole => whole.from <= span.from && span.to <= whole.to));
  if (!hides) return false;
  const composes = imeOwnsKey(event);
  view.dispatch({ effects: hold.of(null), ...(composes && { selection: { anchor: head } }) });
  return !composes;
}

type OpeningPress = Extract<CaretPos, { press: unknown }>;
/** `pos` is the character at a point, or the nearer edge of a construct (`within`) that names none there; `assoc` the
 *  side of it the point is on. */
interface Place { pos: number; assoc?: -1 | 1; within?: Element }

function placeAt(view: EditorView, x: number, y: number): Place {
  const hit = view.dom.ownerDocument.elementFromPoint?.(x, y);
  const inPreview = hit && view.contentDOM.contains(hit) && pressedInPreview(hit, x, y);
  return inPreview || view.posAndSideAtCoords({ x, y }, false);
}

const press = ViewPlugin.fromClass(class {
  /** The single click a double or triple click began with. Its release may have moved the text since. */
  first: { place: Place; x: number; y: number } | undefined;
  /** The press that opened this editor and where it put the caret, read from the block that was pressed (render/pressedPlace.ts). */
  opening: { pos: number; moved: OpeningPress["moved"] } | undefined;
  constructor(readonly view: EditorView) {
    // Before CodeMirror's own handler, which selects at once, and before every block's.
    this.window.addEventListener("mousedown", this.down, true);
    this.window.addEventListener("mouseup", this.release);
    this.window.addEventListener("mousemove", this.release);
  }
  get window() { return this.view.dom.ownerDocument.defaultView!; }
  down = (event: MouseEvent) => {
    const { state, contentDOM } = this.view, own = contentDOM.contains(event.target as Node);
    if (event.button !== 0) return;
    if (event.detail < 2) this.first = undefined;
    // The rest of a double or triple click is for the block that was clicked, wherever its text has gone. And nothing
    // that a construct draws sees the press: the editor gets it as a press on its own text.
    if (!own && this.first || own && drawnConstruct(event.target as Element)) {
      event.preventDefault();
      event.stopImmediatePropagation();
      pressAgain(this.view, event, event.detail);
      return;
    }
    if (own && !pressIsDown(state)) this.view.dispatch({ effects: hold.of(state.selection.ranges) });
  };
  release = (event: MouseEvent) => {
    const { state } = this.view;
    if ((event.type === "mouseup" ? event.button !== 0 : event.buttons & 1) || !pressIsDown(state)) return;
    this.view.dispatch({ effects: hold.of(null), scrollIntoView: state.selection.main.empty });
  };
  /** While the button is down the selection is painted from the editor's state: the browser paints none inside a drawn construct. */
  update({ view, state, startState, selectionSet, docChanged }: ViewUpdate) {
    if (docChanged) this.first = undefined;
    const held = pressIsDown(state);
    if (!selectionSet && held === pressIsDown(startState)) return;
    if (!held) this.caret?.remove();
    const win = this.window as any, { from, to, empty } = state.selection.main, down = held && !empty && !!win.Highlight;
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
    win.CSS.highlights.set("tine-press", new win.Highlight(...ranges));
  }
  unpaint() { (this.window as any).CSS?.highlights?.delete("tine-press"); }
  caret: HTMLElement | undefined;
  /** The browser draws no caret inside a construct that is not text; until the release this one stands there. */
  caretAt(x: number, y: number) {
    const doc = this.view.dom.ownerDocument as Document & { caretRangeFromPoint?: (x: number, y: number) => Range | null };
    const box = doc.caretRangeFromPoint?.(x, y)?.getBoundingClientRect(), home = this.view.dom.getBoundingClientRect();
    if (!box?.height) return;
    this.caret = this.view.dom.appendChild(doc.createElement("span"));
    this.caret.className = "cm6-held-caret";
    this.caret.style.cssText = `left:${box.left - home.left}px;top:${box.top - home.top}px;height:${box.height}px`;
  }
  destroy() {
    this.caret?.remove();
    if (pressIsDown(this.view.state)) this.unpaint();
    this.window.removeEventListener("mousedown", this.down, true);
    this.window.removeEventListener("mouseup", this.release);
    this.window.removeEventListener("mousemove", this.release);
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
  const first = event.detail > 1 ? own.first : undefined;
  const at = first?.place ?? placeAt(view, event.clientX, event.clientY), opening = own.opening, start = (opening?.pos ?? at.pos) === at.pos ? at : { pos: opening!.pos, within: at.within };
  own.opening = undefined;
  if (view.dom.ownerDocument.elementFromPoint?.(event.clientX, event.clientY)?.closest(".cm6-preview")) own.caretAt(event.clientX, event.clientY);
  if (!first) own.first = { place: start, x: event.clientX, y: event.clientY };
  // A later click of the same place follows the character it named, wherever the first release has put it.
  const now = first && view.coordsAtPos(start.pos, 1), dx = now ? now.left - first.x : 0, dy = now ? (now.top + now.bottom) / 2 - first.y : 0;
  let over = false;
  return {
    update({ state }) { over ||= !pressIsDown(state); },
    get(at, extend) {
      if (over) return view.state.selection;
      // The caret of an opening press can stand beside what the editor draws at the pointer: a click that slips is no drag.
      const end = at === event || opening && !opening.moved(at) ? start : placeAt(view, at.clientX + dx, at.clientY + dy);
      if (end.pos !== start.pos) own.caret?.remove();
      const from = unit(view, start, event.detail), to = unit(view, end, event.detail);
      if (extend) return EditorSelection.create([before.main.extend(to.from, to.to)]);
      if (start.pos === end.pos || start.within && start.within === end.within) return EditorSelection.create([from]);
      return EditorSelection.create([start.pos < end.pos ? EditorSelection.range(from.from, to.to) : EditorSelection.range(from.to, to.from)]);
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
export function openedByPress(view: EditorView, { press: event, offset, settle, moved }: OpeningPress, widgets: () => Ranges): boolean {
  if (!view.contentDOM.getBoundingClientRect().height) return false;
  view.dispatch({ effects: hold.of([]) });
  const pos = Math.min(offset ?? Infinity, view.state.doc.length);
  /** The top of that character as it is drawn now, also inside a drawn construct. */
  const top = () => {
    if (pos >= view.state.doc.length) return undefined;
    if (!widgets().some(span => span.from <= pos && pos < span.to)) return view.coordsAtPos(pos, 1)?.top;
    const { node, offset: at } = drawnAt(view, pos, "start"), range = view.dom.ownerDocument.createRange();
    range.setStart(node, at);
    const box = range.getBoundingClientRect();
    return node.nodeType === 3 && box.height ? box.top : undefined;
  };
  const place = () => settle(top);
  place();
  view.plugin(press)!.opening = { pos, moved };
  pressAgain(view, event, 1);
  // Again once the text above a code body is drawn too, still before anything is painted.
  queueMicrotask(() => { if (view.dom.isConnected) place(); });
  return true;
}
