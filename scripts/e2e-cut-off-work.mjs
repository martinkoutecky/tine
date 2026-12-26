// The app is killed in the middle of its work and started again (tine#1041).
// Before the kill, on one graph:
//   - Old is renamed to New while the journals folder, whose page links to Old,
//     cannot be written: New is there, the link and Old wait;
//   - the pages folder stops taking writes, and " mine" is typed on Notes;
//   - the first words are typed on the new page Fresh.
// After the start:
//   - Notes shows the recovered text as soon as it is on screen, before any
//     click, and typing goes on from it, never in place of it;
//   - the folders work again: Notes is saved, and the rename ends whole;
//   - Fresh, which has no file, is named and gets none by itself. "Keep as page"
//     in Unsaved changes writes it.
// A third start has nothing left to say.
// Env: TINE_APP, E2E_ARTIFACT_DIR; Linux only (folders made read-only, SIGKILL).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import net from "node:net";
import { spawn, execFileSync } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { remote } from "webdriverio";
import { APP_ID } from "./lib/app-identity.mjs";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { openPageByLink, openPageByName } from "./lib/e2e-navigation.mjs";
import { editorSelector } from "./lib/e2e-block-editor.mjs";
import { installAccountHome, assertAppLease } from "./lib/e2e-account-home.mjs";
import { tauriCapabilities, webdriverServerArgs } from "./e2e-capabilities.mjs";
import { waitForFileText } from "./e2e-file-poll.mjs";

const root = path.resolve(import.meta.dirname, "..");
// A short path: the app's owner socket lives under this run, and a socket path is capped near 108 bytes.
const artifacts = path.resolve(process.env.E2E_ARTIFACT_DIR || path.join(os.tmpdir(), "tine-e2e-cut-off"));
fs.mkdirSync(artifacts, { recursive: true });
const run = fs.mkdtempSync(path.join(artifacts, "native-"));
const graph = path.join(run, "graph");
const file = (name) => path.join(graph, name);
for (const dir of ["pages", "journals", "logseq"]) fs.mkdirSync(file(dir), { recursive: true });
fs.writeFileSync(file("logseq/config.edn"), "{:tine/guide-announced? true}\n");
fs.writeFileSync(file("pages/Old.md"), "- old text\n");
fs.writeFileSync(file("pages/Notes.md"), "- base\n- go to [[Fresh]]\n");
fs.writeFileSync(file("journals/2020_01_01.md"), "- see [[Old]]\n");
for (const dir of ["data", "config", "cache"]) fs.mkdirSync(path.join(run, dir));
const data = path.join(run, "data", APP_ID);
fs.mkdirSync(data, { recursive: true });
fs.writeFileSync(path.join(data, "tine-settings.json"), JSON.stringify({ known_graphs: [{ name: "graph", path: graph }], last_graph_path: graph }));
// Recovery copies need the app's owner lease: resolve the account home into this run.
const account = installAccountHome(run);
const app = path.join(run, "tine");
fs.copyFileSync(process.env.TINE_APP || path.join(root, "target/release/tine"), app);
fs.chmodSync(app, 0o700);
const env = { ...process.env, TINE_GRAPH: graph, TINE_CUT_OFF_RUN: run, XDG_DATA_HOME: path.join(run, "data"),
  XDG_CONFIG_HOME: path.join(run, "config"), XDG_CACHE_HOME: path.join(run, "cache"),
  WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_COMPOSITING_MODE: "1", LIBGL_ALWAYS_SOFTWARE: "1", GDK_BACKEND: "x11" };
const commit = execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, encoding: "utf8" }).trim();
const log = fs.openSync(path.join(run, "driver.log"), "w");
const assert = (condition, message) => { if (!condition) throw new Error(message); };
const unusedPort = () => new Promise((resolve, reject) => {
  const server = net.createServer(); server.on("error", reject);
  server.listen(0, "127.0.0.1", () => { const { port } = server.address(); server.close(error => error ? reject(error) : resolve(port)); });
});
const writable = (dir, on) => fs.chmodSync(file(dir), on ? 0o755 : 0o555);
let driver, browser, stage = "launch";
const passed = [];

function appPids() {
  return fs.readdirSync("/proc").filter(pid => /^\d+$/.test(pid)).filter(pid => {
    try {
      return fs.readFileSync(`/proc/${pid}/environ`, "utf8").split("\0").includes(`TINE_CUT_OFF_RUN=${run}`)
        && path.basename(fs.readlinkSync(`/proc/${pid}/exe`)) === path.basename(app);
    } catch { return false; }
  }).map(Number);
}
/** SIGKILL to the app itself first, so nothing is flushed. */
async function kill() {
  for (const pid of appPids()) { try { process.kill(pid, "SIGKILL"); } catch {} }
  for (let n = 0; n < 100 && appPids().length; n++) await sleep(100);
  try { await browser?.deleteSession(); } catch {}
  if (driver) { try { process.kill(-driver.pid, "SIGKILL"); } catch {} }
  assert(appPids().length === 0, "the old app must exit before the next start");
  browser = undefined; driver = undefined;
}
async function launch() {
  const port = Number(process.env.E2E_DRIVER_PORT) || await unusedPort();
  let nativePort = await unusedPort();
  while (nativePort === port) nativePort = await unusedPort();
  driver = spawn(process.env.TAURI_DRIVER || "tauri-driver", webdriverServerArgs(port, nativePort, process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"),
    { env, stdio: ["ignore", log, log], detached: true });
  browser = await remote({ hostname: "127.0.0.1", port, path: "/", logLevel: "error", connectionRetryCount: 5,
    connectionRetryTimeout: 30_000, capabilities: tauriCapabilities(app, "cut-off") });
  await ensureMainWindow(browser);
  await browser.$(".graph-switch-btn").waitForExist({ timeout: 30_000 });
}
const drafts = () => {
  const store = path.join(data, "drafts-v2");
  if (!fs.existsSync(store)) return [];
  return fs.readdirSync(store, { recursive: true, withFileTypes: true }).filter(e => e.isFile()).map(e => path.join(e.parentPath ?? e.path, e.name));
};
const draftHolds = (text) => drafts().some(draft => { try { return fs.readFileSync(draft).includes(Buffer.from(text)); } catch { return false; } });
const until = (condition, timeoutMsg, timeout = 30_000) => browser.waitUntil(condition, { timeout, interval: 250, timeoutMsg });
const pageText = () => browser.execute(() => document.querySelector(".main-content")?.innerText ?? "");
const toasts = () => browser.execute(() => [...document.querySelectorAll(".toast .toast-msg")].map(t => t.textContent ?? ""));
/** The caret at the end of the page's first block. */
async function editFirstBlock() {
  // A click that lands while the page is still laid out can miss the block.
  await until(async () => {
    if (await browser.$(editorSelector(".main-content")).isExisting()) return true;
    await browser.$(".main-content [data-block-id] .block-content-wrapper").click();
    return false;
  }, "the first block did not open for editing", 10_000);
  await browser.keys(["End"]);
}

try {
  stage = "a rename waits for a link page, and two pages wait for their folder";
  await launch();
  await assertAppLease(account);
  writable("journals", false);
  await openPageByName(browser, "Old");
  await browser.execute(() => document.querySelector("h1.page-title")
    ?.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, view: window })));
  await browser.$(".page-title-input").waitForExist({ timeout: 5000 });
  await browser.execute(() => {
    const input = document.querySelector(".page-title-input");
    input.focus(); input.value = "New";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  });
  await waitForFileText(file("pages/New.md"), text => text === "- old text\n", { timeoutMs: 30_000 });
  await openPageByName(browser, "Notes");
  writable("pages", false);
  await editFirstBlock();
  await browser.keys(" mine");
  await until(() => draftHolds("base mine"), "the typing never reached a recovery copy");
  await browser.keys(["Escape"]);
  await openPageByLink(browser, "Fresh");
  await editFirstBlock();
  await browser.keys("first words");
  await until(() => draftHolds("first words"), "the new page's text never reached a recovery copy", 60_000);
  assert(fs.existsSync(file("pages/Old.md")), "the old page went before the link followed");
  assert(fs.readFileSync(file("journals/2020_01_01.md"), "utf8") === "- see [[Old]]\n", "the link changed in a folder that takes no writes");
  passed.push(stage);
  await kill();

  stage = "recovered text is on screen before the first click, and typing goes on from it";
  await launch();
  await openPageByName(browser, "Notes");
  await until(async () => (await pageText()).includes("base"), "Notes did not show");
  const shown = await pageText();
  assert(shown.includes("base mine"), `the first text on screen is the file's: ${JSON.stringify(shown.slice(0, 200))}`);
  await editFirstBlock();
  await browser.keys(" and more");
  await until(() => draftHolds("base mine and more"), "the typing after the start is in no recovery copy", 60_000);
  assert(fs.readFileSync(file("pages/Notes.md"), "utf8").startsWith("- base\n"), "a page was written in a folder that takes no writes");
  passed.push(stage);

  stage = "the folders work again: the text is saved and the rename ends whole";
  writable("pages", true);
  writable("journals", true);
  await waitForFileText(file("pages/Notes.md"), text => text.startsWith("- base mine and more\n"), { timeoutMs: 90_000 });
  await waitForFileText(file("journals/2020_01_01.md"), text => text === "- see [[New]]\n", { timeoutMs: 90_000 });
  await until(() => !fs.existsSync(file("pages/Old.md")), "the old page never went", 90_000);
  assert(fs.readFileSync(file("pages/New.md"), "utf8") === "- old text\n", "the renamed page's text changed");
  passed.push(stage);

  stage = "the first text of a new page waits, named, and comes back by Keep as page";
  assert(!fs.existsSync(file("pages/Fresh.md")), "the start wrote a page the user had not saved");
  assert((await toasts()).some(text => text.includes("Fresh")), `no notice names the page: ${JSON.stringify(await toasts())}`);
  await browser.keys(["Escape"]);
  await browser.execute(() => [...document.querySelectorAll(".toast")].find(toast => toast.textContent?.includes("Fresh"))
    ?.querySelector(".toast-action:not(.toast-copy)")?.click());
  const entry = await browser.$(".unsaved-recovery-entry*=Fresh");
  await entry.waitForExist({ timeout: 10_000, timeoutMsg: "Unsaved changes does not list the page" });
  assert((await entry.getText()).includes("first words"), "the list does not show the text");
  await entry.$("button=Keep as page").click();
  await waitForFileText(file("pages/Fresh.md"), text => text === "- first words\n" || text === "- first words", { timeoutMs: 30_000 });
  passed.push(stage);

  stage = "the next start has nothing left to say";
  await until(() => drafts().length === 0, `recovery copies stay: ${drafts().length}`, 60_000);
  await kill();
  await launch();
  await openPageByName(browser, "New");
  await until(async () => (await pageText()).includes("old text"), "New did not show");
  const said = await toasts();
  assert(!said.some(text => /Fresh|Old|Notes/.test(text)), `a finished page is named again: ${JSON.stringify(said)}`);
  assert(!fs.existsSync(file("pages/Old.md")), "the old page came back");
  passed.push(stage);

  fs.writeFileSync(path.join(run, "result.json"), JSON.stringify({ outcome: "pass", testedCommit: commit, workingDiff: true, passed }, null, 2));
  console.log(`PASS: ${passed.join("; ")}. ${run}`);
} catch (error) {
  try { await browser?.saveScreenshot(path.join(run, "failure.png")); } catch {}
  try { fs.writeFileSync(path.join(run, "failure-dom.html"), await browser.execute(() => document.documentElement.outerHTML)); } catch {}
  fs.writeFileSync(path.join(run, "result.json"), JSON.stringify({ outcome: "fail", testedCommit: commit, workingDiff: true, journey: stage,
    expected: stage, observed: String(error), classification: "ambiguous", passed }, null, 2));
  console.error(`FAIL ${stage}: ${error}`);
  process.exitCode = 1;
} finally {
  writable("pages", true);
  writable("journals", true);
  await kill();
  fs.closeSync(log);
  console.log(`Artifacts: ${run}`);
}
