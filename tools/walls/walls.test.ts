import assert from "node:assert/strict";
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { after, test } from "node:test";
import { Directions, countLines } from "./directions.ts";
import { look, outOfDate, tooLong } from "./walls.ts";
import { marked, readParts, sheetOf } from "../../ui/own-names.ts";

const top = join(import.meta.dirname, "../..");

/** A copy of `examples`, in a Git repository and four folders deep, as the real one is; with the real directions. */
function examples(): string {
  mkdirSync(join(top, "scratch/walls"), { recursive: true });
  const outer = mkdtempSync(join(top, "scratch/walls/test-"));
  const root = join(outer, "tools/walls/examples");
  after(() => rmSync(outer, { recursive: true }));
  mkdirSync(join(outer, "ui"));
  copyFileSync(join(top, "ui/tsconfig.json"), join(outer, "ui/tsconfig.json"));
  symlinkSync(join(top, "node_modules"), join(outer, "node_modules"));
  cpSync(join(import.meta.dirname, "examples"), root, { recursive: true });
  copyFileSync(join(top, "design/directions.txt"), join(root, "design/directions.txt"));
  execFileSync("git", ["init", "-q", root]);
  return root;
}

const root = examples();
const outcome = await look(root);

test("a copy within another tree, as a lane of bin/build, is looked at itself", async () => {
  const main = examples();
  const lane = join(main, "target/lanes/1/tree");
  writeFileSync(join(main, ".gitignore"), "target/\n");
  for (const d of ["crates", "app", "ui", "design", "Cargo.toml"]) if (existsSync(join(main, d))) cpSync(join(main, d), join(lane, d), { recursive: true });
  const only = "crates/acts/src/only_here.rs";
  cpSync(join(main, "crates/acts/src/lib.rs"), join(lane, only));
  const said = (await look(lane)).refusals.map((r) => r.file);
  assert.ok(said.includes("crates/acts/src/lib.rs") && said.includes(only), said.join("\n"));
  assert.ok(!said.some((f) => f.startsWith("target/")));
});

test("a page that all read stays short; tables and code are not counted", () => {
  const main = examples();
  const page = join(main, "design/16-surface.md");
  const said = (text: string): string[] => (writeFileSync(page, text), tooLong(main).map((r) => `${r.line} ${r.what}`));
  const table = "| a | b |\n".repeat(300);
  const code = "```ts\n" + "one two\n".repeat(300) + "```\n";
  assert.deepEqual(said("word ".repeat(500) + "\n" + table + code), []);
  assert.deepEqual(said("word ".repeat(499) + "\n" + code + "two more\n"), ["1 501 words, and 500 are allowed"]);
  assert.deepEqual(said(`| ${"word ".repeat(40)}|\n`), ["1 42 words in one line of a table, and 40 are allowed"]);
});

test("refused is what is marked, and nothing else", () => {
  const wanted = new Set([
    "ui/src/shell/old.js:1 hidden",
    "ui/src/loose.ts:1 direction",
    "design/exceptions.txt:3 exception",
    "design/exceptions.txt:4 exception",
  ]);
  for (const f of readdirSync(root, { recursive: true, encoding: "utf8" })) {
    if (!/\.(rs|tsx?|toml|css)$/.test(f)) continue;
    readFileSync(join(root, f), "utf8").split("\n").forEach((l, i) => {
      for (const rule of /~ ([a-z ]+?)(?: \*\/\}?)?$/.exec(l)?.[1]?.split(" ") ?? []) wanted.add(`${f}:${i + 1} ${rule}`);
    });
  }
  const got = new Set(outcome.refusals.map((r) => `${r.file}:${r.line} ${r.rule}`));
  const missed = [...wanted].filter((w) => !got.has(w));
  const tooMany = outcome.refusals.filter((r) => !wanted.has(`${r.file}:${r.line} ${r.rule}`)).map((r) => `${r.file}:${r.line} [${r.rule}] ${r.what}`);
  assert.deepEqual({ missed, tooMany, notes: outcome.notes }, { missed: [], tooMany: [], notes: [] });
});

test("the public interfaces show what others can use, and that they changed", () => {
  const rules = outcome.interfaces.get("rules")!;
  assert.match(rules, /pub fn apply\(pages: &mut Pages\);/);
  assert.match(rules, /pub struct Listeners \{\n    pub all: .*\n    \/\/ and private fields\n\}/);
  assert.match(rules, /pub enum Sign .*\n.*\n\}\nsigns! \{ Star Plus \}/);
  assert.doesNotMatch(rules, /inside|own:|[Hh]idden/);
  assert.match(outcome.interfaces.get("store")!, /\/\/ outside\npub fn save_as\(\);/);
  const ui = outcome.interfaces.get("ui")!;
  assert.match(ui, /\/\/ surface\ntype Kept = \{\n    rows: number;\n\};\nexport declare function column\(name: string\): Kept;\n/);
  assert.doesNotMatch(ui, /draw|tidy/);
  assert.equal(outOfDate(root, outcome.interfaces, false).length, 9);
  outOfDate(root, outcome.interfaces, true);
  assert.deepEqual(outOfDate(root, outcome.interfaces, false), []);
  outcome.interfaces.set("rules", rules + "pub fn new();\n");
  assert.deepEqual(outOfDate(root, outcome.interfaces, false), ["rules.rs.txt"]);
});

test("one name in two parts is two: the elements say who made them, and each sheet reaches its own", () => {
  const shell = join(root, "ui/src/shell");
  writeFileSync(join(shell, "common.css"), ".all { margin: 0; }");
  writeFileSync(join(shell, "one.css"), '.head:hover > .all, .given { margin: 0 } @media print { .head[title=".head"] { & .row:of(two) { margin: 0 } } }');
  writeFileSync(join(shell, "hand.ts"), 'import "./hand.css";\nexport const box = (row: HTMLElement): void => { row.classList.toggle("head", true); row.append(document.createElement("b")); row.innerHTML = "<i class=\\"said\\">"; };\n');
  writeFileSync(join(shell, "hand.css"), ".head { margin: 0 } .said { margin: 0 }");
  const parts = readParts(root);
  const sheet = (file: string): string => sheetOf(root, join(shell, file), readFileSync(join(shell, file), "utf8"), parts).css;
  const mine = ':where([data-made~="one"])', given = ':where(.given·one)';
  assert.equal(sheet("one.css"), `.head${mine}:hover > .all, .given${given} { margin: 0 } @media print { .head${mine}[title=".head"] { & .row:where([data-made~="two"]) { margin: 0 } } }`);
  assert.equal(sheet("hand.css"), '.head:where([data-made~="hand"],:not([data-made])) { margin: 0 } .said:where([data-made~="hand"],:not([data-made])) { margin: 0 }');
  assert.match(marked(parts.all.get("one")!, parts), /<p data-made="one" class="head all"><b data-made="one" class="line" \/><Row class="given given·one" \/>/);
  assert.match(marked(parts.all.get("hand")!, parts), /__of\(row\)\.classList\.toggle\("head", true\); row\.append\(__of\(document\.createElement\("b"\)\)\)/);
});

test("lines are counted without comments, blanks and tests", () => {
  assert.equal(countLines("// a\n\n/* b\n c */\nlet x = 1; // d\n{/* e */}\n}"), 2);
  assert.equal(outcome.lines.get("crates/near/src/lib.rs"), 1);
  assert.equal(outcome.lines.has("crates/acts/src/more.rs"), false);
});

test("a cycle in the directions is refused", () => {
  const file = join(root, "design/directions.txt");
  writeFileSync(file, readFileSync(file, "utf8").replace("rules:\n", "rules: facts\n"));
  assert.throws(() => new Directions(root), /a cycle: rules -> facts -> rules/);
  assert.ok(existsSync(file));
});
