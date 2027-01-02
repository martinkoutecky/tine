// What a command that changes the text says of itself. Which there are, and by which keys: the list of `shell` (17, H2).
import type { BlockId, Children, CodeHere, Expects, Folding, Letters, PageId, PageName, Part, Seen, Stamped, UndoWhich, What } from "../channel";

/** What a command acts on, as the user sees it when he presses the key or opens the menu (W2): no number in it says where in a text. */
export interface On {
  readonly page: PageId;
  readonly section: number;
  /** The cursor; null: blocks are selected, or it is about them. */
  readonly at: Stamped | null;
  /** The selected blocks, or the one with the cursor. */
  readonly blocks: readonly BlockId[];
  /** The letters that are selected in the row with the cursor. */
  readonly part: Part | null;
  /** The picture that a menu was opened for, or at whose link the cursor stands. */
  readonly picture: { readonly part: Part; readonly file: string } | null;
  /** The code block that was pressed, or in which the cursor stands. */
  readonly code: CodeHere | null;
  /** The row drawn above or below the cursor's, in the same section. */
  readonly above: BlockId | null;
  readonly below: BlockId | null;
  /** They stand in what is listed at the foot of a page, as its linked references: under this one. */
  readonly under: { readonly page: PageId; readonly name: PageName } | null;
  /** Document mode: Enter adds a line (`Habits`). */
  readonly entersLines: boolean;
}

/** What a command may ask `near`. */
export interface Seeing {
  seen(section: number, blocks: readonly BlockId[]): Seen[];
  /** For one who has no cursor: the topmost page on the screen. */
  pageSeen(): PageId | null;
  /** Are some of them folded away there? */
  hides(section: number, blocks: readonly Seen[]): boolean;
  /** What Undo and Redo take there. null: they are held to a page, and one is on none. */
  undoes(on: On | null): UndoWhich | null;
  /** The wish that folds or opens these blocks so; all of the section if none are named. null: nothing would change. */
  folding(section: number, blocks: readonly BlockId[], how: Folding): What | null;
  /** Those with somebody else's words, of these blocks and all under them. */
  signed(section: number, blocks: readonly BlockId[]): BlockId[];
  /** What stands directly under each of these blocks, with its name; under a block that holds an embed, what is under its source. */
  children(section: number, blocks: readonly BlockId[]): Children[];
  /** The day that is shown above or below this one; null: it is no day, or none is drawn there yet. */
  dayBeside(section: number, isBelow: boolean): PageId | null;
  /** Is it a point of a numbered list? */
  is_numbered(block: BlockId): boolean;
  /** Is what is under it shown as a table? undefined: it has a query, whose answer looks as it is wanted. */
  is_table(block: BlockId): boolean | undefined;
}

export interface Act {
  /** Without a cursor and a selection `on` is null. Answers null if there is nothing it can act on. */
  readonly what: (on: On | null, near: Seeing) => What | null;
  /** Said where it can act on nothing, instead of that it needs a block. */
  readonly nowhere?: () => string;
  /** It is done to whole blocks, so in an embed's first row to the block that holds it: `on` names that one (W14). */
  readonly ofWhole?: true;
  /** It is something only for more than one. */
  readonly ofSeveral?: true;
  /** It is refused if somebody has changed the words of the blocks meanwhile: what it does hangs on them. */
  readonly goesByWords?: true;
}

/** What a menu holds from when it was opened: the target, for commands on whole blocks and for others, and what it was then. */
export interface Aim {
  /** The result beside the cursor, or the only one of a selected block. */
  readonly result?: string;
  readonly on: On | null;
  readonly whole: On | null;
  readonly words: Expects;
  /** The whole blocks and all under them. */
  readonly seen: readonly Seen[];
  /** What was typed to find the command, and stands there until it acts: it goes in the same step. */
  readonly instead?: Letters;
}
