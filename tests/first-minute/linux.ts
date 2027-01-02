// node tests/first-minute/linux.ts [PROGRAM]: a first start on Linux, as somebody makes it who has just got Tine: the window opens a
// graph, a line is typed into today with the keys of the X screen, it stands in the file, and a second process of Tine reads it from
// the disk. Without PROGRAM: what tools/clean/build.ts built. xdotool and Xvfb (when there is no screen) are packages of the system.
// (Windows and macOS: windows.ps1 and mac.sh beside this.)
// Exit: 0 it works, 1 it doesn't, 2 not tried, as this computer lacks what is said.
import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { programFile, target } from "../../tools/clean/build.ts";

const program = process.argv[2] ?? ["debug", "release"].map((f) => join(target, f, programFile("tine-next"))).find(existsSync);
const pause = (ms: number): Promise<void> => new Promise((come) => setTimeout(come, ms));

function notTried(why: string): never {
  console.log(`first start: SKIPPED: ${why}`);
  process.exit(2);
}

/** Asks until the answer is something; null after so many seconds. */
async function until<T>(seconds: number, ask: () => T | null | undefined | false | Promise<T | null | undefined | false>): Promise<T | null> {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await pause(100)) {
    const answer = await ask();
    if (answer) return answer;
  }
  return null;
}

const ask = (command: string, ...args: string[]): { ok: boolean; said: string } => {
  const r = spawnSync(command, args, { encoding: "utf8", env: process.env });
  return { ok: r.status === 0, said: `${r.stdout ?? ""}${r.stderr ?? ""}`.trim() };
};

/** Answers once the window takes keys; what it answers types. */
const hands = async (app: ChildProcess): Promise<((text: string) => Promise<void>) | null> => {
  const ours = await until(60, () => app.exitCode === null && ask("xdotool", "search", "--onlyvisible", "--pid", String(app.pid)).said.split("\n").filter((l) => /^\d+$/.test(l)).at(-1));
  if (!ours) return null;
  return async (text) => {
    ask("xdotool", "windowfocus", ours);
    ask("xdotool", "type", "--delay", "30", text);
  };
};

if (!program || !existsSync(program)) {
  console.error(`first start: no program (${program ?? "build it first: node tools/clean/build.ts"})`);
  process.exit(1);
}
const folder = mkdtempSync(join(tmpdir(), "tine-first-start-"));
const graph = join(folder, "graph");
const now = new Date();
const today = join(graph, "journals", `${now.getFullYear()}_${String(now.getMonth() + 1).padStart(2, "0")}_${String(now.getDate()).padStart(2, "0")}.md`);
for (const f of ["journals", "pages"]) mkdirSync(join(graph, f), { recursive: true });
writeFileSync(today, "- one\n- two\n");
writeFileSync(join(graph, "pages/Tea.md"), "- green\n");

const env: NodeJS.ProcessEnv = { ...process.env };
let screen: ChildProcess | null = null;
if (spawnSync("xdotool", ["--help"]).error) notTried("xdotool is not installed");
if (!process.env.DISPLAY) {
  if (spawnSync("Xvfb", ["-help"]).error) notTried("no screen, and Xvfb is not installed");
  screen = spawn("Xvfb", ["-displayfd", "1", "-screen", "0", "1280x900x24", "-nolisten", "tcp"], { stdio: ["ignore", "pipe", "ignore"] });
  const number = await new Promise<string>((come) => screen!.stdout!.once("data", (b: Buffer) => come(String(b).trim())));
  process.env.DISPLAY = env.DISPLAY = `:${number}`;
}
Object.assign(env, { HOME: folder, GDK_BACKEND: "x11" });
for (const [name, at] of [["XDG_CONFIG_HOME", "config"], ["XDG_DATA_HOME", "data"], ["XDG_CACHE_HOME", "cache"], ["XDG_STATE_HOME", "state"], ["XDG_RUNTIME_DIR", "run"]] as const) {
  mkdirSync((env[name] = join(folder, at)), { mode: 0o700 });
}

const app = spawn(program, [graph], { env, stdio: ["ignore", "pipe", "pipe"] });
let said = "";
for (const from of [app.stdout, app.stderr]) from.on("data", (b: Buffer) => (said += b));
app.on("error", (e) => (said += e.message));

async function end(why: string | null): Promise<never> {
  if (app.exitCode === null) {
    app.kill("SIGTERM");
    if (!(await until(15, () => app.exitCode !== null || app.signalCode !== null))) {
      app.kill("SIGKILL");
      why ??= "the program did not end when it was asked to";
    }
  }
  if (!why) {
    const again = spawnSync(program!, ["-g", graph, "journal"], { encoding: "utf8", env, timeout: 30_000 });
    if (!again.stdout?.includes(words)) why = `another process of Tine doesn't read it from the disk: ${again.stdout}${again.stderr}`;
  }
  screen?.kill();
  if (why) console.error(`${why}\nthe file: ${JSON.stringify(readFileSync(today, "utf8"))}\nthe program said:\n${said.slice(-4000)}`);
  console.log(why ? `first start: RED (${folder} stays)` : "first start: the window opened, a line was typed, it is in the file, and is read back from there");
  process.exit(why ? 1 : 0);
}

const type = await hands(app);
if (!type) await end(app.exitCode === null ? "no window within a minute" : `the program ended with ${app.exitCode}`);
// It may take the first keys before it has drawn today, or lose none of them: both are seen here, as each try has its own word
let words = "";
for (const nth of ["first", "second", "third"]) {
  words = `the ${nth} line of a new graph`;
  await type!(words);
  if (await until(15, () => readFileSync(today, "utf8").includes(words))) {
    if (nth !== "first") console.log(`note: only the ${nth} try came into the file`);
    await end(null);
  }
}
await end("what was typed never came into the file");
