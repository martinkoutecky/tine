// drive.ts ENGINE [FILTER]: runs the trials whose name matches FILTER, a regular expression, and prints a line for each.
// Engines: chromium, android (EditContext), android-old (without it): input by the test protocol of Playwright's Chromium;
// chromium-ibus, webkit, webkit-fcitx: a real input method (input-methods.sh) and keys from the X server.
// From perf/composition/drive.mjs.
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import { trials } from "./trials.ts";

const [engine = "", filter = ""] = process.argv.slice(2);
const { OUT = "", PLAYWRIGHT_BROWSERS_PATH: BROWSERS = "", WORK = "" } = process.env;
const isReal = /ibus|webkit/.test(engine);
const isWebkit = /webkit/.test(engine);
const isFcitx = /fcitx/.test(engine);
export const wait = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

const log = fs.openSync(`${OUT}/${engine}.log`, "a");
const children: ChildProcess[] = [];
const start = (command: string, args: string[] = []): void => void children.push(spawn(command, args, { stdio: ["ignore", log, log] }));
const run = (command: string, ...args: (string | number)[]): string => execFileSync(command, args.map(String), { stdio: ["ignore", "pipe", log] }).toString().trim();

export type Language = "ja" | "en";
/** One composed word: what stands in the row step by step, the keys for each step, the keys that accept it. */
export const WORD = {
  ja: { steps: ["に", "にほ", "にほん", "日本"], keys: [["n", "i"], ["h", "o"], ["n", "n"], ["space"]], end: ["Return"], text: "日本", behind: "" },
  en: { steps: ["g", "ga", "gar", "gard", "garde", "garden"], keys: [..."garden"].map((k) => [k]), end: ["space"], text: "garden", behind: " " },
};
type Point = [number, number];

/** A web view with the trial page, and the hands of a user. */
export interface Hands {
  readonly engine: string;
  readonly isReal: boolean;
  /** Calls a function of the page's `T`. */
  call(name: string, ...args: (string | number | boolean | object)[]): Promise<any>;
  language(which: Language | "none"): Promise<void>;
  keys(names: string[], gap?: number): Promise<void>;
  /** The steps `from..to` of a word; ends in the middle of a composition. */
  compose(which: Language, from?: number, to?: number): Promise<void>;
  accept(which: Language): Promise<void>;
  /** With keys pressed right after it. */
  click(at: Point, keys?: string[]): Promise<void>;
}

// --- the page

let stream: http.ServerResponse | undefined;
const answers = new Map<number, (a: { value?: unknown; error?: string }) => void>();
const server = http.createServer(async (q, r) => {
  const path = q.url!.split("?")[0]!;
  if (path === "/commands") {
    r.writeHead(200, { "content-type": "text/event-stream" }).write("\n");
    stream = r;
  } else if (path === "/answer") {
    let body = "";
    q.setEncoding("utf8"); // else a letter that lies across two parts is spoiled
    for await (const part of q) body += part;
    const answer = JSON.parse(body);
    answers.get(answer.n)?.(answer);
    r.end();
  } else {
    const type = path.endsWith("js") ? "text/javascript" : path.endsWith("css") ? "text/css" : "text/html";
    r.writeHead(fs.existsSync(OUT + path) ? 200 : 404, { "content-type": type }).end(fs.existsSync(OUT + path) ? fs.readFileSync(OUT + path) : "");
  }
});
await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
const url = `http://127.0.0.1:${(server.address() as { port: number }).port}/page.html`;

async function byStream(): Promise<Hands["call"]> {
  // tests/app/webkit says which one; what a key costs is measured with this computer's own, as all times are
  if (/time/.test(filter)) process.env.APP_WEBKIT = "system";
  const which = `${import.meta.dirname}/../app/webkit`;
  console.log(`with ${run(which, "which")}`);
  const browser = ["/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser", `${url}?rpc`];
  if (process.env.APP_WEBKIT === "system") start(browser[0]!, browser.slice(1));
  else start(which, ["in", ...browser]);
  for (let i = 0; !stream; i++) {
    if (i > 100) throw new Error("the page did not come");
    await wait(100);
  }
  let count = 0;
  return (fn, ...args) =>
    new Promise((good, bad) => {
      const n = ++count;
      const timer = setTimeout(() => bad(new Error(`no answer to ${fn}`)), 30_000);
      answers.set(n, (a) => {
        clearTimeout(timer);
        if (a.error) bad(new Error(a.error));
        else good(a.value);
      });
      stream!.write(`data: ${JSON.stringify({ n, fn, args })}\n\n`);
    });
}

let browser: any;
async function byProtocol(): Promise<{ call: Hands["call"]; protocol: any }> {
  const { chromium } = createRequire(`${process.cwd()}/../../perf/composition/`)("playwright-core");
  const folder = (kind: string): string => `${BROWSERS}/${fs.readdirSync(BROWSERS).find((d) => d.startsWith(`${kind}-`))}`;
  browser = await chromium.launch({
    headless: !isReal,
    executablePath: isReal ? `${folder("chromium")}/chrome-linux64/chrome` : `${folder("chromium_headless_shell")}/chrome-headless-shell-linux64/chrome-headless-shell`,
    args: ["--no-sandbox", ...(isReal ? ["--window-size=1280,950", "--window-position=0,0", "--gtk-version=3"] : [])],
  });
  const phone = `Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${browser.version().split(".")[0]}.0.0.0 Mobile Safari/537.36`;
  const context = await browser.newContext({ viewport: isReal ? null : { width: 1200, height: 800 }, ...(engine.startsWith("android") && { userAgent: phone }) });
  const page = await context.newPage();
  if (engine === "android-old") await page.addInitScript(() => void delete (window as any).EditContext);
  await page.goto(url);
  const call = (fn: string, ...args: any[]): Promise<any> => page.evaluate(([fn, args]: [string, any[]]) => (window as any).T[fn](...args), [fn, args]);
  return { call, protocol: await context.newCDPSession(page) };
}

// --- the hands

async function screen(): Promise<void> {
  process.env.DISPLAY = `:${300 + (process.pid % 600)}`;
  start("Xvfb", [process.env.DISPLAY, "-screen", "0", "1300x1000x24", "-nolisten", "tcp"]);
  await wait(700);
  start("openbox");
  await wait(200);
  if (isFcitx) {
    const folder = `${process.env.XDG_CONFIG_HOME}/fcitx5`;
    fs.mkdirSync(folder, { recursive: true });
    const items = ["keyboard-us", "anthy"].map((name, i) => `[Groups/0/Items/${i}]\nName=${name}\nLayout=\n\n`).join("");
    fs.writeFileSync(`${folder}/profile`, `[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=anthy\n\n${items}[GroupOrder]\n0=Default\n`);
    start("fcitx5");
    process.env.GTK_IM_MODULE = "fcitx";
  } else {
    start("ibus-daemon", ["--panel", "disable", "--config", "disable", "--emoji-extension", "disable"]);
    await wait(1500);
    start("/usr/bin/python3", [`${process.cwd()}/../../perf/composition/words.py`]);
    process.env.GTK_IM_MODULE = "ibus";
  }
  for (let i = 0; !isFcitx && !(fs.existsSync(`${WORK}/words.log`) && fs.readFileSync(`${WORK}/words.log`, "utf8").includes("ready")); i++) {
    if (i > 100) throw new Error("words.py did not come");
    await wait(100);
  }
}

/** With a real input method: keys and clicks go through the X server. */
async function realHands(call: Hands["call"]): Promise<Hands> {
  let seen: Point | null = null;
  for (let i = 0; !seen && i < 80; i++) {
    run("xdotool", "mousemove", 600 + (i % 2), 500);
    await wait(100);
    seen = await call("sawMouse");
  }
  await call("setup"); // fcitx can be switched on only where something is written
  run("xdotool", "click", 1); // before that Chromium gives the page no keys, though it says that it has the focus
  await wait(200);
  const [x = 0, y = 0] = run("xdotool", "getmouselocation").match(/\d+/g)!.map(Number);
  const [dx, dy] = [x - seen![0], y - seen![1]];
  const keys: Hands["keys"] = async (names, gap = 40) => void run("xdotool", "key", "--delay", gap, ...names);
  let now: Language | "none" = "none";
  return {
    engine,
    isReal,
    call,
    keys,
    async language(which) {
      now = which;
      if (isFcitx) return void run("fcitx5-remote", which === "none" ? "-c" : "-o");
      const name = { none: "xkb:us::eng", ja: "anthy", en: "words" }[which];
      const ibus = (...args: string[]): string => {
        try {
          return run("ibus", "engine", ...args);
        } catch {
          return ""; // `ibus engine NAME` ends with 1 here although it did it
        }
      };
      for (let i = 0; ibus() !== name; i++) {
        if (i > 20) throw new Error(`no input method ${name}`);
        ibus(name);
        await wait(50);
      }
    },
    async compose(which, from = 0, to = 99) {
      if (now !== which) throw new Error("another language");
      for (const step of WORD[which].keys.slice(from, to)) {
        await keys(step, 25);
        await wait(60);
      }
    },
    accept: (which) => keys(WORD[which].end),
    async click([a, b], then = []) {
      run("xdotool", "mousemove", Math.round(a + dx), Math.round(b + dy), "click", 1, ...(then.length ? ["key", "--delay", 0, ...then] : []));
    },
  };
}

/** By the test protocol: what a keyboard would set, with a key 229 before it as Android and Windows send. */
function protocolHands(call: Hands["call"], protocol: any): Hands {
  const NAMED: Record<string, [string, number, string?]> = {
    Return: ["Enter", 13, "\r"], Down: ["ArrowDown", 40], Up: ["ArrowUp", 38], space: [" ", 32, " "], BackSpace: ["Backspace", 8], Delete: ["Delete", 46], End: ["End", 35], Home: ["Home", 36],
    Left: ["ArrowLeft", 37], Right: ["ArrowRight", 39], Tab: ["Tab", 9], Escape: ["Escape", 27], F8: ["F8", 119], period: [".", 190, "."],
    parenleft: ["(", 57, "("], parenright: [")", 48, ")"], bracketleft: ["[", 219, "["], bracketright: ["]", 221, "]"], quotedbl: ['"', 222, '"'], grave: ["`", 192, "`"],
  };
  const press = async (name: string): Promise<void> => {
    const [key, code, text] = NAMED[name] ?? [name, name.toUpperCase().charCodeAt(0), name];
    const base = { key, code: key, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code };
    await protocol.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", text, ...base });
    await protocol.send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
  };
  let said = "";
  return {
    engine,
    isReal,
    call,
    language: async () => {},
    async keys(names, gap = 40) {
      const sent = [];
      for (const name of names) {
        sent.push(press(name));
        if (gap) await wait(gap);
      }
      await Promise.all(sent);
    },
    async compose(which, from = 0, to = 99) {
      for (said of WORD[which].steps.slice(from, to)) {
        const key = { key: "Unidentified", windowsVirtualKeyCode: 229, nativeVirtualKeyCode: 229 };
        await protocol.send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...key });
        await protocol.send("Input.imeSetComposition", { text: said, selectionStart: said.length, selectionEnd: said.length });
        await protocol.send("Input.dispatchKeyEvent", { type: "keyUp", ...key });
        await wait(30);
      }
    },
    async accept(which) {
      await protocol.send("Input.insertText", { text: said });
      if (which === "en") await protocol.send("Input.insertText", { text: " " });
    },
    async click([x, y], then = []) {
      for (const type of ["mousePressed", "mouseReleased"]) await protocol.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
      await Promise.all(then.map(press));
    },
  };
}

let failed = 0;
try {
  if (isReal) await screen();
  const page = isWebkit ? { call: await byStream(), protocol: null } : await byProtocol();
  const hands = isReal ? await realHands(page.call) : protocolHands(page.call, page.protocol);
  const results = [];
  for (const { name, run } of trials(isFcitx ? ["ja"] : ["ja", "en"])) {
    if (!new RegExp(filter).test(name) || (/^time/.test(name) && !/time/.test(filter))) continue;
    let wrong: string;
    try {
      wrong = (await run(hands)) ?? "";
    } catch (e) {
      wrong = `FAILED ${e instanceof Error ? e.message.split("\n").slice(0, 3).join(" ") : e}`;
    }
    if (wrong && !wrong.startsWith("ok")) failed++;
    console.log(`${engine} | ${name} | ${wrong || "ok"}`);
    results.push({ name, wrong, log: (await page.call("state").catch(() => null))?.log });
  }
  fs.writeFileSync(`${OUT}/${engine}.json`, JSON.stringify(results, null, 1));
  console.log(`${engine}: ${results.length} trials, ${failed} wrong; events in ${OUT}/${engine}.json`);
} finally {
  await browser?.close();
  for (const child of children.reverse()) child.kill();
  server.close();
  server.closeAllConnections();
}
process.exitCode = failed ? 1 : 0;
