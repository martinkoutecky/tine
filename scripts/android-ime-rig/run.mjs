#!/usr/bin/env node
// Types into the real Tine app on a booted emulator the way a keyboard does, leaves the block, and compares the
// Markdown file. See README.md. O(sequences x exits), one app start each.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";
import { BLANK, CARET, RECORD, RECT, SCREEN } from "./page.mjs";
import { AFTER, applySteps, BEFORE, expectedBlocks, loadSequences, pageFor, parseBlocks, resultTable, verdict, viewBounds } from "./model.mjs";

const EXITS = ["tapBlock", "tapBlank", "enterKey", "enterCommit", "back", "background", "forceStop"];
const { values: opt } = parseArgs({ options: {
  apk: { type: "string" }, keyboard: { type: "string" }, out: { type: "string", default: "artifacts/android-ime" },
  sequences: { type: "string", multiple: true }, only: { type: "string" }, exits: { type: "string", default: EXITS.join(",") },
  editor: { type: "string", default: "cm6" }, serial: { type: "string" }, slow: { type: "string", default: "1" },
  "self-test": { type: "boolean", default: false },
} });
const here = import.meta.dirname, slow = Number(opt.slow), out = path.resolve(opt.out);
const RIG = "page.tine.imerig", APP = "page.tine.beta", GRAPH = "/sdcard/Documents/tine-ime-rig";
/** How long the app gets to save after the exit (its save delay is well under a second). */
const SETTLE_MS = 3000 * slow;

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const adbRaw = (args, input) => execFileSync("adb", [...(opt.serial ? ["-s", opt.serial] : []), ...args],
  { input, maxBuffer: 1 << 28, timeout: 120_000 * slow, stdio: ["pipe", "pipe", "pipe"] });
const adb = (...args) => adbRaw(args).toString().replace(/\r/g, "");
/** One shell command line; each argument is quoted for the device's shell. */
const quote = word => `'${String(word).replace(/'/g, "'\\''")}'`;
const sh = (...words) => adb("shell", words.map(quote).join(" "));
const tryRun = run => { try { return run(); } catch (error) { return `(failed: ${String(error.stderr ?? error.message).trim()})`; } };
async function until(what, ms, check) {
  const end = Date.now() + ms * slow;
  let last;
  while (Date.now() < end) {
    try { const value = await check(); if (value) return value; } catch (error) { if (error.fatal) throw error; last = error; }
    await sleep(250);
  }
  throw new Error(`timed out: ${what}${last ? ` (${last.message})` : ""}`);
}

// --- the page, through the WebView's debugging socket. One short connection per question: nothing stays attached while keys are played.
const PORT = 9333;
async function page(expression) {
  const pid = sh("pidof", opt["self-test"] ? RIG : APP).trim().split(" ")[0];
  adb("forward", `tcp:${PORT}`, `localabstract:webview_devtools_remote_${pid}`);
  const targets = await (await fetch(`http://127.0.0.1:${PORT}/json/list`, { signal: AbortSignal.timeout(10_000 * slow) })).json();
  const target = targets.find(t => t.type === "page" && !/capture\.html/.test(t.url));
  if (!target) throw new Error("no page target");
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  try {
    return await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("page did not answer")), 15_000 * slow);
      socket.onerror = () => reject(new Error("debugging socket failed"));
      socket.onopen = () => socket.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression, returnByValue: true, awaitPromise: true } }));
      socket.onmessage = ({ data }) => {
        const { result, error } = JSON.parse(data);
        clearTimeout(timer);
        if (error || result.exceptionDetails) reject(new Error(error?.message ?? result.exceptionDetails.exception?.description ?? "page error"));
        else resolve(result.result.value);
      };
    });
  } finally { socket.close(); }
}

let origin, first = 0;
/** The page's blocks from the rig's first one on; what the app draws above them does not count. */
const screenBlocks = async () => { const all = await page(SCREEN), at = all.indexOf(BEFORE); if (at >= 0) first = at; return all.slice(first); };
/** Taps a point given in CSS pixels of the page, and checks that the page saw it there: a tap that misses must not read as lost text. */
async function tap(point) {
  const ratio = await page("devicePixelRatio");
  const taps = `(window.__rig ?? []).filter(line => line.includes("| pointerdown |"))`, before = await page(`${taps}.length`);
  sh("input", "tap", Math.round(origin.x + point.x * ratio), Math.round(origin.y + point.y * ratio));
  if (opt["self-test"]) return;
  const seen = await until("the page saw the tap", 5_000, () => page(`${taps}[${before}]`));
  const [x, y] = seen.split(" | ").at(-1).split(",").map(Number);
  if (Math.hypot(x - point.x, y - point.y) > 4) throw new Error(`the tap for ${Math.round(point.x)},${Math.round(point.y)} landed at ${x},${y}`);
}
function findWebView() {
  const bounds = viewBounds(sh("dumpsys", "activity", "top"), opt["self-test"] ? "WebView" : "RustWebView");
  if (!bounds) throw new Error("no WebView in the view tree");
  return bounds;
}
const keyboardLog = () => adb("logcat", "-d", "-v", "time", "-s", "TineImeRig:I");
let played = 0;
async function play(steps) {
  const id = `p${process.pid}-${++played}`;
  sh("am", "broadcast", "-a", `${RIG}.PLAY`, "-p", RIG, "--es", "id", id, "--es", "steps", Buffer.from(JSON.stringify(steps)).toString("base64"));
  const spent = steps.reduce((n, s) => n + (s.op === "delay" ? s.ms : 20), 0);
  await until(`keyboard finished ${id}`, 15_000 + spent, () => {
    const log = keyboardLog(), error = new RegExp(`RIG error ${id} .*`).exec(log);
    if (error) throw Object.assign(new Error(error[0]), { fatal: true });
    return log.includes(`RIG done ${id}`);
  });
}
/** The last field the keyboard was given: where its caret is. */
const lastInput = () => [...keyboardLog().matchAll(/startInput package=(\S+) restarting=\S+ textField=(\w+) selection=(-?\d+)-(-?\d+)/g)].at(-1);

async function prepare() {
  await until("the device booted", 600_000, () => sh("getprop", "sys.boot_completed").trim() === "1");
  adb("install", "-r", "-g", path.resolve(opt.keyboard));
  if (!opt["self-test"]) {
    adb("install", "-r", "-g", path.resolve(opt.apk));
    sh("appops", "set", APP, "MANAGE_EXTERNAL_STORAGE", "allow");
  }
  sh("settings", "put", "secure", "show_ime_with_hard_keyboard", "1");
  for (const scale of ["window_animation_scale", "transition_animation_scale", "animator_duration_scale"]) sh("settings", "put", "global", scale, "0");
  await until("the keyboard is the current one", 60_000, () => {
    sh("ime", "enable", `${RIG}/.RigKeyboard`);
    sh("ime", "set", `${RIG}/.RigKeyboard`);
    return sh("settings", "get", "secure", "default_input_method").includes(RIG);
  });
  const webview = /Current WebView package[^\n]*/.exec(sh("dumpsys", "webviewupdate"))?.[0] ?? "unknown WebView";
  const device = `${webview}\nAndroid ${sh("getprop", "ro.build.version.release").trim()} (API ${sh("getprop", "ro.build.version.sdk").trim()}), ${sh("getprop", "ro.build.fingerprint").trim()}\nEditor: ${opt.editor}\n`;
  fs.writeFileSync(path.join(out, "device.txt"), device);
  console.log(device);
  return device;
}

async function openGraph(sequence) {
  sh("am", "force-stop", APP);
  const day = sh("date", "+%Y_%m_%d").trim(), file = `${GRAPH}/journals/${day}.md`;
  sh("rm", "-rf", GRAPH);
  sh("mkdir", "-p", `${GRAPH}/journals`, `${GRAPH}/pages`, `${GRAPH}/logseq`);
  const write = (to, text) => adbRaw(["shell", `cat > ${quote(to)}`], text);
  write(file, pageFor(sequence.start));
  write(`${GRAPH}/logseq/config.edn`, "{:preferred-format :markdown}\n");
  const graph = GRAPH.replace("/sdcard", "/storage/emulated/0");
  // The app's own settings file: a fresh install opens the welcome screen otherwise.
  adbRaw(["shell", `run-as ${APP} sh -c 'cat > tine-settings.json'`], JSON.stringify({ last_graph_path: graph, known_graphs: [{ name: "tine-ime-rig", path: graph }], experimental_cm6_editor: opt.editor === "cm6" }));
  sh("am", "start", "-W", "-n", `${APP}/page.tine.app.MainActivity`);
  await until("the page shows its blocks", 60_000, async () => (await screenBlocks()).includes(AFTER));
  await page(RECORD);
  origin = findWebView();
  return file;
}

async function leave(exit) {
  if (exit === "tapBlock") await tap(await page(RECT(first + 2)));
  else if (exit === "tapBlank") {
    const point = await page(BLANK);
    if (!point) throw new Error("no blank space on the page");
    await tap(point);
  } else if (exit === "enterKey") await play([{ op: "sendKeyEvent", key: "KEYCODE_ENTER" }]);
  else if (exit === "enterCommit") // Finished first, as keyboards do: committing over an open composition replaces it, by Android's definition.
    await play([{ op: "finishComposingText" }, { op: "commitText", text: "\n" }]);
  else if (exit === "back") sh("input", "keyevent", "KEYCODE_BACK");
  else if (exit === "background") sh("input", "keyevent", "KEYCODE_HOME");
  else if (exit === "forceStop") { await sleep(2000); sh("am", "force-stop", APP); }
  else throw new Error(`unknown exit ${exit}`);
}

async function runCase(sequence, exit) {
  const name = `${sequence.name}--${exit}`, dir = path.join(out, name);
  fs.mkdirSync(dir, { recursive: true });
  const result = { sequence: sequence.name, exit, verdict: "RIG-ERROR", expected: expectedBlocks(sequence, exit), note: "" };
  const screenshot = label => { try { fs.writeFileSync(path.join(dir, `${label}.png`), adbRaw(["exec-out", "screencap", "-p"])); } catch { /* evidence only */ } };
  try {
    adb("logcat", "-c");
    const file = await openGraph(sequence);
    await tap(await page(RECT(first + 1)));
    await until("the block is being edited", 20_000, async () =>
      await page(`!!document.activeElement?.closest?.(".cm-content, textarea")`) && lastInput()?.[1] === APP && lastInput()[2] === "true");
    await sleep(700 * slow); // the keyboard resizes the page and the caret settles
    const caret = await page(CARET);
    // The file may not keep a space that ends a block; a person would type it.
    const missing = sequence.start.slice(caret);
    if (missing && !missing.trim()) await play([{ op: "commitText", text: missing }]);
    else if (caret !== sequence.start.length) throw new Error(`the caret is at ${caret}, not at the block's end`);
    result.editContext = await page(`!!document.activeElement.editContext`);
    await play(sequence.steps);
    await sleep(150);
    const typed = (await screenBlocks().catch(() => null));
    if (typed && typed[1] !== undefined && typed[1].trimEnd() !== (sequence.expect ?? applySteps(sequence.start, sequence.steps).text).trimEnd())
      result.note = `before leaving, the block showed "${typed[1]}"`;
    screenshot("1-typed");
    const keepEvents = async () => { const events = await page("window.__rig.join('\\n')").catch(() => null); if (events) fs.writeFileSync(path.join(dir, "events.txt"), events + "\n"); };
    if (exit === "forceStop") await keepEvents();
    await leave(exit);
    if (sequence.late.length && exit !== "forceStop") {
      await sleep(300 * slow);
      await play(sequence.late).catch(error => { result.note += ` late steps: ${error.message}`; });
    }
    await sleep(SETTLE_MS);
    screenshot("2-left");
    const markdown = adb("exec-out", `cat ${quote(file)}`); // before the app is looked at again
    fs.writeFileSync(path.join(dir, "file.md"), markdown);
    if (exit !== "forceStop") {
      if (exit === "background") { // Android may freeze an app in the background, and its page with it
        sh("am", "start", "-W", "-n", `${APP}/page.tine.app.MainActivity`);
        await sleep(1000 * slow);
      }
      result.screen = await screenBlocks().catch(() => undefined);
      await keepEvents();
    }
    result.file = parseBlocks(markdown).map(block => block.text);
    result.verdict = (sequence.late.length && sequence.expect === undefined ? "OBSERVED-" : "") + verdict(result.expected, result.file, result.screen);
  } catch (error) {
    result.note += ` ${error.message}`;
    screenshot("error");
  }
  fs.writeFileSync(path.join(dir, "keyboard.txt"), tryRun(keyboardLog));
  fs.writeFileSync(path.join(dir, "logcat.txt"), tryRun(() => adb("logcat", "-d", "-v", "threadtime")));
  fs.writeFileSync(path.join(dir, "result.json"), JSON.stringify(result, null, 2) + "\n");
  return result;
}

/** The keyboard against a bare WebView page: shows that the keyboard and the text model agree without Tine. */
async function selfTest(sequences) {
  const results = [];
  for (const sequence of sequences) for (const field of ["a", "b"]) {
    const result = { sequence: sequence.name, exit: field === "a" ? "textarea" : "contenteditable", verdict: "RIG-ERROR", note: "", expected: ["", applySteps(sequence.start, sequence.steps)?.text, ""] };
    try {
      sh("am", "force-stop", RIG);
      adb("logcat", "-c");
      // force-stop disables the keyboard with its package.
      await until("the keyboard is current", 30_000, () => { sh("ime", "enable", `${RIG}/.RigKeyboard`); sh("ime", "set", `${RIG}/.RigKeyboard`); return true; });
      sh("am", "start", "-W", "-n", `${RIG}/.SelfTest`);
      await until("the page is open", 60_000, () => page(`!!document.getElementById("b")`));
      await page(`(() => { a.value = b.textContent = ${JSON.stringify(sequence.start)}; return 1; })()`);
      origin = findWebView();
      await tap(await page(`(() => { const r = ${field}.getBoundingClientRect(); return { x: r.right - 10, y: r.top + 14 }; })()`));
      await until("the field has the keyboard", 20_000, () => lastInput()?.[1] === RIG && lastInput()[2] === "true");
      await sleep(500 * slow);
      await play(sequence.steps);
      await sleep(200 * slow);
      const text = (await page(field === "a" ? "a.value" : "b.innerText")).replace(/\u00a0/g, " ");
      result.screen = [text];
      result.verdict = text.trimEnd() === result.expected[1].trimEnd() ? "OK" : "WRONG";
    } catch (error) { result.note = error.message; }
    if (result.verdict !== "OK") fs.writeFileSync(path.join(out, `selftest-${sequence.name}-${field}.txt`), tryRun(keyboardLog));
    console.log(`${result.verdict}  ${sequence.name}  ${result.exit}  ${result.note}`);
    results.push(result);
  }
  return results;
}

if (!opt.keyboard || (!opt.apk && !opt["self-test"])) throw new Error("--keyboard and --apk are required (or --self-test)");
if (!["cm6", "classic"].includes(opt.editor)) throw new Error("--editor is cm6 or classic");
const exits = opt.exits.split(",");
for (const exit of exits) if (!EXITS.includes(exit)) throw new Error(`unknown exit ${exit}; one of ${EXITS}`);
const wanted = opt.only?.split(",");
const all = (opt.sequences ?? [path.join(here, "sequences.json")]).flatMap(loadSequences);
all.forEach((s, i) => { if (all.findIndex(o => o.name === s.name) < i) s.name += `-${i + 1}`; }); // two files may use one name
const sequences = all.filter(s => !wanted || wanted.includes(s.name));
if (!sequences.length) throw new Error(`no sequence matches ${opt.only}`);
if (!opt["self-test"]) for (const s of sequences) for (const e of exits) expectedBlocks(s, e); // refuse a bad file before booting
fs.mkdirSync(out, { recursive: true });
const device = await prepare();
const results = [];
const save = () => {
  fs.writeFileSync(path.join(out, "results.json"), JSON.stringify(results, null, 2) + "\n");
  fs.writeFileSync(path.join(out, "results.md"), `# Keyboard rig\n\n${device}\n${resultTable(results)}`);
};
if (opt["self-test"]) results.push(...await selfTest(sequences));
else for (const sequence of sequences) for (const exit of exits) {
  const result = await runCase(sequence, exit);
  results.push(result);
  console.log(`${result.verdict}  ${sequence.name}  ${exit}  ${result.note}`);
  save(); // a run that is cut off still leaves its table
}
save();
console.log(`\n${resultTable(results)}`);
// 0: everything saved; 1: the app lost or changed text; 2: the rig itself failed somewhere, so the run proves less than it should.
process.exitCode = results.some(r => r.verdict === "RIG-ERROR") ? 2 : results.some(r => !/OK$|^OBSERVED/.test(r.verdict)) ? 1 : 0;
