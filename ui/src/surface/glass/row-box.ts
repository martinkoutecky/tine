// The one box that stands in the place of lines of a row, or hangs under it (W9): it looks as the first of those lines would, and holds a
// table, a formula or what somebody else draws. What stands behind the first line of the row stands beside that.
import { type EditorView, WidgetType } from "@codemirror/view";
import { type LineLook, looksAs, wear } from "./dress";
import { isBeside } from "./slots";

/** Something small behind the first line of a row. `name`: among those of its row. */
export interface Behind {
  readonly name: string;
  readonly widget: WidgetType;
}
/** What it holds: a table, a formula, or what is drawn by others. */
export type Holds = "table" | "typeset" | "drawn";
/** So much higher than that it is, about; a table has counted it. */
const MORE: Readonly<Record<Holds, number>> = { table: 0, typeset: 8, drawn: 0 };

const areAlike = (a: WidgetType, b: WidgetType): boolean => a === b || (a.constructor === b.constructor && a.eq(b));

export class RowBox extends WidgetType {
  private readonly holds: Holds;
  private readonly line: LineLook;
  private readonly box: WidgetType;
  private readonly behind: readonly Behind[];

  constructor(holds: Holds, line: LineLook, box: WidgetType, behind: readonly Behind[]) {
    super();
    this.holds = holds;
    this.line = line;
    this.box = box;
    this.behind = behind;
  }

  private hasBehindAs({ behind }: RowBox): boolean {
    return behind.length === this.behind.length && behind.every(({ widget }, i) => areAlike(this.behind[i]!.widget, widget));
  }

  override eq(other: RowBox): boolean {
    return other.holds === this.holds && looksAs(other.line, this.line) && areAlike(this.box, other.box) && this.hasBehindAs(other);
  }

  override toDOM(view: EditorView): HTMLElement {
    const row = document.createElement("div");
    wear(row, this.line, this.holds);
    row.append(this.box.toDOM(view));
    this.drawBehind(row, view);
    return row;
  }

  private drawBehind(row: HTMLElement, view: EditorView): void {
    if (!this.behind.length) return;
    const beside = row.appendChild(document.createElement("div"));
    beside.className = "behind";
    beside.append(...this.behind.map(({ widget }) => widget.toDOM(view)));
  }

  override updateDOM(row: HTMLElement, view: EditorView, from: RowBox): boolean {
    const inner = row.firstChild as HTMLElement;
    const isAlike = from.holds === this.holds && areAlike(this.box, from.box);
    if (!isAlike && !(from.holds === this.holds && from.box.constructor === this.box.constructor && this.box.updateDOM(inner, view, from.box))) return false;
    if (!looksAs(from.line, this.line)) {
      for (const name of Object.keys(from.line.data)) row.removeAttribute(name);
      wear(row, this.line, this.holds);
    }
    if (!this.hasBehindAs(from)) {
      // the new ones first: what stays has the same element, which goes when nobody holds it
      const old = row.children[1];
      this.drawBehind(row, view);
      from.destroyBehind(row);
      old?.remove();
    }
    return true;
  }

  /** Each knows its own element. */
  private destroyBehind(row: HTMLElement): void {
    for (const { widget } of this.behind) widget.destroy(row);
  }

  override destroy(row: HTMLElement): void {
    this.box.destroy(row.firstChild as HTMLElement);
    this.destroyBehind(row);
  }

  override get estimatedHeight(): number {
    return this.box.estimatedHeight + MORE[this.holds];
  }

  /** What it holds says it for itself; all else is pressed as a row is. */
  override ignoreEvent(e: Event): boolean {
    const row = rowOf(e.target);
    return !(row && row.closest(".cm-content") === e.currentTarget) && this.box.ignoreEvent(e);
  }
}

/** The box that this is on, and not in what it holds. That may be an editor of its own, as a cell of a grid is, with such boxes in it. */
const rowOf = (target: EventTarget | null): HTMLElement | null =>
  target instanceof HTMLElement && target.matches(".row:is(.table, .typeset, .drawn)") ? target : target instanceof Element ? (target.closest(".row > .behind")?.parentElement ?? null) : null;

/** The box of a table or a formula that this is in. */
export const boxOfLines = (target: EventTarget | null): HTMLElement | null => (target instanceof Element ? target.closest<HTMLElement>(".row:is(.table, .typeset)") : null);

/** The row in whose place, or under which, something is drawn by others, and this is beside that. */
export function besideDrawn(target: EventTarget | null): HTMLElement | null {
  const row = isBeside(target) ? target.closest<HTMLElement>(".row") : rowOf(target);
  return row?.matches(".drawn") ? row : null;
}

/** What stands behind the first line of a row, of which a press was on more than the space round it; `what`: its kind. */
export function behindAt(target: EventTarget | null): { readonly box: HTMLElement; readonly what: string } | null {
  const box = target instanceof Element ? target.closest<HTMLElement>(".slot[data-what]") : null;
  return box && box !== target ? { box, what: box.dataset["what"]! } : null;
}
