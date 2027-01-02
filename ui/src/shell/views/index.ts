// The one list of all views: a line here for each file beside this one.
import type { About, Show } from "../../channel";
import type { Key } from "../../speech";
import { allPages } from "./all-pages";
import { pdf } from "./pdf";
import { search } from "./search";
import type { View } from "./view";

/** Its sentence is `view.NAME` in the words: with a sentence it must stand in the list, and without one it can't. */
export type ViewName = Key extends infer K ? (K extends `view.${infer Name}` ? Name : never) : never;

export const views: Readonly<Record<ViewName, View>> = {
  "all-pages": allPages,
  pdf,
  search,
};

/** To open one. */
export const view = (name: ViewName, about: About | null = null): Show => ({ View: { name, about } });
/** A later Tine may have left one that this one doesn't know. */
export const isKnown = (name: string): name is ViewName => Object.hasOwn(views, name);
