// What is typed into a box that waits for its button survives a kill (SIGKILL) a second after the last key:
// a comment reply, a formula, a query as text, custom CSS, and Quick Capture with a title. One box is typed
// per start, and nothing is closed or left before the kill. The last start finds each text in its own box and
// all five in "Unsaved work"; the graph's files are as they were.
// Env: TINE_APP, E2E_ARTIFACT_DIR; Linux only (SIGKILL, a second `tine --capture`).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import net from "node:net";
import { spawn, execFileSync } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { remote } from "webdriverio";
import { APP_ID } from "./lib/app-identity.mjs";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { ensurePrivateSessionBus } from "./lib/e2e-session-bus.mjs";
import { openPageByName } from "./lib/e2e-navigation.mjs";
import { editorSelector } from "./lib/e2e-block-editor.mjs";
import { installAccountHome } from "./lib/e2e-account-home.mjs";
import { tauriCapabilities, webdriverServerArgs } from "./e2e-capabilities.mjs";

ensurePrivateSessionBus();
const root = path.resolve(import.meta.dirname, "..");
// A short path: the app's owner socket lives under this run, and a socket path is capped near 108 bytes.
const artifacts = path.resolve(process.env.E2E_ARTIFACT_DIR || path.join(os.tmpdir(), "tine-e2e-typed-text"));
fs.mkdirSync(artifacts, { recursive: true });
const run = fs.mkdtempSync(path.join(artifacts, "native-"));
const graph = path.join(run, "graph");
const FILES = {
  "logseq/config.edn": "{:tine/guide-announced? true}\n",
  "pages/Talk.md": "- first then last\n\t- Needle one\n\t  tine.quote:: first\n",
  "pages/Table.md": "- Sums\n  tine.view:: table\n  tine.fields:: points=number\n  tine.formula.tier:: points + 1\n\t- Alpha\n\t  points:: 1\n",
  "pages/Ask.md": "- {{query (task TODO)}}\n- TODO one\n",
};
for (const [name, text] of Object.entries(FILES)) {
  fs.mkdirSync(path.dirname(path.join(graph, name)), { recursive: true });
  fs.writeFileSync(path.join(graph, name), text);
}
fs.mkdirSync(path.join(graph, "journals"));
for (const dir of ["config", "cache"]) fs.mkdirSync(path.join(run, dir));
const data = path.join(run, "data", APP_ID);
fs.mkdirSync(data, { recursive: true });
fs.writeFileSync(path.join(data, "tine-settings.json"), JSON.stringify({ known_graphs: [{ name: "graph", path: graph }], last_graph_path: graph }));
installAccountHome(run);
const app = path.join(run, "tine");
fs.copyFileSync(process.env.TINE_APP || path.join(root, "target/release/tine"), app);
fs.chmodSync(app, 0o700);
const env = { ...process.env, TINE_GRAPH: graph, TINE_TYPED_TEXT_RUN: run, XDG_DATA_HOME: path.join(run, "data"),
  XDG_CONFIG_HOME: path.join(run, "config"), XDG_CACHE_HOME: path.join(run, "cache"),
  WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_COMPOSITING_MODE: "1", LIBGL_ALWAYS_SOFTWARE: "1", GDK_BACKEND: "x11" };
const log = fs.openSync(path.join(run, "driver.log"), "w");
const assert = (condition, message) => { if (!condition) throw new Error(message); };
const unusedPort = () => new Promise((resolve, reject) => {
  const server = net.createServer(); server.on("error", reject);
  server.listen(0, "127.0.0.1", () => { const { port } = server.address(); server.close(error => error ? reject(error) : resolve(port)); });
});
let driver, browser, stage = "launch";
const passed = [];

const appPids = () => fs.readdirSync("/proc").filter(pid => /^\d+$/.test(pid)).filter(pid => {
  try {
    return fs.readFileSync(`/proc/${pid}/environ`, "utf8").split("\0").includes(`TINE_TYPED_TEXT_RUN=${run}`)
      && fs.readlinkSync(`/proc/${pid}/exe`) === app;
  } catch { return false; }
}).map(Number);
async function kill() {
  for (const pid of appPids()) { try { process.kill(pid, "SIGKILL"); } catch {} }
  for (let n = 0; n < 100 && appPids().length; n++) await sleep(100);
  try { await browser?.deleteSession(); } catch {}
  if (driver) { try { process.kill(-driver.pid, "SIGKILL"); } catch {} }
  assert(appPids().length === 0, "the old app must exit before the next start");
  browser = undefined; driver = undefined;
}
async function launch() {
  const port = await unusedPort();
  let nativePort = await unusedPort();
  while (nativePort === port) nativePort = await unusedPort();
  driver = spawn(process.env.TAURI_DRIVER || "tauri-driver", webdriverServerArgs(port, nativePort, process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"),
    { env, stdio: ["ignore", log, log], detached: true });
  browser = await remote({ hostname: "127.0.0.1", port, path: "/", logLevel: "error", connectionRetryCount: 5,
    connectionRetryTimeout: 30_000, capabilities: tauriCapabilities(app, "typed-text") });
  await ensureMainWindow(browser);
  await browser.$(".graph-switch-btn").waitForExist({ timeout: 30_000 });
}
const until = (condition, timeoutMsg, timeout = 15_000) => browser.waitUntil(condition, { timeout, interval: 100, timeoutMsg });
const press = (selector, text) => until(() => browser.execute((selector, text) => {
  const found = [...document.querySelectorAll(selector)].find(element => (element.textContent ?? "").includes(text));
  found?.click();
  return !!found;
}, selector, text), `no ${selector} ${text}`);
async function command(query, label) {
  await browser.keys(["Control", "k"]);
  await browser.keys("NULL");
  await browser.$(".switcher-input").waitForDisplayed({ timeout: 10_000 });
  await browser.$(".switcher-input").setValue(query);
  const option = await browser.$(`//*[@role='option'][contains(., '${label}')]`);
  await option.waitForDisplayed({ timeout: 10_000 });
  await option.click();
}
const value = selector => browser.execute(selector => document.querySelector(selector)?.value, selector);
const focus = async selector => {
  await browser.$(selector).waitForExist({ timeout: 15_000 });
  await browser.execute(selector => { const box = document.querySelector(selector); box.focus(); box.select(); }, selector);
};

const BOXES = [
  { name: "a reply", text: "a reply not sent", field: ".comment-reply-draft", open: async () => {
    await openPageByName(browser, "Talk");
    await until(() => browser.execute(() => {
      if (document.querySelector(".comment-reply-draft")) return true;
      // A tap: a mouse click on the quoted words edits their block.
      const quote = document.querySelector(".comment-quote-anchor[data-comment-id]");
      quote?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, pointerType: "touch" }));
      quote?.click();
      return false;
    }), "the thread did not open");
  } },
  { name: "a formula", text: "points + ", field: "textarea.formula-editor-textarea", open: async () => {
    await openPageByName(browser, "Table");
    await until(() => browser.execute(() => {
      const header = [...document.querySelectorAll(".sheet-field-header")].find(element => (element.textContent ?? "").includes("tier"));
      header?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 120, clientY: 120 }));
      return !!header;
    }), "the formula has no column");
    await press(".ctx-item", "Edit formula");
    await until(() => browser.execute(() => {
      if (document.querySelector("textarea.formula-editor-textarea")) return true;
      document.querySelector(".formula-editor-raw-toggle")?.click();
      return false;
    }), "the formula did not open as text");
  } },
  { name: "a query", text: "@block and content has", field: ".query-text-pane-input", open: async () => {
    await openPageByName(browser, "Ask");
    await browser.$(".page-blocks .query-block .qc-actions > summary").waitForExist({ timeout: 15_000 });
    await browser.$(".page-blocks .query-block .qc-actions > summary").click();
    await press("button", "Edit as text");
    await until(async () => !!await value(".query-text-pane-input"), "the query did not open as text");
  } },
  { name: "custom CSS", text: "/* a style not saved */", field: ".css-editor textarea", open: () => command("custom.css", "Edit custom.css") },
];
const CAPTURE = { title: "A page to be", text: "a thought not filed" };
async function openCapture() {
  const before = await browser.getWindowHandles();
  spawn(app, ["--capture"], { env, stdio: ["ignore", log, log], detached: true }).unref();
  for (let n = 0; n < 150; n++) {
    for (const handle of await browser.getWindowHandles()) {
      await browser.switchToWindow(handle);
      if (await browser.execute(() => !!document.querySelector(".capture-title"))
        && await browser.$(editorSelector(".capture-shell")).isExisting()) return;
    }
    await sleep(100);
  }
  throw new Error(`Quick Capture did not open; windows: ${before.length}`);
}

try {
  for (const box of BOXES) {
    stage = `${box.name}, killed a second after the last key`;
    await launch();
    await box.open();
    await focus(box.field);
    await browser.keys(box.text);
    await until(async () => await value(box.field) === box.text, `typed ${JSON.stringify(await value(box.field))}`);
    await sleep(1000);
    await kill();
    passed.push(stage);
  }
  stage = "Quick Capture, killed a second after the last key";
  await launch();
  await openCapture();
  await sleep(500);
  await focus(".capture-title");
  await browser.keys(CAPTURE.title);
  await browser.keys(["Enter"]);
  await sleep(200);
  await browser.keys(CAPTURE.text);
  await until(async () => (await browser.$(".capture-shell").getText()).includes(CAPTURE.text)
    || await value(".capture-shell textarea") === CAPTURE.text, "the capture was not typed");
  await sleep(1000);
  await kill();
  passed.push(stage);

  stage = "after the start each text is in its own box";
  await launch();
  const lost = [];
  for (const box of BOXES) {
    await box.open();
    await until(async () => await value(box.field) === box.text, "", 5000)
      .catch(async () => lost.push(`${box.name} shows ${JSON.stringify(await value(box.field))}`));
    await browser.keys(["Escape"]);
    await sleep(200);
  }
  assert(lost.length === 0, lost.join("; "));
  assert(await browser.execute(title => [...document.querySelectorAll(".toast")].some(toast => toast.textContent.includes(title)), CAPTURE.title),
    "no notice names the capture");
  passed.push(stage);

  stage = "all are in Unsaved work, with their places";
  await command("unsaved", "Unsaved work");
  await until(async () => await browser.execute(() => document.querySelectorAll(".kept-text-entry").length) === 5, "the list does not hold five texts");
  const listed = await browser.execute(() => [...document.querySelectorAll(".kept-text-entry")].map(entry => entry.textContent));
  await browser.saveScreenshot(path.join(run, "unsaved-work.png"));
  for (const [text, place] of [["a reply not sent", "Talk"], ["points + ", "Table"], ["@block and content has", "Ask"], ["a style not saved", ""], [CAPTURE.text, CAPTURE.title]])
    assert(listed.some(entry => entry.includes(text) && entry.includes(place)), `${text} (${place}) is not listed: ${JSON.stringify(listed)}`);
  passed.push(stage);

  stage = "Quick Capture shows its text and title";
  await openCapture();
  await until(async () => await value(".capture-title") === CAPTURE.title, `the title is ${JSON.stringify(await value(".capture-title"))}`);
  assert(await browser.execute(text => [...document.querySelectorAll(".capture-shell textarea, .capture-shell .page-blocks")].some(element => (element.value ?? element.textContent).includes(text)), CAPTURE.text), "the capture's text is not shown");
  passed.push(stage);

  stage = "nothing was written into the graph";
  for (const [name, text] of Object.entries(FILES)) assert(fs.readFileSync(path.join(graph, name), "utf8") === text, `${name} changed`);
  for (const dir of ["pages", "journals"]) for (const name of fs.readdirSync(path.join(graph, dir)))
    assert(!/not sent|not filed|points \+ $/m.test(fs.readFileSync(path.join(graph, dir, name), "utf8")), `a kept text is in ${name}`);
  passed.push(stage);
  console.log(`PASS: ${passed.join("; ")}. ${run}`);
} catch (error) {
  try { await browser?.saveScreenshot(path.join(run, "failure.png")); } catch {}
  try { fs.writeFileSync(path.join(run, "failure-dom.html"), await browser.execute(() => document.documentElement.outerHTML)); } catch {}
  console.error(`FAIL ${stage}: ${error}`);
  process.exitCode = 1;
} finally {
  const commit = execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, encoding: "utf8" }).trim();
  fs.writeFileSync(path.join(run, "result.json"), JSON.stringify({ outcome: process.exitCode ? "fail" : "pass", testedCommit: commit, workingDiff: true, stage, passed }, null, 2));
  await kill();
  fs.closeSync(log);
  console.log(`Artifacts: ${run}`);
}
