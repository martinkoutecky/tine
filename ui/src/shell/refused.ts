// What the types refuse: nothing imports this, and the compiler complains when one of these does compile.
import type { Show } from "../channel";
import type { Command } from "./commands";
import type { Menus } from "./menus";
import { view } from "./views";

// @ts-expect-error: a name that no command has
export const misspelt: Menus["page"] = ["page/delte"];
// @ts-expect-error: a page is no tab
export const ofAPage: Menus["page"] = ["tab/pin"];
// @ts-expect-error: a tab has no cursor
export const ofATab: Menus["tab"] = ["editor/indent"];
// @ts-expect-error: a row of a table is no column of it
export const ofARow: Menus["row"] = ["field/rename"];
// @ts-expect-error: a page has no split
export const forATab: Command = { name: "page/delete", keys: [], tab: () => true };
// @ts-expect-error: a view that is not in the list
export const unlisted: Show = view("serach");
