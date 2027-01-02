// The list of all commands (chapter 18): a few letters, and Enter. Each acts on what the user was at when it was opened.
import { compareWords, inEnglish, say, sayIfAny } from "../speech";
import { type Command, type CommandName, commands } from "./commands";
import type { Do } from "./do";
import type { Here } from "./frame";
import { type Choice, openPicker } from "./parts";
import { fit, meaningful } from "./ranking";

/** Chosen from the command list or Help since the window was opened, the last one first. */
let used: readonly CommandName[] = [];

/** Order of recent use (0 = last used; unused commands tie last). */
export const commandRank = (name: CommandName): number => (used.indexOf(name) + used.length + 1) % (used.length + 1);

/** Records a command as used last so it rises in both the palette and Help. */
export const rememberUsed = (name: CommandName): void => {
  used = [name, ...used.filter((n) => n !== name)];
};

export interface CommandLine extends Choice {
  readonly name: CommandName;
  /** Its English words, for exact matches in any language. */
  readonly english: string;
  /** Its words, and those by which it is found, too (active language and English). */
  readonly found: string;
  /** What else it is called. */
  readonly also: string;
}

/** By what a command is found: in search, the palette, Help and the list of keys. */
export const commandWords = (c: Command): string => {
  const key = `command.${c.name}` as const;
  return [say(key), inEnglish(key), sayIfAny(`also.${c.name}`), c.name.replace(/[/-]/g, " ")].join(" ");
};

/** All that can be chosen by name, for what the user is at now; those used last come first. Their words follow the language. */
export function commandLines(all: Do, at: Here): readonly CommandLine[] {
  const on = { ...at, aim: at.column.aims.now() };
  return commands
    .filter((c) => !c.unlisted && all.isHere(c.name, on))
    .map((c): CommandLine => {
      const { keys, does } = all.entry(c.name, on);
      return {
        name: c.name,
        english: inEnglish(`command.${c.name}`),
        ...(keys ? { keys } : {}),
        does: () => use(c.name, does),
        get words() {
          return say(`command.${c.name}`);
        },
        get found() {
          return commandWords(c);
        },
        get also() {
          return sayIfAny(`also.${c.name}`);
        },
      };
    })
    .sort((a, b) => commandRank(a.name) - commandRank(b.name) || compareWords(a.words, b.words));
}

/** The lines that fit what was typed, the best first: what is exactly typed, then what begins so, whatever was used last. */
export function ranked(lines: readonly CommandLine[], typed: string): readonly CommandLine[] {
  if (!meaningful(typed)) return lines;
  const all = lines.flatMap((line) => {
    const how = fit([line.words, line.english, line.also], line.found, typed);
    return how === undefined ? [] : [{ line, how }];
  });
  // of those found only by their signs, the shortest name has the least left out
  const length = ({ line, how }: (typeof all)[number]): number => (how === 4 ? line.words.length : 0);
  return all.sort((a, b) => a.how - b.how || length(a) - length(b)).map(({ line }) => line);
}

function use(name: CommandName, does: Choice["does"]): ReturnType<Choice["does"]> {
  rememberUsed(name);
  return does();
}

export function openCommands(all: Do, at: Here): void {
  const lines = commandLines(all, at);
  openPicker({
    get hint() {
      return say("command.command-palette/toggle");
    },
    entries: (typed) => ranked(lines, typed),
    draw: (line) => (
      <>
        <span>{line.words}</span>
        <kbd>{line.keys?.() ?? ""}</kbd>
      </>
    ),
    part: () => ({ sign: say("search.sign.command"), kind: "command" }),
    pick: (line) => line.does(),
    none: () => say("palette.none"),
  });
}
