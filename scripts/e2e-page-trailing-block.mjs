// Real routed-page pointer/keyboard activation and disk round-trip for GH #158.
// This deliberately drives the target and the editor through WebDriver: DOM state
// helpers are evidence only, never the way text is entered or saved.
import { spawn, spawnSync } from "node:child_process";
import { remote } from "webdriverio";
import { setTimeout as sleep } from "node:timers/promises";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  startWebdriverApplication,
  stopWebdriverApplication,
  tauriCapabilities,
  webdriverServerArgs,
} from "./e2e-capabilities.mjs";
import { BLOCK_EDITOR, editorState } from "./lib/e2e-block-editor.mjs";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { openPageByName } from "./lib/e2e-navigation.mjs";
import { waitForFileText } from "./e2e-file-poll.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const APP = process.env.TINE_APP || path.join(ROOT, process.platform === "win32" ? "target/release/tine.exe" : "target/release/tine");
const DRIVER = Number(process.env.E2E_DRIVER_PORT || 4592);
const NATIVE = Number(process.env.E2E_NATIVE_PORT || 4593);
const TMP = path.join(os.tmpdir(), `tine-page-trailing-block-e2e-${process.pid}`);
const GRAPH = path.join(TMP, "graph");
const PAGE = "Trailing target";
const PAGE_FILE = path.join(GRAPH, "pages", `${PAGE}.md`);
const ARTIFACTS = process.env.E2E_ARTIFACT_DIR || TMP;

fs.rmSync(TMP, { recursive: true, force: true });
for (const dir of ["pages", "journals", "logseq", "assets"]) fs.mkdirSync(path.join(GRAPH, dir), { recursive: true });
for (const dir of ["data", "config", "cache"]) fs.mkdirSync(path.join(TMP, "xdg", dir), { recursive: true });
fs.mkdirSync(ARTIFACTS, { recursive: true });
fs.writeFileSync(path.join(GRAPH, "logseq", "config.edn"), "{}\n");
fs.writeFileSync(PAGE_FILE, "- Existing root\n");

const env = {
  ...process.env,
  TINE_GRAPH: GRAPH,
  XDG_DATA_HOME: path.join(TMP, "xdg", "data"),
  XDG_CONFIG_HOME: path.join(TMP, "xdg", "config"),
  XDG_CACHE_HOME: path.join(TMP, "xdg", "cache"),
  APPDATA: path.join(TMP, "appdata"),
  LOCALAPPDATA: path.join(TMP, "localappdata"),
  WEBKIT_DISABLE_DMABUF_RENDERER: "1",
  WEBKIT_DISABLE_COMPOSITING_MODE: "1",
  LIBGL_ALWAYS_SOFTWARE: "1",
  GDK_BACKEND: "x11",
};

if (process.platform === "win32" && process.env.CI === "true") {
  spawnSync("taskkill", ["/IM", path.basename(APP), "/T", "/F"], { stdio: "ignore" });
}
const webviewTarget = await startWebdriverApplication(APP, env, NATIVE);
const driverLog = fs.openSync(path.join(ARTIFACTS, "tauri-driver.log"), "w");
const driver = spawn(
  process.env.TAURI_DRIVER || "tauri-driver",
  webdriverServerArgs(DRIVER, NATIVE, process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"),
  { env: webviewTarget.env, stdio: ["ignore", driverLog, driverLog], detached: process.platform !== "win32" },
);

let browser;
async function activeEditorReceipt(label) {
  // Editors mounted in the block that holds the focus, one request.
  const focus = await browser.execute((selector) => {
    const active = document.activeElement;
    const row = active?.closest?.("[data-block-id]");
    return {
      id: row?.getAttribute("data-block-id") ?? null,
      editorCount: row?.querySelectorAll(selector).length ?? 0,
      inRightSidebar: !!active?.closest?.(".right-sidebar"),
    };
  }, BLOCK_EDITOR);
  const state = focus.id ? await editorState(browser, `[data-block-id="${focus.id}"]`) : null;
  const receipt = { ...focus, kind: state?.kind ?? null, focused: state?.focused ?? false, selectionStart: state?.start ?? null, selectionEnd: state?.end ?? null };
  fs.writeFileSync(path.join(ARTIFACTS, `${label}-active.json`), JSON.stringify(receipt, null, 2) + "\n");
  if (!receipt.focused || receipt.editorCount !== 1 || receipt.selectionStart !== 0 || receipt.selectionEnd !== 0 || receipt.inRightSidebar) {
    throw new Error(`${label} did not mount one focused main-surface editor: ${JSON.stringify(receipt)}`);
  }
  return receipt;
}

async function target() {
  const button = await browser.$(".page-trailing-block-target");
  await button.waitForExist({ timeout: 5_000 });
  return button;
}

try {
  await sleep(2500);
  browser = await remote({
    hostname: "127.0.0.1", port: DRIVER, path: "/", logLevel: "error", connectionRetryCount: 1, connectionRetryTimeout: 60_000,
    capabilities: tauriCapabilities(APP, "default", process.platform, webviewTarget.debuggerAddress),
  });
  await ensureMainWindow(browser);
  await browser.$(".page-title").waitForExist({ timeout: 20_000 });
  await openPageByName(browser, PAGE, { entry: process.platform === "win32" ? "button" : "shortcut" });

  // Literal pointer path: WebDriver clicks the target, then ordinary keyboard
  // text enters the mounted editor immediately.
  await (await target()).click();
  const pointer = await activeEditorReceipt("pointer");
  if (!pointer.id) throw new Error("the new block has no id");
  await browser.keys("native trailing text");
  await browser.keys("Tab");
  const persisted = await waitForFileText(PAGE_FILE, (text) => text.includes("native trailing text"), { timeoutMs: 10_000 });
  if ((persisted.match(/native trailing text/g) || []).length !== 1) throw new Error(`pointer text duplicated: ${JSON.stringify(persisted)}`);

  await browser.refresh();
  await browser.$(".page-title").waitForExist({ timeout: 15_000 });
  await openPageByName(browser, PAGE, { entry: process.platform === "win32" ? "button" : "shortcut" });
  const renderedCopies = await browser.execute(() => (document.body.textContent?.match(/native trailing text/g) || []).length);
  if (renderedCopies !== 1) throw new Error("reloaded page did not render exactly one persisted text copy");

  // GH #158: the trailing target ALWAYS adds a new writable block, even when the
  // page already ends in an empty bullet (stacking empty last blocks is allowed).
  // A user whose last block is empty — especially an indented one — must always be
  // able to get a fresh block below it, not silently re-focus the existing empty one.
  await (await target()).click();
  const blank = await activeEditorReceipt("new-empty-tail");
  await browser.keys("Tab");
  const rootsBeforeAdd = (await browser.$$('[data-block-id]')).length;
  await (await target()).click();
  const added = await activeEditorReceipt("added-empty-tail");
  const rootsAfterAdd = (await browser.$$('[data-block-id]')).length;
  if (added.id === blank.id || rootsAfterAdd !== rootsBeforeAdd + 1) {
    throw new Error(`trailing target did not add a new block after an empty tail: before=${rootsBeforeAdd} after=${rootsAfterAdd} sameId=${added.id === blank.id}`);
  }
  await browser.keys("Tab");

  // Keyboard accessibility is a separate native path: focus the actual target,
  // then activate with Enter and Space, each requiring the same focused caret.
  const enterTarget = await target();
  await browser.execute((element) => element.focus(), enterTarget);
  await browser.keys("Enter");
  await activeEditorReceipt("keyboard-enter");
  await browser.keys("Tab");
  const spaceTarget = await target();
  await browser.execute((element) => element.focus(), spaceTarget);
  await browser.keys(" ");
  await activeEditorReceipt("keyboard-space");
  await browser.keys("Tab");

  fs.writeFileSync(path.join(ARTIFACTS, "persisted-page.md"), fs.readFileSync(PAGE_FILE, "utf8"));
  console.log("PASS: routed page trailing target supports pointer, immediate native typing, persistence, adding a new block after an empty tail, Enter, and Space");
} catch (error) {
  try { await browser?.saveScreenshot(path.join(ARTIFACTS, "failure.png")); } catch {}
  try { fs.writeFileSync(path.join(ARTIFACTS, "persisted-page.md"), fs.readFileSync(PAGE_FILE, "utf8")); } catch {}
  console.error(`E2E ERROR: ${String(error).split("\n").slice(0, 5).join(" | ")}`);
  process.exitCode = 1;
} finally {
  try { await browser?.deleteSession(); } catch {}
  if (process.platform === "win32") {
    spawnSync("taskkill", ["/PID", String(driver.pid), "/T", "/F"], { stdio: "ignore" });
  } else {
    try { process.kill(-driver.pid, "SIGKILL"); } catch {}
  }
  stopWebdriverApplication(webviewTarget);
  fs.closeSync(driverLog);
}
