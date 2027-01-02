// Reads design/directions.txt and says which module a file belongs to.
import { readFileSync } from "node:fs";
import { join } from "node:path";

export type Refusal = { file: string; line: number; rule: Rule; what: string };

/** The rules, with the text a refusal shows. */
export const RULES = {
  name: "whether two names are one, and whether a text fits what was typed, is asked of the core: `nameKey`, `begins`, `holds` of surface",
  direction: "a module may import only what design/directions.txt allows it, and of another module in the window only its index",
  library: "a library is used only by the modules that an `only` line of design/directions.txt names for it",
  only: "design/directions.txt gives this to other modules only (files are written by `store` alone, edits applied where it says so)",
  bag: "no bags without a type: say what is in it; the types of messages are made from Rust by `bin/make types` (HOW.md, 5.5)",
  reaction: "nothing that runs because data changed may hand in a wish, not even later (HOW.md 5.4, design/17 H3)",
  callback: "a module may not keep a function that others give it: it answers with a value or a message (HOW.md, 5.1)",
  menu: "a menu on a thing is a list of names in ui/src/shell/menus.ts, opened by `Do.menu`; a value is chosen by `openChoices`, which can do nothing (design/22-open.md, O3)",
  field: "a text is written in a `TextField` of ui/src/shell/parts: it stays his when what it is drawn in goes (design/17, H13)",
  syntax: "only `page` knows how Logseq's text looks: ask it for the meaning or the marks of a block (design/11-page.md)",
  colour: "every colour has a name in ui/src/shell/look.css, light and dark in one line, and is asked for by it: var(--name) (design/26-look.md)",
  size: "how large letters are, how round a corner: by a name from ui/src/shell/look.css, var(--name); a part of what the text round it has (em), a part of a whole (%) and points on paper are none (design/26-look.md)",
  over: "a box that lies over the window says which kind it is, `ref={over(\"bar\")}`: who is on top stands in ui/src/shell/parts/over.css, and what lies in the page has a z-index under 9 (design/17, H14)",
  own: "each part has names of its own: the sheet that `x.tsx` takes in speaks of what is made there, `.name:of(y)` of what another file makes; what all have is in ui/src/shell/common.css (ui/own-names.ts, design/26-look.md)",
  value: "a name of ui/src/shell/look.css has its value there; give what is meant here a name of its own, or write in look.css that a place may set it",
  kept: "what `attr(x)` reads stands in the list of `:host([x])` at the top of ui/src/surface/glass/glass.css, or for the shell of ui/src/shell/common.css: else WebKitGTK goes on showing the old word",
  press: "return the promise to Action, Buttons or the command that began it (design/17)",
  once: "WebKit never gives a MessageChannel back: one is made for the whole window, beside all functions (`afterPaint`)",
  long: "a page everybody reads who builds here grows with each of them: whoever adds a sentence takes one out, or puts it beside the code it is about (HOW.md, 4). Tables and code don't count",
  hidden: "this hides code from the compiler or from this tool",
  unreadable: "this must be in order before the tool can vouch for anything",
  exception: "each line of design/exceptions.txt has a reason and is needed",
} as const;
export type Rule = keyof typeof RULES;

/** Where the code of each module lies, if not in the crate of its name. The longest path that fits counts. */
const PLACES: [string, string][] = [
  ["crates/near/", "surface"],
  ["app/", "app"],
  ["ui/src/channel/", "channel"],
  ["ui/src/surface/", "surface"],
  ["ui/src/surface/glass/", "surface/glass"],
  ["ui/src/shell/", "shell"],
  ["ui/src/speech/", "speech"],
];

export function moduleOf(path: string): string | undefined {
  return PLACES.filter(([p]) => path.startsWith(p)).sort((a, b) => b[0].length - a[0].length)[0]?.[1] ?? /^crates\/([^/]+)\//.exec(path)?.[1];
}

/** Module and those it is a part of: `surface/glass` is also `surface`. */
export const withParents = (m: string): string[] => (m.includes("/") ? [m, m.split("/")[0]!] : [m]);

/** `*` stands for one part of a path. */
export const isIn = (path: string[], name: string[]): boolean => name.length <= path.length && name.every((n, i) => n === "*" || n === path[i]);

const parts = (name: string): string[] => name.replaceAll("-", "_").split("::");

export class Directions {
  /** module -> what it may import; `store.outside` as ["store", "outside"], `by-message:doors` as ["channel"] */
  readonly allowed = new Map<string, string[][]>();
  readonly only: { name: string; modules: string[] }[] = [];
  readonly wishes: string[] = [];
  readonly hearing: string[] = [];
  /** The files that may open the one menu. */
  readonly menus: string[] = [];

  constructor(root: string) {
    const words = (s: string): string[] => s.trim().split(/\s+/).filter(Boolean);
    for (const line of readFileSync(join(root, "design/directions.txt"), "utf8").split("\n")) {
      if (/^\s*(#|$)/.test(line)) continue;
      const [, head, tail] = /^([^:]+):(.*)$/.exec(line) ?? [];
      if (head === undefined || tail === undefined) throw new Error(`design/directions.txt: cannot read "${line}"`);
      if (head === "hands in a wish") this.wishes.push(...words(tail));
      else if (head === "hears of accepted edits") this.hearing.push(...words(tail));
      else if (head === "opens menus") this.menus.push(...words(tail));
      else if (head.startsWith("only ")) for (const name of words(tail)) this.only.push({ name, modules: words(head.slice(5)) });
      else this.allowed.set(head, words(tail).map((w) => (w.startsWith("by-message:") ? ["channel"] : w.split("."))));
    }
    this.refuseCycles();
  }

  private refuseCycles(): void {
    const visit = (m: string, way: string[]): void => {
      if (way.includes(m)) throw new Error(`design/directions.txt: a cycle: ${[...way, m].join(" -> ")}`);
      for (const [next] of this.allowed.get(m) ?? []) visit(next!, [...way, m]);
    };
    for (const m of this.allowed.keys()) visit(m, []);
  }

  mayImport(from: string, to: string): boolean {
    return withParents(from).some((m) => m === to || this.allowed.get(m)?.some((a) => a[0] === to));
  }

  /** The lines that keep names from `module`: of libraries, parts of std, single functions, and what `store.outside` leaves out. */
  keptFrom(module: string): string[][] {
    return this.only.filter((o) => !o.modules.some((m) => withParents(module).includes(m))).map((o) => parts(o.name));
  }

  /** The one part of another crate that a module may use, if it may not use the whole. */
  onlyPart(module: string, crate: string): string | undefined {
    return this.allowed.get(module)?.find((a) => a[0] === crate)?.[1];
  }

  /** May the module use this library (a crate, or a package by its npm name)? */
  mayUse(module: string, library: string): boolean {
    const [name] = parts(library);
    return this.only.some((o) => parts(o.name).length === 1 && parts(o.name)[0] === name && o.modules.some((m) => withParents(module).includes(m)));
  }
}

/** The text of a literal, looked at as Logseq's syntax. */
const BRACKETS = /\[\[|\]\]|\(\(|\)\)|\{\{|\}\}|::/;
/** The words of tasks, as the program itself has them. */
const STATES = [...readFileSync(join(import.meta.dirname, "../../crates/page/src/state.rs"), "utf8").matchAll(/State::\w+ => "([^"]+)"/g)].map((m) => m[1]!);
if (!STATES.length) throw new Error("crates/page/src/state.rs: no words of states are found there");
const MARKERS = new Set([...STATES, "SCHEDULED:", "DEADLINE:", "CLOCK:", ":LOGBOOK:", ":PROPERTIES:", ":END:", "#+"]);
const BULLETS = new Set(["- ", "* ", "+ "]);

/** Nothing but brackets of a link, a reference or a macro, or the sign of a property: no other use is thinkable. */
export const isBracket = (text: string): boolean => /^\W+$/.test(text) && text.trim().replace(new RegExp(BRACKETS, "g"), "") === "" && BRACKETS.test(text);
export const isMarker = (text: string): boolean => MARKERS.has(text.trim());
/** Syntax, if a text is searched for it. */
export const isSearched = (text: string): boolean => {
  const plain = text.replaceAll("\\", "");
  return BRACKETS.test(plain) || isMarker(plain) || BULLETS.has(plain) || /\b(TODO|DOING)\b/.test(plain) || /^#\+/.test(plain);
};

/** Lines that are neither blank nor comment, but for the ranges left out (tests). */
export function countLines(text: string, leftOut: [number, number][] = []): number {
  let inComment = false;
  return text.split("\n").filter((raw, row) => {
    const line = raw.trim();
    if (leftOut.some(([from, to]) => row >= from && row <= to)) return false;
    if (!inComment && !/^(\/\*|\{\/\*|<!--)/.test(line)) return line !== "" && !line.startsWith("//");
    inComment = !/(\*\/|-->)/.test(line);
    return false;
  }).length;
}
