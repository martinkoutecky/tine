// Boxes that somebody else draws in; the editor leaves the box and gives it its height (W9). Among the words of a row, each in
// the place of a part of its text: a picture; while the cursor is at one, its text is shown instead. And above a section.
import { StateEffect } from "@codemirror/state";
import { type EditorView, WidgetType } from "@codemirror/view";
import type { BlockId, Quoted, Slot, SlotKind } from "../../channel";
import { type LineLook, looksAs, wear } from "./dress";
import { ours, writtenRow } from "./focus";
import { heldStill } from "./still";
import { type Asks, drawQuoted, wearReference } from "./words";
import { holdsPicture } from "./picture";

/** Draws into the box, says how high that is, now or later and whenever it changes, and answers with what undoes it.
 *  `box.dataset.source`, in a row: the text in whose place it stands. When it shows something else, it is drawn into again, with
 *  what was drawn before still in it. */
export type DrawBox = (box: HTMLElement, isHigh: (pixels: number) => void) => () => void;
export type DrawSlot = (what: SlotKind, ...args: [...Parameters<DrawBox>, by: InSlot]) => () => void;

/** What a box among the words is given. */
export interface InSlot {
  /** Changes what stands in it, later than when it was first drawn: what one reads stays where it is on the screen (W5). */
  still(change: () => void): void;
  /** Writes what another block says into this part of it; `draws`: the boxes among those words. Answers with what undoes them. */
  write(into: HTMLElement, says: Quoted, draws: DrawSlot): () => void;
}

/** Boxes have another height than before, or may stand again where a word was composed. */
export const boxesAnew: ReturnType<typeof StateEffect.define<null>> = StateEffect.define<null>();

/** Of a box that has never said how high it is: a line. */
const UNKNOWN = 26;

/** Which box: of two of one kind in a row, the first or the second. */
export interface Named {
  readonly section: number;
  readonly block: BlockId;
  readonly what: SlotKind;
  readonly nth: number;
}

/** Something to write in of its own. */
const isWrittenIn = (target: EventTarget | null): boolean => target instanceof HTMLInputElement || (target instanceof HTMLElement && target.isContentEditable);
/** In the space that a box above a section leaves free: on itself, or on the one element that is drawn into it to hold all others. */
export const isBeside = (target: EventTarget | null): target is HTMLElement =>
  target instanceof HTMLElement && (target.matches(".above") || target.parentElement?.matches(".above") === true);

/** As `DrawBox`, in this editor. */
type Drawn = (...args: [...Parameters<DrawBox>, view: EditorView]) => () => void;

class Box extends WidgetType {
  private readonly boxes: Boxes;
  readonly name: string;
  readonly draw: Drawn;
  /** What it shows, as far as its name doesn't say: when this is another, it is drawn anew in its element. */
  readonly shows: string;
  /** The text in whose place it stands; null: it stands above a section. */
  readonly source: string | null;
  private readonly height: number;
  /** Of the row that it stands under, or in the place of; null: it stands above a section. */
  private readonly line: LineLook | null;

  constructor(boxes: Boxes, name: string, draw: Drawn, shows: string, source: string | null, height: number, line: LineLook | null) {
    super();
    this.boxes = boxes;
    this.name = name;
    this.draw = draw;
    this.shows = shows;
    this.source = source;
    this.height = height;
    this.line = line;
  }

  override eq(other: Box): boolean {
    return other.name === this.name && other.shows === this.shows && other.source === this.source && other.height === this.height && looksAs(other.line, this.line);
  }

  /** The same element as long as the box stands somewhere. CodeMirror asks anew for a box behind the word that is being
   *  composed, at every letter; another element there, and WebKit ends the word. */
  override toDOM(view: EditorView): HTMLElement {
    const box = this.boxes.take(this, view);
    this.fit(box);
    return box;
  }

  override updateDOM(box: HTMLElement, view: EditorView, from: Box): boolean {
    if (from.name !== this.name) return false;
    this.boxes.show(this, view);
    this.fit(box);
    return true;
  }

  private fit(box: HTMLElement): void {
    if (this.line) wear(box, this.line, "above");
    box.style.height = `${this.height}px`;
    if (this.source !== null) box.dataset["source"] = this.source; // `readRightly` puts it back into the line
  }

  override destroy(): void {
    this.boxes.giveBack(this.name);
  }

  override get estimatedHeight(): number {
    return this.height;
  }

  /** A press on one in a row puts the cursor there; one above a section keeps what is done in it, but not beside all that is in it. */
  override ignoreEvent(e: Event): boolean {
    return this.source === null && !(e.type === "mousedown" && isBeside(e.target));
  }
}

/** Of a box that stands for a text in which one writes between signs: where, from the beginning of that text. */
export const wordsOfBox: WeakMap<Element, readonly [number, number]> = new WeakMap();
export function wordsIn(what: SlotKind, source: string): readonly [number, number] {
  return "Formula" in what ? [what.Formula.opens, source.length - what.Formula.closes] : [source.length, source.length];
}

/** The same, said on the box itself, where it is known where in the text of the row it stands (`inBox`). */
export function wearWords(element: HTMLElement, [first, last]: readonly [number, number], from: number): void {
  element.dataset["first"] = String(from + first);
  element.dataset["at"] = String(from + last);
}

/** What a box is, apart from what it shows: the result beside a line of a calculator changes as one types, and the box stays
 *  the same, also behind a word that is being composed; a picture gets another size. A kind without a line here is all that it holds: when any of it
 *  changes the box is another one, and a word that is being composed beside it ends. */
const nameOf = (what: SlotKind): string => Object.keys(what)[0]!;
export function kindOf(what: SlotKind): string {
  if ("Calculated" in what) return `Calculated ${what.Calculated.line}`;
  if ("Media" in what) return "Media " + what.Media.file;
  if ("Code" in what) return "Code";
  return "Picture" in what ? `Picture ${what.Picture.file}` : JSON.stringify(what);
}

/** For the name of each of a row's boxes: of those that are alike, the first or the second (`Named.nth`). */
export function nthOf(slots: readonly Slot[]): readonly number[] {
  const found = new Map<string, number>();
  return slots.map(({ what }) => {
    const kind = kindOf(what);
    const nth = found.get(kind) ?? 0;
    found.set(kind, nth + 1);
    return nth;
  });
}

/** So many heights are kept. */
const HEIGHTS = 5000;

export class Boxes {
  /** A row that comes back to the screen has at once the height it had. */
  private readonly high = new Map<string, number>();
  private readonly told = new Map<string, number>();
  /** Those that stand somewhere. `places`: how many of the editor's boxes hold the element; for a moment it can be two. */
  private readonly drawn = new Map<string, { readonly element: HTMLElement; places: number; shows: string; undo: () => void }>();
  private readonly drawSlot: DrawSlot;
  private readonly asks: Asks;
  /** What is to be changed in boxes, all in one, as each costs a layout. */
  private changes: (() => void)[] = [];

  constructor(drawSlot: DrawSlot, asks: Asks) {
    this.drawSlot = drawSlot;
    this.asks = asks;
  }

  /** `source`: the text in whose place it stands. */
  inRow(named: Named, source: string): WidgetType {
    const draw = (box: HTMLElement, isHigh: (pixels: number) => void, view: EditorView): (() => void) => {
      if ("Formula" in named.what) wordsOfBox.set(box, wordsIn(named.what, source));
      holdsPicture(box, named.what, 0, source);
      if (!source) box.dataset["what"] = nameOf(named.what);
      return this.drawIn({ from: 0, what: named.what }, box, isHigh, (change) => this.still(view, change));
    };
    const { what } = named;
    return this.box(JSON.stringify({ ...named, what: kindOf(what) }), draw, JSON.stringify(what), source);
  }
  /** As long as it stands, one of the same name is the same, whoever would draw it. */
  above(name: string, draw: DrawBox, line: LineLook | null = null): WidgetType {
    return this.box(`above ${name}`, draw, "", null, line);
  }
  private box(name: string, draw: Drawn, shows: string, source: string | null, line: LineLook | null = null): WidgetType {
    return new Box(this, name, draw, shows, source, this.high.get(name) ?? UNKNOWN, line);
  }

  standing(name: string): HTMLElement | null {
    return this.drawn.get(`above ${name}`)?.element ?? null;
  }

  /** A box in what measures itself, as a cell of a table: nothing waits for its height. `changed`: it has another one. */
  inCell(slot: Slot, source: string, changed: () => void): { readonly element: HTMLElement; readonly undo: () => void } {
    const element = document.createElement("span");
    element.className = "slot";
    element.dataset["source"] = source;
    if ("Formula" in slot.what) wearWords(element, wordsIn(slot.what, source), slot.from);
    holdsPicture(element, slot.what, slot.from, source);
    return { element, undo: this.drawIn(slot, element, changed, (change) => (change(), changed())) };
  }

  /** `from`: where it stands in the text of its cell. */
  private drawIn({ from, what }: Pick<Slot, "from" | "what">, element: HTMLElement, isHigh: (pixels: number) => void, still: InSlot["still"], draws = this.drawSlot): () => void {
    wearReference(element, what, from);
    const write: InSlot["write"] = (into, says, draws) => {
      const undo: (() => void)[] = [];
      drawQuoted(into, says, this.asks, (box, slot) => {
        const inner = box.appendChild(document.createElement("span"));
        inner.className = "slot";
        undo.push(this.drawIn({ ...slot, from }, inner, () => still(() => {}), still, draws));
      });
      return () => undo.forEach((u) => u());
    };
    return draws(what, element, isHigh, { still, write });
  }

  private still(view: EditorView, change: () => void): void {
    if (!this.changes.length) queueMicrotask(() => this.changeAll(view));
    this.changes.push(change);
  }
  private changeAll(view: EditorView): void {
    const { changes } = this;
    this.changes = [];
    if (!view.dom.isConnected) return changes.forEach((change) => change());
    heldStill(view, [writtenRow(view.state)], 0, false, null, () => {
      changes.forEach((change) => change());
      view.requestMeasure(); // before it is asked where the row is now: else the editor, which hears later of the new heights, moves the page for them once more
    });
  }

  take(box: Box, view: EditorView): HTMLElement {
    const { name, shows, source } = box;
    const old = this.drawn.get(name);
    if (old) {
      old.places++;
      this.show(box, view);
      return old.element;
    }
    const element = document.createElement(source === null ? "div" : "span");
    element.className = source === null ? "above" : "slot";
    if (source !== null) element.dataset["source"] = source; // for who draws into it
    // a press that is for nothing in it would take the cursor out of its row; one beside all that is in it is for the rows above
    if (source === null) element.addEventListener("mousedown", (e) => isWrittenIn(e.target) || isBeside(e.target) || e.preventDefault());
    this.drawn.set(name, { element, places: 1, shows, undo: this.draw(box, element, view) });
    return element;
  }

  /** Anew in its element, if it shows something else than before. */
  show(box: Box, view: EditorView): void {
    const drawn = this.drawn.get(box.name);
    if (!drawn || drawn.shows === box.shows) return;
    drawn.undo();
    drawn.shows = box.shows;
    drawn.undo = this.draw(box, drawn.element, view);
  }

  private draw({ name, draw }: Box, element: HTMLElement, view: EditorView): () => void {
    return draw(element, (pixels) => {
      if (!this.told.size) queueMicrotask(() => this.change(view));
      this.told.set(name, Math.round(pixels));
    }, view);
  }

  giveBack(name: string): void {
    const box = this.drawn.get(name);
    if (!box || --box.places) return;
    this.drawn.delete(name);
    box.undo();
  }

  /** All that was told in one task goes in one change, for each costs the web view a layout. */
  private change(view: EditorView): void {
    const others = [...this.told].filter(([name, pixels]) => this.high.get(name) !== pixels);
    this.told.clear();
    for (const [name, pixels] of others) this.high.set(name, pixels);
    for (const name of this.high.keys()) if (this.high.size > HEIGHTS) this.high.delete(name); // the oldest
    if (others.length) heldStill(view, [writtenRow(view.state)], 0, false, null, () => view.dispatch({ effects: boxesAnew.of(null), annotations: ours.of(true) }));
  }
}
