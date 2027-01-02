// A row of the favourites in the left side bar, and all of them together (chapter 07). One that leads to a page has the menu of that page.
import type { GivenId } from "../../../channel";
import { say } from "../../../speech";
import { type Favourite, type Favourites, keepNoMore } from "../../arranged";
import { arrange, handOver, newHeading } from "../../favourites";
import type { Frame, How } from "../../frame";
import type { Now } from "../command";
import type { OnThing } from "./thing";

/** Of a block only its id is known, so it is no place yet. */
const blockOf = ({ is }: Favourite): GivenId | null => ("Block" in is ? is.Block : null);
const ofBlock = (_: Frame, row: Favourite): Now => (blockOf(row) === null ? null : {});
const open = (how: How) => (frame: Frame, row: Favourite): void => void frame.goToId(blockOf(row)!, how);
/** A page arranges them, or not; null: nobody can say it yet. */
const isArranged = ({ page, isAwaited }: Favourites): boolean | null => (isAwaited ? null : page !== null);

export const favourites: readonly OnThing[] = [
  { name: "favourite/open", favourite: open("here"), now: ofBlock },
  { name: "favourite/open-behind", favourite: open("tab"), now: ofBlock },
  { name: "favourite/open-beside", favourite: open("split"), now: ofBlock },
  { name: "favourite/open-aside", favourite: open("panel"), now: ofBlock },
  { name: "favourite/remove", favourite: (frame, row) => keepNoMore(frame, [row]), now: (_, { is }) => ("Heading" in is ? { words: say("favourites.removeHeading") } : {}) },
  { name: "favourites/new-heading", favourites: (_, __, all) => newHeading(all), now: (_, all) => (isArranged(all) === null ? null : {}) },
  { name: "favourites/open-page", favourites: (frame) => frame.go({ Page: frame.settings.favorites_page! }), now: (_, all) => (isArranged(all) ? {} : null) },
  { name: "favourites/arrange", favourites: (_, __, all) => arrange(all), now: (_, all) => (isArranged(all) === false ? {} : null) },
  { name: "favourites/hand-over", favourites: handOver, now: (_, all) => (isArranged(all) ? {} : null) },
];
