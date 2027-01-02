// The code of a block (chapter 03), for the lines on the screen only: the number beside each line, the colours of its language,
// and, where long lines aren't broken, the box in which it scrolls sideways.
import { type EditorState, type Extension, Prec, type Range, StateEffect } from "@codemirror/state";
import { BlockWrapper, Decoration, EditorView, keymap } from "@codemirror/view";
import type { Mark } from "../../channel";
import { afterPaint } from "./after-paint";
import { Coloured, type Stretch } from "./code-colours";
import { languageOf } from "./code-language";
import type { LineLook } from "./dress";
import type { Group, Layout } from "./layout";

/** More of some code has been read: its colours can be drawn. */
export const coloursAnew: ReturnType<typeof StateEffect.define<null>> = StateEffect.define<null>();

interface Known {
  readonly language: string;
  /** null: it has no colours, or its language is on its way. */
  coloured: Coloured | null;
  /** The code in it that is on the screen. */
  code: string;
}

/** So many are kept: more than can be on the screen. */
const KEPT = 40;

/** A tab ends where a fourth letter would. */
const TAB = 4;
function longest(code: string): number {
  let most = 0;
  for (const line of code.split("\n")) if (line.length * TAB > most) most = Math.max(most, line.length + (line.split("\t").length - 1) * (TAB - 1));
  return most;
}
/** Not at each letter another one. */
const STEP = 20;

const colours = new Map<string, Decoration>();
function colour(kind: string): Decoration {
  let found = colours.get(kind);
  if (!found) colours.set(kind, (found = Decoration.mark({ class: kind })));
  return found;
}

/** A row, as far as its code has to know it. */
export interface CodeRow {
  readonly layout: Layout;
  readonly row: number;
  readonly text: string;
  readonly marks: readonly Mark[];
  /** The keyboard composes in it. */
  readonly isLeftAlone: boolean;
}

export const isCode = ({ kind }: Mark): boolean => typeof kind !== "string" && "CodeText" in kind;

/** Where the code of this mark stands in the document. */
export function placeOfCode(state: EditorState, layout: Layout, row: number, { from, to }: Pick<Mark, "from" | "to">): { readonly from: number; readonly to: number } {
  return { from: layout.position(state.doc, { row, at: from }), to: layout.position(state.doc, { row, at: to }, true) };
}

export class Codes {
  private readonly wraps: () => boolean;
  private readonly known = new Map<string, Known>();
  /** Some code is not yet read to the end of what is on the screen. */
  private isBehind = false;

  constructor(wraps: () => boolean) {
    this.wraps = wraps;
  }

  /** `lookOf`: how a line within this code looks. `boxes`: those that scroll. */
  draw(view: EditorView, of: CodeRow, lookOf: (code: Mark) => LineLook, made: Range<Decoration>[], boxes: Range<BlockWrapper>[]): void {
    const g = of.layout.groups[of.row]!;
    of.marks.filter(isCode).forEach((mark, nth) => {
      const { from, to } = placeOfCode(view.state, of.layout, of.row, mark);
      const code = of.text.slice(mark.from, mark.to);
      this.lines(view, g, from, to, code, made);
      const { CodeText: language } = mark.kind as { readonly CodeText: string };
      const known = this.of(view, `${g.section} ${g.block} ${nth}`, language, code);
      if (known) this.colours(view, of, mark, known, made);
      if (this.wraps()) return;
      const { name, style } = lookOf(mark);
      boxes.push(BlockWrapper.create({ tagName: "div", attributes: { class: `code-box ${name}`, style, dir: "ltr" } }).range(from, to));
    });
  }

  /** The number beside each line. Where the screen breaks a line and the text does not (W10), the rest has none. */
  private lines({ state, viewport }: EditorView, { cuts }: Group, from: number, to: number, code: string, made: Range<Decoration>[]): void {
    const [first, last] = [state.doc.lineAt(from).number, state.doc.lineAt(to).number];
    const wide = this.wraps() ? "" : `;--longest:${Math.ceil((longest(code) + 1) / STEP) * STEP}`;
    const start = Math.max(first, state.doc.lineAt(Math.max(from, viewport.from)).number);
    const isCut = cutLines(state, first, last, code, cuts.length > 0);
    const digits = String(last - first + 1 - isCut.size).length;
    let number = start - first + 1 - [...isCut].filter((n) => n <= start).length;
    for (let n = start; n <= last; n++) {
      const line = state.doc.line(n);
      if (line.from > viewport.to) return;
      if (n > start && !isCut.has(n)) number++;
      const data = isCut.has(n) ? {} : { "data-line": String(number) };
      made.push(Decoration.line({ class: "coded", attributes: { style: `--digits:${digits}${wide}`, ...data } }).range(line.from));
    }
  }

  private colours({ state, viewport }: EditorView, { layout, row, isLeftAlone }: CodeRow, { from, to }: Mark, known: Known, made: Range<Decoration>[]): void {
    const its = placeOfCode(state, layout, row, { from, to });
    const inCode = (at: number): number => layout.place(state.doc, Math.min(Math.max(at, its.from), its.to))!.at - from;
    const [a, b] = [inCode(viewport.from), inCode(viewport.to)];
    if (a >= b || !known.coloured) return;
    let found: readonly Stretch[] = known.coloured.last;
    if (!isLeftAlone) {
      const read = known.coloured.stretches(a, b);
      this.isBehind ||= !read.isAll;
      found = read.found;
    }
    for (const { from: f, to: t, kind } of found) if (t > a && f < b) made.push(colour(kind).range(layout.position(state.doc, { row, at: from + f }), layout.position(state.doc, { row, at: from + t }, true)));
  }

  /** null: it is in no language that is known, or that is still on its way. */
  private of(view: EditorView, name: string, language: string, code: string): Known | null {
    const old = this.known.get(name);
    if (old?.language === language) {
      this.known.delete(name); // the newest stand last
      this.known.set(name, old);
      old.code = code;
      old.coloured?.becomes(code);
      return old.coloured && old;
    }
    const known: Known = { language, coloured: null, code };
    this.known.set(name, known);
    for (const oldest of this.known.keys()) if (this.known.size > KEPT) this.known.delete(oldest);
    void languageOf(language).then(
      (found) => {
        if (!found || this.known.get(name) !== known) return;
        known.coloured = new Coloured(found, known.code);
        this.tell(view);
      },
      () => this.known.get(name) === known && this.known.delete(name), // it can't be loaded: the next one who draws it tries again
    );
    return null;
  }

  /** To be called when all is drawn: the rest is read behind the picture. */
  goOn(view: EditorView): void {
    if (!this.isBehind) return;
    this.isBehind = false;
    afterPaint(() => this.tell(view));
  }

  private tell(view: EditorView): void {
    if (view.dom.isConnected) view.dispatch({ effects: coloursAnew.of(null) });
  }
}

/** The lines of the document with which no line of the code begins. */
function cutLines(state: EditorState, first: number, last: number, code: string, areCuts: boolean): ReadonlySet<number> {
  const found = new Set<number>();
  if (!areCuts) return found;
  let at = 0;
  for (let n = first; n < last; n++) {
    at += state.doc.line(n).length;
    if (code.charAt(at) === "\n") at++;
    else found.add(n + 1);
  }
  return found;
}

/** The box round this place that scrolls sideways. */
function boxAt(view: EditorView, position: number): Element | null {
  const { node } = view.domAtPos(position);
  return (node instanceof Element ? node : node.parentElement)?.closest(".code-box") ?? null;
}

/** Where Home and End lead in such a box; the editor would look for the edge of the column. Null: this place is in none. */
export function edgeInItsBox(view: EditorView, position: number, isEnd: boolean): number | null {
  const line = view.state.doc.lineAt(position);
  return boxAt(view, position) && (isEnd ? line.to : line.from);
}
const toEdge = (isEnd: boolean, stretches: boolean) => (view: EditorView): boolean => {
  const { anchor, head } = view.state.selection.main;
  const edge = edgeInItsBox(view, head, isEnd);
  if (edge === null) return false;
  // Home goes to the first letter, and once more before the blanks, as the editor has it everywhere
  const letter = isEnd ? edge : edge + /^\s*/.exec(view.state.doc.lineAt(head).text)![0].length;
  const to = head === letter ? edge : letter;
  view.dispatch({ selection: { anchor: stretches ? anchor : to, head: to }, userEvent: "select", scrollIntoView: true });
  return true;
};
export const edgeKeys: Extension = Prec.high(
  keymap.of([
    { key: "Home", run: toEdge(false, false), shift: toEdge(false, true) },
    { key: "End", run: toEdge(true, false), shift: toEdge(true, true) },
  ]),
);

/** Where code scrolls sideways, what is brought into sight has to come into sight there, too: the editor sees to the column alone. */
export const seenInItsBox: Extension = EditorView.scrollHandler.of((view, { head }, { xMargin }) => {
  const { node, offset } = view.domAtPos(head);
  const box = boxAt(view, head);
  if (!box || box.scrollWidth <= box.clientWidth) return false;
  // the editor can't be asked where it stands in the midst of its own drawing
  const line = (node instanceof Element ? node : node.parentElement)!.closest(".coded");
  if (!line) return false;
  const before = document.createRange();
  before.setStart(line, 0);
  before.setEnd(node, offset);
  const { left } = box.getBoundingClientRect();
  const numbers = numbersOf(box);
  const at = Math.max(line.getBoundingClientRect().left + numbers, ...[...before.getClientRects()].map((r) => r.right));
  const [from, to] = [left + box.clientLeft + numbers, left + box.clientLeft + box.clientWidth];
  if (at - xMargin < from) box.scrollLeft -= from + xMargin - at;
  else if (at + xMargin > to) box.scrollLeft += at + xMargin - to;
  return false;
});
/** So much of the box the numbers cover. */
const numbersOf = (box: Element): number => parseFloat(getComputedStyle(box.querySelector(".coded") ?? box).paddingLeft) || 0;
