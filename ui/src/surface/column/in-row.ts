// What stands in one row, as `near` has it now: its signs, links, boxes, dates and name. Whoever wants to know something more of a row
// asks it here: `glass` while it draws, `shell` for a menu, a press. It keeps nothing, and knows neither the cursor nor what column it is for.
import type { Caret, DateKind, Direction, GivenId, Holding, Kind, Mark, MarkKind, OwnTemplate, Part, Priority, Row, Slot, When, Worked } from "../../channel";
import type { On } from "../act";
import type { InRow as OfGlass } from "../glass";
import type { Reference } from "../later";
import type { Link, Window } from "../window";

/** Where this leads that stands in a text; null: nowhere. */
export function leadsTo(mark: MarkKind): Link | null {
  if (typeof mark === "string") return null;
  if ("PageLink" in mark) return { page: mark.PageLink };
  if ("Tag" in mark) return { page: mark.Tag };
  if ("BlockLink" in mark) return { block: mark.BlockLink };
  return "Address" in mark ? { address: mark.Address } : null;
}

/** A link in a row, where it stands there, and what one reads of it. */
export interface Found {
  readonly link: Link;
  readonly words: string;
  readonly from: Caret;
  readonly to: number;
}

export class InRow implements OfGlass {
  private readonly window: Window;

  constructor(window: Window) {
    this.window = window;
  }

  // --- for drawing: if `near` has fallen, nothing is known, and what stands there stays

  marks({ section, block }: Holding): readonly Mark[] {
    return this.window.tries(() => this.window.near.marks(section, block)) ?? [];
  }
  direction({ section, block }: Holding): Direction | null {
    return this.window.tries(() => this.window.near.direction(section, block)) ?? null;
  }
  slots({ section, block }: Holding): readonly Slot[] {
    return this.window.tries(() => this.window.near.slots(section, block)) ?? [];
  }
  queryIn({ section, block }: Holding): { readonly from: number; readonly to: number } | null {
    const row = this.window.tries(() => this.window.near.queries(section))?.find((q) => q.section === section && q.block === block);
    return row && row.query.language !== "Under" ? { from: row.query.part.start, to: row.query.part.end } : null;
  }
  kindAt(section: number): Kind {
    return this.window.tries(() => this.window.pageOf(section))?.kind ?? "Markdown";
  }

  // --- for what is done: if `near` falls over it, that is told (`Window.comesOf`), and the next page does it

  /** As it is drawn, where its section stands; undefined: it lies in a fold, or is gone. */
  row({ section, block }: Holding): Row | undefined {
    return this.window.rows(this.window.within(section)).find((r) => r.section === section && r.block === block);
  }
  /** The block whose words one sees in the row of this one: an embed shows its source. */
  seenIn({ section, block }: Holding): Holding {
    return this.window.rows(this.window.within(section)).find(({ holder }) => holder?.section === section && holder.block === block) ?? { section, block };
  }
  /** The page's own properties, before its first bullet: they are no block. */
  isHead(of: Holding): boolean {
    return this.row(of)?.state === "Head";
  }
  /** Its `id::`. */
  idOf(of: Holding): GivenId | null {
    return this.row(of)?.id ?? null;
  }
  /** The spans in which this task was worked on, as its time record says. */
  spansOf(of: Holding): readonly Worked[] {
    return this.row(of)?.worked ?? [];
  }
  priorityOf({ section, block }: Holding): Priority | null {
    return this.window.near.planned(section, block)?.priority ?? null;
  }
  /** The date it has, as it stands in its text, */
  dateOf({ section, block }: Holding, which: DateKind): When | null {
    const planned = this.window.near.planned(section, block);
    return (which === "Scheduled" ? planned?.scheduled : planned?.deadline) ?? null;
  }
  /** and where. */
  dateMark({ section, block }: Holding, which: DateKind): Mark | undefined {
    return this.window.near.marks(section, block).find(({ kind }) => typeof kind !== "string" && "Date" in kind && kind.Date.which === which);
  }
  /** What it is as a template; null: it is gone. */
  templateOf({ section, block }: Holding): OwnTemplate | null {
    return this.window.near.own_template(section, block);
  }
  /** What stands in this code block, letter for letter, without its fences. */
  codeIn({ section, code }: On): string | null {
    return code && this.window.near.code_in(section, code.first.letters);
  }
  /** The box that a list's entry has at this place. */
  boxAt(at: Caret): Part | null {
    const { near } = this.window;
    const box = near.marks(at.section, at.block).find((m) => typeof m.kind !== "string" && "Check" in m.kind && m.from <= at.at && at.at <= m.to);
    return (box && near.part({ ...at, at: box.from }, box.to)) || null;
  }

  linksIn({ section, block, text }: Row): Found[] {
    const marks = this.window.near.marks(section, block);
    return marks.flatMap(({ from, to, kind }) => {
      const link = leadsTo(kind);
      if (!link) return [];
      let [words, at] = ["", from];
      for (const sign of marks.filter((m) => m.kind === "Sign" && m.from >= from && m.to <= to)) {
        words += text.slice(at, Math.max(at, sign.from));
        at = Math.max(at, sign.to);
      }
      return { link, words: words + text.slice(at, to), from: { section, block, at: from }, to };
    });
  }
  /** A picture or another box is drawn in its place, so one sees no link. */
  isBox({ from, to }: Found): boolean {
    return this.window.near.slots(from.section, from.block).some((s) => s.from === from.at && s.to === to && !("Reference" in s.what));
  }
  /** The reference to a block round this place, of several the innermost. */
  referenceAt(at: Caret): Reference | null {
    const { near } = this.window;
    const around = near.marks(at.section, at.block).filter(({ from, to, kind }) => typeof kind !== "string" && "BlockLink" in kind && from <= at.at && at.at <= to);
    const [mark] = around.sort((a, b) => a.to - a.from - (b.to - b.from));
    const part = mark && near.part({ ...at, at: mark.from }, mark.to);
    if (!part || typeof mark.kind === "string" || !("BlockLink" in mark.kind)) return null;
    const isBare = near.slots(at.section, at.block).some((s) => "Reference" in s.what && s.from === mark.from && s.to === mark.to);
    return { id: mark.kind.BlockLink, section: at.section, letters: part.letters, isNamed: !isBare };
  }

  /** The picture at whose link this place is. */
  pictureAt(caret: Caret): On["picture"] {
    return this.pictures(caret).find(({ from, to }) => from <= caret.at && caret.at <= to)?.picture ?? null;
  }
  /** The pictures of the page that stands around this block, from the top down, and which of them is meant. */
  picturesAround({ section, picture }: On): { readonly all: readonly NonNullable<On["picture"]>[]; readonly at: number } {
    const all = this.window.rows(this.window.within(section)).flatMap((row) => this.pictures(row).flatMap((one) => one.picture ?? []));
    const at = all.findIndex((one) => JSON.stringify(one.part.letters) === JSON.stringify(picture?.part.letters));
    return at < 0 && picture ? { all: [picture], at: 0 } : { all, at };
  }
  private pictures({ section, block }: Holding): { readonly from: number; readonly to: number; readonly picture: On["picture"] }[] {
    const { near } = this.window;
    return near.slots(section, block).flatMap(({ from, to, what }) => {
      if (!("Picture" in what)) return [];
      const part = near.part({ section, block, at: from }, to);
      return [{ from, to, picture: part && { part, file: what.Picture.file, drawing: what.Picture.drawing } }];
    });
  }
}
