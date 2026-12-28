// Real-app journey: a title typed into a page's properties is typed to its end.
// Every automatic save gives the page the name it then has, and the same file
// under a new name is no navigation: the editor stays, and so does the typing
// in a body block entered right after the properties.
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
const BODY = ["enter", "click", "arrow"];
const PLAIN = "x:: y\n\n- first row\n- second row\n";
put("logseq/config.edn", `{:file/name-format :triple-lowbar\n :favorites [${LEAVES.map((n) => `"L-${n}"`).join(" ")} "Side"]\n :default-home {:page "L-click"}}\n`);
for (const name of ["Run", "Pauses", "Loaded", "Unloaded", "Shown", "Hidden", "Outside", "Removed", "Killed", "Side",
  ...LEAVES.map((n) => `L-${n}`), ...BODY.map((n) => `B-${n}`)]) {
  put(`pages/${name}.md`, PLAIN);
}
// The sidebar shows a page's properties when they are its first bullet.
put("pages/Side.md", "- x:: y\n- second row\n");
// Its heading in Shown's Linked References opens a card that has a name and no file.
put("pages/Referrer.md", "- x:: y\n- see [[Shown]]\n");
put("pages/Linked.md", `x:: y\n\n${Array.from({ length: 60 }, (_, i) => `- line ${i}${i % 10 === 3 ? " [[Linked]]" : ""}`).join("\n")}\n`);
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
  const answers = () => fetch(`http://127.0.0.1:${DRIVER_PORT}/status`).then((reply) => reply.ok, () => false);
  for (const until = Date.now() + 15_000; !(await answers());) {
    assert.ok(Date.now() < until, "the WebDriver server did not start");
    await sleep(100);
  }
  browser = await remote({ hostname: "127.0.0.1", port: DRIVER_PORT, path: "/", logLevel: "error", connectionRetryCount: 1,
    connectionRetryTimeout: 60_000, capabilities: tauriCapabilities(APP, "default", process.platform, target.debuggerAddress) });
  await ensureMainWindow(browser);
  await browser.$(".ls-block, .journal-title, .page-title").waitForExist({ timeout: 40_000 });
  await sleep(1500);
  await dismissNotices();
}
// A notice on screen takes the first Escape for itself.
const dismissNotices = () => browser.execute(() => document.querySelectorAll(".toast button")
  .forEach((button) => { if (button.textContent.trim() === "×") button.click(); }));
async function stop() {
  try { await browser?.deleteSession(); } catch {}
  try { process.kill(-driver.pid, "SIGKILL"); } catch {}
  try { await stopWebdriverApplication(target); } catch {}
  await sleep(1000);
}

const type = async (text, gap = 100) => { for (const key of text) { await browser.keys(key); await sleep(gap); } };
const open = async (name) => { await openPageByName(browser, name); await sleep(600); };
/** Put the caret at the end of the properties, on a new line. */
async function editProperties(scope = ".page-blocks", row = ".page-properties .prop-row") {
  await browser.$(row).click();
  await browser.$(editorSelector(scope)).waitForExist({ timeout: 5000 });
  const text = await editorText(browser, scope);
  await selectEditor(browser, text.length, text.length, scope);
  await browser.keys(["Shift", "Enter"]);
}
const focusedEditor = () => browser.execute(() => {
  const element = document.activeElement;
  const view = element?.cmTile?.root?.view;
  if (element instanceof HTMLTextAreaElement) return { text: element.value, caret: element.selectionStart };
  return view ? { text: view.state.doc.toString(), caret: view.state.selection.main.head } : null;
});
/** The properties editor is open, focused, with the caret after `title:: <title>`. */
async function assertTyping(title, label) {
  const state = await focusedEditor();
  assert.ok(state, `${label}: the editor lost the caret`);
  assert.equal(state.text, `x:: y\ntitle:: ${title}`, `${label}: the editor's text`);
  assert.equal(state.caret, state.text.length, `${label}: the caret`);
}
async function assertPage(expected, label) {
  try {
    await browser.waitUntil(async () => (await currentPageTitle(browser)) === expected, { timeout: 8000 });
  } catch {
    const shown = await browser.execute(() => document.querySelector(".main-content")?.textContent?.slice(0, 200));
    assert.fail(`${label}: page is ${JSON.stringify(await currentPageTitle(browser))}, not ${expected}; focus ${JSON.stringify(await focusedEditor())}; shown ${JSON.stringify(shown)}`);
  }
}
/** The save comes on its own time: wait for it. */
async function fileContains(file, text, label) {
  for (const until = Date.now() + 8000; !read(file).includes(text) && Date.now() < until;) await sleep(100);
  assert.ok(read(file).includes(text), `${label}: ${file} holds ${JSON.stringify(read(file))}`);
}
const fileHas = (file, title, label) => fileContains(file, `title:: ${title}\n`, label);
/** A completion list takes Escape and the arrows for itself: close it first. It can open a moment after the last key. */
async function closeCompletion() {
  const list = browser.$(".autocomplete, .ac-popup");
  const opened = await list.waitForExist({ timeout: 400, interval: 50 }).catch(() => false);
  if (!opened) return;
  await browser.keys("Escape");
  await list.waitForExist({ reverse: true, timeout: 5000 });
}

const word = "abcdefghijklmnopqrstuvwxyzabcdefghijklmn";
const cases = {
  async noPause() {
    await open("Run");
    await editProperties();
    await type(`title:: ${word}`);
    await sleep(2500);
    await assertTyping(word, "40 letters without a pause");
    await assertPage(word, "named while typing");
    await fileHas("pages/Run.md", word, "40 letters");
  },
  async threePauses() {
    await open("Pauses");
    await editProperties();
    await type("title:: ");
    const title = "gj to tj".repeat(5);
    for (let part = 0; part < 4; part++) {
      await type(title.slice(part * 10, part * 10 + 10));
      if (part < 3) await sleep(3000);
      await assertTyping(title.slice(0, part * 10 + 10), `pause ${part}`);
    }
    await sleep(2500);
    await assertPage(title, "named while typing");
    await fileHas("pages/Pauses.md", title, "three pauses");
  },
  async bodyAfterLeaving() {
    for (const how of BODY) {
      const from = `B-${how}`, to = `Body ${how}`;
      await open(from);
      await editProperties();
      await type(`title:: ${to}`, 30);
      // Leave at once, so that the save that renames comes while typing below.
      if (how === "enter") {
        await closeCompletion();
        await browser.keys(["Shift", "Enter"]);
        await browser.keys("Enter");
      }
      if (how === "click") await (await browser.$$(".page-blocks .ls-block .block-content-wrapper")).at(-1).click();
      if (how === "arrow") {
        await closeCompletion();
        await browser.keys("ArrowDown");
      }
      await sleep(100);
      await browser.keys("End");
      await type(word);
      await sleep(2500);
      const focused = await focusedEditor();
      assert.ok(focused?.text.includes(word), `${how}: the body editor holds ${JSON.stringify(focused)}`);
      await assertPage(to, how);
      await fileHas(`pages/${from}.md`, to, how);
      await fileContains(`pages/${from}.md`, word, how);
    }
  },
  async otherPagesName() {
    for (const [page, other] of [["Loaded", "Shown"], ["Unloaded", "Hidden"]]) {
      if (page === "Loaded") await open(other);
      await open(page);
      await dismissNotices();
      await editProperties();
      await type(`title:: ${other}`);
      await sleep(3000);
      await assertTyping(other, `paused on ${other}`);
      // Another save that wants the same taken name: the notice is not repeated.
      await closeCompletion();
      await browser.keys(["Shift", "Enter"]);
      await type("y:: z");
      await sleep(2500);
      const notices = await browser.execute(() => [...document.querySelectorAll(".toast")].map((toast) => toast.textContent));
      console.log(`  notices past ${other}: ${JSON.stringify(notices)}`);
      assert.ok(notices.length <= 1, `notices: ${JSON.stringify(notices)}`);
      assert.equal((await focusedEditor())?.text, `x:: y\ntitle:: ${other}\ny:: z`, `typed past ${other}`);
      assert.equal(read(`pages/${other}.md`), PLAIN, `${other} changed`);
      assert.equal(read(`pages/${page}.md`), `x:: y\ntitle:: ${other}\ny:: z\n\n- first row\n- second row\n`, `${page}`);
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
      await type(`title:: Ne`);
      await sleep(1500);
      await type(to.slice(2));
      await sleep(1500);
      if (how === "click") await (await browser.$$(".page-blocks .ls-block .block-content-wrapper")).at(-1).click();
      if (how === "escape" || how === "arrow") await closeCompletion();
      if (how === "escape") await browser.keys("Escape");
      if (how === "arrow") await browser.keys("ArrowDown");
      if (how === "page") await openPageByName(browser, "Shown");
      if (how === "tab") await browser.keys(["Control", "PageDown"]);
      await sleep(2500);
      if (how === "tab") await browser.keys(["Control", "PageUp"]);
      if (how === "page") await open(to);
      await sleep(700);
      await assertPage(to, how);
      await fileHas(`pages/${from}.md`, to, how);
      const names = await browser.execute(() => ({
        body: document.body.textContent,
        listed: [...document.querySelectorAll(".tab-title, .nav-page")].map((item) => item.textContent?.trim()),
      }));
      console.log(`  left by ${how}: ${JSON.stringify(names.listed)}`);
      assert.ok(!names.body.includes(from), `${how}: the old name is still shown (tab, Recent, sidebar or favorites)`);
      assert.ok(!names.listed.some((name) => name?.endsWith("Ne")), `${how}: a half typed name is left`);
      assert.ok(names.body.includes(to), `${how}: the new name is not shown`);
    }
    const config = read("logseq/config.edn");
    for (const how of LEAVES) assert.equal(config.split(`"New ${how}"`).length - 1, how === "click" ? 2 : 1, `favorites and home once: ${config}`);
    assert.ok(!config.includes('"L-') && !config.includes('"Ne"'), `old names in config: ${config}`);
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
    await assertPage("Removed", "title removed");
    assert.equal((await focusedEditor())?.text, "x:: y", "removed: the editor stays");
  },
  async sidebar() {
    await open("Shown");
    await browser.execute(() => [...document.querySelectorAll(".nav-page")].find((item) => item.textContent?.trim().endsWith("Side"))
      ?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true })));
    const first = ".right-sidebar .ls-block .block-content-wrapper";
    await browser.$(first).waitForExist({ timeout: 5000 });
    await editProperties(".right-sidebar", first);
    await type(`title:: ${word}`);
    await sleep(2500);
    await assertTyping(word, "in the sidebar");
    await fileHas("pages/Side.md", word, "sidebar");
  },
  async sidebarFromReferences() {
    // Opened by a heading in Linked References the card has only a name, no file.
    await open("Shown");
    await browser.waitUntil(() => browser.execute(() => [...document.querySelectorAll(".linked-references *")]
      .some((item) => item.children.length === 0 && item.textContent?.trim() === "Referrer")), { timeout: 10_000, timeoutMsg: "no Referrer heading in Linked References" });
    await browser.execute(() => {
      const title = [...document.querySelectorAll(".linked-references *")].find((item) => item.children.length === 0 && item.textContent?.trim() === "Referrer");
      title.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
    });
    const first = ".right-sidebar .rs-item:first-child .ls-block .block-content-wrapper";
    await browser.waitUntil(() => browser.execute(() => document.querySelector(".right-sidebar .rs-item-title")?.textContent?.trim() === "Referrer"), { timeout: 5000 });
    await browser.$(first).waitForExist({ timeout: 5000 });
    await editProperties(".right-sidebar .rs-item:first-child", first);
    await type("title:: ");
    for (const part of ["gj to tj ", "abcdefghij", "klmnopqrst"]) {
      await type(part);
      await sleep(2500);
    }
    await assertTyping("gj to tj abcdefghijklmnopqrst", "in a card opened from Linked References");
    await fileHas("pages/Referrer.md", "gj to tj abcdefghijklmnopqrst", "card without a file");
  },
  async back() {
    // The old name is an empty page now, and Back from it shows the renamed one.
    await open("Linked");
    await browser.execute(() => { document.querySelector(".main-content").scrollTop = 0; });
    await editProperties();
    await type("title:: Renamed");
    await sleep(2500);
    await blurEditor(browser, ".page-blocks");
    await assertPage("Renamed", "titled");
    await browser.execute(() => { document.querySelector(".main-content").scrollTop = 600; });
    await sleep(700);
    const place = await browser.execute(() => document.querySelector(".main-content").scrollTop);
    assert.ok(place > 200, `scrolled to ${place} of ${await browser.execute(() => { const e = document.querySelector(".main-content"); return `${e.scrollHeight}/${e.clientHeight}`; })}`);
    await open("Linked");
    await assertPage("Linked", "the old name");
    assert.ok(!(await browser.execute(() => document.querySelector(".page-blocks").textContent)).includes("line 5"), "an empty page");
    await browser.keys(["Alt", "ArrowLeft"]);
    await assertPage("Renamed", "Back");
    await sleep(1000);
    assert.ok((await browser.execute(() => document.querySelector(".page-blocks").textContent)).includes("line 5"), "Back shows the page's text");
    const again = await browser.execute(() => document.querySelector(".main-content").scrollTop);
    assert.ok(Math.abs(again - place) < 60, `scroll place ${again}, was ${place}`);
  },
  async killed() {
    await open("Killed");
    await editProperties();
    await type("title:: Half typ");
    await sleep(2500);
    // The whole process group at once: nothing gets to close or save.
    process.kill(-driver.pid, "SIGKILL");
    await stop();
    await fileHas("pages/Killed.md", "Half typ", "killed");
    await start();
    await open("Half typ");
    assert.ok((await browser.execute(() => document.body.textContent)).includes("second row"));
  },
};

const failed = [];
try {
  await start();
  for (const name of (process.env.E2E_CASES || Object.keys(cases).join(" ")).split(" ")) {
    const began = Date.now();
    const took = () => `${((Date.now() - began) / 1000).toFixed(1)} s`;
    try {
      await cases[name]();
      console.log(`PASS ${KIND} ${name} (${took()})`);
    } catch (error) {
      failed.push(name);
      console.log(`FAIL ${KIND} ${name} (${took()}): ${String(error.message).slice(0, 600)}`);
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
