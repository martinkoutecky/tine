// What a menu on a thing holds, and the one place that opens it (22, O3): a name of `menus.ts`, and what it was opened on.
import { say } from "../speech";
import type { AnyName, Now } from "./commands";
import type { Target } from "./do";
import { inMenu, type Menus, menus } from "./menus";
import { type Box, type Choice, choiceOf, type Entry } from "./parts";
import { openMenu } from "./parts/menu";

/** A line for a command that is here. */
export interface Found {
  readonly now: NonNullable<Now>;
  /** What it says of itself at this moment, if it has words of its own. */
  readonly words: () => string | undefined;
  readonly entry: Choice;
  /** It takes something away; it stands last, and red. */
  readonly harms?: true;
}
/** Finds in a target what a command is for, mostly once; not at all: it is not here. */
export type Finds = (name: AnyName, target: Target) => readonly Found[];

/** What a colour or a heading shows of itself in a row of them: how it ends, and a heading of a level its number. */
const signOf = (name: AnyName): string => {
  const last = name.slice(name.lastIndexOf("-") + 1);
  if (last === "none") return "";
  if (last === "auto") return say("menu.auto");
  return /^\d$/.test(last) ? `H${last}` : last;
};

/** What is not here is left out, and with it a line that would divide nothing. */
function entriesOf(finds: Finds, which: keyof Menus, target: Target, at: Box): readonly Entry[] {
  const all = menus[which].flatMap((name): Entry[] => {
    if (name === "line") return [name];
    if (typeof name === "object" && "strip" in name) {
      const choices = entriesOf(finds, name.strip, target, at).flatMap((entry) => (typeof entry === "object" && "does" in entry ? [entry] : []));
      const all = menus[name.strip];
      return choices.length === all.length ? [{ strip: name.strip, words: say(`menu.${name.strip}`), choices: choices.map((choice, i) => ({ choice, sign: signOf(all[i]!) })) }] : [];
    }
    if (typeof name === "object") {
      const words = (): string => say(`menu.${name.menu}`);
      return entriesOf(finds, name.menu, target, at).length ? [choiceOf(words, { leads: true, does: () => openOn(finds, name.menu, words(), target, at) })] : [];
    }
    const short = inMenu[which]?.[name];
    return finds(name, target).map(({ now, words: own, entry, harms }) => {
      const { words: _, ...of } = entry; // asked again whenever it is read
      const { words: __, ...stands } = now;
      return choiceOf(() => own() ?? (short ? say(`menu.${short}`) : entry.words), { ...of, ...stands, ...(harms ? { harms } : {}) });
    });
  });
  const divides = (i: number): boolean => all.slice(0, i).some((e) => e !== "line") && all[i + 1] !== undefined && all[i + 1] !== "line";
  return all.filter((entry, i) => entry !== "line" || divides(i));
}

/** False: nothing of it is here. */
export function openOn(finds: Finds, which: keyof Menus, label: string, target: Target, at: Box): boolean {
  const all = entriesOf(finds, which, target, at);
  if (all.length) openMenu(at, label, all);
  return all.length > 0;
}
