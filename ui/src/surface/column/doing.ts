// The ways by which something is done in a column that the owners beside it ask for. Each wish goes through one of them, and its turn, the
// cursor and the drawing are the column's.
import type { What } from "../../channel";
import type { Act, Aim } from "../act";
import type { RowOf, Sees } from "../glass";
import type { Later } from "../later";

export interface Doing {
  /** From a button or a menu: what one is doing in the text is brought to its end before, and the text has the keys after it. */
  wish(what: What, section: number | null, row?: RowOf): void;
  /** The same without that: the keys stay where they are. */
  wishes(what: What, section: number, sees: Sees): void;
  /** What a command says. False: it means nothing there. */
  act(act: Act, aim: Aim): boolean;
  /** Pressed on what he sees, and it changes the text: behind the keys that wait. */
  inItsTurn(one: Later): void;
}
