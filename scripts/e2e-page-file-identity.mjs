// QC1: real page menu after an external namespace-file deletion, with the watcher running.
// Run under xvfb-run; TINE_APP must name the candidate binary.
import { spawn } from "node:child_process";
import assert from "node:assert/strict";
import fs from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { remote } from "webdriverio";
import { currentPageTitle, openPageByLink, openPageByName } from "./lib/e2e-navigation.mjs";
import { answerNativeDialog, nativeDialogWindows } from "./lib/e2e-native-dialog.mjs";
import { blurEditor, editorSelector, editorText, selectEditor } from "./lib/e2e-block-editor.mjs";

const root = fs.mkdtempSync(join(tmpdir(), "tine-qc1-identity-"));
const graph = `${root}/graph`;
for (const dir of ["pages", "journals", "logseq"]) fs.mkdirSync(`${graph}/${dir}`, { recursive: true });
for (const dir of ["data", "config", "cache"]) fs.mkdirSync(`${root}/xdg/${dir}`, { recursive: true });
fs.writeFileSync(`${graph}/logseq/config.edn`, '{:file/name-format :triple-lowbar :journal/page-title-format "yyyy_MM_dd"}\n');
fs.writeFileSync(`${graph}/pages/Example___Namespace.md`, "- namespace body\n");
fs.writeFileSync(`${graph}/pages/Clean___Namespace.md`, "- clean body\n");
fs.writeFileSync(`${graph}/pages/Untouched.md`, "- sibling survives\n");
// GH #978: two files claim "XX1"; the top-level file opens for the name.
const twinKept = "tags:: 笔记\n\n- 子文件夹里的副本\n";
fs.mkdirSync(`${graph}/pages/笔记集`);
fs.writeFileSync(`${graph}/pages/XX1.md`, "- top-level copy\n");
fs.writeFileSync(`${graph}/pages/笔记集/XX1.md`, twinKept);
const canonicalFile = `${graph}/pages/Foo.md`;
const twinFile = `${graph}/pages/x.md`;
const twinText = "title:: Foo\n\n- Twin body\n";
fs.writeFileSync(canonicalFile, "icon:: canon\n\n- Canonical body\n");
fs.writeFileSync(twinFile, twinText);
fs.writeFileSync(`${graph}/pages/Name Links.md`, "- Follow [[Foo]]\n- Start [[Missing]]\n");
const latePages = [
  { name: "Late Menu", file: "pages/Late Menu.md", entry: "actions" },
  { name: "2026_11_04", file: "journals/2026_11_04.md", entry: "title", journal: true },
  { name: "Late Link", file: "pages/Late Link.md", entry: "link" },
];
fs.writeFileSync(`${graph}/pages/Late Links.md`, latePages.map(({ name }) => `- [[${name}]]\n`).join(""));
const retireFile = `${graph}/pages/Retire.md`;
fs.writeFileSync(retireFile, "- Retire this file from [[Retire Link]]\n");
fs.writeFileSync(`${graph}/pages/Retire Link.md`, "- Follow [[Retire]]\n");
const env = { ...process.env, TINE_GRAPH: graph, XDG_DATA_HOME: `${root}/xdg/data`,
  XDG_CONFIG_HOME: `${root}/xdg/config`, XDG_CACHE_HOME: `${root}/xdg/cache`,
  WEBKIT_DISABLE_DMABUF_RENDERER: "1", LIBGL_ALWAYS_SOFTWARE: "1",
  WEBKIT_DISABLE_COMPOSITING_MODE: "1", GDK_BACKEND: "x11" };
const port = Number(process.env.E2E_DRIVER_PORT || 4490);
const log = fs.openSync(`${root}/driver.log`, "w");
const driver = spawn(process.env.TAURI_DRIVER || `${process.env.CARGO_HOME}/bin/tauri-driver`,
  ["--port", String(port), "--native-port", String(port + 1), "--native-driver",
    process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"],
  { env, stdio: ["ignore", log, log], detached: true });
let browser;
const main = ".main-content";
const mainBody = () => browser.execute(() => document.querySelector(".main-content .page-blocks")?.textContent ?? "");
const action = (id) => browser.$(`[data-page-action-id="${id}"]`);
const fooLink = ".main-content a.page-ref[data-ref='foo']";

async function openNameLinkMenu(link = fooLink) {
  await browser.$(link).waitForExist();
  await browser.execute(selector => document.querySelector(selector).dispatchEvent(new MouseEvent("contextmenu", {
    bubbles: true, cancelable: true, button: 2, clientX: 300, clientY: 200,
  })), link);
  await action("open").waitForExist();
}

async function exerciseEmptyDeleteConfirmation() {
  const unexpected = [];
  for (const { name, file, entry, journal } of latePages) {
    await openPageByName(browser, "Late Links");
    await openPageByLink(browser, name);
    const path = `${graph}/${file}`;
    assert.ok(!fs.existsSync(path), `${name} should open without a file`);
    if (entry === "actions") {
      await browser.$(`${main} [data-page-actions-trigger]`).click();
    } else if (entry === "title") {
      await openNameLinkMenu(`${main} .page-title`);
    } else {
      await openPageByName(browser, "Late Links");
      await openNameLinkMenu(`${main} a.page-ref[data-ref="${name.toLowerCase()}"]`);
    }
    const remove = action(journal ? "delete-journal" : "delete-page");
    await remove.waitForExist();
    await remove.click();
    await browser.waitUntil(() => nativeDialogWindows(env).length > 0, {
      timeout: 8_000, timeoutMsg: `${entry}: deletion prompt did not open`,
    });
    const body = `- Text from another writer for ${name}\n`;
    fs.writeFileSync(path, body);
    await answerNativeDialog("yes", { env });
    await browser.waitUntil(async () => !fs.existsSync(path) || await browser.execute(() =>
      [...document.querySelectorAll(".toast-error")].some(toast => toast.textContent.includes("target changed"))),
    { timeout: 8_000, timeoutMsg: `${entry}: Delete did not refuse a changed target` });
    if (!fs.existsSync(path)) unexpected.push(`${entry} trashed ${file}`);
    else assert.equal(fs.readFileSync(path, "utf8"), body);
    await browser.execute(() => document.querySelectorAll(".toast-close").forEach(button => button.click()));
  }
  assert.deepEqual(unexpected, []);
  for (const trash of [".recycle", ".tine-trash"]) assert.ok(!fs.existsSync(`${graph}/logseq/${trash}`));
  console.log("PASS page actions, journal title and link Delete keep files created during confirmation");

  await openPageByLink(browser, "Late Link");
  await browser.waitUntil(async () => (await mainBody()).includes("Text from another writer for Late Link"), {
    timeout: 8_000, timeoutMsg: "the file kept by Delete did not open",
  });
  await openPageByName(browser, "Late Links");
  await openNameLinkMenu(`${main} a.page-ref[data-ref="late link"]`);
  await action("delete-page").click();
  await answerNativeDialog("yes", { env });
  await browser.waitUntil(() => !fs.existsSync(`${graph}/pages/Late Link.md`), {
    timeout: 8_000, timeoutMsg: "a fresh confirmation did not delete the file the view held",
  });
  console.log("PASS link Delete succeeds once the new file is the held target");
}

async function exerciseLinkDeleteRetirement() {
  await browser.$(".nav-all-pages-open").click();
  const row = browser.$('.all-pages-open[title="pages/Retire.md"]');
  await row.waitForExist();
  await row.click();
  const pinned = '[data-pane-id="main"]';
  const ref = `${pinned} a.page-ref[data-ref='retire link']`;
  await browser.$(ref).waitForExist();
  await browser.execute(selector => document.querySelector(selector).dispatchEvent(new MouseEvent("click", {
    bubbles: true, cancelable: true, altKey: true,
  })), ref);
  await openNameLinkMenu('.pane-leaf:not([data-pane-id="main"]) a.page-ref[data-ref="retire"]');
  assert.equal(await browser.$(`${pinned} .page-title`).getText(), "Retire");
  await action("delete-page").click();
  await answerNativeDialog("yes", { env });
  await browser.waitUntil(() => !fs.existsSync(retireFile), { timeout: 8_000, timeoutMsg: "link Delete did not remove Retire.md" });
  await browser.waitUntil(() => browser.execute(selector => {
    const pane = document.querySelector(selector);
    return pane && ![...pane.querySelectorAll(".tab-title")].some(tab => tab.textContent.trim() === "Retire");
  }, `.pane-leaf${pinned}`), { timeout: 8_000, timeoutMsg: "link Delete left an exact route to Retire.md in the other pane" });
  assert.equal(fs.readFileSync(`${graph}/pages/Retire Link.md`, "utf8"), "- Follow [[Retire]]\n");
  console.log("PASS link Delete retires the exact-path route in the other pane");
}

async function warmTwin() {
  await browser.$(".nav-all-pages-open").click();
  const row = browser.$('.all-pages-open[title="pages/x.md"]');
  await row.waitForExist();
  await row.click();
  await browser.waitUntil(async () => (await mainBody()).includes("Twin body"), { timeout: 8_000, timeoutMsg: "All Pages did not show x.md" });
  // The actual file menu advertises exact deletion once the conflict inventory has settled.
  await browser.execute(() => document.querySelector(".page-title").dispatchEvent(new MouseEvent("contextmenu", {
    bubbles: true, cancelable: true, clientX: 300, clientY: 200,
  })));
  await action("delete-file").waitForExist();
  await browser.keys("Escape");
  await openPageByName(browser, "Name Links");
  await browser.$(fooLink).waitForExist();
}

async function editFirstBlock(scope = main) {
  await browser.$(`${scope} .page-blocks .block-content`).click();
  await browser.$(editorSelector(scope)).waitForExist();
}

async function expectCanonical(scope) {
  await browser.waitUntil(async () => browser.execute(selector =>
    document.querySelector(selector)?.textContent.includes("Canonical body"), scope),
  { timeout: 5_000, timeoutMsg: `resolver body missing from ${scope}` });
}

async function exerciseNameIdentity() {
  const failures = [];
  const check = async (label, run) => {
    try { await run(); console.log(`PASS name identity: ${label}`); }
    catch (error) { failures.push(`${label}: ${error.message}; main body ${JSON.stringify(await mainBody())}`); }
  };
  await check("link click writes and reloads the resolver's file", async () => {
    await warmTwin();
    await openPageByLink(browser, "Foo");
    await editFirstBlock();
    const length = (await editorText(browser, main)).length;
    await selectEditor(browser, length, length, main);
    await browser.keys(" revised");
    await blurEditor(browser, main);
    await browser.waitUntil(() => [canonicalFile, twinFile].some(file => fs.readFileSync(file, "utf8").includes(" revised")),
      { timeout: 8_000, timeoutMsg: "edit did not reach either claimant" });
    assert.ok(fs.readFileSync(canonicalFile, "utf8").includes("Canonical body revised"), "edit was not saved in Foo.md");
    assert.equal(fs.readFileSync(twinFile, "utf8"), twinText);
    await openPageByName(browser, "Name Links");
    await openPageByName(browser, "Foo");
    await browser.waitUntil(async () => (await mainBody()).includes("Canonical body revised"),
      { timeout: 8_000, timeoutMsg: "the saved edit did not render after reopening Foo" });
  });
  for (const keys of [["Control", "o"], ["Control", "Shift", "o"]]) {
    await check(keys.join("+"), async () => {
      await warmTwin();
      await editFirstBlock();
      const linkOffset = (await editorText(browser, main)).indexOf("[[Foo]]");
      assert.ok(linkOffset >= 0);
      await selectEditor(browser, linkOffset + 3, linkOffset + 3, main);
      await browser.keys(keys);
      try {
        await expectCanonical(keys.includes("Shift") ? ".right-sidebar .rs-item-body" : ".main-content .page-blocks");
      } finally {
        if (keys.includes("Shift")) await browser.execute(() => document.querySelector(".rs-item .rs-close")?.click());
      }
    });
  }
  await check("link menu Open shows the resolver's file", async () => {
    await warmTwin();
    await openNameLinkMenu();
    await action("open").click();
    await expectCanonical(".main-content .page-blocks");
  });
  await check("link menu Rename and Delete refuse the shared name", async () => {
    await warmTwin();
    const originals = [canonicalFile, twinFile].map(file => fs.readFileSync(file, "utf8"));
    await openNameLinkMenu();
    await action("rename-page").click();
    await browser.$(".ctx-rename-name").setValue("Renamed Foo");
    await browser.keys("Enter");
    await browser.waitUntil(() => browser.execute(() => [...document.querySelectorAll(".toast")]
      .some(toast => toast.textContent.includes("claim the same page"))), { timeout: 8_000, timeoutMsg: "Rename did not report the duplicate name" });
    assert.deepEqual([canonicalFile, twinFile].map(file => fs.readFileSync(file, "utf8")), originals);
    await openNameLinkMenu();
    await browser.$('[data-page-action-id^="delete-"]').click();
    await answerNativeDialog("yes", { env });
    await browser.waitUntil(async () => !fs.existsSync(twinFile) || !fs.existsSync(canonicalFile)
      || await browser.execute(() => [...document.querySelectorAll(".toast")]
        .some(toast => toast.textContent.includes("Delete failed"))), { timeout: 8_000, timeoutMsg: "Delete did not resolve" });
    assert.ok(fs.existsSync(twinFile), "Delete removed the loaded pages/x.md");
    assert.ok(fs.existsSync(canonicalFile), "Delete removed the resolver's pages/Foo.md");
    assert.deepEqual([canonicalFile, twinFile].map(file => fs.readFileSync(file, "utf8")), originals);
  });
  await browser.execute(() => document.querySelector(".ctx-overlay")?.click());
  await check("new page keeps its body on first save", async () => {
    await openPageByName(browser, "Name Links");
    await openPageByLink(browser, "Missing");
    await editFirstBlock();
    await browser.keys("New page text");
    await blurEditor(browser, main);
    const file = `${graph}/pages/Missing.md`;
    await browser.waitUntil(() => fs.existsSync(file) && fs.readFileSync(file, "utf8").includes("New page text"),
      { timeout: 8_000, timeoutMsg: "new page was not saved" });
    await browser.waitUntil(async () => (await mainBody()).includes("New page text"), { timeout: 8_000 });
  });
  if (failures.length) throw new Error(failures.join("\n"));
}

try {
  // Driver readiness is observed, not assumed from a delay.
  const deadline = Date.now() + 10_000;
  while (true) {
    try { if ((await fetch(`http://127.0.0.1:${port}/status`)).ok) break; } catch {}
    if (Date.now() > deadline) throw new Error("driver did not become ready");
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  browser = await remote({ hostname: "127.0.0.1", port, path: "/", logLevel: "error",
    capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true,
      "tauri:options": { application: process.env.TINE_APP } }, connectionRetryCount: 0 });
  await browser.$(".ls-block, .page-title").waitForExist({ timeout: 30_000 });
  await exerciseEmptyDeleteConfirmation();
  await openPageByName(browser, "Example/Namespace");
  await browser.$(".nav-first-level.nav-section-toggle:not([data-sidebar-section])").click();
  await browser.waitUntil(async () => browser.execute(() =>
    [...document.querySelectorAll(".ns-node-label")].some((e) => e.textContent.trim() === "Example")),
    { timeout: 8_000, timeoutMsg: "seed namespace was not visible" });
  // Original report: a clean external deletion retires the abandoned namespace.
  await openPageByName(browser, "Clean/Namespace");
  fs.unlinkSync(`${graph}/pages/Clean___Namespace.md`);
  await browser.waitUntil(async () => (await currentPageTitle(browser)) !== "Clean/Namespace"
    && await browser.execute(() => ![...document.querySelectorAll(".ns-node-label")]
      .some((e) => e.textContent.trim() === "Clean")),
    { timeout: 8_000, timeoutMsg: "clean external deletion left an abandoned namespace" });
  await openPageByName(browser, "Example/Namespace");
  // The menu snapshots a path; external removal can retire its route during confirmation.
  await browser.execute(() => document.querySelector(".page-title")
    .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true,
      clientX: 300, clientY: 200 })));
  await browser.$('[data-page-action-id="delete-page"]').waitForExist();
  await browser.execute(() => document.querySelector('[data-page-action-id="delete-page"]').click());
  fs.unlinkSync(`${graph}/pages/Example___Namespace.md`);
  await browser.waitUntil(async () => browser.execute(() =>
    ![...document.querySelectorAll(".ns-node-label")].some((e) => e.textContent.trim() === "Example")),
    { timeout: 8_000, timeoutMsg: "external deletion left a ghost namespace in the sidebar" });
  console.log("PASS external deletion: namespace inventory retires while confirmation is open");
  await answerNativeDialog("yes", { env });
  await browser.waitUntil(async () => browser.execute(() =>
    [...document.querySelectorAll(".toast")].some((e) => e.textContent.includes("Deleted"))),
    { timeout: 8_000, timeoutMsg: "GH #620: page-menu deletion of the externally deleted namespace failed" });
  if ((await currentPageTitle(browser)) === "Example/Namespace") throw new Error("deleted page remains routed");
  if (fs.existsSync(`${graph}/pages/Example___Namespace.md`)) throw new Error("deleted namespace was recreated");
  if (fs.readFileSync(`${graph}/pages/Untouched.md`, "utf8") !== "- sibling survives\n") throw new Error("sibling changed");
  console.log("PASS GH #620: watcher deletion followed by page-menu deletion retires the page without writing siblings");
  // GH #978: the page menu of one twin deletes exactly that file.
  await browser.execute(() => document.querySelectorAll(".toast").forEach((e) => e.remove()));
  await openPageByName(browser, "XX1");
  await browser.execute(() => document.querySelector(".page-title")
    .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true,
      clientX: 300, clientY: 200 })));
  await browser.$('[data-page-action-id="delete-file"]').waitForExist({ timeout: 8_000,
    timeoutMsg: "GH #978: the twin page's menu does not offer Delete file" });
  const label = await browser.execute(() => document.querySelector('[data-page-action-id="delete-file"]').textContent);
  if (!label.includes("pages/XX1.md")) throw new Error(`GH #978: Delete file names the wrong file: ${label}`);
  await browser.execute(() => document.querySelector('[data-page-action-id="delete-file"]').click());
  await answerNativeDialog("yes", { env });
  await browser.waitUntil(async () => browser.execute(() =>
    [...document.querySelectorAll(".toast")].some((e) => e.textContent.includes("Deleted") && e.textContent.includes("pages/XX1.md"))),
    { timeout: 8_000, timeoutMsg: "GH #978: deleting one twin file failed" });
  if (fs.existsSync(`${graph}/pages/XX1.md`)) throw new Error("GH #978: the deleted twin file remains");
  if (fs.readFileSync(`${graph}/pages/笔记集/XX1.md`, "utf8") !== twinKept) throw new Error("GH #978: the kept twin changed");
  // The name now opens the remaining file, and its menu deletes by name again.
  await openPageByName(browser, "XX1");
  await browser.waitUntil(async () => browser.execute(() =>
    [...document.querySelectorAll(".ls-block")].some((e) => e.textContent.includes("子文件夹里的副本"))),
    { timeout: 8_000, timeoutMsg: "GH #978: the name does not open the remaining file" });
  await browser.execute(() => document.querySelector(".page-title")
    .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true,
      clientX: 300, clientY: 200 })));
  await browser.waitUntil(async () => browser.execute(() => !!document.querySelector('[data-page-action-id="delete-page"]')
    && !document.querySelector('[data-page-action-id="delete-file"]')),
    { timeout: 8_000, timeoutMsg: "GH #978: the name conflict did not clear" });
  console.log("PASS GH #978: the page menu deletes one twin file and leaves the other byte-identical");
  await browser.keys("Escape");
  await exerciseNameIdentity();
  await exerciseLinkDeleteRetirement();
} catch (error) {
  console.error(String(error));
  if (browser) {
    console.error(await browser.execute(() => ({ titles: [...document.querySelectorAll(".page-title")].map((e) => e.textContent),
      messages: [...document.querySelectorAll(".toast, .conflict-bar")].map((e) => e.textContent) })));
  }
  process.exitCode = 1;
} finally {
  await Promise.race([browser?.deleteSession().catch(() => {}), new Promise((resolve) => setTimeout(resolve, 3000))]);
  try { process.kill(-driver.pid, "SIGKILL"); } catch {}
  fs.closeSync(log);
  console.log(`QC1 artifacts: ${root}`);
}
