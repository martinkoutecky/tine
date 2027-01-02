// Boxes that somebody else draws in; the editor leaves the box and gives it its height (W9). Among the words of a row, each in
// the place of a part of its text: a picture; while the cursor is at one, its text is shown instead. And above a section.
import { StateEffect } from "@codemirror/state";
import { type EditorView, WidgetType } from "@codemirror/view";
import type { BlockId, Holding, Quoted, Slot, SlotKind } from "../../channel";
import { isAtRest } from "./at-rest";
import { type LineLook, looksAs, wear } from "./dress";
import { ours, writtenRow } from "./focus";
import { heldStill } from "./still";
import { Heights, isBare } from "./heights";
import { type Asks, drawQuoted, wearReference } from "./words";
import { holdsPicture } from "./picture";

/** Draws into the box, now or later, and answers with what undoes it. How high that is, the box finds out itself.
 *  `box.dataset.source`, in a row: the text in whose place it stands. When it shows something else, it is drawn into again, with
 *  what was drawn before still in it. */
export interface DrawBox {
  (box: HTMLElement): () => void;
  /** About so many pixels high, for who knows it beforehand: until it is drawn, so that nothing leaps. */
  readonly guess?: number;
}
type NameIn<Kinds> = Kinds extends Kinds ? keyof Kinds : never;
type Told<Kinds, Name extends PropertyKey> = Kinds extends Record<Name, infer What> ? What : never;
export type NameOfSlot = NameIn<SlotKind>;
/** What is told of a kind of box. */
export type SlotOf<Name extends NameOfSlot> = Told<SlotKind, Name>;
export type DrawSlot = (what: SlotKind, box: HTMLElement, by: InSlot) => () => void;

/** What a box among the words is given. */
export interface InSlot {
  /** Where in its column it stands. It is the same when the box is drawn anew, and when the user comes back to the page; no other box
   *  there has it. So what he does in the box can be kept for that box alone. */
  place(): string;
  /** Changes what stands in it, later than when it was first drawn: what one reads stays where it is on the screen (W5). */
  still(change: () => void): void;
  /** Writes what another block says into this part of it; `draws`: the boxes among those words. Answers with what undoes them. */
  write(into: HTMLElement, says: Quoted, draws: DrawSlot): () => void;
}

/** Boxes have another height than before, or may stand again where a word was composed. */
export const boxesAnew: ReturnType<typeof StateEffect.define<null>> = StateEffect.define<null>();

/** Of a box of which nobody knows how high it is: a line. */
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
type Drawn = (box: HTMLElement, view: EditorView) => () => void;

class Box extends WidgetType {
  private readonly boxes: Boxes;
  readonly name: string;
  /** Of a box among the words: what kind of thing. */
  readonly kind: string | null;
  readonly draw: Drawn;
  /** What it shows, as far as its name doesn't say: when this is another, it is drawn anew in its element. */
  readonly shows: string;
  /** The text in whose place it stands; null: it stands above a section. */
  readonly source: string | null;
  private readonly height: number;
  /** Of the row that it stands under, or in the place of; null: it stands above a section. */
  private readonly line: LineLook | null;

  constructor(boxes: Boxes, name: string, kind: string | null, draw: Drawn, shows: string, source: string | null, height: number, line: LineLook | null) {
    super();
    this.boxes = boxes;
    this.name = name;
    this.kind = kind;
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
    box.style.height = isBare(box) ? "" : `${this.height}px`;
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
 *  the same, also behind a word that is being composed; a picture gets another size. */
type Identity = { [Name in NameOfSlot]: SlotOf<Name> }[NameOfSlot] | string | null;
const KINDS: { readonly [Name in NameOfSlot]: (what: SlotOf<Name>) => Identity } = {
  Calculated: ({ line }) => line,
  Code: () => null, // one in a row
  Formula: (all) => all,
  Media: ({ file }) => file,
  Moment: (seconds) => seconds,
  Picture: ({ file }) => file,
  Player: (all) => all,
  Reference: (id) => id,
  Referred: (id) => id,
  Tree: (page) => page,
  Upcoming: () => null,
  Worked: () => null, // one in a row
};
const nameOf = (what: SlotKind): NameOfSlot => Object.keys(what)[0] as NameOfSlot; // a kind is told as one field, of its name
export function kindOf(what: SlotKind): string {
  const name = nameOf(what);
  return `${name} ${JSON.stringify((KINDS[name] as (what: never) => Identity)((what as Record<typeof name, never>)[name]))}`;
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
  private readonly told = new Map<Box, number>();
  private readonly heights = new Heights();
  /** Of each kind among the words, the last that was no higher than a line: so high will be the next, and nothing changes when it is. */
  private readonly small = new Map<string, number>();
  /** Those that stand somewhere. `places`: how many of the editor's boxes hold the element; for a moment it can be two. */
  private readonly drawn = new Map<string, { readonly element: HTMLElement; places: number; shows: string; undo: () => void }>();
  private readonly drawSlot: DrawSlot;
  private readonly placeOf: (row: Holding) => string;
  private readonly asks: Asks;
  /** What is to be changed in boxes, all in one, as each costs a layout. */
  private changes: (() => void)[] = [];

  /** `placeOf`: where the row stands (`InSlot.place`). */
  constructor(drawSlot: DrawSlot, placeOf: (row: Holding) => string, asks: Asks) {
    this.drawSlot = drawSlot;
    this.placeOf = placeOf;
    this.asks = asks;
  }

  /** `source`: the text in whose place it stands. */
  inRow(named: Named, source: string): WidgetType {
    const draw: Drawn = (box, view) => {
      if ("Formula" in named.what) wordsOfBox.set(box, wordsIn(named.what, source));
      holdsPicture(box, named.what, 0, source);
      if (!source) box.dataset["what"] = nameOf(named.what);
      return this.drawIn({ from: 0, what: named.what }, box, { place: () => this.placeIn(named, named.what, named.nth), still: (change) => this.still(view, change) });
    };
    const { what } = named;
    const kind = nameOf(what);
    const name = JSON.stringify({ ...named, what: kindOf(what) });
    return new Box(this, name, kind, draw, JSON.stringify(what), source, this.high.get(name) ?? this.small.get(kind) ?? UNKNOWN, null);
  }
  /** As long as it stands, one of the same name is the same, whoever would draw it. */
  above(name: string, draw: DrawBox, line: LineLook | null = null): WidgetType {
    const key = `above ${name}`;
    return new Box(this, key, null, draw, "", null, this.high.get(key) ?? draw.guess ?? UNKNOWN, line);
  }

  standing(name: string): HTMLElement | null {
    return this.drawn.get(`above ${name}`)?.element ?? null;
  }

  private placeIn(row: Holding, what: SlotKind, nth: number): string {
    return `${this.placeOf(row)} ${nth} ${kindOf(what)}`;
  }

  /** A box in what measures itself, as a cell of a table: nothing waits for its height. `nth`: as in `Named`. `changed`: it has another one. */
  inCell(row: Holding, slot: Slot, nth: number, source: string, changed: () => void): { readonly element: HTMLElement; readonly undo: () => void } {
    const element = document.createElement("span");
    element.className = "slot";
    element.dataset["source"] = source;
    if ("Formula" in slot.what) wearWords(element, wordsIn(slot.what, source), slot.from);
    holdsPicture(element, slot.what, slot.from, source);
    const undo = this.drawIn(slot, element, { place: () => this.placeIn(row, slot.what, nth), still: (change) => (change(), changed()) });
    const unwatch = this.heights.watch(element, changed);
    return { element, undo: () => (unwatch(), undo()) };
  }

  /** `from`: where it stands in the text of its cell. */
  private drawIn({ from, what }: Pick<Slot, "from" | "what">, element: HTMLElement, by: Omit<InSlot, "write">, draws = this.drawSlot): () => void {
    wearReference(element, what, from);
    const write: InSlot["write"] = (into, says, draws) => {
      const undo: (() => void)[] = [];
      const nth = nthOf(says.slots);
      drawQuoted(into, says, this.asks, (box, slot) => {
        const inner = box.appendChild(document.createElement("span"));
        inner.className = "slot";
        const place = (): string => `${by.place()} ${nth[says.slots.indexOf(slot)]} ${kindOf(slot.what)}`;
        undo.push(this.drawIn({ ...slot, from }, inner, { place, still: by.still }, draws));
        undo.push(this.heights.watch(inner, () => by.still(() => {})));
      });
      return () => undo.forEach((u) => u());
    };
    return draws(what, element, { ...by, write });
  }

  private still(view: EditorView, change: () => void): void {
    if (!this.changes.length) queueMicrotask(() => this.changeAll(view));
    this.changes.push(change);
  }
  private changeAll(view: EditorView): void {
    const { changes } = this;
    this.changes = [];
    if (!view.dom.isConnected || isAtRest(view)) return changes.forEach((change) => change());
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

  private draw(box: Box, element: HTMLElement, view: EditorView): () => void {
    const undo = box.draw(element, view);
    const unwatch = this.heights.watch(element, (pixels) => {
      if (!this.told.size) queueMicrotask(() => this.change(view));
      this.told.set(box, Math.round(pixels));
    });
    return () => (unwatch(), undo());
  }

  giveBack(name: string): void {
    const box = this.drawn.get(name);
    if (!box || --box.places) return;
    this.drawn.delete(name);
    box.undo();
  }

  /** All that was told in one task goes in one change, for each costs the web view a layout; none, if all are as high as they stand. */
  private change(view: EditorView): void {
    const told = [...this.told];
    this.told.clear();
    const others = told.filter(([{ name }, pixels]) => (this.drawn.get(name)?.element.style.height ?? "") !== `${pixels}px`);
    for (const [{ name, kind }, pixels] of told) {
      this.high.set(name, pixels);
      if (kind && pixels <= UNKNOWN) this.small.set(kind, pixels);
    }
    for (const name of this.high.keys()) if (this.high.size > HEIGHTS) this.high.delete(name); // the oldest
    if (!others.length) return;
    const draws = (): void => view.dispatch({ effects: boxesAnew.of(null), annotations: ours.of(true) });
    if (isAtRest(view)) draws();
    else heldStill(view, [writtenRow(view.state)], 0, false, null, draws);
  }
}
