// What the menu at `/` offers (chapter 02, Completion menus): every command that inserts or does something where one writes. A new
// one is there by itself, behind these.
import { compareWords, inEnglish, type Key, say } from "../speech";
import { holds } from "../surface";
import { type Command, type CommandName, commands } from "./commands";
import { TEXT_COLOURS } from "./commands/format";
import { inOrder } from "./ranking";

/** What stands first as long as nothing is typed, in the order of the chapter. */
const FIRST: readonly CommandName[] = [
  "editor/insert-page-link",
  "editor/insert-block-link",
  "editor/state-todo",
  "editor/state-doing",
  "editor/state-later",
  "editor/state-now",
  "editor/state-waiting",
  "editor/state-done",
  "editor/state-canceled",
  "editor/state-none",
  "editor/priority-a",
  "editor/priority-b",
  "editor/priority-c",
  "editor/schedule",
  "editor/deadline",
  "editor/link-today",
  "editor/link-tomorrow",
  "editor/link-yesterday",
  "editor/link-day",
  "editor/insert-time",
  "editor/insert-quote",
  "editor/insert-note",
  "editor/insert-code",
  "editor/insert-calculation",
  "editor/insert-formula",
  "editor/insert-formula-block",
  "editor/insert-table",
  "editor/show-as-table",
  "editor/insert-query",
  "editor/insert-file",
  "editor/insert-embed-of-page",
  "editor/insert-embed-of-block",
  "editor/insert-template",
  "editor/insert-property",
];
/** What is done with a picture is no word one writes: it has its menu, and all commands their list. */
const isOfPicture = (name: CommandName): boolean => name.startsWith("picture/");
/** Where one writes nothing is selected: no words that could get a colour, and no second block. */
const isOfSelection = (c: Command): boolean => TEXT_COLOURS.includes(c.name) || ("act" in c && c.act.ofSeveral === true);
/** Undo would take back what was typed for it, and a fold in a list of references is only for looking (W11). What means something
 *  only in such a list would stand here for nothing nearly always. */
const NEVER: readonly CommandName[] = ["editor/collapse-block-children", "editor/expand-block-children", "editor/move-to-page", "editor/redo", "editor/undo"];

export interface SlashLine {
  readonly name: CommandName;
  readonly words: string;
}

const eligible = commands.filter((c) => ("act" in c || "opens" in c) && !c.fixed && !c.unlisted && !NEVER.includes(c.name) && !isOfPicture(c.name) && !isOfSelection(c));
const place = (name: CommandName): number => (FIRST.indexOf(name) + FIRST.length + 1) % (FIRST.length + 1); // the others: behind these

/** By words of the user's language or by English ones, also those of the command's name: `todo`. */
export function slashLines(typed: string): readonly SlashLine[] {
  const all = eligible
    .map((c): SlashLine => ({ name: c.name, words: say(`command.${c.name}`) }))
    .sort((a, b) => place(a.name) - place(b.name) || compareWords(a.words, b.words));
  const said = (line: SlashLine): string => `${line.words} ${inEnglish(`command.${line.name}` as Key)} ${line.name.slice(line.name.indexOf("/") + 1).replaceAll("-", " ")}`;
  const how = (line: SlashLine): number => {
    if (holds(line.words.slice(0, typed.length), typed)) return 0;
    if (said(line).split(/[^\p{L}\p{N}]+/u).some((word) => holds(word.slice(0, typed.length), typed))) return 1;
    return holds(said(line), typed) ? 2 : inOrder(line.words, typed) ? 3 : 4;
  };
  return typed ? [0, 1, 2, 3].flatMap((n) => all.filter((line) => how(line) === n)) : all;
}
