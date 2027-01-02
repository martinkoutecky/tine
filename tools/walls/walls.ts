// bin/walls: the tool that holds the walls between the modules. See its --help.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { Directions, RULES, moduleOf, type Refusal } from "./directions.ts";
import { checkRust } from "./rust.ts";
import { checkWindow } from "./window.ts";

export type Outcome = { refusals: Refusal[]; notes: string[]; interfaces: Map<string, string>; lines: Map<string, number> };

const git = (root: string, ...args: string[]) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });

/** All files of the tree that Git knows or would take. A lane of bin/build is a copy without a `.git` of its own, within
 * the main folder: Git would speak of that one, if it weren't told which tree is meant. */
const filesOf = (root: string): string[] =>
  [...new Set(git(root, `--git-dir=${git(root, "rev-parse", "--absolute-git-dir").trim()}`, `--work-tree=${root}`, "ls-files", "-co", "--exclude-standard", "--", "crates", "app", "ui").split("\n"))]
    .filter((p) => p && existsSync(join(root, p)))
    .sort();

export async function look(root: string): Promise<Outcome> {
  const directions = new Directions(root);
  const paths = filesOf(root);
  const rust = await checkRust(root, paths, directions);
  const window = checkWindow(root, paths, directions);
  return {
    refusals: [...withoutExceptions(root, [...rust.refusals, ...window.refusals]), ...tooLong(root)],
    notes: rust.notes,
    interfaces: new Map([...rust.interfaces, ["ui", window.publicText]]),
    lines: new Map([...rust.lines, ...window.lines]),
  };
}

/** So many words at most has a page of those that every builder in the window reads, and a line of a table in it. */
const WORDS = 500;
const IN_LINE = 40;
const SHORT = ["design/16-surface.md", "design/17-shell.md"];

/** Of what one has to read through: the tables, in which one looks a thing up, and examples of code are not counted, but no line of a table is a paragraph. */
export function tooLong(root: string): Refusal[] {
  const refusals: Refusal[] = [];
  const words = (text: string): number => text.split(/\s+/).filter(Boolean).length;
  for (const file of SHORT) {
    if (!existsSync(join(root, file))) continue;
    let [all, isCode] = [0, false];
    readFileSync(join(root, file), "utf8").split("\n").forEach((l, i) => {
      if (l.startsWith("```")) isCode = !isCode;
      else if (l.startsWith("|")) {
        if (words(l) > IN_LINE) refusals.push({ file, line: i + 1, rule: "long", what: `${words(l)} words in one line of a table, and ${IN_LINE} are allowed` });
      } else if (!isCode) all += words(l);
    });
    if (all > WORDS) refusals.push({ file, line: 1, rule: "long", what: `${all} words, and ${WORDS} are allowed` });
  }
  return refusals;
}

/** design/exceptions.txt: `RULE FILE | WHAT THE TOOL QUOTED | REASON`. One that nothing needs any more is refused itself. */
function withoutExceptions(root: string, refusals: Refusal[]): Refusal[] {
  const file = "design/exceptions.txt";
  const lines = existsSync(join(root, file)) ? readFileSync(join(root, file), "utf8").split("\n") : [];
  let left = refusals;
  lines.forEach((l, i) => {
    if (/^\s*(#|$)/.test(l)) return;
    const [head = "", what = "", reason = ""] = l.split(" | ").map((x) => x.trim());
    const kept = left.filter((r) => `${r.rule} ${r.file}` !== head || r.what !== what);
    if (!reason) left = [...left, { file, line: i + 1, rule: "exception", what: `without a reason: ${l}` }];
    else if (kept.length === left.length) left = [...left, { file, line: i + 1, rule: "exception", what: l }];
    else left = kept;
  });
  return left;
}

const header = (name: string): string => `// The public interface of ${name}, made by \`bin/walls --write\`. Don't edit.\n\n`;

/** The files in design/public that are not as they should be. */
export function outOfDate(root: string, interfaces: Map<string, string>, write: boolean): string[] {
  const folder = join(root, "design/public");
  mkdirSync(folder, { recursive: true });
  const wanted = new Map([...interfaces].map(([name, text]) => [`${name}.${name === "ui" ? "ts" : "rs"}.txt`, header(name) + text]));
  const old = [...wanted].filter(([f, text]) => !existsSync(join(folder, f)) || readFileSync(join(folder, f), "utf8") !== text).map(([f]) => f);
  if (write) for (const f of old) writeFileSync(join(folder, f), wanted.get(f)!);
  const left = readdirSync(folder).filter((f) => !wanted.has(f)).map((f) => `${f}, which belongs to no module any more`);
  return [...(write ? [] : old), ...left];
}

/** Lines per module as HOW.md counts them, beside what design/00-whole.md expects. */
function sizes(root: string, lines: Map<string, number>): string {
  const modules = new Directions(root).allowed;
  const expected = new Map([...readFileSync(join(root, "design/00-whole.md"), "utf8").matchAll(/\b([a-z]+) (\d+(?:,\d{3})+)(?=[;.])/g)].map((m): [string, number] => [m[1]!, Number(m[2]!.replaceAll(",", ""))]).filter(([m]) => modules.has(m)));
  const home: Record<string, string> = { "surface/glass": "surface", app: "doors", channel: "doors" };
  const have = new Map([...expected.keys()].map((m) => [m, 0]));
  for (const [file, n] of lines) {
    if (/\/translations\//.test(file)) continue;
    const m = moduleOf(file) ?? "?";
    have.set(home[m] ?? m, (have.get(home[m] ?? m) ?? 0) + n);
  }
  const sum = (m: Map<string, number>): number => [...m.values()].reduce((a, b) => a + b, 0);
  const row = (name: string, n: number, e?: number): string => `  ${name.padEnd(10)}${n.toLocaleString("en").padStart(8)} of ${(e ?? 0).toLocaleString("en").padStart(7)}${e !== undefined && n > e ? "  more than expected" : ""}`;
  return ["lines of code (doors with app/ and the channel, surface with near):", ...[...have].map(([m, n]) => row(m, n, expected.get(m))), row("together", sum(have), sum(expected))].join("\n");
}

const HELP = `bin/walls            refuses what breaks the walls of design/directions.txt, and a design/public that is out of date; counts lines
bin/walls --write    writes design/public anew first
Exceptions: design/exceptions.txt. Tests of the tool: bin/walls --test`;

if (import.meta.main) {
  const root = resolve(import.meta.dirname, "../..");
  if (process.argv.includes("--help")) {
    console.log(HELP);
    process.exit(0);
  }
  const { refusals, notes, interfaces, lines } = await look(root);
  const old = outOfDate(root, interfaces, process.argv.includes("--write"));
  for (const r of refusals) console.log(`${r.file}:${r.line}: [${r.rule}] ${r.what}\n    ${RULES[r.rule]}`);
  for (const f of old) console.log(`design/public/${f} is out of date: run bin/walls --write, and look at what changed`);
  for (const n of notes) console.log(`note: ${n}`);
  console.log(sizes(root, lines));
  console.log(refusals.length + old.length ? `walls: ${refusals.length + old.length} refused` : "walls: nothing refused");
  process.exit(refusals.length + old.length ? 1 : 0);
}
