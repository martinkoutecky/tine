import type { Parked, Workspace } from "../../../channel";
import type { Favourite, Favourites } from "../../arranged";
import type { Frame } from "../../frame";
import type { Do } from "../../do";
import type { Answer, CommandName, Now } from "../command";
import type { Condition } from "./clauses";
import type { OfColumn } from "./fields";
import type { ListedGraph } from "./listed";
import type { Row } from "./rows";
import type { Selected } from "./selected";

/** What a menu can be opened on, handed in by whoever draws it. Its name begins the names of its commands. */
export interface Things {
  readonly clause: Condition;
  readonly favourite: Favourite;
  readonly favourites: Favourites;
  readonly field: OfColumn;
  readonly listed: ListedGraph;
  readonly right: readonly Parked[];
  readonly row: Row;
  readonly selected: Selected;
  readonly workspace: Workspace;
}
export type OfThing<Kind extends keyof Things> = Extract<CommandName, `${Kind}/${string}`>;
type On<Kind extends keyof Things> = {
  readonly name: OfThing<Kind>;
  readonly now?: (frame: Frame, it: Things[Kind]) => Now;
  /** In a menu it is a line for each of these. */
  readonly each?: (it: Things[Kind]) => readonly Things[Kind][];
} & { readonly [kind in Kind]: (frame: Frame, it: Things[Kind], all: Do) => Answer };
export interface OnListed {
  readonly name: OfThing<"listed">;
  readonly now?: (it: ListedGraph) => Now;
  readonly listed: (it: ListedGraph) => Answer;
}
type WithFrame = Exclude<keyof Things, "listed">;
export type OnThing = OnListed | { [Kind in WithFrame]: On<Kind> }[WithFrame];
