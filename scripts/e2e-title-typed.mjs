// Real-app journey: a title typed into a page's properties is typed to its end
// and names the page once, when the properties are left. Before that, every
// automatic save renamed the page, which closed the editor under the user's
// hands and ran the remaining letters as shortcuts.
// Run once per editor: E2E_EDITOR=cm6 (default) or E2E_EDITOR=textarea.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { remote } from "webdriverio";
import { setTimeout as sleep } from "node:timers/promises";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { blurEditor, editorSelector, editorText, selectEditor } from "./lib/e2e-block-editor.mjs";
import { seedClassicEditorProfile } from "./lib/e2e-classic-profile.mjs";
import { startWebdriverApplication, stopWebdriverApplication, tauriCapabilities, webdriverServerArgs } from "./e2e-capabilities.mjs";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { currentPageTitle, openPageByName } from "./lib/e2e-navigation.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const APP = process.env.TINE_APP || path.join(ROOT, "target/release/tine");
const DRIVER_PORT = Number(process.env.E2E_DRIVER_PORT || 4486);
const NATIVE_PORT = Number(process.env.E2E_NATIVE_PORT || 4487);
const KIND = process.env.E2E_EDITOR === "textarea" ? "textarea" : "cm6";
const TMP = process.env.E2E_TITLE_TMP || "/tmp/tine-title-typed-e2e";
const GRAPH = `${TMP}/graph`;

fs.rmSync(TMP, { recursive: true, force: true });
for (const dir of ["graph/pages", "graph/journals", "graph/logseq", "xdg/data", "xdg/config", "xdg/cache"]) {
  fs.mkdirSync(`${TMP}/${dir}`, { recursive: true });
}
const put = (file, text) => fs.writeFileSync(`${GRAPH}/${file}`, text);
const read = (file) => fs.readFileSync(`${GRAPH}/${file}`, "utf8");
const LEAVES = ["click", "escape", "arrow", "page", "tab"];
put("logseq/config.edn", `{:file/name-format :triple-lowbar\n :favorites [${LEAVES.map((n) => `"L-${n}"`).join(" ")}]\n :default-home {:page "L-click"}}\n`);
for (const name of ["Run", "Pauses", "Loaded", "Unloaded", "Shown", "Hidden", "Outside", "Removed", "Killed", ...LEAVES.map((n) => `L-${n}`)]) {
  put(`pages/${name}.md`, "x:: y\n\n- first row\n- second row\n");
}
put("pages/OrgPage.org", "#+title: OrgPage\n\n* body of OrgPage\n");

const env = {
  ...process.env,
  TINE_GRAPH: GRAPH,
  XDG_DATA_HOME: `${TMP}/xdg/data`, XDG_CONFIG_HOME: `${TMP}/xdg/config`, XDG_CACHE_HOME: `${TMP}/xdg/cache`,
  WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_COMPOSITING_MODE: "1", LIBGL_ALWAYS_SOFTWARE: "1", GDK_BACKEND: "x11",
};
// Old editor: it stays until 0.11; the typed letters must hold in both.
if (KIND === "textarea") seedClassicEditorProfile({ ...env, E2E_CLASSIC_PROFILE: "1" });

let target, driver, browser;
async function start() {
  target = await startWebdriverApplication(APP, env, NATIVE_PORT);
  const log = fs.openSync(`${TMP}/tauri-driver.log`, "a");
  driver = spawn(process.env.TAURI_DRIVER || "tauri-driver", webdriverServerArgs(DRIVER_PORT, NATIVE_PORT, process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"),
    { env: target.env, stdio: ["ignore", log, log], detached: true });
  await sleep(2500);
  browser = await remote({ hostname: "127.0.0.1", port: DRIVER_PORT, path: "/", logLevel: "error", connectionRetryCount: 1,
    connectionRetryTimeout: 60_000, capabilities: tauriCapabilities(APP, "default", process.platform, target.debuggerAddress) });
  await ensureMainWindow(browser);
  await browser.$(".ls-block, .journal-title, .page-title").waitForExist({ timeout: 40_000 });
  await sleep(1500);
  // A notice on screen takes the first Escape for itself.
  await browser.execute(() => document.querySelectorAll(".toast button").forEach((button) => { if (button.textContent.trim() === "×") button.click(); }));
}
async function stop() {
  try { await browser?.deleteSession(); } catch {}
  try { process.kill(-driver.pid, "SIGKILL"); } catch {}
  try { await stopWebdriverApplication(target); } catch {}
  await sleep(1000);
}

const type = async (text, gap = 100) => { for (const key of text) { await browser.keys(key); await sleep(gap); } };
const open = async (name) => { await openPageByName(browser, name); await sleep(600); };
/** Put the caret at the end of the properties, on a new line. */
async function editProperties() {
  await browser.$(".page-properties .prop-row").click();
  await browser.$(editorSelector(".page-blocks")).waitForExist({ timeout: 5000 });
  const text = await editorText(browser, ".page-blocks");
  await selectEditor(browser, text.length, text.length, ".page-blocks");
  await browser.keys(["Shift", "Enter"]);
}
/** The properties editor is open, focused, with the caret after `title:: <title>`. */
async function assertTyping(title, label) {
  const state = await browser.execute(() => {
    const element = document.activeElement;
    const view = element?.cmTile?.root?.view;
    if (element instanceof HTMLTextAreaElement) return { text: element.value, caret: element.selectionStart };
    return view ? { text: view.state.doc.toString(), caret: view.state.selection.main.head } : null;
  });
  assert.ok(state, `${label}: the editor lost the caret`);
  assert.equal(state.text, `x:: y\ntitle:: ${title}`, `${label}: the editor's text`);
  assert.equal(state.caret, state.text.length, `${label}: the caret`);
}
async function assertPage(expected, label) {
  await browser.waitUntil(async () => (await currentPageTitle(browser)) === expected, { timeout: 8000, timeoutMsg: `${label}: page is not ${expected}` });
}
const fileHas = (file, title, label) => assert.ok(read(file).includes(`title:: ${title}\n`), `${label}: ${file} holds ${JSON.stringify(read(file))}`);

const word = "abcdefghijklmnopqrstuvwxyzabcdefghijklmn";
const cases = {
  async noPause() {
    await open("Run");
    await editProperties();
    await type(`title:: ${word}`);
    await sleep(2500);
    await assertTyping(word, "40 letters without a pause");
    assert.equal(await currentPageTitle(browser), "Run");
    fileHas("pages/Run.md", word, "40 letters");
    await blurEditor(browser, ".page-blocks");
    await assertPage(word, "left");
  },
  async threePauses() {
    await open("Pauses");
    await editProperties();
    await type("title:: ");
    const title = "gj to tj".repeat(5);
    for (let part = 0; part < 4; part++) {
      await type(title.slice(part * 10, part * 10 + 10));
      if (part < 3) await sleep(3000);
      await assertTyping(title.slice(0, part * 10 + 10).trimEnd() + (title.slice(0, part * 10 + 10).endsWith(" ") ? " " : ""), `pause ${part}`);
    }
    await sleep(2500);
    fileHas("pages/Pauses.md", title, "three pauses");
    await blurEditor(browser, ".page-blocks");
    await assertPage(title, "left");
  },
  async otherPagesName() {
    for (const [page, other] of [["Loaded", "Shown"], ["Unloaded", "Hidden"]]) {
      if (page === "Loaded") await open(other);
      await open(page);
      await editProperties();
      await type(`title:: ${other}`);
      await sleep(3000);
      await assertTyping(other, `paused on ${other}`);
      assert.equal(await currentPageTitle(browser), page);
      await type("rse");
      await sleep(2500);
      await assertTyping(`${other}rse`, `typed past ${other}`);
      await blurEditor(browser, ".page-blocks");
      await assertPage(`${other}rse`, "left");
    }
  },
  async orgPanel() {
    await open("OrgPage");
    for (let i = 1; i <= 10; i++) {
      await browser.$("[data-page-actions-trigger]").click();
      const item = await browser.$('[data-page-action-id="page-properties"]');
      await item.waitForExist({ timeout: 5000 });
      await item.click();
      await browser.$(".page-props-panel").waitForExist({ timeout: 5000 });
      const index = await browser.execute(() => [...document.querySelectorAll(".page-props-panel .pp-field")]
        .findIndex((field) => field.querySelector(".pp-label")?.textContent?.trim() === "Display title"));
      const input = (await browser.$$(".page-props-panel .pp-field .pp-input"))[index];
      await input.setValue(`Org ${i}`);
      await browser.keys("Enter");
      await sleep(500);
      if (await browser.$(".page-props-panel").isExisting()) await browser.keys("Escape");
      await sleep(2000);
      const shown = await browser.execute(() => document.body.textContent);
      assert.ok(!/Couldn.t open this page/.test(shown), `change ${i}: the page left the screen`);
      await assertPage(`Org ${i}`, `change ${i}`);
    }
  },
  async leaving() {
    for (const how of LEAVES) {
      const from = `L-${how}`, to = `New ${how}`;
      await open(from);
      if (how === "tab") {
        // A second tab behind this one, from the sidebar's favorite.
        await browser.execute(() => [...document.querySelectorAll(".nav-page")].find((item) => item.textContent?.includes("L-tab"))
          ?.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 1 })));
        await sleep(700);
        assert.equal(await browser.execute(() => document.querySelectorAll(".tab-bar .tab").length), 2, "a second tab");
        // Visited once: a tab never shown still holds the favorite's written name.
        await browser.keys(["Control", "PageDown"]);
        await assertPage(from, "the second tab");
        await browser.keys(["Control", "PageUp"]);
        await assertPage(from, "back on the first tab");
      }
      await editProperties();
      await type(`title:: ${to}`);
      await sleep(1500);
      assert.equal(await currentPageTitle(browser), from, `${how}: renamed before leaving`);
      if (how === "click") await (await browser.$$(".page-blocks .ls-block .block-content-wrapper")).at(-1).click();
      // A completion list takes Escape and the arrows for itself: close it first.
      if ((how === "escape" || how === "arrow") && await browser.$(".autocomplete, .ac-popup").isExisting()) {
        await browser.keys("Escape");
        await sleep(300);
      }
      if (how === "escape") await browser.keys("Escape");
      if (how === "arrow") await browser.keys("ArrowDown");
      if (how === "page") await openPageByName(browser, "Shown");
      if (how === "tab") await browser.keys(["Control", "PageDown"]);
      await sleep(2500);
      if (how === "tab") await browser.keys(["Control", "PageUp"]);
      if (how === "page") await open(to);
      await sleep(700);
      await assertPage(to, how);
      fileHas(`pages/${from}.md`, to, how);
      const names = await browser.execute(() => ({
        body: document.body.textContent,
        tabs: [...document.querySelectorAll(".tab-title")].map((tab) => tab.textContent?.trim()),
      }));
      assert.ok(!names.body.includes(from), `${how}: the old name is still shown (tab, Recent, sidebar or favorites)`);
      assert.ok(names.body.includes(to), `${how}: the new name is not shown`);
      console.log(`  left by ${how}: tabs ${JSON.stringify(names.tabs)}`);
    }
    const config = read("logseq/config.edn");
    for (const how of LEAVES) assert.equal(config.split(`"New ${how}"`).length - 1, how === "click" ? 2 : 1, `favorites and home once: ${config}`);
    assert.ok(!config.includes('"L-'), `old names in config: ${config}`);
  },
  async outsideAndRemoved() {
    await open("Outside");
    put("pages/Outside.md", "title:: From outside\nx:: y\n\n- body of Outside\n");
    await assertPage("From outside", "changed by another program");
    await open("Removed");
    await editProperties();
    await type("title:: Titled");
    await blurEditor(browser, ".page-blocks");
    await assertPage("Titled", "titled");
    await browser.$(".page-properties .prop-row").click();
    await browser.$(editorSelector(".page-blocks")).waitForExist({ timeout: 5000 });
    const text = await editorText(browser, ".page-blocks");
    await selectEditor(browser, "x:: y".length, text.length, ".page-blocks");
    await browser.keys("Backspace");
    await sleep(2500);
    assert.equal(await currentPageTitle(browser), "Titled", "renamed before leaving");
    await blurEditor(browser, ".page-blocks");
    await assertPage("Removed", "title removed");
  },
  async killed() {
    await open("Killed");
    await editProperties();
    await type("title:: Half typ");
    await sleep(2500);
    // The whole process group at once: nothing gets to close or save.
    process.kill(-driver.pid, "SIGKILL");
    await stop();
    fileHas("pages/Killed.md", "Half typ", "killed");
    await start();
    await open("Half typ");
    assert.ok((await browser.execute(() => document.body.textContent)).includes("second row"));
  },
};

const failed = [];
try {
  await start();
  for (const name of (process.env.E2E_CASES || Object.keys(cases).join(" ")).split(" ")) {
    try {
      await cases[name]();
      console.log(`PASS ${KIND} ${name}`);
    } catch (error) {
      failed.push(name);
      console.log(`FAIL ${KIND} ${name}: ${String(error.message).slice(0, 600)}`);
      // A failed case leaves unknown focus and tabs; the next one starts clean.
      await stop();
      await start();
    }
  }
} finally {
  await stop();
}
if (failed.length) process.exitCode = 1;
console.log(failed.length ? `FAILED: ${failed.join(" ")}` : `ALL PASS ${KIND}`);
process.exit(process.exitCode || 0);
