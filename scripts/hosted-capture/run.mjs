// Hosted check of Quick Capture on Windows and macOS. Everything a person does is
// done with OS input; the app runs on a synthetic graph and its own empty app
// data. Usage: node run.mjs <app> <helper> <out> <scenario,...>
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [appArg, helper, outArg, which] = process.argv.slice(2);
const WIN = process.platform === "win32";
const ID = "page.tine.TineBeta";
const out = path.resolve(outArg);
fs.mkdirSync(out, { recursive: true });
const results = {};
const logFile = path.join(out, "steps.log");
const log = (...parts) => {
  const line = `${new Date().toISOString().slice(11, 23)} ${parts.map(p => (typeof p === "string" ? p : JSON.stringify(p))).join(" ")}`;
  console.log(line);
  fs.appendFileSync(logFile, `${line}\n`);
};
const help = (args, timeout = 30_000, env = process.env) =>
  execFileSync(helper, args.map(String), { encoding: "utf8", timeout, env }).split(/\r?\n/).filter(Boolean).map(l => JSON.parse(l));
// The app can outlive the helper that starts it and would keep a pipe open, so
// this one answer goes through a file.
function helpToFile(args, timeout, env) {
  const file = path.join(out, "answer.json");
  const fd = fs.openSync(file, "w");
  try { execFileSync(helper, args.map(String), { timeout, env, stdio: ["ignore", fd, "ignore"] }); } finally { fs.closeSync(fd); }
  return JSON.parse(fs.readFileSync(file, "utf8"));
}
const stem = (() => { const d = new Date(); return `${d.getFullYear()}_${String(d.getMonth() + 1).padStart(2, "0")}_${String(d.getDate()).padStart(2, "0")}`; })();
const alivePid = pid => { try { process.kill(pid, 0); return true; } catch { return false; } };
async function until(what, fn, ms) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await sleep(150);
  }
}
function shot(name) {
  const file = path.join(out, `${name}.png`);
  try {
    if (WIN) execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $r=[System.Windows.Forms.SystemInformation]::VirtualScreen; $b=New-Object System.Drawing.Bitmap($r.Width,$r.Height); [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($r.Left,$r.Top,0,0,$r.Size); $b.Save('${file}')`], { timeout: 30_000 });
    else execFileSync("screencapture", ["-x", file], { timeout: 30_000 });
  } catch (e) { log("screenshot failed", String(e.message).slice(0, 200)); }
}

/** One fresh device: its own graph, app data and (Windows) portable folder. */
class Device {
  constructor(name, { cdp = 0 } = {}) {
    this.name = name;
    this.dir = path.join(out, "devices", name);
    this.graph = path.join(this.dir, "graph");
    for (const d of ["pages", "journals", "logseq"]) fs.mkdirSync(path.join(this.graph, d), { recursive: true });
    this.journal = path.join(this.graph, "journals", `${stem}.md`);
    fs.writeFileSync(this.journal, "- seed\n");
    fs.writeFileSync(path.join(this.graph, "logseq", "config.edn"), "{:preferred-workflow :todo :tine/guide-announced? true}\n");
    this.env = { ...process.env, TINE_GRAPH: this.graph, TINE_DEBUG: "1" };
    this.cdp = cdp;
    if (WIN) {
      const folder = path.join(this.dir, "portable");
      fs.mkdirSync(path.join(folder, "tine-data"), { recursive: true });
      this.exe = path.join(folder, "tine.exe");
      fs.copyFileSync(appArg, this.exe);
      this.settings = path.join(folder, "tine-data", ID, "roaming", "tine-settings.json");
      if (cdp) this.env.TAURI_WEBVIEW_AUTOMATION = this.env.TAURI_AUTOMATION = "true";
      if (cdp) this.env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = `--remote-debugging-port=${cdp}`;
    } else {
      this.exe = path.resolve(appArg);
      this.env.HOME = path.join(this.dir, "home");
      this.settings = path.join(this.env.HOME, "Library/Application Support", ID, "tine-settings.json");
      fs.mkdirSync(path.dirname(this.settings), { recursive: true });
    }
    this.runs = 0;
  }
  logEnv() { return { ...this.env, TINE_DEBUG_LOG: path.join(this.dir, `debug-${++this.runs}.log`) }; }
  windows() { return this.pid ? help(["windows", this.pid]) : []; }
  captures() { return this.windows().filter(w => (WIN ? w.title === "Quick Capture" : w.width === 600)); }
  main() { return this.windows().find(w => w.visible && w.width > 700 && (WIN ? w.title.startsWith("Tine") : true)); }
  async launch(settle = 6000) {
    const child = spawn(this.exe, [], { env: this.logEnv(), stdio: "ignore" });
    this.pid = child.pid;
    await until("the main window", () => this.main(), 90_000);
    await sleep(settle);
    if (!alivePid(this.pid)) throw new Error("the app exited after launch");
  }
  async quit() {
    if (!this.pid) { if (WIN) try { execFileSync("taskkill", ["/IM", "tine.exe", "/T", "/F"], { stdio: "ignore" }); } catch {} return; }
    const pid = this.pid;
    if (WIN) help(["quit", this.main()?.id ?? 0]); else process.kill(pid, "SIGTERM");
    try { await until("the app to quit", () => !alivePid(pid), 20_000); } catch (e) { log(this.name, e.message, "- killed"); this.kill(); }
    this.pid = 0;
    await sleep(1500);
  }
  kill() {
    if (!this.pid) return;
    try { WIN ? execFileSync("taskkill", ["/PID", String(this.pid), "/T", "/F"], { stdio: "ignore" }) : process.kill(this.pid, "SIGKILL"); } catch {}
    this.pid = 0;
  }
  file(text) { const f = path.join(this.dir, "text.txt"); fs.writeFileSync(f, text); return f; }
  /** `tine --capture`, then `text` the moment Quick Capture is in front. */
  capture(text, { delay = 0, timeout = 30_000, gap = 15 } = {}) {
    const env = this.pid ? { ...this.env, TINE_DEBUG: "0" } : this.logEnv();
    const r = helpToFile(["capture", this.exe, this.pid || 0, timeout, delay, gap, this.file(text)], timeout + 60_000, env);
    if (!this.pid) this.pid = r.pid;
    log(this.name, "capture", r);
    if (!r.ok) { shot(`${this.name}-no-capture`); throw new Error(`Quick Capture did not come to the front: ${JSON.stringify({ r, windows: this.windows(), front: help(["front"]) })}`); }
    return r;
  }
  chord(name) { help(["chord", name]); }
  shown() { return this.captures().some(w => w.visible); }
  async hidden(ms = 8000) { await until("Quick Capture to hide", () => !this.shown(), ms); }
  /** Submit, then compare the whole journal file with what was typed so far. */
  async file_(lines) {
    await sleep(500);
    if (this.cdp) log(this.name, "page before submit", await this.page().catch(e => String(e)));
    shot(`${this.name}-${lines.length}-typed`);
    this.chord("submit");
    const want = `- seed\n${lines.map(l => `- ${l}\n`).join("")}`;
    let got = "";
    try { await until("the text in the journal", () => { got = fs.readFileSync(this.journal, "utf8"); return got === want || got === want.trimEnd(); }, 15_000); }
    catch { shot(`${this.name}-${lines.length}-notfiled`); throw new Error(`filed text differs: want ${JSON.stringify(want)} got ${JSON.stringify(got)}; other app got ${JSON.stringify(other.text())}; front ${JSON.stringify(help(["front"]))}; capture shown ${this.shown()}`); }
    await this.hidden();
    return JSON.stringify(got);
  }
  async targets() { return (await (await fetch(`http://127.0.0.1:${this.cdp}/json/list`)).json()).filter(t => t.type === "page" || t.type === "webview"); }
  async eval(match, expression) {
    const t = (await this.targets()).find(x => match(x.url));
    if (!t) throw new Error("no such page");
    const ws = new WebSocket(t.webSocketDebuggerUrl);
    try {
      return await Promise.race([new Promise((resolve, reject) => {
        ws.onerror = () => reject(new Error("devtools socket"));
        ws.onopen = () => ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
        ws.onmessage = m => { const d = JSON.parse(m.data); if (d.id === 1) resolve(d.result.exceptionDetails ? { threw: d.result.exceptionDetails.exception?.description ?? d.result.exceptionDetails.text } : d.result.result.value); };
      }), sleep(5000).then(() => { throw new Error("the page did not answer in 5 s"); })]);
    } finally { ws.close(); }
  }
  page() {
    return this.eval(u => u.includes("capture.html"), `(() => { const e = document.activeElement, s = getSelection();
      return { hasFocus: document.hasFocus(), visibility: document.visibilityState, active: e?.className ?? "", text: document.querySelector(".capture-shell .page-blocks")?.innerText ?? null, caret: s?.focusOffset, status: document.querySelector(".capture-status")?.innerText ?? "" }; })()`);
  }
  keep() { try { return JSON.parse(fs.readFileSync(this.settings, "utf8")).keep_capture_ready ?? null; } catch { return "unreadable"; } }
}

/** The app the user is in when they ask for Quick Capture. */
const other = {
  file: path.join(out, "other.txt"),
  async start() {
    this.child = spawn(helper, ["other", this.file], { stdio: "ignore" });
    await until("the other app", () => fs.existsSync(this.file) && help(["windows", this.child.pid]).find(w => w.visible && w.title !== "" || (!WIN && w.visible)), 20_000);
    await sleep(500);
  },
  async front() {
    const w = help(["windows", this.child.pid]).filter(x => x.visible).sort((p, q) => q.width * q.height - p.width * p.height)[0];
    const [f] = WIN ? help(["activate", w.id]) : help(["click", w.x + w.width / 2, w.y + w.height / 2]);
    if (f.pid !== this.child.pid) throw new Error(`rig: the other app is not in front: ${JSON.stringify(f)}`);
    await sleep(300);
  },
  text() { try { return fs.readFileSync(this.file, "utf8"); } catch { return null; } },
};

async function step(id, device, fn) {
  log("----", id);
  try { const detail = await fn(device); results[id] = { ok: true, detail }; log("PASS", id, detail); }
  catch (e) { results[id] = { ok: false, detail: String(e.message ?? e) }; log("FAIL", id, String(e.message ?? e)); shot(`fail-${id}`); }
}

const PLAIN = "first words typed at once 0123456789 the quick brown fox";
const UNICODE = "Příliš žluťoučký kůň — 漢字 ελληνικά façade";
const HIDDEN_MS = Number(process.env.HIDDEN_MS || 15 * 60_000);
const scenarios = {
  async first(n) {
    const d = new Device(`first-${n}`);
    try {
      await step(`first-use-${n}`, d, async () => {
        await d.launch();
        const before = d.captures().length;
        await other.front();
        const typedBefore = other.text();
        const r = d.capture(PLAIN);
        const filed = await d.file_([PLAIN]);
        return { captureWindowsBeforeUse: before, shownMs: r.visibleMs, frontMs: r.frontMs, mainWorstReplyMs: r.mainWorstReplyMs, mainHung: r.mainHung, filed, strayKeys: other.text().length - typedBefore.length, keep: d.keep() };
      });
      if (d.pid) await step(`second-use-${n}`, d, async () => {
        await other.front();
        const r = d.capture(UNICODE);
        const filed = await d.file_([PLAIN, UNICODE]);
        return { shownMs: r.visibleMs, frontMs: r.frontMs, filed };
      });
    } finally { await d.quit(); }
  },
  async cold(n) {
    const d = new Device(`cold-${n}`);
    try {
      await step(`cold-${n}`, d, async () => {
        await other.front();
        const r = d.capture(PLAIN, { timeout: 60_000 });
        const filed = await d.file_([PLAIN]);
        return { shownMs: r.visibleMs, frontMs: r.frontMs, filed };
      });
      if (!results[`cold-${n}`].ok && d.pid) {
        log(d.name, "4 s later", d.windows(), help(["front"]));
        // Is the app stuck, or did only this show go wrong?
        await step(`cold-${n}-again`, d, async () => { await other.front(); const r = d.capture(""); return { shownMs: r.visibleMs, frontMs: r.frontMs }; });
      }
    } finally { await d.quit(); }
  },
  draft: n => scenarios.keptDraft(n, "close"),
  leave: n => scenarios.keptDraft(`leave-${n}`, "leave"),
  async keptDraft(n, how) {
    const d = new Device(`draft-${n}`, { cdp: WIN ? 9333 : 0 });
    try {
      await step(`draft-${n}`, d, async () => {
        await d.launch();
        await other.front();
        d.capture("a draft kept");
        await sleep(400);
        let hiddenBy = "leaving for the other app";
        if (how === "close") {
          await step(`close-chord-${n}`, d, async () => { d.chord("close"); await d.hidden(4000); return "hidden"; });
          if (results[`close-chord-${n}`].ok) hiddenBy = "the close chord";
          else if (!WIN) {
            shot(`${d.name}-after-chord`);
            await step(`close-menu-${n}`, d, async () => { const item = help(["closeitem", d.pid]); log("the menu item with Cmd+W", item); await d.hidden(4000); return item; });
            if (results[`close-menu-${n}`].ok) hiddenBy = "the menu item";
          }
        }
        await sleep(500);
        await other.front();
        await d.hidden();
        await sleep(1500);
        if (!alivePid(d.pid)) throw new Error("the app ended with the close");
        if (d.captures().length !== 1) throw new Error(`capture windows after close: ${JSON.stringify(d.windows())}`);
        await other.front();
        const r = d.capture(" and typed on");
        const page = d.cdp ? await d.page().catch(e => String(e)) : help(["focus"])[0];
        const filed = await d.file_(["a draft kept and typed on"]);
        return { hiddenBy, reopenShownMs: r.visibleMs, page, filed };
      });
    } finally { await d.quit(); }
  },
  /** macOS: the menu's Close Window alone, then with About and with a graph window in front. */
  async menu(n) {
    if (WIN) return;
    const d = new Device(`menu-${n}`);
    const mainFront = async () => { const w = d.main(); help(["click", w.x + w.width / 2, w.y + 8]); await sleep(500); };
    const others = () => d.windows().filter(w => w.visible && w.layer === 0 && w.width !== 600 && w.id !== d.main()?.id && w.height > 60);
    try {
      await d.launch();
      await step(`menu-capture-${n}`, d, async () => {
        await other.front();
        d.capture("a draft kept");
        await sleep(400);
        const item = help(["closeitem", d.pid])[0];
        await d.hidden(4000);
        if (!alivePid(d.pid)) throw new Error("the app ended with the close");
        await other.front();
        d.capture(" and typed on");
        return { item, filed: await d.file_(["a draft kept and typed on"]) };
      });
      await step(`menu-about-${n}`, d, async () => {
        await mainFront();
        const pressed = help(["pressitem", d.pid, "About"])[0];
        await until("the About panel", () => others().length === 1, 8000);
        shot(`${d.name}-about`);
        const front = help(["front"])[0];
        d.chord("close");
        await until("the About panel to close", () => others().length === 0, 5000);
        if (!d.main()) throw new Error("the graph window went too");
        return { pressed, front };
      });
      await step(`menu-graph-${n}`, d, async () => {
        await mainFront();
        const front = help(["front"])[0], item = help(["closeitem", d.pid])[0];
        await sleep(3000);
        return { front, item, alive: alivePid(d.pid), mainVisible: alivePid(d.pid) && !!d.main() };
      });
    } finally { if (d.pid && !alivePid(d.pid)) d.pid = 0; await d.quit(); }
  },
  /** Asked for as soon as the main window shows, and twice in a row. */
  async early(n) {
    const d = new Device(`early-${n}`);
    try {
      await step(`early-${n}`, d, async () => {
        await d.launch(0);
        const r = d.capture(PLAIN);
        return { shownMs: r.visibleMs, frontMs: r.frontMs, filed: await d.file_([PLAIN]) };
      });
    } finally { await d.quit(); }
  },
  async twice(n) {
    const d = new Device(`twice-${n}`);
    try {
      await step(`twice-${n}`, d, async () => {
        await d.launch();
        await other.front();
        spawn(d.exe, ["--capture"], { env: { ...d.env, TINE_DEBUG: "0" }, stdio: "ignore" });
        await sleep(100);
        const r = d.capture(PLAIN);
        const windows = d.captures().length;
        if (windows !== 1) throw new Error(`${windows} capture windows`);
        return { shownMs: r.visibleMs, frontMs: r.frontMs, windows, filed: await d.file_([PLAIN]) };
      });
    } finally { await d.quit(); }
  },
  async counts() {
    const d = new Device("counts", { cdp: WIN ? 9334 : 0 });
    const count = async () => ({ windows: 1 + d.captures().length, ...(d.cdp ? { webviews: await d.targets().then(t => t.length, String) } : { webContentProcesses: Number(execFileSync("bash", ["-c", "pgrep -f com.apple.WebKit.WebContent | wc -l"], { encoding: "utf8" })) }), keep: d.keep() });
    const seen = [];
    try {
      await step("counts", d, async () => {
        await d.launch(); seen.push({ at: "fresh", ...await count() });
        await other.front(); d.capture(""); await sleep(1500); d.chord("escape"); await d.hidden();
        seen.push({ at: "after use", ...await count() });
        await d.quit(); await d.launch(); seen.push({ at: "restart", ...await count() });
        let how = "settings file";
        if (d.cdp) {
          const r = await d.eval(u => !u.includes("capture.html"), `window.__TAURI_INTERNALS__.invoke("set_app_string", { key: "keep_capture_ready", value: "off" }).then(() => "ok", e => "refused " + e)`).catch(String);
          log("switch off by command:", r);
          if (r === "ok") how = "the command the switch sends";
        }
        await d.quit();
        if (d.keep() !== "off") { const j = JSON.parse(fs.readFileSync(d.settings, "utf8")); j.keep_capture_ready = "off"; fs.writeFileSync(d.settings, JSON.stringify(j)); }
        await d.launch(); seen.push({ at: "off, restart", ...await count() });
        await other.front(); const r = d.capture("used while off"); await d.file_(["used while off"]);
        await d.quit(); await d.launch(); seen.push({ at: "off, used, restart", ...await count() });
        const got = seen.filter(s => s.at !== "after use").map(s => s.windows).join(",");
        if (got !== "1,2,1,1") throw new Error(`windows before use ${got}: ${JSON.stringify(seen)}`);
        return { how, usedWhileOffShownMs: r.visibleMs, seen };
      });
    } finally { log("counts", seen); await d.quit(); }
  },
  async hidden() {
    const d = new Device("hidden");
    try {
      await step("hidden", d, async () => {
        await d.launch();
        await other.front();
        d.capture("before the wait");
        await d.file_(["before the wait"]);
        await other.front();
        log(`hidden for ${HIDDEN_MS} ms`);
        await sleep(HIDDEN_MS);
        if (!alivePid(d.pid)) throw new Error("the app ended while hidden");
        await other.front();
        const r = d.capture(PLAIN);
        const filed = await d.file_(["before the wait", PLAIN]);
        return { hiddenMs: HIDDEN_MS, shownMs: r.visibleMs, frontMs: r.frontMs, filed };
      });
    } finally { await d.quit(); }
  },
};

if (!WIN) log("permissions", help(["trust"]));
await other.start();
for (const item of which.split(",")) {
  const [name, times] = item.split("*");
  for (let i = 1; i <= Number(times || 1); i++) {
    try { await scenarios[name](i); } catch (e) { results[`${name}-${i}-rig`] = { ok: false, detail: String(e.stack ?? e) }; log("RIG", name, String(e.stack ?? e)); }
  }
}
other.child.kill();
fs.writeFileSync(path.join(out, "result.json"), JSON.stringify(results, null, 2));
// Only text evidence is uploaded from the devices.
for (const d of fs.readdirSync(path.join(out, "devices"))) for (const big of ["portable", "home"]) try { fs.rmSync(path.join(out, "devices", d, big), { recursive: true, force: true, maxRetries: 5, retryDelay: 1000 }); } catch (e) { log("cleanup", e.code); }
const table = Object.entries(results).map(([k, v]) => `| ${k} | ${v.ok ? "pass" : "FAIL"} | \`${JSON.stringify(v.detail).slice(0, 700).replaceAll("|", "\\|").replaceAll("`", "'")}\` |`).join("\n");
if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `| step | result | detail |\n|---|---|---|\n${table}\n`);
process.exitCode = Object.values(results).every(r => r.ok) ? 0 : 1;
process.exit();
