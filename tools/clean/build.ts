// Builds Tine with Rust and Node alone, on Linux, Windows and macOS. Here are the steps, once; bin/make calls them too.
//   node tools/clean/build.ts [--release] [--target TRIPLE] [--packages]
//     everything, also what a clean computer lacks: the packages of Node and the compiler's target for the window.
//     TRIPLE universal-apple-darwin: one program for both kinds of Mac. --packages: a release, and the files to download of it.
//     TINE_BUILD, if set, is the version that the program says of itself.
//   node tools/clean/build.ts app [--release] [cargo's options]     the same without fetching anything
//   node tools/clean/build.ts words [FOLDER FILE.rs] | types [FOLDER] | wasm [FOLDER] | window     one step
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";

export const top = join(import.meta.dirname, "../..");
const IS_WINDOWS = process.platform === "win32";
const WEB = "wasm32-unknown-unknown";
const MAC = ["aarch64-apple-darwin", "x86_64-apple-darwin"];

/** Cargo's folder for what it builds. */
export const target = resolve(top, process.env.CARGO_TARGET_DIR ?? "target");
/** The name of a program's file here. */
export const programFile = (name: string, triple = ""): string => (triple.includes("windows") || (!triple && IS_WINDOWS) ? `${name}.exe` : name);

/** Runs a program in the top folder; what it says is seen. Ends this one with its code if it fails. */
function run(program: string, args: readonly string[]): void {
  // npm is a script on Windows, which only the shell starts; its arguments here are words without spaces
  const done = spawnSync(program, args, { cwd: top, stdio: "inherit", shell: IS_WINDOWS && program === "npm" });
  if (done.error) console.error(`build: ${program}: ${done.error.message}`);
  if (done.status !== 0) {
    console.error(`build: failed: ${program} ${args.join(" ")}`);
    process.exit(done.status ?? 1);
  }
}
const node = (file: string, ...args: string[]): void => run(process.execPath, [join(top, file), ...args]);

const steps = {
  words: (folder = "ui/src/speech/generated", rust = "crates/doors/src/words.rs") => node("tools/words/words.ts", "words", folder, rust),
  types: (folder = "ui/src/channel/generated") => {
    mkdirSync(resolve(top, folder), { recursive: true });
    run("cargo", ["run", "--quiet", "-p", "make", "--", "types", `${folder}/types.ts`]);
  },
  // for the window, and for published sites; through the target's own folder: the file has the name of the crate
  wasm: (folder?: string) => {
    for (const [crate, its] of [["near", "ui/src/surface/near"], ["reader", "ui/src/channel/live/made"]] as const) {
      run("cargo", ["rustc", "--quiet", "-p", crate, "--profile", "wasm", "--target", WEB, "--crate-type", "cdylib"]);
      run("cargo", ["run", "--quiet", "-p", "make", "--", "wasm", join(target, WEB, `wasm/${crate}.wasm`), folder ?? its]);
    }
  },
  window: () => {
    node("node_modules/typescript/bin/tsc", "-p", "ui");
    node("node_modules/vite/bin/vite.js", "build", "ui", "--logLevel", "warn");
  },
};

/** All of it; the program by cargo, with these options. */
function app(options: readonly string[]): void {
  steps.words();
  steps.types();
  steps.wasm();
  steps.window();
  run("cargo", ["build", "-p", "tine", ...options]);
}

/** What a clean computer lacks. */
function prepare(targets: readonly string[]): void {
  const has = join(top, "node_modules/.package-lock.json");
  if (!existsSync(has) || statSync(has).mtimeMs < statSync(join(top, "package-lock.json")).mtimeMs) run("npm", ["ci", "--no-audit", "--no-fund"]);
  if (spawnSync("rustup", ["--version"], { stdio: "ignore" }).status === 0) run("rustup", ["target", "add", WEB, ...targets]);
}

async function whole(args: readonly string[]): Promise<void> {
  const at = args.indexOf("--target");
  const triple = at < 0 ? "" : (args[at + 1] ?? "");
  const unknown = args.filter((a, i) => !["--release", "--packages", "--target"].includes(a) && !(at >= 0 && i === at + 1));
  if (unknown.length || (at >= 0 && !/^\w+-/.test(triple))) {
    console.error(`build: not understood: ${args.join(" ")}; see the head of tools/clean/build.ts`);
    process.exit(2);
  }
  const isRelease = args.includes("--release") || args.includes("--packages");
  const both = triple === "universal-apple-darwin";
  const triples = both ? MAC : triple ? [triple] : [];
  const how = isRelease ? ["--release"] : [];
  prepare(triples);
  app([...how, ...triples.flatMap((t) => ["--target", t])]);
  const folder = isRelease ? "release" : "debug";
  const program = join(target, triple, folder, programFile("tine-next", triple));
  if (both) {
    mkdirSync(join(target, triple, folder), { recursive: true });
    run("lipo", ["-create", "-output", program, ...MAC.map((t) => join(target, t, folder, "tine-next"))]);
  }
  console.log(`the program: ${program}`);
  if (args.includes("--packages")) {
    const packer = new URL("../package/package.ts", import.meta.url).href;
    const { pack } = (await import(packer)) as { pack: (what: { program: string; target: string }) => Promise<void> };
    await pack({ program, target: triple || host() });
  }
}

/** The triple of this computer, as the compiler names it. */
function host(): string {
  const said = spawnSync("rustc", ["-vV"], { cwd: top, encoding: "utf8" }).stdout;
  return /^host: (\S+)/m.exec(said)![1]!;
}

if (import.meta.main) {
  const [what = "", ...rest] = process.argv.slice(2);
  if (what === "app") app(rest);
  else if (Object.hasOwn(steps, what)) (steps[what as keyof typeof steps] as (...to: string[]) => void)(...rest);
  else await whole(process.argv.slice(2));
}
