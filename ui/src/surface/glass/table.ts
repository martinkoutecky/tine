// What takes whole lines of a text stands in their place, as long as nobody writes in its row (W9): a table written as text,
// and a formula of several lines. The row round it, its bullet and what stands behind its first line, is drawn by `RowBox`.
import { type EditorState, type Extension, Facet, type Range, StateField } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, WidgetType } from "@codemirror/view";
import type { Direction, Holding, Mark, MarkKind, Slot } from "../../channel";
import type { InRow } from "./asks";
import { type Endings, type Way, wayOf } from "./dress";
import { rowWithSigns } from "./only-code";
import { foundIn, type FoundPart } from "./found";
import { type Group, layoutOf } from "./layout";
import type { Chosen } from "./look";
import { lengthOf } from "./sheet";
import { boxOfLines, type Holds } from "./row-box";
import { type Boxes, nthOf, wordsIn } from "./slots";

/** What a table asks for; the words of a cell are drawn as those of a row are. */
export interface AskedByTables {
  readonly inRow: InRow;
  isLate(group: Group): boolean;
  showsArrows(): boolean;
  endings(): Endings | null;
  chosenIn(state: EditorState): (row: number) => Chosen | null;
  isLeftAlone(group: Group): boolean;
  readonly boxes: Boxes;
  /** Of `row` the `text` between `from` and `to`, with its marks and boxes, into `box`. `changed`: something in it has another size.
   *  Answers with what undoes the boxes. */
  draw(box: HTMLElement, row: Holding, text: string, marks: readonly Mark[], slots: readonly Slot[], from: number, to: number, changed: () => void): () => void;
  /** `box` stands for the lines of this row that `of` lies in. `words`: where a press on it puts the cursor (`inBox`). */
  inPlace(state: EditorState, row: number, of: Stretch, holds: Holds, box: WidgetType, is: { readonly text: string; readonly marks: readonly Mark[]; readonly way: Way | null; readonly chosen: Chosen | null; readonly words?: readonly [number, number] }): Range<Decoration>;
}

/** In places of a row's text. */
export interface Stretch {
  readonly from: number;
  readonly to: number;
}
/** `rows`: from the first `|` of each cell to the next. */
interface Table extends Stretch {
  readonly head: boolean;
  readonly sides: readonly (string | null)[];
  readonly rows: readonly (readonly Mark[])[];
}
interface Known {
  readonly way: Way | null;
  readonly text: string;
  readonly marks: readonly Mark[];
  /** All of the row's, for the cells of its tables and for the names of the boxes. */
  readonly slots: readonly Slot[];
  readonly tables: readonly Table[];
  /** Those of the slots that are formulas of several lines with nothing beside them. */
  readonly alone: readonly Slot[];
}
const NONE: Known = { way: "ltr", text: "", marks: [], slots: [], tables: [], alone: [] };

const isFormula = ({ what }: Slot): boolean => "Formula" in what;
/** Of several lines, with nothing before it in the first but the signs of a quote, and nothing behind it in the last. */
function isAlone(text: string, slot: Slot): boolean {
  const { from, to } = slot;
  if (!isFormula(slot) || !text.slice(from, to).includes("\n")) return false;
  const end = text.indexOf("\n", to);
  return /^[\s>]*$/.test(text.slice(text.lastIndexOf("\n", from) + 1, from)) && !text.slice(to, end < 0 ? text.length : end).trim();
}

const tableOf = (kind: MarkKind): { readonly head: boolean; readonly sides: readonly (string | null)[] } | null => (typeof kind !== "string" && "Table" in kind ? kind.Table : null);

function read(text: string, marksOf: () => readonly Mark[], slots: readonly Slot[], direction: () => Direction | null): Known {
  // all rows of the page are looked at: only one with a `|` can have a table
  const tables = (text.includes("|") ? marksOf() : []).flatMap(({ from, to, kind }): Table[] => {
    const table = tableOf(kind);
    if (!table) return [];
    const rows: Mark[][] = [];
    let last = -1;
    for (const cell of marksOf()) {
      if (cell.kind !== "Cell" || cell.from < from || cell.to > to) continue;
      const line = text.lastIndexOf("\n", cell.from - 1);
      if (line !== last || !rows.length) rows.push([]);
      last = line;
      rows.at(-1)!.push(cell);
    }
    return rows.length ? [{ from, to, ...table, rows }] : [];
  });
  const alone = slots.filter((s) => isAlone(text, s));
  return tables.length || alone.length ? { way: wayOf(direction()), text, marks: marksOf(), slots, tables, alone } : NONE;
}

class TableBox extends WidgetType {
  private readonly row: Holding;
  private readonly known: Known;
  private readonly table: Table;
  private readonly asked: AskedByTables;
  private readonly showsArrows: boolean;
  private readonly endings: Endings | null;
  private readonly undo = new WeakMap<HTMLElement, (() => void)[]>();
  private readonly found: readonly FoundPart[];

  constructor(row: Holding, known: Known, table: Table, asked: AskedByTables, found: readonly FoundPart[]) {
    super();
    this.row = row;
    this.known = known;
    this.table = table;
    this.asked = asked;
    this.found = found;
    this.showsArrows = asked.showsArrows();
    this.endings = asked.endings();
  }

  override eq(other: TableBox): boolean {
    return JSON.stringify(other.found) === JSON.stringify(this.found) && other.known === this.known && other.table === this.table && other.showsArrows === this.showsArrows && other.endings === this.endings;
  }

  override toDOM(view: EditorView): HTMLElement {
    const { text, marks, slots } = this.known;
    const undo: (() => void)[] = [];
    const scroll = document.createElement("div");
    scroll.className = "scroll sideways";
    const table = scroll.appendChild(document.createElement("table"));
    this.table.rows.forEach((cells, i) => {
      const row = table.insertRow();
      cells.forEach((cell, nth) => {
        const isHead = this.table.head && i === 0;
        const place = row.appendChild(document.createElement(isHead ? "th" : "td"));
        const side = this.table.sides[nth];
        if (side) place.classList.add(side);
        place.dir = "auto";
        for (const { at, to, now } of this.found) if (at < cell.to && cell.from < to) place.classList.add("found", ...(now ? ["now"] : []));
        const words = /^\|?\s*(.*?)\s*$/s.exec(text.slice(cell.from, cell.to))![1]!;
        const from = cell.from + text.slice(cell.from, cell.to).indexOf(words, text[cell.from] === "|" ? 1 : 0);
        place.dataset["at"] = String(from + words.length);
        undo.push(this.asked.draw(place, this.row, text, marks, slots, from, from + words.length, () => view.requestMeasure()));
      });
    });
    this.undo.set(scroll, undo);
    return scroll;
  }

  override destroy(box: HTMLElement): void {
    this.undo.get(box)?.forEach((undo) => undo());
  }

  /** With the room that its row keeps round it. Only a guess until it has been drawn. */
  override get estimatedHeight(): number {
    return 2 * lengthOf("--table-room") + this.table.rows.length * lengthOf("--table-row") + (this.table.head ? lengthOf("--table-head") - lengthOf("--table-row") : 0);
  }

  override ignoreEvent(): boolean {
    return false;
  }
}

interface Shown {
  readonly all: DecorationSet;
  /** By row; a row that nothing touched is the same one. */
  readonly known: WeakMap<Group, Known>;
  readonly count: number;
}

const asks = Facet.define<AskedByTables, AskedByTables | null>({ combine: (all) => all[0] ?? null });

function show(state: EditorState, known: WeakMap<Group, Known>): Shown {
  const asked = state.facet(asks)!;
  const layout = layoutOf(state);
  const [cursor, chosenOf] = [rowWithSigns(state), asked.chosenIn(state)];
  const made: Range<Decoration>[] = [];
  layout.groups.forEach((g, row) => {
    if (row === cursor || asked.isLeftAlone(g)) return void known.delete(g); // its letters may change, and it stays the same row
    let is = known.get(g);
    if (!is) {
      if (asked.isLate(g)) return;
      const text = layout.text(state.doc, row);
      let marks: readonly Mark[] | null = null;
      // only one of several lines has a box of whole lines
      is = /[|\n]/.test(text) ? read(text, () => (marks ??= asked.inRow.marks(g)), asked.inRow.slots(g), () => asked.inRow.direction(g)) : NONE;
      known.set(g, is);
    }
    if (is === NONE) return;
    const found = foundIn(state, g);
    const how = { text: is.text, marks: is.marks, way: is.way, chosen: chosenOf(row) };
    for (const table of is.tables) made.push(asked.inPlace(state, row, table, "table", new TableBox(g, is, table, asked, found), how));
    const nths = is.alone.length ? nthOf(is.slots) : [];
    for (const slot of is.alone) {
      const source = is.text.slice(slot.from, slot.to);
      const nth = nths[is.slots.indexOf(slot)]!;
      const box = asked.boxes.inRow({ section: g.section, block: g.block, what: slot.what, nth }, source);
      const [opens, closes] = wordsIn(slot.what, source);
      made.push(asked.inPlace(state, row, slot, "typeset", box, { ...how, words: [slot.from + opens, slot.from + closes] }));
    }
  });
  return { all: Decoration.set(made, true), known, count: made.length };
}

const shown = StateField.define<Shown>({
  create: (state) => show(state, new WeakMap()),
  update(before, tr) {
    if (!tr.docChanged && !tr.selection && !tr.effects.length) return before;
    // The row showing its signs has no box. While only its words change, the others merely move.
    if (!tr.effects.length && layoutOf(tr.startState) === layoutOf(tr.state)) {
      const row = rowWithSigns(tr.startState);
      if (row !== undefined && row === rowWithSigns(tr.state)) {
        const layout = layoutOf(tr.startState);
        const { doc } = tr.startState;
        let here = true;
        tr.changes.iterChangedRanges((from, to) => {
          if (from < layout.start(doc, row) || to > layout.end(doc, row)) here = false;
        });
        if (here) return before.count && tr.docChanged ? { ...before, all: before.all.map(tr.changes) } : before;
      }
    }
    const next = show(tr.state, before.known);
    return next.count || before.count ? next : before;
  },
  provide: (field) => EditorView.decorations.from(field, (is) => is.all),
});

export const tables = (asked: AskedByTables): Extension => [asks.of(asked), shown];

/** Does a box stand in the place of the text here? */
export function isBoxAt(state: EditorState, position: number): boolean {
  let is = false;
  state.field(shown).all.between(position, position, () => {
    is = true;
    return false;
  });
  return is;
}

/** The one under the mouse; `at`: where a press puts the cursor in the text of the row: behind
 *  the words there, or before those of a formula in its left half. */
export function inBox({ target, clientX }: MouseEvent): { readonly box: HTMLElement; readonly at: number | null } | null {
  const box = boxOfLines(target);
  if (!box) return null;
  const words = (target as Element).closest<HTMLElement>("[data-at]");
  const { left, width } = (words ?? box).getBoundingClientRect();
  const at = (clientX < left + width / 2 ? words?.dataset["first"] : undefined) ?? words?.dataset["at"];
  return { box, at: at === undefined ? null : Number(at) };
}
