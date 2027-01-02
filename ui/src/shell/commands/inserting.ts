import type { Boxed, Chosen, Signs, Spot, What } from "../../channel";
import type { OnText } from "./command";
import type { Command, CommandName } from "./command";
import { moment } from "../players";
import { chooseFiles } from "../files";
import { insertDrawing } from "../drawings";

/** Written at the cursor, which is in it then. */
const insert = (name: CommandName, into: Chosen): Command => ({ name, keys: [], act: { what: at((spot) => ({ Complete: { at: spot, letters: { page: spot.page, block: spot.block, runs: [] }, into, with_blank: false } })) } });
const signs = (name: CommandName, what: Signs): Command => insert(name, { Signs: what });
const box = (name: CommandName, what: Boxed): Command => insert(name, { Box: what });

function at(make: (spot: Spot) => What): OnText["act"]["what"] {
  return (on) => {
    const spot = on?.at?.spot;
    return spot ? make(spot) : null;
  };
}

const two = (n: number): string => String(n).padStart(2, "0");
const now = (): string => {
  const time = new Date();
  return `${two(time.getHours())}:${two(time.getMinutes())}`;
};

/** What somebody may begin at the cursor without knowing its signs (chapter 02, Completion menus). */
export const inserting: readonly Command[] = [
  signs("editor/insert-block-link", "BlockLink"),
  insert("editor/insert-calculation", { Language: "calc" }),
  signs("editor/insert-code", "Code"),
  { name: "editor/insert-drawing", keys: [], opens: insertDrawing },
  signs("editor/insert-embed-of-block", "EmbedBlock"),
  signs("editor/insert-embed-of-page", "EmbedPage"),
  { name: "editor/insert-file", keys: [], opens: chooseFiles },
  signs("editor/insert-formula", "Formula"),
  signs("editor/insert-formula-block", "FormulaBlock"),
  signs("editor/insert-page-link", "PageLink"),
  signs("editor/insert-property", "Property"),
  signs("editor/insert-query", "Query"),
  signs("editor/insert-table", "Table"),
  { name: "editor/insert-time", keys: [], act: { what: at((spot) => ({ Type: { spot, text: now(), instead_of: null } })) } },
  { name: "editor/insert-upcoming", keys: [], act: { what: at((spot) => ({ Type: { spot, text: "{{upcoming}}", instead_of: null } })) } },
  { name: "editor/insert-youtube-timestamp", keys: [], act: { what: (on) => {
    const spot = on?.at?.spot;
    const seconds = moment();
    return spot && seconds !== null ? { Type: { spot, text: `{{youtube-timestamp ${seconds}}}`, instead_of: null } } : null;
  } } },
  box("editor/insert-caution", "Caution"),
  box("editor/insert-centered", "Center"),
  box("editor/insert-example", "Example"),
  box("editor/insert-important", "Important"),
  box("editor/insert-note", "Note"),
  box("editor/insert-pinned", "Pinned"),
  box("editor/insert-quote", "Quote"),
  box("editor/insert-tip", "Tip"),
  box("editor/insert-verse", "Verse"),
  box("editor/insert-warning", "Warning"),
];
