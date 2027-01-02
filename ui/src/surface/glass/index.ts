// Rows on the screen, cursor, keys, composition. The only part that knows CodeMirror, and that a column is one editor of it.
// design/16-surface.md
export type { Between, InRow, Mouse, Says, Transfer } from "./asks";
export { afterPaint } from "./after-paint";
export { areSameOffers, type Offer, type StandsFor, type Section } from "./focus";
export { fallenTurn, hasWaited, isAsideKey, isHeld, isLetter, nameOf, oneMoreTurn, pressAgain, pressedAt, timeOf, type Turn, turnNow, type Waiting as WaitingKey, wordsOf, writeIn } from "./keys";
export type { Bar, Landing, RowOf } from "./landing";
export { difference } from "./redraw";
export { titleAt } from "./look";
export type { DrawBox, DrawSlot, InSlot, NameOfSlot, SlotOf } from "./slots";
export type { FoundPart } from "./found";
export { type AtRest, type Drawing, Glass, type Habits, type Hands, type InBlock, type Point, type Pressed, type Sees, type SelectedText, type Target, type Way } from "./glass";
export type { Kin } from "./layout";
export type { OnPicture } from "./picture";
