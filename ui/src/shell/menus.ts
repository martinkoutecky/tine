// The menus on a thing: a name, and a list of names of commands (22, O3). What is not here at the moment is left out.
import type { CommandName, OfBlocks, OfPage, OfPictures, OfPlace, OfQueries, OfTabs, OfReference, OfThing } from "./commands";
import { TEXT_COLOURS } from "./commands/format";
import { COLOURS, HEADINGS } from "./commands/headings";
import { SIZES } from "./commands/pictures";

/** An entry that opens one of the menus here in the place of its own; its words are `menu.NAME`. */
export interface Further {
  readonly menu: "folding" | "moving" | "task";
}
/** Those of a menu here, side by side in one row. */
export interface InRow {
  readonly strip: "heading" | "colour";
}

export interface Menus {
  readonly page: readonly (OfPage | OfPlace | "line")[];
  readonly tab: readonly (OfTabs | OfPage | OfPlace | "line")[];
  readonly bar: readonly (CommandName | "line")[];
  readonly block: readonly (OfBlocks | OfPlace | Further | InRow | "line")[];
  readonly clause: readonly OfThing<"clause">[];
  readonly favourite: readonly OfThing<"favourite">[];
  readonly favouriteHeading: readonly (OfThing<"favourite" | "favourites"> | "line")[];
  readonly favourites: readonly (OfThing<"favourites"> | "line")[];
  readonly field: readonly (OfThing<"field"> | "line")[];
  readonly listed: readonly (OfThing<"listed"> | "line")[];
  readonly right: readonly OfThing<"right">[];
  readonly row: readonly OfThing<"row">[];
  readonly selected: readonly OfThing<"selected">[];
  readonly workspace: readonly OfThing<"workspace">[];
  readonly query: readonly (OfQueries | "line")[];
  readonly picture: readonly (OfPictures | "line")[];
  readonly reference: readonly (OfReference | "line")[];
  readonly goneReference: readonly OfReference[];
  readonly words: readonly OfBlocks[];
  readonly text: readonly OfBlocks[];
  readonly folding: readonly OfBlocks[];
  readonly moving: readonly OfBlocks[];
  readonly task: readonly OfBlocks[];
  readonly heading: readonly OfBlocks[];
  readonly colour: readonly OfBlocks[];
  readonly textColour: readonly CommandName[];
}

/** What a command is called in a menu, where the thing itself is under the hand, if that is shorter than in the list of all. */
export const inMenu: { readonly [menu in keyof Menus]?: { readonly [name in CommandName]?: "export" | "copyBlock" | "cutBlock" | "copyLink" | "copyEmbed" } } = {
  page: { "page/export": "export", "page/copy-link": "copyLink", "page/copy-embed": "copyEmbed" },
  tab: { "page/export": "export" },
  block: { "editor/export": "export", "editor/copy": "copyBlock", "editor/cut": "cutBlock" },
};

const ofFavourites: Menus["favourites"] = ["favourites/new-heading", "favourites/open-page", "favourites/arrange", "line", "favourites/hand-over"];
const ways = ["sidebar/park-page", "page/open-behind", "page/open-beside"] as const;

export const menus: Menus = {
  /** Of whatever names a page, a view or the journal, alike on every row and title (chapters 07 and 10). */
  page: ["page/open", ...ways, "command/toggle-favorite", "page/home", "line", "page/copy-link", "page/copy-external-link", "page/copy-embed", "page/export", "page/print", "page/show-file", "page/outside", "line", "page/carry-tasks", "page/fetch-tasks", "line", "page/icon", "page/rename", "page/older", "page/delete"],
  tab: ["tab/close", "tab/close-others", ...ways, "line", "tab/pin", "tab/under", "tab/out", "line", "split/right", "split/down", "split/fill", "tab/to-next-split", "split/close", "tab/reopen", "line", "page/export", "page/print", "page/carry-tasks", "page/fetch-tasks", "line", "page/icon", "page/rename", "page/older", "page/delete"],
  /** At the right end of the bar: what has no button there, and what loses its own where the bar is short. */
  bar: ["command-palette/toggle", "go/search", "go/backward", "go/forward", "tab/new", "tab/list", "line", "split/right", "split/down", "split/fill", "split/other", "split/close", "line", "go/day", "go/journals", "ui/toggle-theme", "ui/quick-capture", "window/new", "line", "graph/publish", "graph/backups", "page/trash", "ui/diagnostics", "line", "ui/toggle-settings", "help/open"],
  /** Of a block, or of all that are selected, from its bullet (chapter 02); a single one can be opened by itself, as a page can. */
  block: [
    { strip: "colour" },
    { strip: "heading" },
    "line",
    "page/open",
    ...ways,
    "line",
    "editor/add-block-above",
    "editor/copy-reference",
    "editor/copy-embed",
    "editor/copy-external-link",
    "editor/toggle-favorite-block",
    "editor/copy",
    "editor/copy-calculator-result",
    "editor/export",
    "editor/cut",
    "editor/duplicate",
    "editor/number",
    "line",
    "editor/collapse-block-children",
    "editor/expand-block-children",
    { menu: "folding" },
    "editor/show-as-table",
    "editor/show-as-grid",
    "editor/show-as-outline",
    { menu: "moving" },
    { menu: "task" },
    "editor/make-template",
    "editor/take-author-off",
    "line",
    "editor/delete-selection",
  ],

  /** Of a condition of a query in its builder (chapter 08). */
  clause: ["clause/switch", "clause/ungroup", "clause/add-task", "clause/group", "clause/exclude", "clause/up", "clause/down", "clause/into", "clause/remove"],
  /** Of a block among the favourites, a heading there, and of all of them (chapter 07). */
  favourite: ["favourite/open", "favourite/open-behind", "favourite/open-beside", "favourite/open-aside", "favourite/remove"],
  favouriteHeading: ["favourite/remove", "line", ...ofFavourites],
  favourites: ofFavourites,
  /** Of a column of a table (chapter 09). */
  field: ["field/formula", "field/rename", "field/new", "field/new-computed", "line", "field/delete"],
  /** Of a graph in the list of those this computer knows. */
  listed: ["listed/locate", "listed/try-again", "listed/switch", "listed/new-window", "listed/focus", "listed/show-folder", "listed/copy-path", "line", "listed/remove"],
  /** Of all that stands in the right side bar. */
  right: ["right/fold-all", "right/close-all"],
  /** Of a row of a table. */
  row: ["row/new", "row/delete"],
  /** Of a field, or of words that are selected where nothing else has a menu. */
  selected: ["selected/cut", "selected/copy", "selected/paste"],
  /** Of an arrangement with a name, in their list (chapter 10). */
  workspace: ["workspace/rename", "workspace/delete"],
  /** Of a query, from its head (chapter 08). */
  query: ["query/build", "line", "query/as-list", "query/as-table", "query/as-excerpts", "line", "query/sort", "query/group", "query/largest-first", "query/columns", "query/computed", "query/totals", "query/sample", "query/another-sample", "line", "query/pages", "query/ways", "query/fold-all", "query/unfold-all", "line", "query/copy", "query/export", "query/publish", "query/as-search"],
  /** Of a picture in a text (chapter 03). */
  picture: ["picture/large", "picture/edit", "picture/copy", "line", ...SIZES, "line", "picture/remove"],
  /** Of a reference to a block (chapter 04). */
  reference: ["reference/open", "reference/open-behind", "reference/open-beside", "reference/open-aside", "line", "reference/copy", "reference/label", "line", "editor/replace-block-reference-at-point", "reference/embed", "reference/remove"],
  /** Of one whose block is gone: all else would need the block. */
  goneReference: ["reference/copy", "reference/remove"],
  /** Of the letters that are selected; … */
  words: ["editor/cut", "editor/copy", "editor/paste", "editor/paste-text-in-one-block-at-point"],
  /** … of a place among them. */
  text: ["editor/paste", "editor/paste-text-in-one-block-at-point"],
  folding: ["editor/fold-level", "editor/unfold-level", "editor/show-children", "editor/fold-all-under", "editor/unfold-all-under"],
  moving: ["editor/indent", "editor/outdent", "editor/move-block-up", "editor/move-block-down", "editor/move-to-page", "editor/sort-children", "editor/join-lines"],
  task: ["editor/cycle-todo", "editor/priority", "editor/schedule", "editor/deadline"],
  heading: ["editor/heading-auto", ...HEADINGS, "editor/heading-none"],
  colour: COLOURS,
  /** Of the selected letters, in their bar. */
  textColour: TEXT_COLOURS,
};
