// node tools/clean/test.ts [PACKAGE... | examples]: the tests of the core, and those of the window that need no window, with Rust and Node alone.
// Run tools/clean/build.ts first: the tests of the command line try the program that it built. A crate that doesn't compile is red by
// itself, the others run all the same. At the end stand what was red, each skipped test with its reason, and the numbers. A test that
// can't run on a computer says `SKIPPED: reason` and returns, or is `#[ignore = "reason"]`; none is left out in silence.
// In parts: by package, and `examples` for those in the documentation and in Node.
// Exit: 0 nothing red (skipped ones are counted, not hidden), 1 something red.
import { spawn, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { programFile, target, top } from "./build.ts";

const IN_NODE = ["tools/words/words.test.ts", "tests/code-colours/colours.test.ts", "tests/answers/live.test.ts", "tests/areas/areas.test.ts", "tests/drafts/drafts.test.ts"];
const LIMIT = 20 * 60_000;  // ms for one test program

const red: string[] = [];
const skipped: string[] = [];
let passed = 0;

/** Runs it, what it says is seen and kept. */
function hear(program: string, args: readonly string[], cwd = top, env: NodeJS.ProcessEnv = {}): Promise<{ code: number; said: string }> {
  return new Promise((come) => {
    const p = spawn(program, args, { cwd, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"], timeout: LIMIT });
    const parts: Buffer[] = [];
    for (const [from, to] of [[p.stdout, process.stdout], [p.stderr, process.stderr]] as const) from.on("data", (b: Buffer) => (parts.push(b), to.write(b)));
    const end = (code: number): void => come({ code, said: Buffer.concat(parts).toString().replaceAll("\r", "") });
    p.on("error", (e) => (console.error(e.message), end(127)));
    p.on("close", (code, signal) => (signal && console.error(`ended by ${signal}`), end(code ?? 1)));
  });
}

/** What Rust's own test harness has said. */
function count(name: string, code: number, said: string): void {
  let failed = 0;
  for (const m of said.matchAll(/^test result: .*? (\d+) passed; (\d+) failed;/gm)) {
    passed += Number(m[1]);
    failed += Number(m[2]);
  }
  for (const m of said.matchAll(/^test (.+?)(?: - should panic)? \.\.\. ignored(?:, (.*))?$/gm)) skipped.push(`${name} ${m[1]}: ${m[2] ?? "ignored, without a reason"}`);
  // with --show-output: each test that said something, under its name
  for (const part of said.split(/^---- /m).slice(1)) {
    const why = /^SKIPPED: (.+)$/m.exec(part);
    if (why) (skipped.push(`${name} ${part.slice(0, part.search(/ stdout/))}: ${why[1]}`), passed--);
  }
  for (const m of said.matchAll(/^test (.+?) \.\.\. FAILED$/gm)) red.push(`${name} ${m[1]}`);
  if (code !== 0 && !failed) red.push(`${name}: ended with ${code}`);
}

/** Compiles all tests, and answers the programs that came of it. */
function compiled(packages: readonly string[]): { name: string; folder: string; file: string }[] {
  const which = packages.length ? packages.flatMap((p) => ["-p", p]) : ["--workspace"];
  const built = spawnSync("cargo", ["build", "--tests", "--keep-going", "--message-format=json-render-diagnostics", ...which], { cwd: top, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 30 });
  const found = [];
  for (const line of (built.stdout ?? "").split("\n")) {
    if (!line.startsWith("{")) continue;
    const m = JSON.parse(line) as { reason: string; executable?: string | null; manifest_path: string; profile?: { test: boolean }; target: { name: string; kind: string[] } };
    if (m.reason !== "compiler-artifact" || !m.executable || !m.profile?.test) continue;
    const folder = dirname(m.manifest_path);
    found.push({ name: `${relative(top, folder).replaceAll("\\", "/")} ${m.target.kind[0] === "test" ? m.target.name : "itself"}`, folder, file: m.executable });
  }
  // what the compiler said stands above, by crate
  if (built.status !== 0) red.push("the tests of some crate don't compile: see `error: could not compile` above");
  return found;
}

const packages = process.argv.slice(2).filter((p) => p !== "examples");
const isPart = process.argv.length > 2, hasExamples = !isPart || process.argv.includes("examples");
const program = [process.env.TINE_BIN, join(target, "debug", programFile("tine-next")), join(target, "release", programFile("tine-next"))].find((p) => p && existsSync(p));
for (const { name, folder, file } of isPart && !packages.length ? [] : compiled(packages)) {
  console.log(`\n===== ${name}`);
  const isOwn = /conformance (cli|abilities)$/.test(name); // these have a main of their own, and say with 2 that they could only skip
  const { code, said } = await hear(file, isOwn ? [] : ["--show-output"], folder, { CARGO_MANIFEST_DIR: folder, ...(program ? { TINE_BIN: program } : {}) });
  if (!isOwn) count(name, code, said);
  else {
    for (const m of said.matchAll(/^[\w ]+: (\d+) passed/gm)) passed += Number(m[1]);
    const without = [...said.matchAll(/^SKIPPED.*$/gm)].map((m) => `${name}: ${m[0]}`);
    skipped.push(...without);
    if (code !== 0 && !(code === 2 && without.length)) red.push(`${name}: see above`);
  }
}
if (hasExamples) {
  console.log("\n===== the examples in the documentation");
  const docs = await hear("cargo", ["test", "--doc", "--workspace", "--no-fail-fast"]);
  count("documentation", docs.code, docs.said);
  for (const file of IN_NODE) {
    console.log(`\n===== ${file}`);
    const { code, said } = await hear(process.execPath, ["--test", "--test-reporter=tap", file]);
    passed += Number(/^# pass (\d+)$/m.exec(said)?.[1] ?? 0);
    for (const m of said.matchAll(/^ *ok \d+ - (.+?) # SKIP ?(.*)$/gm)) skipped.push(`${file} ${m[1]}: ${m[2] || "without a reason"}`);
    const bad = [...said.matchAll(/^ *not ok \d+ - (.+)$/gm)].map((m) => `${file} ${m[1]}`);
    if (code !== 0) red.push(...(bad.length ? bad : [`${file}: ended with ${code}`]));
  }
}
console.log("\n===== all together");
for (const s of skipped) console.log(`skipped: ${s}`);
for (const r of red) console.log(`RED: ${r}`);
// conformance says with one line for each reason how many cases it is
const left = skipped.reduce((n, s) => n + Number(/: SKIPPED (\d+) case/.exec(s)?.[1] ?? 1), 0);
console.log(`${passed} passed, ${red.length} red, ${left} skipped`);
process.exit(red.length ? 1 : 0);
