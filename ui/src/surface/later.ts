// What waits for its turn (W6): what he did behind keys that wait, and what has come that these waited for. None of it says by a
// number where in a text it goes, for that is elsewhere by then: only `near` makes a `Stamped`, `Letters` and a `Spot` (W2).
import type { Attach, BlockId, Caret, Expects, GivenId, Incoming, InItsPlace, Letters, PageId, PasteAs, Seen, Stamped, What } from "../channel";
import type { Act, Aim, On } from "./act";
import type { Paper } from "./clipboard";
import type { Landing, Point, RowOf } from "./glass";

export type FilePlace = Omit<Attach, "files"> & { readonly section: number };

/** A reference to a block, as it stands in a row (chapter 04). */
export interface Reference {
  readonly id: GivenId;
  readonly section: number;
  readonly letters: Letters;
  /** It has words of its own. */
  readonly isNamed: boolean;
}

/** Blocks that are selected in this section, on this page. */
export interface Chosen {
  readonly section: number;
  readonly page: PageId;
  readonly blocks: readonly BlockId[];
}
/** What was pasted. */
export interface Pasted {
  readonly puts: Paper;
  readonly how: PasteAs;
  /** When it was asked for there was a place for it, or that was on its way. */
  readonly hadPlace: boolean;
}
/** What the keys go to. */
export type KeptPlace = Stamped | Chosen;

export type Later =
  /** The cursor, or the selection, goes there: a click, a drop. `into`: in this section now. */
  | { readonly goes: KeptPlace; readonly into?: number }
  /** Under all blocks of this section one goes on writing. */
  | { readonly underAll: PageId }
  /** The menu in a text, at this place of the screen. */
  | { readonly menuAt: Point }
  /** null: where the cursor is by then. */
  | { readonly files: readonly Incoming[]; readonly to: FilePlace | null; readonly after?: (file: string) => void }
  | { readonly paste: PasteAs }
  | Pasted
  /** The clipboard has it, so it goes. */
  | { readonly cuts: Letters; readonly section: number }
  | { readonly cutsBlocks: On; readonly seen: readonly Seen[] }
  | { readonly wish: What; readonly section: number; readonly sees: "stays" | "cursorIfMoved" | RowOf; readonly expects?: Expects }
  /** These letters came into the text when `near` had fallen, instead of those that stood from `before` letters in front of the cursor on. */
  | { readonly writes: string; readonly before: number; readonly instead: string }
  /** He clicked there when `near` had fallen, and nobody could say any more which letter that is. */
  | { readonly stood: Omit<Caret, "section">; readonly page: PageId; readonly anchor: number | null }
  /** `isOfNow`: when it was chosen nobody had changed what the menu was opened for; so his own letters before it are no change either. */
  | { readonly act: Act; readonly aim: Aim | null; readonly isOfNow: boolean }
  /** These blocks were dragged there. */
  | { readonly lands: Landing; readonly of: Chosen; readonly to: PageId; readonly isReference: boolean }
  | { readonly turns: Reference; readonly to: InItsPlace }
  /** The words that a reference has got in this block are to be typed over. */
  | { readonly names: BlockId }
  /** So is all that the row says. */
  | { readonly overAll: true };

/** The text in it, to be offered back if it has no place any more. */
export const wordsIn = (one: Later): string => ("puts" in one ? one.puts.text : "writes" in one ? one.writes : "");
/** The page to which the keys behind it go. */
export const pageIn = (one: Later): PageId | null => ("underAll" in one ? one.underAll : "stood" in one ? one.page : "goes" in one ? pageOf(one.goes) : null);
export const pageOf = (place: KeptPlace): PageId => ("blocks" in place ? place.page : place.spot.page);
/** From here on the keys go elsewhere. */
export const isPlace = (one: Later): boolean => "goes" in one || "underAll" in one || "stood" in one;
