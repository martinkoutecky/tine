// What only the menu of a thing offers, as it needs that thing: no key has it, and no list of commands (22, O2).
import type { OnThing } from "./thing";
import { clauses } from "./clauses";
import { favourites } from "./favourites";
import { fields } from "./fields";
import { listed } from "./listed";
import { right } from "./right";
import { rows } from "./rows";
import { selected } from "./selected";
import { workspace } from "./workspace";

export type { OfThing, OnThing, Things } from "./thing";

export const things: readonly OnThing[] = [
  ...clauses, //
  ...favourites,
  ...fields,
  ...listed,
  ...right,
  ...rows,
  ...selected,
  ...workspace,
];
