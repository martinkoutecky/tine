// What `glass` asks of whoever it draws for, by its question. While it draws: what stands in a row, and the words beside it; nothing of
// that changes anything, or knows of a cursor. And what it says of the mouse and the clipboard.
import type { Caret, DateKind, Direction, Ends, Holding, Incoming, Kind, Mark, PageId, PageName, Slot, Stamped } from "../../channel";
import type { Point, Pressed } from "./glass";
import type { OnPicture } from "./picture";

export interface InRow {
  marks(of: Holding): readonly Mark[];
  /** Which way the row is read; null: no word of it says that yet. */
  direction(of: Holding): Direction | null;
  /** The parts of the row in whose place `drawSlot` draws. */
  slots(of: Holding): readonly Slot[];
  /** Where in its text the query stands whose answer is under it. */
  queryIn(of: Holding): { readonly from: number; readonly to: number } | null;
  /** Which signs the text of this section is formatted with. */
  kindAt(section: number): Kind;
}

/** What a place between two sections, or under the last (`next`: null), belongs to. */
export interface Between {
  /** One is under all blocks of the first; not between the parts of a foot, nor in the space of a box between two rows of one page. */
  isUnderAll(section: number, next: number | null): boolean;
  /** … and goes on writing on this page there; null: nowhere. */
  pageUnder(section: number, next: number | null): PageId | null;
  /** Where this row stands in the column, the same whenever it stands there (`InSlot.place`). */
  placeOf(row: Holding): string;
}

export interface Says {
  /** What a box of this kind, `note` and its like, is called above its words. */
  boxName(kind: string): string;
  /** What the box of a task is called, for a screen reader: what a press on it does. */
  tickName(isDone: boolean): string;
  /** What a date of a task says, that its chip doesn't show. */
  dateName(which: DateKind): string;
  /** Why an embed isn't shown; it stands behind the row. null: it will be there soon. */
  notShown(why: Ends): string | null;
  /** What the button says that copies code or an address, before and after. */
  forCopy(): readonly [string, string];
}

/** What the mouse has pressed in the text. */
export interface Mouse {
  /** False: it means nothing here. */
  press(on: Pressed, by: MouseEvent): boolean;
  /** The bullet of this block was pressed, and the mouse goes away with it. */
  drag(what: Holding, button: number, now: MouseEvent): void;
  /** The bullet of this block was pressed for a menu. */
  menu(of: Holding, at: Point): void;
  /** The link in a text that leads to a page, or a tag, was pressed for a menu. */
  menuOfPage(name: PageName, by: MouseEvent): void;
  /** A reference to a block was, which stands at this place. */
  menuOfReference(at: Caret, by: Point): void;
  /** A picture in a text was. */
  menuOfPicture(on: OnPicture, at: Point): void;
  /** A picture was pulled to this width, in hundredths of the room. */
  resize(on: OnPicture, width: number): void;
  /** The text was: where the cursor stands now, or at the letters that are selected. */
  menuInText(at: Point): void;
}

export interface Transfer {
  /** The browser asks what to copy or cut. False: it is nothing of ours. */
  copy(e: ClipboardEvent, cut: boolean): boolean;
  /** Something is pasted; where, `plays` is told by the time it is there. */
  pasting(e: ClipboardEvent, wasWriting: boolean): void;
  /** Files were let go here. */
  dropped(files: readonly Incoming[], to: { readonly at: Stamped } | { readonly underAll: PageId }): void;
}
