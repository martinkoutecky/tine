// Real-app journey: a title typed into a page's properties is typed to its end,
// and when the user leaves them the page is renamed once, as the title bar
// renames it: file, links, favorites and home. No save before that names the
// page anew, the editor stays, and so does the typing in a body block entered
// right after the properties.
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
import { installAccountHome } from "./lib/e2e-account-home.mjs";
import { answerNativeDialog, nativeDialogWindows } from "./lib/e2e-native-dialog.mjs";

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
for (const name of ["Run", "Pauses", "Loaded", "Unloaded", "Shown", "Hidden", "Outside", "Killed", "Closed", "Merged", "Into", "Side",
  ...LEAVES.map((n) => `L-${n}`), ...BODY.map((n) => `B-${n}`)]) {
  put(`pages/${name}.md`, PLAIN);
}
// The sidebar shows a page's properties when they are its first bullet.
put("pages/Side.md", "- x:: y\n- second row\n");
// Its heading in Shown's Linked References opens a card that has a name and no file.
put("pages/Referrer.md", "- x:: y\n- see [[Shown]]\n");
// Every way of leaving, and the title bar, renames a page this one names in every form.
const NAMING = (name) => `- [[${name}]] and #[[${name}]]\n  ${name.toLowerCase()}:: v\n- [[${name}/Below]]\n`;
const NAMER = (name) => `Naming ${name.replace("L-", "by ")}`;
const RENAMED = [...LEAVES.map((n) => [`L-${n}`, `New ${n}`]), ["Bar", "New bar"]];
for (const [name] of RENAMED) {
  put(`pages/${NAMER(name)}.md`, NAMING(name));
  put(`pages/${name}___Below.md`, `- of [[${name}]]\n`);
}
put("pages/Bar.md", PLAIN);
put("pages/Naming Fresh.md", "- see [[Fresh]]\n");
put("pages/Naming Killed.md", NAMING("Killed"));
put("pages/Linked.md", `x:: y\n\n${Array.from({ length: 60 }, (_, i) => `- line ${i}${i % 10 === 3 ? " [[Linked]]" : ""}`).join("\n")}\n`);
put("pages/OrgPage.org", "#+title: OrgPage\n\n* body of OrgPage\n");

// A rename needs the graph's owner lock, which stands in the account's home.
installAccountHome(TMP);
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
  await browser.$(".ls-block, .journal-title, .page-title").waitForExist({ timeout: 40_000 }).catch(async () => {
    assert.fail(`no page after a start: ${JSON.stringify(await browser.execute(() => document.body.textContent?.slice(0, 500)))}`);
  });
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
    assert.fail(`${label}: page is ${JSON.stringify(await currentPageTitle(browser))}, not ${expected}; focus ${JSON.stringify(await focusedEditor())}; toasts ${JSON.stringify(await browser.execute(() => [...document.querySelectorAll(".toast")].map((toast) => toast.textContent)))}; shown ${JSON.stringify(shown)}`);
  }
}
/** The save comes on its own time: wait for it. */
async function fileContains(file, text, label) {
  const holds = () => fs.existsSync(`${GRAPH}/${file}`) && read(file);
  for (const until = Date.now() + 8000; !(holds() || "").includes(text) && Date.now() < until;) await sleep(100);
  assert.ok((holds() || "").includes(text), `${label}: ${file} holds ${JSON.stringify(holds())}`);
}
/** The page's file has its name, which needs no title line then, as after a rename in the title bar. */
const fileHas = async (file, label) => {
  await fileContains(file, "- ", label);
  assert.ok(!read(file).includes("title::"), `${label}: ${file} holds ${JSON.stringify(read(file))}`);
};
const gone = (file) => !fs.existsSync(`${GRAPH}/${file}`);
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
    await assertPage("Run", "while typing");
    assert.ok(!read("pages/Run.md").includes(word), "a save wrote the unfinished title");
    await blurEditor(browser, ".page-blocks");
    await assertPage(word, "left");
    await fileHas(`pages/${word}.md`, "40 letters");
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
    await assertPage("Pauses", "while typing");
    await blurEditor(browser, ".page-blocks");
    await assertPage(title, "left");
    await fileHas(`pages/${title}.md`, "three pauses");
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
      await fileHas(`pages/${to}.md`, how);
      await fileContains(`pages/${to}.md`, word, how);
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
      assert.deepEqual(nativeDialogWindows(env), [], `asked while typing ${other}`);
      await closeCompletion();
      await browser.keys(["Shift", "Enter"]);
      await type("y:: z");
      await sleep(2500);
      assert.equal(read(`pages/${other}.md`), PLAIN, `${other} changed`);
      // Not by a blur: the native question before took the X focus, and a window without it keeps its editor.
      await closeCompletion();
      await browser.keys("Escape");
      await answerNativeDialog("no", { env });
      await assertPage(page, `${other} declined`);
      await fileContains(`pages/${page}.md`, "y:: z", "the other property");
      await sleep(1500);
      assert.equal(read(`pages/${other}.md`), PLAIN, `${other} changed`);
      assert.equal(read(`pages/${page}.md`), "x:: y\ny:: z\n\n- first row\n- second row\n", `${page}`);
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
      await fileHas(`pages/${to}.md`, how);
      // A notice about a property key names the page it was.
      await dismissNotices();
      const names = await browser.execute(() => ({
        body: document.body.textContent,
        listed: [...document.querySelectorAll(".tab-title, .nav-page")].map((item) => item.textContent?.trim()),
      }));
      console.log(`  left by ${how}: ${JSON.stringify(names.listed)}`);
      assert.ok(!names.body.includes(from), `${how}: the old name is still shown (tab, Recent, sidebar or favorites): ${names.body.slice(Math.max(0, names.body.indexOf(from) - 80), names.body.indexOf(from) + 60)}`);
      assert.ok(!names.listed.some((name) => name?.endsWith("Ne")), `${how}: a half typed name is left`);
      assert.ok(names.body.includes(to), `${how}: the new name is not shown`);
    }
    await open("Bar");
    await browser.execute(() => document.querySelector("h1.page-title").dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, view: window })));
    await browser.$(".page-title-input").waitForExist({ timeout: 5000 });
    await browser.execute(() => {
      const input = document.querySelector(".page-title-input");
      input.focus();
      input.value = "New bar";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    });
    await assertPage("New bar", "title bar");
    await fileContains("pages/Naming Bar.md", "[[New bar]]", "title bar");
    const written = (from, to) => Object.fromEntries([[`${to}`, `pages/${to}.md`], ["below", `pages/${to}___Below.md`], ["naming", `pages/${NAMER(from)}.md`]]
      .map(([label, file]) => [label === to ? "page" : label, read(file).replaceAll(to, "TO").replaceAll(to.toLowerCase().replaceAll(" ", "-"), "to-key")]));
    const bar = written("Bar", "New bar");
    console.log(`  title bar wrote ${JSON.stringify(bar)}`);
    for (const how of LEAVES) {
      const typed = written(`L-${how}`, `New ${how}`);
      assert.equal(typed.page, bar.page, `${how}: the page`);
      assert.deepEqual({ ...typed, page: "" }, { ...bar, page: "" }, `${how}: links as the title bar writes them`);
      assert.ok(gone(`pages/L-${how}.md`) && gone(`pages/L-${how}___Below.md`), `${how}: the old files`);
    }
    const config = read("logseq/config.edn");
    for (const how of LEAVES) assert.equal(config.split(`"New ${how}"`).length - 1, how === "click" ? 2 : 1, `favorites and home once: ${config}`);
    assert.ok(!config.includes('"L-') && !config.includes('"Ne"'), `old names in config: ${config}`);
  },
  async outsideAndRemoved() {
    await open("Outside");
    put("pages/Outside.md", "title:: From outside\nx:: y\n\n- body of Outside\n");
    await assertPage("From outside", "changed by another program");
    await browser.$(".page-properties .prop-row").click();
    await browser.$(editorSelector(".page-blocks")).waitForExist({ timeout: 5000 });
    const text = await editorText(browser, ".page-blocks");
    assert.equal(text, "title:: From outside\nx:: y", "the properties");
    await selectEditor(browser, 0, text.indexOf("x::"), ".page-blocks");
    await browser.keys("Backspace");
    await sleep(2500);
    assert.equal((await focusedEditor())?.text, "x:: y", "removed: the editor stays");
    await blurEditor(browser, ".page-blocks");
    // Without a title the page has its file's name.
    await assertPage("Outside", "title removed");
    await sleep(2500);
    assert.equal(read("pages/Outside.md"), "x:: y\n\n- body of Outside\n", "the line stays removed");
  },
  async sidebar() {
    await open("Shown");
    await browser.execute(() => [...document.querySelectorAll(".nav-page")].find((item) => item.textContent?.trim().endsWith("Side"))
      ?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true })));
    const first = ".right-sidebar .ls-block .block-content-wrapper";
    await browser.$(first).waitForExist({ timeout: 5000 });
    await editProperties(".right-sidebar", first);
    await type(`title:: ${word}2`);
    await sleep(2500);
    await assertTyping(`${word}2`, "in the sidebar");
    assert.ok(!read("pages/Side.md").includes(word), "a save wrote the unfinished title");
    await closeCompletion();
    await browser.keys("Escape");
    await fileHas(`pages/${word}2.md`, "sidebar");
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
    await closeCompletion();
    await browser.keys("Escape");
    await fileHas("pages/gj to tj abcdefghijklmnopqrst.md", "card without a file");
  },
  async back() {
    // Back from another page shows the renamed one.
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
    await open("Shown");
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
    assert.equal(read("pages/Killed.md"), PLAIN, "killed: the page has its old name");
    assert.equal(read("pages/Naming Killed.md"), NAMING("Killed"), "killed: no link changed");
    await start();
    // The typed letters are there again, and the page is renamed as if they had been left.
    await fileHas("pages/Half typ.md", "started again");
    await fileContains("pages/Naming Killed.md", "[[Half typ]] and #[[Half typ]]", "started again");
    assert.ok(gone("pages/Killed.md"), "one file");
    await open("Half typ");
    assert.ok((await browser.execute(() => document.body.textContent)).includes("second row"));
  },
  async fresh() {
    // A page without a file, and nothing in it but the title.
    await open("Naming Fresh");
    await browser.$(".page-blocks .page-ref").click();
    await assertPage("Fresh", "followed a link");
    await browser.$(".page-blocks .ls-block .block-content-wrapper, .page-blocks .ls-block").click();
    await browser.$(editorSelector(".page-blocks")).waitForExist({ timeout: 5000 });
    await type("title:: Fresh name");
    await sleep(1500);
    await closeCompletion();
    await browser.keys("Escape");
    await assertPage("Fresh name", "a page without a file");
    await fileContains("pages/Naming Fresh.md", "[[Fresh name]]", "a page without a file");
  },
  async keptByMerge() {
    // As the title bar merges: the other properties come along, and no line of the title is left over.
    await open("Merged");
    await editProperties();
    await type("title:: Into");
    await sleep(1500);
    await closeCompletion();
    await browser.keys("Escape");
    await answerNativeDialog("yes", { env });
    await assertPage("Into", "merged");
    await sleep(1500);
    assert.equal(read("pages/Into.md"), "x:: y\n\n- first row\n- second row\n-\n  x:: y\n- first row\n- second row\n", "the merged page");
  },
  async closed() {
    await open("Closed");
    await editProperties();
    await type("title:: Closed well");
    await sleep(1500);
    // The caret still stands in the properties: the window's own close.
    await browser.execute(() => window.__TAURI__?.window?.getCurrentWindow?.().close() ?? window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }));
    await sleep(5000);
    await stop();
    assert.equal(read("pages/Closed.md"), PLAIN, "closed: the page has its old name");
    await start();
    await fileContains("pages/Closed well.md", "x:: y", "started again");
    assert.ok(gone("pages/Closed.md"), "one file");
    await open("Closed well");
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
