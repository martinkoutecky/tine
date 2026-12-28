// Probe, not a test: the real app of develop, one set of unsaved texts of graph A, and
// what Tine says and offers when A's folder is gone, renamed, replaced or copied.
// Run from <tree>/scripts (it imports the repo's e2e helpers):
//   TINE_APP=<binary> PROBE_OUT=<file.json> xvfb-run -a node scripts/lost-graph.mjs [scenario...]
import fs from "node:fs";
import path from "node:path";
import net from "node:net";
import { spawn, execFileSync } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { remote } from "webdriverio";
import { APP_ID } from "./lib/app-identity.mjs";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { openPageByLink, openPageByName } from "./lib/e2e-navigation.mjs";
import { editorSelector } from "./lib/e2e-block-editor.mjs";
import { installAccountHome } from "./lib/e2e-account-home.mjs";
import { tauriCapabilities, webdriverServerArgs } from "./e2e-capabilities.mjs";

const run = fs.mkdtempSync("/tmp/lgr-");
const disk = fs.mkdtempSync("/dev/shm/lgr-");
const at = (name) => path.join(run, "g", name);
const A = at("notes"), B = at("work"), C = at("third"), X = at("other"), Y = at("noid"), Z = at("zeta");
const make = (root, files) => {
  for (const dir of ["pages", "journals", "logseq"]) fs.mkdirSync(path.join(root, dir), { recursive: true });
  fs.writeFileSync(path.join(root, "logseq/config.edn"), "{:tine/guide-announced? true}\n");
  for (const [name, text] of Object.entries(files)) fs.writeFileSync(path.join(root, name), text);
};
make(A, { "pages/Notes.md": "- base\n- go to [[Fresh]]\n" });
make(B, { "pages/Notes.md": "- work notes\n", "pages/Home.md": "- home\n" });
make(C, { "pages/Home.md": "- home\n" });
make(X, { "pages/Notes.md": "- other notes\n", "pages/Home.md": "- home\n", "logseq/tine-graph-id": "11111111-2222-4333-8444-555555555555\n" });
make(Y, { "pages/Notes.md": "- notes without id\n", "pages/Home.md": "- home\n" });
for (const dir of ["config", "cache"]) fs.mkdirSync(path.join(run, dir));
const data = path.join(run, "data", APP_ID), snap = path.join(run, "snap");
fs.mkdirSync(data, { recursive: true });
fs.writeFileSync(path.join(data, "tine-settings.json"), JSON.stringify({ known_graphs: [A, B, C].map(p => ({ name: path.basename(p), path: p })), last_graph_path: A }));
installAccountHome(run);
const app = path.join(run, "tine");
fs.copyFileSync(process.env.TINE_APP, app); fs.chmodSync(app, 0o700);
const base = { ...process.env, TINE_LGR: run, XDG_DATA_HOME: path.join(run, "data"), XDG_CONFIG_HOME: path.join(run, "config"), XDG_CACHE_HOME: path.join(run, "cache"),
  WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_COMPOSITING_MODE: "1", LIBGL_ALWAYS_SOFTWARE: "1", GDK_BACKEND: "x11" };
const log = fs.openSync(path.join(run, "driver.log"), "w");
const port0 = () => new Promise((ok, no) => { const s = net.createServer(); s.on("error", no); s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => ok(port)); }); });
let driver, browser;
const pids = () => fs.readdirSync("/proc").filter(p => /^\d+$/.test(p)).filter(p => {
  try { return fs.readFileSync(`/proc/${p}/environ`, "utf8").split("\0").includes(`TINE_LGR=${run}`) && fs.readlinkSync(`/proc/${p}/exe`) === app; } catch { return false; }
}).map(Number);
async function kill() {
  for (const p of pids()) { try { process.kill(p, "SIGKILL"); } catch {} }
  for (let n = 0; n < 100 && pids().length; n++) await sleep(100);
  try { await browser?.deleteSession(); } catch {}
  if (driver) { try { process.kill(-driver.pid, "SIGKILL"); } catch {} }
  browser = driver = undefined;
}
async function launch(graph) {
  const env = { ...base }; delete env.TINE_GRAPH; if (graph) env.TINE_GRAPH = graph;
  const port = await port0(); let native = await port0(); while (native === port) native = await port0();
  driver = spawn(process.env.TAURI_DRIVER || "tauri-driver", webdriverServerArgs(port, native, "/usr/bin/WebKitWebDriver"), { env, stdio: ["ignore", log, log], detached: true });
  await sleep(1000);
  browser = await remote({ hostname: "127.0.0.1", port, path: "/", logLevel: "error", connectionRetryCount: 5, connectionRetryTimeout: 60_000, capabilities: tauriCapabilities(app, "cut-off") });
  await ensureMainWindow(browser);
  await sleep(6000); // the notice, the toasts and the first scan
}
const files = (dir) => fs.existsSync(dir) ? fs.readdirSync(dir, { recursive: true, withFileTypes: true }).filter(e => e.isFile()).map(e => path.join(e.parentPath ?? e.path, e.name)) : [];
const stores = () => { const d = path.join(data, "drafts-v2"); return Object.fromEntries((fs.existsSync(d) ? fs.readdirSync(d) : []).map(n => [n, files(path.join(d, n)).length]).filter(([, n]) => n)); };
const holds = (text) => files(path.join(data, "drafts-v2")).some(f => fs.readFileSync(f).includes(Buffer.from(text)));
const until = (c, m, timeout = 60_000) => browser.waitUntil(c, { timeout, interval: 250, timeoutMsg: m });
const click = (selector, label) => browser.execute((s, l) => { const b = [...document.querySelectorAll(s)].find(b => b.textContent.trim().startsWith(l)); b?.click(); return !!b; }, selector, label);
async function editFirst() {
  await until(async () => { if (await browser.$(editorSelector(".main-content")).isExisting()) return true; await browser.$(".main-content [data-block-id] .block-content-wrapper").click(); return false; }, "no editor", 20_000);
  await browser.keys(["End"]);
}
const seen = () => browser.execute(() => ({
  notices: [...document.querySelectorAll('[data-testid="root-recovery-notice"]')].map(n => n.innerText.replace(/\s+/g, " ")),
  toasts: [...document.querySelectorAll(".toast")].map(n => n.innerText.replace(/\s+/g, " ")),
  signs: [...document.querySelectorAll(".conflict-bar, .unsaved-sign, .conflict-queue-badge")].map(n => n.innerText.replace(/\s+/g, " ")),
  graph: document.querySelector(".graph-switch-name")?.textContent ?? null,
}));
async function allGraphs() {
  const there = await browser.$(".graph-switch-btn").isExisting();
  if (!there) return { reachable: false, body: await browser.execute(() => document.body.innerText.slice(0, 700)) };
  await browser.execute(() => document.querySelector(".graph-switch-btn").click()); await sleep(500);
  await click(".graph-switch-menu .ctx-item", "All graphs"); await sleep(1500);
  return browser.execute(() => [...document.querySelectorAll(".all-graphs-row")].map(r => r.innerText.replace(/\s+/g, " ")));
}
const rowButton = (root, label) => browser.execute((root, label) => {
  const row = [...document.querySelectorAll(".all-graphs-row")].find(r => r.innerText.includes(root));
  const b = [...row?.querySelectorAll("button") ?? []].find(b => label === null || b.textContent.trim() === label); b?.click(); return !!b;
}, root, label);
async function panel() {
  await click(".toast button, .toast-action", "Review unsaved"); await sleep(1500);
  return browser.execute(() => document.querySelector(".unsaved-recovery-panel")?.innerText ?? null);
}
const pages = (root) => Object.fromEntries(files(path.join(root, "pages")).map(f => [path.basename(f), fs.readFileSync(f, "utf8")]));
const settings = () => { const s = JSON.parse(fs.readFileSync(path.join(data, "tine-settings.json"), "utf8")); return { graphs: s.graphs, known: s.known_graphs.map(g => g.path) }; };
const setSettings = (f) => { const p = path.join(data, "tine-settings.json"); const s = JSON.parse(fs.readFileSync(p, "utf8")); f(s); fs.writeFileSync(p, JSON.stringify(s)); };
const look = async () => ({ ...await seen(), allGraphs: await allGraphs(), stores: stores() });
const gone = path.join(run, "gone");

const shot = async (name) => { await sleep(500); execFileSync("import", ["-window", "root", `${process.env.PROBE_OUT}.${name}.png`]); };
const panelText = () => browser.execute(() => document.querySelector(".unsaved-recovery-panel")?.innerText ?? null);
const contents = () => files(path.join(data, "drafts-v2")).map(f => [path.relative(data, f), fs.readFileSync(f, "base64")]).sort();
const close = () => click(".unsaved-recovery-panel button", "Keep working");
const line = () => browser.execute(() => document.querySelector("[data-missing-texts]")?.textContent ?? null);
const lookButton = () => click('[data-testid="root-recovery-notice"] button', "Look at the texts");
const x = (...args) => execFileSync("xdotool", args, { env: process.env }).toString().trim();
async function answerDialog() {
  await sleep(1500);
  const id = x("search", "--onlyvisible", "--name", "^Unsaved work$").split("\n").pop();
  const g = Object.fromEntries(x("getwindowgeometry", "--shell", id).split("\n").map(l => l.split("=")));
  execFileSync("import", ["-window", "root", `${process.env.PROBE_OUT}.dialog.png`]);
  x("mousemove", String(+g.X + Math.round(+g.WIDTH * 0.25)), String(+g.Y + +g.HEIGHT - 22), "click", "1");
  await sleep(2500);
}
const scenarios = {
  async deleted_look_and_throw() {
    fs.renameSync(A, gone); await launch(B); const r = { notice: (await seen()).notices, before: contents().length };
    const untouched = JSON.stringify(contents());
    r.look = await lookButton(); await sleep(2000); r.panel = await panelText(); await shot("panel"); r.unchanged = untouched === JSON.stringify(contents());
    await browser.setWindowSize(420, 800); await sleep(1000); await shot("panel-narrow"); await close(); await sleep(500);
    await allGraphs(); r.line = await line(); await shot("allgraphs-narrow"); await browser.setWindowSize(1100, 800); await sleep(1000);
    r.clickLine = await click("button", "Unsaved texts of graphs"); await sleep(2000); r.panelFromLine = !!(await panelText());
    r.throwAway = await click(".unsaved-elsewhere button", "Throw away"); await answerDialog();
    r.after = { panel: await panelText(), notices: (await seen()).notices, stores: stores(), line: await line() };
    await kill(); await launch(B); r.nextStart = { notices: (await seen()).notices, allGraphs: await allGraphs(), line: await line() };
    return r;
  },
  async replaced_line() {
    fs.renameSync(A, gone); fs.renameSync(X, A); const r = {};
    try {
      await launch(A); await kill(); await launch(C); r.notices = (await seen()).notices; await allGraphs(); r.line = await line();
      r.click = await click("button", "Unsaved texts of graphs"); await sleep(2000); r.panel = await panelText(); await shot("replaced");
    } finally { await kill(); fs.renameSync(A, X); }
    return r;
  },
  // All graphs is open while the notice's texts are taken into this graph.
  async recover_ends_the_line() {
    fs.renameSync(A, gone); await launch(B); await allGraphs(); const r = { before: await line() };
    await click('[data-testid="root-recovery-notice"] button', "Recover into this graph"); await sleep(6000);
    r.after = { line: await line(), notices: (await seen()).notices }; await shot("recovered-line"); return r;
  },
  // A graph that only an older Tine's list names is taken off that list, its folder still there.
  async old_list_removed() {
    setSettings(s => { delete s.graphs; s.known_graphs = [A, B].map(p => ({ name: path.basename(p), path: p })); });
    await launch(B); await allGraphs(); const r = { before: await line() };
    r.removed = await rowButton(A, "Remove from this list"); await sleep(2000);
    r.after = { line: await line(), rows: await browser.execute(() => document.querySelectorAll(".all-graphs-row").length), known: settings().known, stores: stores() };
    await shot("old-list"); return r;
  },
  // `tine serve` has a graph open that the settings of the app do not know.
  async served_elsewhere() {
    const id = Object.keys(stores())[0]; const r = {};
    setSettings(s => { delete s.graphs; s.known_graphs = [B].map(p => ({ name: path.basename(p), path: p })); });
    const env = { ...base }; delete env.TINE_GRAPH;
    await launch(B); await allGraphs(); r.unknown = await line();
    await click("button", "Unsaved texts of graphs"); await sleep(2000); r.panel = (await panelText())?.slice(0, 400); await shot("unnamed");
    const saved = { files: contents().length, pages: pages(A) };
    const serve = spawn(app, ["serve", A], { env, stdio: ["ignore", log, log] }); await sleep(4000);
    await click(".unsaved-elsewhere button", "Throw away"); await answerDialog();
    r.whileServed = { panel: (await panelText())?.slice(0, 700), files: contents().length, pages: pages(A), saved }; await shot("served");
    await close(); await sleep(1000); r.lineOnceServed = await line(); r.graphs = settings().graphs.map(g => g.place); r.known = settings().known;
    serve.kill("SIGTERM"); r.id = id; return r;
  },
  async recover_then_look() {
    fs.renameSync(A, gone); await launch(B);
    await openPageByName(browser, "Notes"); await sleep(1500);
    await click('[data-testid="root-recovery-notice"] button', "Recover into this graph"); await sleep(8000);
    const r = { toasts: (await seen()).toasts, signs: (await seen()).signs, main: await browser.execute(() => document.querySelector(".main-content")?.innerText.slice(0, 500)) };
    await browser.keys(["Control", "k"]); await sleep(800); await browser.keys("Unsaved work"); await sleep(1000); r.items = await browser.execute(() => { const all = [...document.querySelectorAll("[role=option], .switcher-item, .switcher-row")]; const texts = all.map(e => e.textContent); const item = all.find(e => e.textContent.includes("Unsaved work") && !/create/i.test(e.textContent)); item?.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })); item?.click(); return texts; }); await sleep(2500);
    r.panel = await panelText(); await shot("recovered"); r.disk = pages(B); return r;
  },
};

const out = {}, only = process.argv.slice(2);
const save = () => fs.writeFileSync(process.env.PROBE_OUT, JSON.stringify(out, null, 2).replaceAll(run, "<run>").replaceAll(disk, "<disk2>"));
try {
  await launch(B); await kill(); await launch(C); await kill(); await launch(A);
  await openPageByName(browser, "Notes");
  fs.chmodSync(path.join(A, "pages"), 0o555);
  await editFirst(); await browser.keys(" mine"); await until(() => holds("base mine"), "no draft of Notes");
  await browser.keys(["Escape"]); await openPageByLink(browser, "Fresh"); await editFirst(); await browser.keys("first words");
  await until(() => holds("first words"), "no draft of Fresh");
  await kill(); fs.chmodSync(path.join(A, "pages"), 0o755);
  out.prepared = { stores: stores(), settings: settings(), id: fs.existsSync(path.join(A, "logseq/tine-graph-id")) }; save();
  fs.cpSync(data, snap, { recursive: true });
  const keep = Object.fromEntries([A, B, C, X, Y].map(g => [g, pages(g)]));
  for (const [name, play] of Object.entries(scenarios)) {
    if (only.length && !only.includes(name)) continue;
    const t = Date.now();
    try { out[name] = await play(); } catch (error) { out[name] = { error: String(error) }; try { await browser?.saveScreenshot(`${process.env.PROBE_OUT}.${name}.png`); } catch {} }
    out[name].seconds = Math.round((Date.now() - t) / 1000); save(); await kill();
    if (fs.existsSync(gone)) fs.renameSync(gone, A);
    for (const [g, all] of Object.entries(keep)) { for (const f of files(path.join(g, "pages"))) fs.unlinkSync(f); for (const [n, text] of Object.entries(all)) fs.writeFileSync(path.join(g, "pages", n), text); }
    fs.rmSync(data, { recursive: true }); fs.cpSync(snap, data, { recursive: true });
    console.log(name, "done", out[name].error ?? "");
  }
} catch (error) { out.fatal = String(error); console.error(error); }
finally { await kill(); save(); for (const d of [run, disk]) { try { fs.chmodSync(path.join(A, "pages"), 0o755); } catch {} fs.rmSync(d, { recursive: true, force: true }); } }
