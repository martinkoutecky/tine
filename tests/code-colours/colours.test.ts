// Which language a word behind a fence means, and what each part of a piece of code is (fixtures/code-colours).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";

/** The files of the window name each other without an ending, as Vite has it. */
const loaded: string[] = [];
registerHooks({
  resolve(name, context, next) {
    loaded.push(name);
    return next(/^\.\.?\//.test(name) && context.parentURL?.includes("/ui/src/") && !/\.\w+$/.test(name) ? `${name}.ts` : name, context);
  },
});
const glass = "../../ui/src/surface/glass";
const { Coloured } = (await import(`${glass}/code-colours.ts`)) as typeof import("../../ui/src/surface/glass/code-colours");
const { describe, languageOf } = (await import(`${glass}/code-language.ts`)) as typeof import("../../ui/src/surface/glass/code-language");
type Stretch = { readonly from: number; readonly to: number; readonly kind: string };

const read = <T>(file: string): readonly T[] => JSON.parse(readFileSync(new URL(`../../fixtures/code-colours/${file}`, import.meta.url), "utf8"));

/** All of it, and how long the longest go was, in ms. */
async function coloured(info: string, code: string): Promise<{ found: readonly Stretch[]; longest: number; goes: number }> {
  const language = await languageOf(info);
  if (!language) return { found: [], longest: 0, goes: 0 };
  let longest = 0;
  const timed = <T>(does: () => T): T => {
    const began = performance.now();
    const what = does();
    longest = Math.max(longest, performance.now() - began);
    return what;
  };
  const all = timed(() => new Coloured(language, code));
  for (let goes = 1; ; goes++) {
    const { found, isAll } = timed(() => all.stretches(0, code.length));
    if (isAll) return { found, longest, goes };
    assert.ok(goes < 1000, "it comes to an end");
  }
}

test("nothing of the list is loaded with the program", () => assert.ok(!loaded.some((name) => name.includes("language-data"))));

test("the language of each name", async () => {
  const names = read<{ typed: string; language: string | null }>("names.json");
  assert.equal(names.length, 80);
  for (const { typed, language } of names) assert.equal((await describe(typed))?.name ?? null, language, JSON.stringify(typed));
});

test("the stretches of each piece", async () => {
  const pieces = read<{ language: string; code: string; stretches: readonly Stretch[] }>("pieces.json");
  assert.equal(pieces.length, 19);
  for (const { language, code, stretches } of pieces) assert.deepEqual((await coloured(language, code)).found, stretches, code);
});

test("empty and unknown ones", async () => {
  for (const [name, code] of [["", "let a"], ["  ", "let a"], ["js", ""], ["constructor", "a"], ["__proto__", "a"], ["nonsense", "let"]] as const) {
    assert.deepEqual((await coloured(name, code)).found, [], `${name}: ${code}`);
  }
  const [a, b] = await Promise.all([coloured("rust", "let a;"), coloured("rust", "let a;")]);
  assert.deepEqual(a, { ...b, longest: a.longest });
  assert.equal(a.found[0]?.kind, "tok-keyword");
});

/** Deep or endless code stays plain at worst. */
test("hostile code comes to an end", { timeout: 60_000 }, async () => {
  for (const [name, code] of [
    ["js", "(".repeat(99_000)],
    ["json", "[".repeat(50_000)],
    ["html", "<div>".repeat(20_000)],
    ["css", "a{".repeat(50_000)],
    ["python", `${"x = 1\n".repeat(10_000)}'''`],
  ] as const) {
    const began = performance.now();
    const { longest, goes } = await coloured(name, code);
    console.log(`${name}: ${goes} goes, the longest ${Math.round(longest)} ms, ${Math.round(performance.now() - began)} ms in all`);
  }
});

/** Letter by letter it is what it would be read at once, and a letter costs little in long code. */
test("written on", async () => {
  const language = (await languageOf("js"))!;
  const line = (n: number): string => `const a${n} = "x" + ${n}; // so\n`;
  let code = Array.from({ length: 3000 }, (_, n) => line(n)).join("");
  const all = new Coloured(language, code);
  const whole = (it: InstanceType<typeof Coloured>, from: number, to: number): readonly Stretch[] => {
    for (;;) {
      const { found, isAll } = it.stretches(from, to);
      if (isAll) return found;
    }
  };
  whole(all, 0, code.length);
  const at = code.indexOf("const a1500");
  const times: number[] = [];
  let written = "";
  for (const letter of "let b = `c${1}`;\n\"") {
    code = code.slice(0, at + written.length) + letter + code.slice(at + written.length);
    written += letter;
    const began = performance.now();
    all.becomes(code);
    whole(all, at, at + 2000);
    times.push(performance.now() - began);
    const inSight = (found: readonly Stretch[]): readonly Stretch[] => found.filter((s) => s.from >= at && s.to < at + 2000);
    assert.deepEqual(inSight(all.last), inSight(whole(new Coloured(language, code), 0, code.length)), written);
  }
  times.sort((a, b) => a - b);
  console.log(`a letter in 3000 lines: ${times[times.length >> 1]!.toFixed(1)} ms, at most ${times.at(-1)!.toFixed(1)} ms`);
});

/** As Tab and Shift+Tab do it, until it is read again: no piece is drawn over what it is not. */
test("each line goes further in or out", async () => {
  const language = (await languageOf("js"))!;
  const code = (by: string): string => Array.from({ length: 300 }, (_, n) => `${by}${"  ".repeat(n % 3)}let v${n} = "ž${n}"; // ${n}`).join("\n");
  const words = (text: string, found: readonly Stretch[]): readonly string[] => found.map(({ from, to, kind }) => `${kind} ${text.slice(from, to)}`);
  const all = new Coloured(language, code(""));
  while (!all.stretches(0, code("").length).isAll);
  const first = words(code(""), all.last);
  assert.ok(first.length > 1000);
  for (const by of ["  ", "    ", "  ", ""]) {
    all.becomes(code(by));
    assert.deepEqual(words(code(by), all.last), first, JSON.stringify(by));
  }
  // what is replaced by something else has no colour until it is read
  all.becomes("let a");
  assert.deepEqual(words("let a", all.last).slice(1), []);
  while (!all.stretches(0, 5).isAll);
  assert.deepEqual(words("let a", all.last)[0], "tok-keyword let");
});
