// QC1: real page menu after an external namespace-file deletion, with the watcher running.
// Run under xvfb-run; TINE_APP must name the candidate binary.
import { spawn } from "node:child_process";
import fs from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { remote } from "webdriverio";
import { currentPageTitle, openPageByName } from "./lib/e2e-navigation.mjs";
import { answerNativeDialog } from "./lib/e2e-native-dialog.mjs";
import { blurEditor, editorSelector, editorText, selectEditor } from "./lib/e2e-block-editor.mjs";
import { assertAppLease, installAccountHome } from "./lib/e2e-account-home.mjs";

const root = fs.mkdtempSync(join(tmpdir(), "tine-qc1-identity-"));
const graph = `${root}/graph`;
for (const dir of ["pages", "journals", "logseq", "assets"]) fs.mkdirSync(`${graph}/${dir}`, { recursive: true });
for (const dir of ["data", "config", "cache"]) fs.mkdirSync(`${root}/xdg/${dir}`, { recursive: true });
fs.writeFileSync(`${graph}/logseq/config.edn`, '{:file/name-format :triple-lowbar :journal/page-title-format "yy-MM-dd"}\n');
fs.writeFileSync(`${graph}/pages/Example___Namespace.md`, "- namespace body\n");
fs.writeFileSync(`${graph}/pages/Clean___Namespace.md`, "- clean body\n");
fs.writeFileSync(`${graph}/pages/Untouched.md`, "- sibling survives\n");
const linkSource = "- [[Write target]] [[ZZ Link Decoy]]\n";
const linkDecoy = "alias:: Write target\nicon:: Decoy-icon\n\n- neighboring alias claimant\n";
fs.writeFileSync(`${graph}/pages/Link Source.md`, linkSource);
fs.writeFileSync(`${graph}/pages/Link Target.md`, "alias:: Write target\n\n- before link edit\n");
fs.writeFileSync(`${graph}/pages/ZZ Link Decoy.md`, linkDecoy);
fs.writeFileSync(`${graph}/pages/Journal Links.md`, "- [[2026_11_02]] [[Earlier]] [[notes]]\n");
fs.writeFileSync(`${graph}/journals/1926_11_02.md`, "alias:: Earlier\nicon:: Earlier-icon\n\n- Earlier journal body\n");
fs.writeFileSync(`${graph}/journals/2026_11_02.md`, "icon:: ![](../assets/mark.png)\n\n- Exact journal body\n");
const nonDateJournal = "icon:: Journal-only-icon\n\n- Non-date journal body\n";
fs.writeFileSync(`${graph}/journals/notes.md`, nonDateJournal);
fs.writeFileSync(`${graph}/assets/mark.png`, Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aFOkAAAAASUVORK5CYII=", "base64"));
// GH #978: two files claim "XX1"; the top-level file opens for the name.
const twinKept = "tags:: 笔记\n\n- 子文件夹里的副本\n";
fs.mkdirSync(`${graph}/pages/笔记集`);
fs.writeFileSync(`${graph}/pages/XX1.md`, "- top-level copy\n");
fs.writeFileSync(`${graph}/pages/笔记集/XX1.md`, twinKept);
const account = installAccountHome(root);
const env = { ...process.env, TINE_GRAPH: graph, XDG_DATA_HOME: `${root}/xdg/data`,
  XDG_CONFIG_HOME: `${root}/xdg/config`, XDG_CACHE_HOME: `${root}/xdg/cache`,
  WEBKIT_DISABLE_DMABUF_RENDERER: "1", LIBGL_ALWAYS_SOFTWARE: "1",
  WEBKIT_DISABLE_COMPOSITING_MODE: "1", GDK_BACKEND: "x11" };
const confirmDelete = () => answerNativeDialog("yes", { env, expectedTitle: "Tine" });
const port = Number(process.env.E2E_DRIVER_PORT || 4490);
const log = fs.openSync(`${root}/driver.log`, "w");
const driver = spawn(process.env.TAURI_DRIVER || `${process.env.CARGO_HOME}/bin/tauri-driver`,
  ["--port", String(port), "--native-port", String(port + 1), "--native-driver",
    process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"],
  { env, stdio: ["ignore", log, log], detached: true });
let browser;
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
  await assertAppLease(account);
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
  await confirmDelete();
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
  await confirmDelete();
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

  const openWriteTarget = async () => {
    await openPageByName(browser, "Link Source");
    const link = await browser.$('.page-blocks a[data-ref="write target"]');
    await link.waitForExist();
    await link.click();
  };
  await openPageByName(browser, "Link Source");
  await browser.waitUntil(() => browser.execute(() =>
    document.querySelector('.page-blocks a[data-ref="zz link decoy"] .page-ref-icon')?.textContent === "Decoy-icon"),
    { timeoutMsg: "The neighboring alias declarer's direct link did not display its icon" });
  if (await browser.$('.page-blocks a[data-ref="write target"] .page-ref-icon').isExisting()) {
    throw new Error("The alias displays the icon of the file that the link does not open");
  }
  console.log("PASS the alias link displays the selected file's icon");
  await openWriteTarget();
  await browser.waitUntil(async () => (await currentPageTitle(browser)) === "Link Target", { timeoutMsg: "The alias did not open its original file" });
  await browser.$(".page-blocks .block-content").click();
  await browser.$(editorSelector(".page-blocks")).waitForExist();
  const before = await editorText(browser, ".page-blocks");
  await selectEditor(browser, 0, before.length, ".page-blocks");
  await browser.keys("after link edit");
  await blurEditor(browser, ".page-blocks");
  const hasSavedEdit = (path) => fs.existsSync(path) && fs.readFileSync(path, "utf8").includes("- after link edit\n");
  await browser.waitUntil(() => hasSavedEdit(`${graph}/pages/Link Target.md`), { timeoutMsg: "The link target's file did not receive the edit" });
  await openWriteTarget();
  await browser.waitUntil(async () => (await currentPageTitle(browser)) === "Link Target"
    && (await browser.$(".page-blocks").getText()).includes("after link edit"), { timeoutMsg: "Reopening the alias did not show the saved edit" });

  await browser.execute(() => document.querySelector("h1.page-title")
    .dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, view: window })));
  await browser.waitUntil(() => browser.execute(() => document.activeElement?.matches(".page-title-input")), { timeoutMsg: "The page title editor did not receive focus" });
  await browser.keys("Renamed Link Target");
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await currentPageTitle(browser)) === "Renamed Link Target"
    && hasSavedEdit(`${graph}/pages/Renamed Link Target.md`) && !fs.existsSync(`${graph}/pages/Link Target.md`), { timeoutMsg: "Rename did not move the edited file" });
  await openWriteTarget();
  await browser.waitUntil(async () => (await currentPageTitle(browser)) === "Renamed Link Target", { timeoutMsg: "The alias did not reopen the renamed file" });
  await browser.execute(() => document.querySelector(".page-title")
    .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 300, clientY: 200 })));
  const deletePage = await browser.$('[data-page-action-id="delete-page"]');
  await deletePage.waitForClickable();
  await deletePage.click();
  await confirmDelete();
  await browser.waitUntil(async () => !fs.existsSync(`${graph}/pages/Renamed Link Target.md`)
    && (await currentPageTitle(browser)) !== "Renamed Link Target", { timeoutMsg: "Delete did not retire the reopened file" });
  if (fs.readFileSync(`${graph}/pages/Link Source.md`, "utf8") !== linkSource
      || fs.readFileSync(`${graph}/pages/ZZ Link Decoy.md`, "utf8") !== linkDecoy
      || fs.readFileSync(`${graph}/pages/Untouched.md`, "utf8") !== "- sibling survives\n") {
    throw new Error("An operation from the link wrote a neighboring file");
  }
  console.log("PASS edit, rename and delete from a page reached through an alias keep the same file identity");

  const linkTo = name => `.page-blocks a[data-ref="${name}"]`;
  const shift = async selector => {
    await browser.$(selector).waitForDisplayed();
    await browser.execute(target => document.querySelector(target).dispatchEvent(
      new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true })), selector);
  };
  const shows = (selector, text) => browser.waitUntil(async () => browser.execute(
    (target, value) => document.querySelector(target)?.textContent.includes(value), selector, text),
    { timeoutMsg: `${selector} did not show ${text}` });
  await openPageByName(browser, "Journal Links");
  await browser.$(`${linkTo("2026_11_02")} img[data-page-image-icon]`).waitForExist({
    timeoutMsg: "The cold exact-date link did not show its file's relative image",
  });
  await shift(linkTo("2026_11_02"));
  await shows(".rs-item-body", "Exact journal body");
  await browser.$(".rs-item .rs-close").click();
  await browser.$(linkTo("2026_11_02")).click();
  await shows(".page-blocks", "Exact journal body");

  await openPageByName(browser, "Journal Links");
  await shift(linkTo("earlier"));
  await shows(".rs-item-body", "Earlier journal body");
  await shows(".rs-item-title", "Earlier-icon");
  await browser.$(".rs-item .rs-close").click();
  await browser.$(".nav-all-pages-open").click();
  await browser.$(".all-pages-journals input").click();
  await shows('.all-pages-open[title="journals/1926_11_02.md"]', "Earlier-icon");
  await browser.$(".all-pages-filter").setValue("notes");
  await shift('.all-pages-open[title="journals/notes.md"]');
  await shows(".rs-item-body", "Non-date journal body");
  await openPageByName(browser, "Journal Links");
  await shift(linkTo("notes"));
  await browser.waitUntil(() => browser.execute(() => {
    const item = document.querySelector(".rs-item");
    return !!item?.querySelector(".rs-item-body .ls-block") && !item.textContent.includes("Non-date journal body")
      && !item.textContent.includes("Journal-only-icon");
  }), { timeoutMsg: "The ordinary sidebar link did not show a blank page" });
  if (fs.readFileSync(`${graph}/journals/notes.md`, "utf8") !== nonDateJournal || fs.existsSync(`${graph}/pages/notes.md`)) {
    throw new Error("Opening the ordinary sidebar link changed graph files");
  }
  await browser.$(".rs-item-body .block-content").click();
  await browser.$(editorSelector(".rs-item-body")).waitForExist();
  await browser.keys("Ordinary sidebar note");
  await blurEditor(browser, ".rs-item-body");
  const ordinaryPath = `${graph}/pages/notes.md`;
  await browser.waitUntil(() => fs.existsSync(ordinaryPath) && fs.readFileSync(ordinaryPath, "utf8").includes("- Ordinary sidebar note"),
    { timeoutMsg: "Editing from the ordinary sidebar link did not save its own page" });
  if (fs.readFileSync(`${graph}/journals/notes.md`, "utf8") !== nonDateJournal) {
    throw new Error("Editing the ordinary sidebar link changed the journal");
  }
  console.log("PASS exact date and pinned alias keep their bodies and icons, and the warm ordinary link saves to its own file");
} catch (error) {
  console.error(error?.stack ?? String(error));
  if (browser) {
    console.error(await browser.execute(() => ({ titles: [...document.querySelectorAll(".page-title")].map((e) => e.textContent),
      links: [...document.querySelectorAll(".page-blocks a[data-ref]")].map((e) => e.getAttribute("data-ref")),
      files: [...document.querySelectorAll(".all-pages-open")].map((e) => e.title),
      blocks: document.querySelector(".page-blocks")?.textContent,
      messages: [...document.querySelectorAll(".toast, .conflict-bar")].map((e) => e.textContent) })));
    await browser.saveScreenshot(join(root, "failure.png")).catch(() => {});
  }
  process.exitCode = 1;
} finally {
  await Promise.race([browser?.deleteSession().catch(() => {}), new Promise((resolve) => setTimeout(resolve, 3000))]);
  try { process.kill(-driver.pid, "SIGKILL"); } catch {}
  fs.closeSync(log);
  console.log(`QC1 artifacts: ${root}`);
}
