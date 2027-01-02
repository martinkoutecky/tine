// Text on the screen: cursor, selection, composition, unanswered wishes. design/16-surface.md
import load from "./near/near.js";
import "./glass/glass.css";
import "./glass/code.css";

export type { Act, Aim, On, Seeing } from "./act";
export type { Column } from "./column";
export type { GivenDay, Part, Under } from "./column/stand";
export type { Alone, GivenPage } from "./column/told";
export type { Goal, OnItsWay } from "./column/visit";
export type { Found } from "./column/in-row";
export type { Reference } from "./later";
export type { Find, Finding } from "./find";
export { BOXES } from "./box-name";
export { noClick } from "./dragging";
export { writesIn } from "./fallen";
export { holdsHand, listensToHand, takesKeys } from "./hand";
export { afterPaint, type DrawBox, type DrawSlot, type InSlot, type NameOfSlot, type SlotOf, isHeld, isLetter, nameOf, timeOf, titleAt, type WaitingKey, type Way, wordsOf } from "./glass";
/** Whether two names are one, and whether a text fits what was typed: the core's own rules. */
export { begins, dayTitle, fits, holds, nameKey, pageName, propertyName, said } from "./near/near.js";
/** The `id::` of a block: made from what stands in a page, and as it is written there. */
export { givenId, idAsWritten } from "./near/near.js";
export { arrangesToday, formulaLiteral, formulaName, formulaSource, looksWith, searchFor, searchText, sectionsOfToday } from "./near/near.js";
export { whyReadOnly } from "./read-only";
export { type Around, type HearsAround, type Link, now, type Waiter, Window } from "./window";
export type { Picture } from "./picture";
export type { Habits, Offer, Point } from "./glass";

/** Loads `near`. Nothing of the surface may be used before. */
export async function start(): Promise<void> {
  await load();
}
