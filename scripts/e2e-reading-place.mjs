// K21 real-layout harness, round 4. See README for the separate fresh sessions.
//   xvfb-run -a -s "-screen 0 1920x1080x24" env TINE_APP=<debug or release tine built with custom-protocol> \
//     node scripts/e2e-reading-place.mjs > cells.tsv
// Prints one TSV line per cell: cell, before row/offset, after row/offset, delta (px), held (|delta| <= 1), note.
// The reader's row is measured by the rule, not by any implementation: the open editor when one is focused in the
// scroller, else the first row whose top is at or below the scroller's top. A row is a [data-block-id] block, or in
// Search a [data-query-result] hit, or in unlinked references a .reference-excerpt-row (keyed by data-reference-block).
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { remote } from "webdriverio";
import { startWebdriverApplication, stopWebdriverApplication, tauriCapabilities, webdriverServerArgs } from "./e2e-capabilities.mjs";
import { accountHomeFixture, assertAppLease } from "./lib/e2e-account-home.mjs";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { openJournals, openPageByName } from "./lib/e2e-navigation.mjs";
import { editorSelector } from "./lib/e2e-block-editor.mjs";

const mode = process.argv[2] ?? "main";
const root = path.resolve(import.meta.dirname, "..");
const app = process.env.TINE_APP || path.join(root, "target/release/tine");
const driverPort = +(process.env.E2E_DRIVER_PORT || 4760);
const nativePort = +(process.env.E2E_NATIVE_PORT || 4761);
const run = fs.mkdtempSync(path.join(os.tmpdir(), "tine-k21-"));
const out = process.env.E2E_ARTIFACT_DIR || run;
const graph = path.join(run, "graph");
for (const dir of ["logseq", "pages", "journals"]) fs.mkdirSync(path.join(graph, dir), { recursive: true });
fs.writeFileSync(path.join(graph, "logseq/config.edn"), mode==="tall" ? '{:tine/guide-announced? true :shortcuts {:ui/toggle-code-block-wrap "mod+alt+w"}}\n' : "{:tine/guide-announced? true}\n");
const line = (i, what) => `- ${what} ${i} ${"reading text that wraps a little in the pane ".repeat(1 + (i % 3))}\n` + (["loss","back","forward"].includes(mode) ? `\t- Remove ${what} ${i}\n` : "");
const long = Array.from({length:500}, (_, i) => line(i, "WinRow")).join("");
fs.writeFileSync(path.join(graph, "pages/LongWindowed.md"), long);
const READING = Array.from({ length: 160 }, (_, i) => line(i, "Row")).join("");
fs.writeFileSync(path.join(graph, "pages/Reading.md"), mode === "up" ? long : READING);
fs.writeFileSync(path.join(graph, "pages/Away.md"), "- A small destination\n");
fs.writeFileSync(path.join(graph, "pages/Short.md"), Array.from({ length: 6 }, (_, i) => `- Short row ${i}\n`).join(""));
fs.writeFileSync(path.join(graph, "pages/Topic.md"), Array.from({ length: 12 }, (_, i) => line(i, "Own")).join(""));
// 40 mentions: under the linked-references collapse threshold (50), so the section draws expanded.
for (let s = 0; s < 40; s++) fs.writeFileSync(path.join(graph, `pages/Source ${s}.md`),
  `- Mention ${s}/0 of [[Topic]] with some words ${"to read in the references ".repeat(1 + (s % 3))}\n`);
// Search: 25 pages with 3 hits each (75 rows in the Search tab).
const needle = (s, n) => Array.from({ length: n }, (_, j) => `- findmeunique ${s}/${j} ${"words around the hit ".repeat(1 + (j % 2))}\n`).join("");
for (let s = 0; s < 25; s++) fs.writeFileSync(path.join(graph, `pages/Needle ${String(s).padStart(2, "0")}.md`), needle(s, 3));
// Unlinked references: 40 pages that name Quokka in plain text.
fs.writeFileSync(path.join(graph, "pages/Quokka.md"), Array.from({ length: 4 }, (_, i) => line(i, "Own")).join(""));
const plain = (s, n) => Array.from({ length: n }, (_, j) => `- Saw a Quokka ${s}/${j} with words ${"to read in the excerpt ".repeat(1 + (s % 3))}\n`).join("");
for (let s = 0; s < 40; s++) fs.writeFileSync(path.join(graph, `pages/Plain ${String(s).padStart(2, "0")}.md`), plain(s, 1));
// The right sidebar: a page that links the reading page.
fs.writeFileSync(path.join(graph, "pages/Hub.md"), "- see [[Reading]] in the sidebar\n");
fs.writeFileSync(path.join(graph, "pages/Tasks.md"), "- {{query (task TODO)}}\n" +
  Array.from({ length: 30 }, (_, i) => line(i, "Tail")).join(""));
for (let s = 0; s < 30; s++) fs.writeFileSync(path.join(graph, `pages/Task ${s}.md`),
  Array.from({ length: 5 }, (_, j) => `- TODO Task ${s}/${j} with words to read\n`).join(""));
const today = new Date();
const dayFile = d => `${d.getFullYear()}_${String(d.getMonth() + 1).padStart(2, "0")}_${String(d.getDate()).padStart(2, "0")}.md`;
const days = Array.from({ length: 20 }, (_, k) => new Date(today.getFullYear(), today.getMonth(), today.getDate() - k));
days.forEach((d, k) => (!["history","days"].includes(mode) || k!==1) && fs.writeFileSync(path.join(graph, "journals", dayFile(d)),
  mode === "up" && !k ? long : Array.from({ length: 12 }, (_, j) => line(j, `Day${k} note`)).join("")));

if (mode === "tall") for (const n of [55,100]) {
  const block = lines => "- ```js\n  " + lines.join("\n  ") + "\n  ```\n";
  const above = block(Array(8).fill("// " + "long code line ".repeat(28))).repeat(8);
  fs.writeFileSync(path.join(graph,"pages/Tall"+n+".md"), above + block(Array.from({length:n},(_,i)=>"// TALL "+i)) +
    (n===100 ? "\t- Child below fold\n" : ""));
}
const fileOf=name=>path.join(graph,"pages",name+".md");
const foldText=closed=>"- Fold here\n"+(closed?"  collapsed:: true\n":"")+Array.from({length:25},(_,i)=>"\t- Child "+i+" words\n").join("")+Array.from({length:50},(_,i)=>line(i,"Row")).join("");
const tasks=n=>Array.from({length:n},(_,i)=>"- TODO Extra task "+i+"\n").join("");
if(["more","fold"].includes(mode)) {
  fs.writeFileSync(fileOf("Folding"),foldText(true));
  fs.writeFileSync(fileOf("FoldDisk"),foldText(true));
  fs.writeFileSync(fileOf("EmbedSrc"),"- Embedded 0\n");
  fs.writeFileSync(fileOf("Embedding"),"- {{embed [[EmbedSrc]]}}\n"+READING);
  fs.writeFileSync(fileOf("AAA Extra"),tasks(1));
  fs.writeFileSync(fileOf("Hub"),"- [[Reading]] and [[Embedding]]\n");
  fs.writeFileSync(fileOf("TopicSmall"),"- Topic body\n");
  for(let i=0;i<30;i++)fs.writeFileSync(fileOf("Small "+i),"- [[TopicSmall]] source "+i+"\n");
}
let slowServer;
let slowPort = 0;
let slowReqs = 0;
if (mode === "restore") {
  slowServer = http.createServer((req, res) => {
    slowReqs++;
    setTimeout(() => {
      res.writeHead(200, {
        "Content-Type": "image/svg+xml",
        "Cache-Control": "no-store, no-cache, must-revalidate, max-age=0",
        "Pragma": "no-cache",
        "Expires": "0",
        "Access-Control-Allow-Origin": "*",
      });
      res.end('<svg xmlns="http://www.w3.org/2000/svg" width="400" height="1600"><rect width="400" height="1600" fill="#88a"/></svg>');
    }, 750);
  });
  await new Promise(resolve => slowServer.listen(0, "127.0.0.1", resolve));
  slowPort = slowServer.address().port;
  fs.writeFileSync(fileOf("BodyPlusRefs"), Array.from({ length: 25 }, (_, i) => line(i, "BodyRow")).join(""));
  for (let i = 0; i < 35; i++) fs.writeFileSync(fileOf(`RefSrc ${String(i).padStart(2, "0")}`),
    `- Backlink ${i} to [[BodyPlusRefs]] with words ${"for scroll range below body ".repeat(1 + (i % 3))}\n`);
  fs.writeFileSync(fileOf("BigEmbed"), Array.from({ length: 45 }, (_, i) => line(i, "EmbedLine")).join(""));
  fs.writeFileSync(fileOf("BodyPlusEmbed"), Array.from({ length: 25 }, (_, i) => line(i, "EBodyRow")).join("") + "- {{embed [[BigEmbed]]}}\n");
  fs.writeFileSync(fileOf("SlowImgShort"), `- ![slow](http://127.0.0.1:${slowPort}/slow.svg?v=1)\n` +
    Array.from({ length: 10 }, (_, i) => line(i, "ShortAfterImg")).join(""));
  fs.writeFileSync(fileOf("SlowImgDel"), `- ![slow](http://127.0.0.1:${slowPort}/slow2.svg?v=1)\n` +
    Array.from({ length: 10 }, (_, i) => line(i, "DelAfterImg")).join(""));
}
const fixture = accountHomeFixture(run, out, {
  ...process.env, TINE_GRAPH: graph,
  XDG_DATA_HOME: path.join(run, "data"), XDG_CONFIG_HOME: path.join(run, "config"), XDG_CACHE_HOME: path.join(run, "cache"),
  WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_COMPOSITING_MODE: "1", LIBGL_ALWAYS_SOFTWARE: "1", GDK_BACKEND: "x11",
});
const launcher = await startWebdriverApplication(app, fixture.env, nativePort, "k21");
const log = fs.openSync(path.join(out, "driver.log"), "w");
const driver = spawn(process.env.TAURI_DRIVER || "tauri-driver",
  webdriverServerArgs(driverPort, nativePort, process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"),
  { env: launcher.env, stdio: ["ignore", log, log], detached: true });

// In-page: the reader's row by the rule. Returns { id, offset, editor, scrollTop } or null.
const KINDS = { block: ["[data-block-id]", "data-block-id"], hit: ["[data-query-result]", "data-query-result"],
  excerpt: [".reference-excerpt-row", "data-reference-block"] };
const PLACE = `(sel, rows, key) => {
  const sc = document.querySelector(sel); if (!sc) return null;
  const { top, bottom } = sc.getBoundingClientRect();
  const ed = document.activeElement;
  if (ed && sc.contains(ed) && ed.matches('textarea, [contenteditable="true"]')) {
    const row = ed.closest('[data-block-id]');
    return { id: row?.getAttribute('data-block-id') ?? 'editor', offset: Math.round(ed.getBoundingClientRect().top - top), editor: true, scrollTop: Math.round(sc.scrollTop) };
  }
  for (const row of sc.querySelectorAll(rows)) {
    const r = row.getBoundingClientRect();
    if (r.height > 0 && r.top >= top - 0.5 && r.top < bottom && !row.closest(".sticky-ancestor")) return { id: row.getAttribute(key), offset: Math.round(r.top - top), editor: false, scrollTop: Math.round(sc.scrollTop) };
  }
  return null;
}`;
const placeOf = (browser, sel, kind = "block") => browser.execute(`return (${PLACE})(arguments[0], arguments[1], arguments[2])`, sel, ...KINDS[kind]);
const offsetOf = (browser, sel, id, editor, kind = "block") => browser.execute(`
  const [sel, id, editor, key] = arguments; const sc = document.querySelector(sel); const top = sc.getBoundingClientRect().top;
  const el = editor ? document.activeElement : sc.querySelector('[' + key + '="' + CSS.escape(id) + '"]');
  if (!el || !sc.contains(el)) return null; return Math.round(el.getBoundingClientRect().top - top);`, sel, id, editor, KINDS[kind][1]);
const frames = (browser, n = 12) => browser.executeAsync((n, done) => {
  let k = 0; const f = () => (++k >= n ? done() : requestAnimationFrame(f)); requestAnimationFrame(f); }, n);
// A user scroll: the wheel event a gesture sends, then the scroll it causes.
const userScroll = (browser, sel, dy) => browser.execute((sel, dy) => {
  const sc = document.querySelector(sel);
  sc.dispatchEvent(new WheelEvent("wheel", { deltaY: dy, bubbles: true, cancelable: true }));
  sc.scrollTop += dy;
}, sel, dy);
const scrollTo = (browser, sel, y) => userScroll(browser, sel, 0).then(() => browser.execute((sel, y) => {
  document.querySelector(sel).scrollTop = y; }, sel, y));
// Grow the last mounted row whose box is wholly above the scroller's top (not one grown before), through layout only;
// growAbove(…, 0) shrinks the row grown last back to its own height.
const growAbove = (browser, sel, px, rowsSel = "[data-block-id]") => browser.execute((sel, px, rowsSel) => {
  const sc = document.querySelector(sel); const top = sc.getBoundingClientRect().top;
  if (px === 0) { const row = [...sc.querySelectorAll('[data-k21-grown]')].at(-1); if (!row) return null;
    row.style.paddingBottom = ''; row.removeAttribute('data-k21-grown'); return 'shrink'; }
  // A row grown by an earlier cell is skipped, so every cell grows a row of its own (a held place keeps the same
  // row above it across cells, and growing it twice would drive nothing).
  const contentOf = r => r.querySelector('.block-content') ?? r;
  const rows = [...sc.querySelectorAll(rowsSel)].filter(r => { const b = r.getBoundingClientRect(); return b.height > 0 && b.bottom < top - 4; });
  const row = rows.filter(r => !rows.some(o => o !== r && r.contains(o)) && !contentOf(r).hasAttribute('data-k21-grown')).at(-1);
  if (!row) return null;
  const content = contentOf(row);
  const before = content.getBoundingClientRect().height;
  content.setAttribute('data-k21-grown', '');
  content.style.paddingBottom = `${px}px`;
  const growth = content.getBoundingClientRect().height - before;
  return growth > 0 ? 'grow=' + Math.round(growth) : null;
}, sel, px, rowsSel);
const clickRowText = async (browser, sel, which) => {
  const ok = await browser.execute((sel, which) => {
    const sc = document.querySelector(sel); const box = sc.getBoundingClientRect();
    const rows = [...sc.querySelectorAll('[data-block-id] .block-content')].filter(c => {
      const r = c.getBoundingClientRect(); return r.top >= box.top + 10 && r.bottom <= box.bottom - 4; });
    const el = which === "last" ? rows.at(-1) : rows[Math.min(3, rows.length - 1)];
    if (!el) return false;
    for (const old of document.querySelectorAll("[data-k21-click]")) old.removeAttribute("data-k21-click");
    el.setAttribute("data-k21-click", "");
    return true;
  }, sel, which);
  if (!ok) throw new Error("no row to click");
  // A real WebDriver click (round 2): synthetic mouse events let WebKitGTK end the edit on the next scroll (check J4).
  await browser.$("[data-k21-click]").click();
  await browser.$(editorSelector()).waitForExist({ timeout: 5000, timeoutMsg: "editor did not open" });
};

const rows = [];
let opened = true; // false after a page that did not open: its cells are reported as not driven
async function cell(browser, name, sel, event, { settle = 20, wait = 400, kind = "block", visible = false } = {}) {
  if (!opened) { rows.push([name, "-", "-", "-", "error", "not driven: its page did not open"]); return; }
  try {
    await frames(browser, 6); await delay(wait);
    const before = await placeOf(browser, sel, kind);
    if (!before) throw new Error("no reader row");
    if (process.env.K21_DIAG) await browser.execute(() => { globalThis.__k21 = [];
      if (!globalThis.__k21f) { globalThis.__k21f = true; document.addEventListener("focusout", e => globalThis.__k21.push(`focusout ${e.target.tagName} -> ${e.relatedTarget?.tagName} ${new Error().stack.split("\n").slice(1, 4).join("|")}`), true); } });
    if(name==="diag.feed-external-day-above" || name==="attack.feed-new-day-file-above") {
      rows.push(["# feed before",await browser.execute(id=>{
        const sc=document.querySelector(".main-content"),row=sc.querySelector('[data-block-id="'+id+'"]');
        return JSON.stringify([row.closest("[data-feed-day]")?.dataset.feedDay,row.textContent.slice(0,20),sc.scrollTop,
          [...sc.querySelectorAll("[data-feed-day]")].map(d=>d.dataset.feedDay)]);
      },before.id)]);
    }
    const note = await event();
    if (!note || note.includes("shown=false")) throw new Error("change not witnessed: " + note);
    await frames(browser, settle); await delay(150);
    if (before.editor && !await browser.execute(() => document.activeElement.matches('textarea,[contenteditable="true"]'))) throw new Error("edit ended");
    const after = await offsetOf(browser, sel, before.id, before.editor, kind);
    if(name==="diag.feed-external-day-above" || name==="attack.feed-new-day-file-above") {
      rows.push(["# feed after",await browser.execute(()=>{
        const sc=document.querySelector(".main-content");
        return JSON.stringify([sc.scrollTop,[...sc.querySelectorAll("[data-feed-day]")].map(d=>d.dataset.feedDay)]);
      })]);
    }
    const now = await placeOf(browser, sel, kind);
    const delta = after === null ? "gone" : after - before.offset;
    // visible: an editor that moved out of the scroller's view is "hidden" (develop's late caret reveal keeps it in view).
    const height = visible && await browser.execute(sel => document.querySelector(sel).clientHeight, sel);
    const outcome = delta !== "gone" && Math.abs(delta) <= 1 ? "held" : visible && after !== null && (after < 0 || after > height - 20) ? "hidden" : "moved";
    const short = id => kind === "hit" ? id.replace(/[^\w/]+/g, "").slice(-12) : id.slice(0, 8);
    rows.push([name, `${short(before.id)}@${before.offset}${before.editor ? "(editor)" : ""}`,
      after === null ? "gone" : `${short(before.id)}@${after}`, delta,
      outcome, `${note} now=${now && short(now.id)}@${now?.offset}`]);
    if (process.env.K21_DIAG) rows.push(["diag", JSON.stringify((await browser.execute(() => globalThis.__k21 ?? [])).slice(0, 12))]);
  } catch (error) { rows.push([name, "-", "-", "-", "error", String(error.message ?? error).slice(0, 160)]); }
}

let browser;
try {
  const deadline = Date.now() + 30_000;
  while ((await fetch(`http://127.0.0.1:${driverPort}/status`).catch(() => null))?.ok !== true) {
    if (driver.exitCode !== null || Date.now() >= deadline) throw new Error("WebDriver did not start");
    await delay(100);
  }
  browser = await remote({ hostname: "127.0.0.1", port: driverPort, path: "/", logLevel: "error", connectionRetryCount: 0,
    capabilities: tauriCapabilities(app, "k21", process.platform, launcher.debuggerAddress) });
  await ensureMainWindow(browser);
  await browser.setTimeout({ script: 45_000 });
  try { await browser.setWindowRect(0, 0, 1280, 800); } catch {}
  await assertAppLease(fixture);
  const M = ".main-content";
  rows.push(["# right sidebar open at startup", String(await browser.execute(() => !!document.querySelector(".right-sidebar")))]);
  const native = await browser.execute(() => CSS.supports("overflow-anchor", "auto"));
  // A fresh routed page: away first, so no state of an earlier cell (synthetic heights, an editor) survives.
  const page = (name, y, scrollable = 2, ready) => openPage(name, y, scrollable, ready).then(() => { opened = true; }, error => {
    opened = false;
    rows.push([`open ${name}`, "-", "-", "-", "error", String(error.message ?? error).slice(0, 300)]); });
  const openPage = async (name, y, scrollable, ready) => {
    await openPageByName(browser, "Away");
    await openPageByName(browser, name);
    if (ready) await ready();
    // Lazy sections (references, query groups) mount near the view: walk to the end until the height holds.
    for (let k = 0, last = -1; k < 12; k++) {
      const h = await browser.execute(sel => { const s = document.querySelector(sel); s.scrollTop = s.scrollHeight; return s.scrollHeight; }, M);
      if (h === last) break; last = h; await delay(700);
    }
    await browser.execute(sel => { document.querySelector(sel).scrollTop = 0; }, M); await delay(300);
    await browser.waitUntil(() => browser.execute((sel, k) => { const s = document.querySelector(sel); return s.scrollHeight > s.clientHeight * k; }, M, scrollable),
      { timeout: 30_000, timeoutMsg: `${name} not scrollable` }).catch(async error => {
      const info = await browser.execute(sel => { const s = document.querySelector(sel);
        return `${s.scrollHeight}/${s.clientHeight} rows=${s.querySelectorAll('[data-block-id]').length} refs=${s.querySelectorAll('.reference-group').length} title=${document.querySelector("h1.page-title")?.textContent} tail=${s.textContent.slice(-300)} classes=${[...new Set([...s.querySelectorAll("[class*=ref]")].map(e => e.className))].slice(0,12).join("|")}`; }, M);
      await browser.saveScreenshot(path.join(out, `fail-${name}.png`)).catch(() => {});
      throw new Error(`${error.message}: ${info}`);
    });
    await frames(browser, 10); await delay(1000);
    await scrollTo(browser, M, y);
  };
  const esc = () => browser.keys("Escape");

  const fresh = async name => {
    const title = "AAA Fresh " + name;
    const text = name === "Quokka" ? plain(99, 10) : "- New reference to [[Topic]]\n";
    fs.writeFileSync(path.join(graph, "pages", title + ".md"), text);
    await browser.waitUntil(() => browser.execute((sel, title) => {
      const sc = document.querySelector(sel);
      return [...sc.querySelectorAll(".reference-group")].some(g => g.textContent.includes(title)
        && g.getBoundingClientRect().top < sc.getBoundingClientRect().top);
    }, M, title), { timeout: 15000, timeoutMsg: title + " group absent above" });
    return title + " shown=true";
  };
  const nearBottom = () => browser.execute(sel => { const s = document.querySelector(sel);
    s.dispatchEvent(new WheelEvent("wheel", { deltaY: 1, bubbles: true })); s.scrollTop = s.scrollHeight - s.clientHeight - 30; }, M);
  const search = async () => {
    try {
      await openPageByName(browser, "Away");
      await browser.keys(["Control", "k"]); await browser.releaseActions();
      const input = await browser.$(".switcher-input"); await input.waitForDisplayed();
      await input.setValue("findmeunique");
      const open = await browser.$("[data-open-search-tab]"); await open.waitForDisplayed(); await open.click();
      await browser.waitUntil(() => browser.execute(() => document.querySelectorAll(".main-content [data-query-result]").length >= 75),
        { timeout: 20_000, timeoutMsg: "Search tab did not show 75 hits" });
      await frames(browser, 10); await delay(800);
      await scrollTo(browser, M, 900);
      opened = true;
    } catch (error) { opened = false; rows.push(["open search", "-", "-", "-", "error", String(error.message ?? error).slice(0, 300)]); }
  };
  const unlinked = () => page("Quokka", 1400, 2.5, async () => {
    await browser.waitUntil(() => browser.execute(() => !!document.querySelector(".unlinked-references .references-header")),
      { timeout: 15_000, timeoutMsg: "no unlinked references section" });
    await browser.execute(() => { if (document.querySelector(".unlinked-references .ref-collapse.collapsed")) document.querySelector(".unlinked-references .references-header").click(); });
    await browser.waitUntil(() => browser.execute(() => document.querySelectorAll(".reference-excerpt-row").length >= 8),
      { timeout: 20_000 }).catch(async () => { throw new Error(`unlinked references did not draw their excerpts: ${await browser.execute(() => {
        const u = document.querySelector(".unlinked-references");
        return `rows=${document.querySelectorAll(".reference-excerpt-row").length} blocks=${u?.querySelectorAll("[data-block-id]").length} groups=${u?.querySelectorAll(".reference-group").length} text=${u?.textContent.slice(0, 200)} classes=${[...new Set([...(u?.querySelectorAll("*") ?? [])].map(e => e.className))].slice(0, 25).join("|")}`; })}`); });
  });
  const feed = async () => {
    await openPageByName(browser, "Away");
    await openJournals(browser);
    for (let k = 0, last = -1; k < 8; k++) {
      const h = await browser.execute(sel => document.querySelector(sel).scrollHeight, M);
      if (h === last && h > 4000) break; last = h;
      await browser.execute(sel => { const s = document.querySelector(sel); s.scrollTop = Math.min(s.scrollHeight, 2600); }, M); await delay(700);
    }
    await delay(800); await scrollTo(browser, M, 2200);
    opened = true;
  };
  const S = ".right-sidebar";
  const sidebar = async reopen => {
    try {
      await esc();
      if (!reopen) {
        await openPageByName(browser, "Hub");
        await browser.execute(() => { const link = [...document.querySelectorAll(".main-content .page-ref")].find(a => a.textContent.includes("Reading"));
          link.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true, button: 0 })); });
      } else {
        await browser.execute(() => document.querySelector(".rs-close")?.click());
        await browser.waitUntil(() => browser.execute(() => !document.querySelector(".right-sidebar")), { timeout: 10_000, timeoutMsg: "sidebar did not close" });
        await delay(500);
        const button = await browser.execute(() => { const b = document.querySelector('[data-toolbar-action="right-sidebar"]'); b?.click(); return !!b; });
        if (!button) { await browser.keys(["t"]); await browser.keys(["r"]); }
      }
      await browser.waitUntil(() => browser.execute(() => { const s = document.querySelector(".right-sidebar");
        return !!s && s.querySelectorAll("[data-block-id]").length > 15 && s.scrollHeight > s.clientHeight * 2; }),
        { timeout: 20_000 }).catch(async () => { throw new Error(`the sidebar did not show Reading: ${await browser.execute(() => {
          const s = document.querySelector(".right-sidebar");
          return `sidebar=${!!s} blocks=${s?.querySelectorAll("[data-block-id]").length} sh=${s?.scrollHeight}/${s?.clientHeight} text=${s?.textContent.slice(0, 200)} links=${[...document.querySelectorAll(".main-content .page-ref")].map(a => a.textContent).join(",")}`; })}`); });
      await frames(browser, 10); await delay(800);
      await scrollTo(browser, S, 1400);
      opened = true;
    } catch (error) { opened = false; rows.push([`open sidebar${reopen ? " again" : ""}`, "-", "-", "-", "error", String(error.message ?? error).slice(0, 300)]); }
  };
  const jump = async (label, sel, y, kind = "block", simulate = false) => {
    if (!opened) throw new Error("failed open " + label);
    await scrollTo(browser, sel, 1e6);
    await frames(browser, 40);
    const info = await browser.execute((sel, y, rows, simulate) => {
      const sc = document.querySelector(sel);
      const from = sc.scrollTop;
      const v = sc.getBoundingClientRect();
      const around = [...sc.querySelectorAll(rows)].filter(e => {
        const r = e.getBoundingClientRect(), dest = r.top + from - y;
        return r.height && dest >= v.top - 2 && dest < v.bottom + 2;
      });
      const parked = [];
      if (simulate) for (const el of around) {
        const spacer = document.createElement("div");
        spacer.style.height = el.getBoundingClientRect().height + "px";
        el.replaceWith(spacer);
        parked.push([el, spacer]);
      }
      window.__putBack = () => { for (const [el, spacer] of parked) spacer.replaceWith(el); };
      sc.dispatchEvent(new WheelEvent("wheel", { deltaY: y - from, bubbles: true }));
      sc.scrollTop = y;
      const next = [...sc.querySelectorAll(rows)].map(e => e.getBoundingClientRect()).find(r => r.height && r.top >= v.top - .5);
      return { from, to: sc.scrollTop, before: around.length, parked: parked.length,
        first: next && Math.round(next.top - v.top), gap: !next || next.top >= v.bottom, windows: sc.querySelectorAll("[data-outline-window]").length };
    }, sel, y, KINDS[kind][0], simulate);
    await frames(browser, 4);
    await browser.execute(() => { window.__putBack(); delete window.__putBack; });
    rows.push(["# jump " + label, JSON.stringify(info)]);
    if (!info.gap && (simulate || !["query", "search"].includes(label))) throw new Error("expected an unmounted window " + label);
    if (!(info.from > info.to)) throw new Error("did not scroll up " + label);
    await browser.waitUntil(() => placeOf(browser, sel, kind), { timeout: 10000 });
    await frames(browser, 45);
  };
  const grow = (name, sel = M, kind = "block") =>
    cell(browser, name, sel, () => growAbove(browser, sel, 300, KINDS[kind][0]), {kind});
  const read = async (sel, kind) => {
    await frames(browser, 25);
    const held = await placeOf(browser, sel, kind);
    if (!held) throw new Error("empty view at removal");
    const text = await browser.execute((sel, key, id) => {
      const row = document.querySelector(sel).querySelector('[' + key + '="' + CSS.escape(id) + '"]');
      return row.textContent.trim();
    }, sel, KINDS[kind][1], held.id);
    return { ...held, text };
  };
  const remove = async (name, sel, kind, change) => {
    const held = await read(sel, kind);
    rows.push(["# removed " + name, held.text.slice(0, 65), held.id.slice(0, 12), held.offset]);
    await change(held);
    await browser.waitUntil(async () => await offsetOf(browser, sel, held.id, false, kind) === null,
      { timeout: 12000, timeoutMsg: "still mounted " + name });
    await frames(browser, 45);
    if (await offsetOf(browser, sel, held.id, false, kind) !== null) throw new Error("returned " + name);
    if (!await placeOf(browser, sel, kind)) throw new Error("nothing left in " + name);
  };
  const dropLine = (file, token) => {
    const body = fs.readFileSync(file, "utf8").split("\n");
    const next = body.filter(l => l.trim() !== "- " + token);
    if (next.length !== body.length - 1) throw new Error("missing line " + token);
    fs.writeFileSync(file, next.join("\n"));
  };
  const unmatched = (prefix, m) => fs.writeFileSync(path.join(graph, "pages", prefix + m + ".md"), "- No match here\n");
  const countHits = n => browser.waitUntil(() => browser.execute(n => document.querySelectorAll(".main-content [data-query-result]").length === n, n), {timeout: 15000});

  if (mode === "attacks") {
    await search();
    await remove("search", M, "hit", async held => {
      const token = held.text.match(/findmeunique 4\/[012]/)?.[0];
      if (!token) throw new Error("wanted a Needle 04 hit: " + held.text);
      fs.writeFileSync(path.join(graph, "pages/Needle 04.md"), needle(4,3).replace(token, "removed"));
      await countHits(74);
    });
    await cell(browser, "attack.search-deleted-hit-then-refresh", M, async () => {
      fs.writeFileSync(path.join(graph, "pages/Needle 00.md"), needle(0, 13));
      await countHits(84);
      return "75>74>84 shown=true";
    }, {kind:"hit",settle:30});
    await page("LongWindowed", 0);
    await jump("page", M, 4000);
    await grow("attack.long-windowed-scroll-up-then-grow");
    await unlinked();
    await jump("unlinked", M, 1400, "excerpt");
    await grow("attack.unlinked-scroll-up-then-grow", M, "excerpt");
    await unlinked();
    await jump("new-source", M, 1400, "excerpt");
    await cell(browser, "attack.unlinked-new-source-above", M, () => fresh("Quokka"), {kind:"excerpt",settle:30});
  }
  if (mode === "zoom") {
    await page("Reading", 0);
    await browser.execute(() => { document.documentElement.style.zoom = "1.5"; });
    await frames(browser, 24);
    await scrollTo(browser, M, 2400);
    rows.push(["# zoom", await browser.execute(sel => {
      const sc = document.querySelector(sel);
      return JSON.stringify([document.documentElement.style.zoom, sc.offsetHeight, sc.getBoundingClientRect().height, sc.clientHeight]);
    }, M)]);
    await grow("zoom.grow");
  }
  if (mode === "gaps") {
    await page("Tasks", 0, 2.5);
    await jump("query-gap", M, 1800, "block", true);
    await grow("query.gap-grow");
    await search();
    await jump("search-gap", M, 900, "hit", true);
    await grow("search.gap-grow", M, "hit");
  }
  if (mode === "up") {
    await page("Topic", 0, 2.5);
    await jump("linked", M, 2000);
    await grow("refs.up-grow");
    await page("Tasks", 0, 2.5);
    await jump("query", M, 1800);
    await grow("query.up-grow");
    await search();
    await jump("search", M, 900, "hit");
    await grow("search.up-grow", M, "hit");
    await feed();
    await jump("feed", M, 4000);
    await grow("feed.up-grow");
    await sidebar(false);
    await jump("sidebar", S, 4000);
    await grow("sidebar.up-grow", S);
  }
  const aimChild = async sel => {
    await frames(browser, 32);
    await browser.execute(sel => {
      const sc = document.querySelector(sel);
      const y = sc.getBoundingClientRect().top;
      const child = [...sc.querySelectorAll("[data-block-id]")].find(r =>
        r.getBoundingClientRect().top >= y + 10 && r.textContent.trim().startsWith("Remove "));
      if (!child) throw new Error("no child");
      sc.scrollTop += child.getBoundingClientRect().top - y - 5;
    }, sel);
  };
  const record = (key,before,after,info) => {
    const d = after===null ? "gone" : Math.round(after-before);
    rows.push([key,"@"+Math.round(before),"@"+Math.round(after),d,Math.abs(d)<=1?"held":"moved",info]);
  };
  if(mode==="engine") {
    await openPageByName(browser,"Away");
    const measurements=await browser.executeAsync(async done=>{
      try {
        const sc=document.querySelector(".main-content"), host=sc.querySelector(".main-content-inner");
        const frames=async n=>{while(n--)await new Promise(r=>requestAnimationFrame(r))};
        const prop=Object.getOwnPropertyDescriptor(Element.prototype,"scrollTop");
        const writes=[];
        Object.defineProperty(sc,"scrollTop",{configurable:true,get(){return prop.get.call(this)},set(v){writes.push(Math.round(v));prop.set.call(this,v)}});
        for(const child of host.children)child.style.display="none";
        const box=document.createElement("section");host.prepend(box);
        const out=[];
        for(const policy of ["","none"]) for(const name of ["ordinary-grow","tall-code-with-child.grow","tall-last-block-tail.grow","query-table-rows.grow","all-pages.grow","namespaces.grow","conflicts.grow","graphs.grow","css-zoom-1.5.grow","css-zoom-0.75.grow","removed-row-then-grow","display-none-mutation"]) {
          sc.scrollTop=0;sc.style.overflowAnchor=policy;
          document.documentElement.style.zoom=name.includes("1.5")?"1.5":name.includes("0.75")?".75":"1";
          const shape=name.split(".")[0],tall=name.startsWith("tall");
          const table=["query-table-rows","all-pages"].includes(shape);
          const kind={"query-table-rows":"query-table","all-pages":"all-pages","namespaces":"namespace-row","conflicts":"conflict-overview-row","graphs":"all-graphs-row"}[shape];
          const container=document.createElement(table?"table":"div");
          const before=document.createElement("div");
          before.style.height="700px";box.replaceChildren(before,container);
          container.className=kind??"";
          const items=[];
          for(let i=0;i<80;i++){
            const item=table?container.insertRow():container.appendChild(document.createElement("div"));
            if(!kind)item.dataset.blockId="probe-"+i;
            if(shape==="all-pages")item.dataset.pageKey="page-"+i;
            const body=table?item.insertCell():item.appendChild(document.createElement("div"));
            body.textContent="Reader "+i;
            if(!kind)body.className="block-main";
            body.style.height=(tall&&i===5?1250:50)+"px";
            if(tall&&i===5){
              if(shape.includes("child")){const sub=document.createElement("div");sub.dataset.blockId="child";sub.textContent="child";item.append(sub)}
              else {items.push(item);break}
            }
            items.push(item);
          }
          await frames(6);
          const off=r=>r.getBoundingClientRect().top-sc.getBoundingClientRect().top;
          sc.dispatchEvent(new WheelEvent("wheel",{deltaY:1200,bubbles:true}));
          sc.scrollTop=tall?(shape.includes("child")?1100:1850):name.includes("removed")?1150:1200;
          await frames(9);
          if(name.includes("removed")){items.find(e=>off(e)>=0).remove();await frames(6)}
          const reader=tall?items[5]:items.find(e=>e.isConnected&&off(e)>=-.5);
          const start=off(reader),st=sc.scrollTop;
          writes.length=0;
          const bump=document.createElement("div");bump.style.height="300px";bump.textContent="Inserted above";
          if(name.includes("display")){items[0].style.display="none";bump.style.height="150px"}
          box.prepend(bump);
          await frames(12);
          out.push([(policy?"off.":"engine.")+name,start,off(reader),JSON.stringify({st,to:sc.scrollTop,writes:[...writes],css:getComputedStyle(sc).overflowAnchor})]);
        }
        done(out);
      }catch(e){done(String(e))}
    });
    if(!Array.isArray(measurements))throw Error(measurements);
    for(const result of measurements)record(...result);
  }
  const image = async (px,editor=false) => {
    const ok=await browser.execute((px,editor)=>{
      const sc=document.querySelector(".main-content"),y=sc.getBoundingClientRect().top;
      const slots=[...sc.querySelectorAll(".block-content")];
      const slot=sc.scrollTop===0?slots[0]:slots.filter(r=>r.getBoundingClientRect().bottom<y-5).at(-1);
      if(!slot)return false;
      const img=document.createElement("img");
      img.style.cssText="display:block;width:10px";
      slot.append(img);
      img.src="data:image/svg+xml,"+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="10" height="'+px+'"/>');
      window.__image=img;return true;
    },px,editor);
    if(!ok)throw Error("no image slot");
    await browser.waitUntil(()=>browser.execute(px=>window.__image?.offsetHeight===px,px),{timeout:5000});
    return "img="+px;
  };
  if(mode==="typing"){
    await page("Reading",2400);await frames(browser,30);
    await clickRowText(browser,M,"first");
    const keys=async px=>{
      const content=()=>browser.execute(()=>document.activeElement.value??document.activeElement.textContent);
      const old=await content();
      await browser.keys("p");
      if(px)await image(px,true);
      await browser.keys("q");
      await frames(browser,8);
      if(!(await content()).includes("pq")||(await content()).length!==old.length+2)throw Error("typed text changed");
      return "focus and keys exact, image="+px;
    };
    await cell(browser,"attack.typing-no-growth",M,()=>keys(0));
    await cell(browser,"attack2.typing-image-keys",M,()=>keys(400));
    await cell(browser,"diag.editor-scroll-real-click",M,()=>browser.execute(()=>{document.querySelector(".main-content").scrollTop+=60;return "scroll+60"}));
    await esc();await page("Reading",0);await frames(browser,30);await clickRowText(browser,M,"first");
    await cell(browser,"attack.typing-image-at-top0",M,()=>keys(300));await esc();
    await page("Reading",2400);await frames(browser,30);await clickRowText(browser,M,"last");
    await cell(browser,"diag.j2-real-click-grow-reveal",M,()=>growAbove(browser,M,240),{wait:50});
    await esc();await page("Reading",2400);
    await cell(browser,"attack.image-loading-above",M,()=>image(400));
    await browser.execute(()=>{
      const sc=document.querySelector(".main-content"),y=sc.getBoundingClientRect().top;
      const el=[...sc.querySelectorAll(".block-content")].find(r=>r.getBoundingClientRect().top>y+140);
      const r=el.getBoundingClientRect();
      for(const type of ["mousedown","mouseup","click"])el.dispatchEvent(new MouseEvent(type,{bubbles:true,clientX:r.left+10,clientY:r.top+10}));
    });
    await frames(browser,12);
    const start=await placeOf(browser,M);await userScroll(browser,M,60);await frames(browser,20);
    const end=await placeOf(browser,M);
    rows.push(["diag.j4-synthetic-wheel","focused="+start.editor,"focused="+end.editor,end.scrollTop-start.scrollTop,"scroll","synthetic click"]);
  }
  if(mode==="days"){
    await openPageByName(browser,"Away");
    await openJournals(browser);
    const count=()=>browser.execute(()=>document.querySelectorAll("h1.journal-title").length);
    await browser.waitUntil(async()=>await count()>=3);
    await frames(browser,20);
    const initial=await count();
    const before=await browser.execute(()=>{
      const s=document.querySelector(".main-content");s.dispatchEvent(new WheelEvent("wheel",{deltaY:2000,bubbles:true}));s.scrollTop=s.scrollHeight;
      const t=s.getBoundingClientRect().top;
      const r=[...s.querySelectorAll("[data-block-id]")].find(r=>r.getBoundingClientRect().top>=t);
      return {id:r.dataset.blockId,y:r.getBoundingClientRect().top-t};
    });
    await browser.waitUntil(async()=>await count()>initial,{timeout:10000});
    await frames(browser,30);
    record("feed.extend-visible",before.y,await offsetOf(browser,M,before.id,false),initial+"->"+await count());
    await scrollTo(browser,M,1050);await frames(browser,35);
    await cell(browser,"feed.insert-before-survivor",M,async()=>{
      fs.writeFileSync(path.join(graph,"journals",dayFile(days[1])),Array.from({length:28},(_,i)=>line(i,"FreshDay")).join(""));
      await browser.waitUntil(()=>browser.execute(()=>document.body.textContent.includes("FreshDay")),{timeout:15000});
      return "new day before day 2";
    },{settle:60});
  }
  if(mode==="history"){
    await feed();
    await cell(browser,"attack.feed-new-day-file-above",M,async()=>{
      fs.writeFileSync(path.join(graph,"journals",dayFile(days[1])),Array.from({length:28},(_,i)=>line(i,"FreshDay")).join(""));
      await browser.waitUntil(()=>browser.execute(()=>document.body.textContent.includes("FreshDay")),{timeout:15000});
      return "day created";
    });
    for(const button of [false,true])for(const journal of [false,true]){
      if(journal)await feed();else await page("Reading",2400);
      const label=button?(journal?"zoom-bullet-journals-back":"zoom-bullet-page-back"):(journal?"zoom-journals-and-back":"zoom-in-and-back");
      await cell(browser,"attack."+label,M,async()=>{
        await browser.execute(()=>{
          const sc=document.querySelector(".main-content"),box=sc.getBoundingClientRect();
          [...sc.querySelectorAll(".bullet-container")].find(b=>{const r=b.getBoundingClientRect();return r.height&&r.top>box.top+100&&r.bottom<box.bottom}).setAttribute("data-zoom-me","");
        });
        await browser.$("[data-zoom-me]").click();
        await browser.$(".zoomed-page").waitForExist({timeout:10000});
        await frames(browser,20);
        if(button)await browser.$('button[title="Go back"]').click();
        else await browser.keys(["Alt","ArrowLeft"]);
        await browser.waitUntil(()=>browser.execute(()=>!document.querySelector(".zoomed-page")),{timeout:10000});
        return label;
      },{settle:65});
      if(!journal)await grow(button?"attack.zoom-bullet-page-back-grow":"attack.zoom-back-then-grow");
    }
    await feed();
    await scrollTo(browser,M,1e6);
    await browser.waitUntil(()=>browser.execute(()=>document.querySelectorAll("h1.journal-title").length>=6),{timeout:12000});
    await scrollTo(browser,M,2200);await frames(browser,30);
    await cell(browser,"attack.feed-scroll-new-days",M,()=>browser.execute(()=>document.querySelectorAll("h1.journal-title").length+" days after scroll"));
    await page("LongWindowed",0);await scrollTo(browser,M,12000);await frames(browser,45);
    await grow("attack.down-jump-long-windowed");
  }
  const includes=async (token,expected=true)=>browser.waitUntil(()=>browser.execute((t,v)=>document.querySelector(".main-content").textContent.includes(t)===v,token,expected),{timeout:12000,timeoutMsg:"expected "+token+" "+expected});
  if(mode==="fold"){
    await page("Folding",1150);
    for(const disk of [false,true]) for(const close of [false,true]){
      if(disk&&!close)await page("FoldDisk",1150);
      const label=disk?"collapsed-block-"+(close?"collapse":"expand")+"-above":"collapsed-above-"+(close?"collapse":"expand");
      await cell(browser,"attack."+label,M,async()=>{
        const h=()=>browser.execute(()=>document.querySelector(".main-content [data-block-id]").getBoundingClientRect().height);
        const initial=await h();
        if(disk)fs.writeFileSync(fileOf("FoldDisk"),foldText(close));
        else await browser.execute(()=>document.querySelector(".main-content .collapse-toggle").click());
        await browser.waitUntil(async()=>close?initial-await h()>400:await h()-initial>400,{timeout:6000}).catch(async()=>{throw Error("fold "+initial+"->"+await h()+" "+await browser.execute(()=>document.querySelector(".main-content [data-block-id]").textContent.slice(0,70)))});
        return (disk?"disk":"toggle")+" 25 children "+initial+"->"+await h();
      },{settle:45});
      if(!disk&&close)await delay(1200);
    }
  }
  if(mode==="more"){
    await page("Embedding",820);
    await cell(browser,"attack.embed-loading-above",M,async()=>{
      fs.writeFileSync(fileOf("EmbedSrc"),Array.from({length:25},(_,i)=>line(i,"Embedded")).join(""));
      await includes("Embedded 24");return "embed 1>25";
    });
    await page("Tasks",1800);
    for(const n of [10,1])await cell(browser,"attack.query-refresh-"+(n===10?"grow":"shrink"),M,async()=>{
      fs.writeFileSync(fileOf("AAA Extra"),tasks(n));
      await includes("Extra task 9",n===10);return "tasks="+n;
    },{settle:40});
    await page("TopicSmall",1400);
    await cell(browser,"attack.refs-expanded-external",M,async()=>{
      fs.writeFileSync(fileOf("AAA Small"),"- New small [[TopicSmall]]\n");
      await browser.waitUntil(()=>browser.execute(()=>[...document.querySelectorAll(".references-count")].some(e=>e.textContent.trim()==="31")),{timeout:8000});return "small 30>31";
    });
    await cell(browser,"attack.refs-expanded-grow",M,()=>growAbove(browser,M,280));
    await page("Topic",2200);
    await cell(browser,"attack.refs-new-source-above",M,()=>fresh("Topic"));
    await sidebar(false);
    await browser.execute(()=>[...document.querySelectorAll(".main-content .page-ref")].find(a=>a.textContent.includes("Embedding")).dispatchEvent(new MouseEvent("click",{shiftKey:true,bubbles:true})));
    await browser.waitUntil(()=>browser.execute(()=>document.querySelectorAll(".rs-item").length===2));
    await frames(browser,40);
    await browser.execute(()=>{const s=document.querySelector(".right-sidebar");s.scrollTop+=s.querySelectorAll(".rs-item")[1].getBoundingClientRect().top-s.getBoundingClientRect().top+600});
    await cell(browser,"attack.right-sidebar-collapse-item-above",S,async()=>{
      await browser.execute(()=>document.querySelector(".rs-item-toggle").click());
      await browser.waitUntil(()=>browser.execute(()=>document.querySelector(".rs-item-toggle").getAttribute("aria-expanded")==="false"));
      return "collapsed first item";
    });
    await browser.execute(()=>document.querySelector(".rs-close").click());
    await frames(browser,25);
    await browser.execute(()=>document.querySelector(".main-content .page-ref").dispatchEvent(new MouseEvent("click",{altKey:true,bubbles:true})));
    await browser.waitUntil(()=>browser.execute(()=>document.querySelectorAll(".main-content").length===2),{timeout:8000,timeoutMsg:"no split"});
    await browser.waitUntil(()=>browser.execute(()=>[...document.querySelectorAll(".main-content")].some(e=>e.textContent.includes("Row 0 "))),{timeout:10000});
    const other=await browser.execute(()=>{
      const s=[...document.querySelectorAll(".main-content")].find(e=>e.textContent.includes("Row 0 "));
      s.dataset.secondary="";return "[data-secondary]";
    });
    await scrollTo(browser,other,1800);await frames(browser,30);
    await grow("attack.split-pane-grow",other);
  }
  if (mode === "tall") {
    const toggle = async expected => {
      await browser.keys(["Control","Alt","w"]);
      await frames(browser,8);
      await browser.waitUntil(()=>browser.execute(on => {
        const cards=[...document.querySelectorAll("pre.code-block")];
        return cards.length>0 && cards.every(c=>c.classList.contains("code-wrapping")===on);
      },expected),{timeout:10000,timeoutMsg:"wrap did not change"});
      await frames(browser,60);
    };
    for (const n of [100,55]) {
      await page("Tall"+n,0);
      const geometry = aim => browser.execute((n,aim)=>{
        const sc=document.querySelector(".main-content"), v=sc.getBoundingClientRect();
        const row=[...sc.querySelectorAll("[data-block-id]")].find(r=>r.textContent.includes("TALL"));
        if(!row) throw Error("missing tall row");
        const body=row.querySelector(":scope > .block-main")??row;
        if(aim) sc.scrollTop+= (n===100 ? body.getBoundingClientRect().top+300 : body.getBoundingClientRect().bottom-350)-v.top;
        const r=body.getBoundingClientRect();
        return {offset:row.getBoundingClientRect().top-v.top,end:r.bottom-v.top,child:row.querySelector("[data-block-id]")?.getBoundingClientRect().top-v.top,h:v.height,st:sc.scrollTop};
      },n,aim);
      for(let k=0;k<3;k++){await geometry(true); await frames(browser,30)}
      const g=await geometry(false);
      if(g.offset>=0||g.end<=0||(n===100?!(g.child>=g.h):g.end>=g.h))throw Error("wrong tall geometry "+JSON.stringify(g));
      await toggle(true);
      const after=await geometry(false);
      record(n===100?"Tall100.codewrap":"attack.tall-last-block-tail.codewrap",g.offset,after.offset,JSON.stringify([g,after]));
      await toggle(false);
      if(n===55){
        await geometry(true); await frames(browser,45);
        const before=await geometry(false);
        const info=await growAbove(browser,M,300);
        if(!info)throw Error("no growth");
        await frames(browser,35);
        record("attack.tall-last-block-tail.grow",before.offset,(await geometry(false)).offset,info);
      }
    }
  }
  if (mode==="back"||mode==="forward") {
    const history=async dir=>{
      await browser.keys(["Alt",dir==="back"?"ArrowLeft":"ArrowRight"]);await browser.releaseActions();
      await frames(browser,10);
    };
    for(const name of ["Quokka","Topic","Reading"]) {
      const kind=name==="Quokka"?"excerpt":"block";
      if(name==="Quokka")await unlinked();
      else if(name==="Topic")await page(name,2600,2.5);
      else {await page(name,2000);await aimChild(M)}
      const held=await read(M,kind);
      if(mode==="back")await openPageByName(browser,"Away");
      else await history("back");
      await browser.waitUntil(()=>browser.execute(()=>document.querySelector("h1.page-title")?.textContent.includes("Away")),{timeout:10000});
      if(name==="Quokka")await unmatched("Plain ",held.text.match(/Quokka (\d+)/)[1].padStart(2,"0"));
      else if(name==="Topic")await unmatched("Source ",held.text.match(/Mention (\d+)/)[1]);
      else await dropLine(path.join(graph,"pages/Reading.md"),held.text.match(/Remove Row \d+/)[0]);
      await delay(1100);
      await history(mode);
      await browser.waitUntil(()=>browser.execute(name=>document.querySelector("h1.page-title")?.textContent.includes(name),name),{timeout:10000});
      await frames(browser,90);
      if(await offsetOf(browser,M,held.id,false,kind)!==null)throw Error("deleted key returned "+held.text);
      const label=name==="Quokka"?"unlinked-ref":name==="Topic"?"linked-ref":"page-row";
      rows.push(["# "+label,held.text.slice(0,55),held.scrollTop,JSON.stringify(await placeOf(browser,M,kind))]);
      await cell(browser,"attack."+mode+"-deleted-"+label,M,()=>name==="Reading"?growAbove(browser,M,300):fresh(name),{kind,settle:40});
    }
  }
  if (mode === "loss") {
    await page("Reading", 2400);
    await aimChild(M);
    await remove("page", M, "block", held => dropLine(path.join(graph, "pages/Reading.md"), held.text.match(/Remove Row \d+/)[0]));
    await grow("page.removed-grow");
    await page("Topic", 2600, 2.5);
    await remove("linked", M, "block", held => unmatched("Source ", held.text.match(/Mention (\d+)/)[1]));
    await grow("refs.removed-grow");
    await unlinked();
    await remove("unlinked", M, "excerpt", held => unmatched("Plain ", held.text.match(/Quokka (\d+)/)[1].padStart(2, "0")));
    await grow("unlinked.removed-grow", M, "excerpt");
    await page("Tasks", 1800, 2.5);
    await remove("query", M, "block", async held => {
      const box = await browser.$('.main-content [data-block-id="' + held.id + '"] [role=checkbox]');
      await box.click();
    });
    await grow("query.removed-grow");
    await feed();
    await aimChild(M);
    await remove("feed", M, "block", held => {
      const [token,k] = held.text.match(/Remove Day(\d+) note \d+/);
      dropLine(path.join(graph, "journals", dayFile(days[Number(k)])), token);
    });
    await grow("feed.removed-grow");
    await sidebar(false);
    await aimChild(S);
    await remove("sidebar", S, "block", held => dropLine(path.join(graph, "pages/Reading.md"), held.text.match(/Remove Row \d+/)[0]));
    await grow("sidebar.removed-grow", S);
  }
  if (mode === "old") {
    await page("Reading", 2400);
    if (opened) { await nearBottom(); await frames(browser, 10); await growAbove(browser, M, 600); await frames(browser, 10); await nearBottom(); }
    await cell(browser, "attack2.shrink-near-bottom-clamp", M, () => growAbove(browser, M, 0));
    await search();
    await cell(browser, "attack3.search-workspace-refresh", M, async () => {
      fs.writeFileSync(path.join(graph, "pages/Needle 00.md"), needle(0, 13));
      await countHits(85);
      return "75>85 shown=true";
    }, {kind:"hit",settle:30});
    await feed();
    await cell(browser, "diag.feed-external-day-above", M, async () => {
      fs.writeFileSync(path.join(graph, "journals", dayFile(days[0])), Array.from({length:30}, (_,j) => line(j, "Day0 note")).join(""));
      await browser.waitUntil(() => browser.execute(() => document.body.textContent.includes("Day0 note 29")), {timeout:15000});
      return "day 0 shown=true";
    }, {settle:30});
    await sidebar(false);
    await grow("attack.right-sidebar-grow", S);
  }
  if (mode === "restore") {
    // H8: async content below saved row (Linked References, Page Embed) and slow image above short page.
    await page("BodyPlusRefs", 1050, 2);
    await cell(browser, "restore.back-body-plus-refs", M, async () => {
      await openPageByName(browser, "Away"); await delay(500);
      await browser.keys(["Alt", "ArrowLeft"]);
      await browser.waitUntil(() => browser.execute(() =>
        document.querySelector("h1.page-title")?.textContent?.includes("BodyPlusRefs")
        && document.querySelectorAll(".reference-group").length >= 20), { timeout: 15_000 });
      return "back-refs";
    }, { settle: 60 });

    await page("BodyPlusEmbed", 1050, 2);
    await cell(browser, "restore.back-body-plus-embed", M, async () => {
      await openPageByName(browser, "Away"); await delay(500);
      await browser.keys(["Alt", "ArrowLeft"]);
      await browser.waitUntil(() => browser.execute(() =>
        document.querySelector("h1.page-title")?.textContent?.includes("BodyPlusEmbed")
        && document.body.textContent.includes("EmbedLine 10")), { timeout: 15_000 });
      return "back-embed";
    }, { settle: 60 });

    const waitSlowImg = async (title, extraText, urlPart = "127.0.0.1") => {
      await browser.waitUntil(() => browser.execute((title, extraText, urlPart) => {
        if (!document.querySelector("h1.page-title")?.textContent?.includes(title)) return false;
        if (extraText && !document.body.textContent.includes(extraText)) return false;
        const img = document.querySelector(`.main-content img[src*="${urlPart}"]`);
        return !!img && img.complete && img.naturalHeight >= 1600;
      }, title, extraText, urlPart), { timeout: 15_000, timeoutMsg: `${title} slow image did not load` });
    };
    await page("SlowImgShort", 1450, 2, () => waitSlowImg("SlowImgShort", null, "v=1"));
    await cell(browser, "restore.back-slow-img-short", M, async () => {
      const beforeReqs = slowReqs;
      await openPageByName(browser, "Away"); await delay(500);
      fs.writeFileSync(path.join(graph, "pages/SlowImgShort.md"),
        `- ![slow](http://127.0.0.1:${slowPort}/slow.svg?v=2)\n` +
        Array.from({ length: 10 }, (_, i) => line(i, "ShortAfterImg")).join(""));
      await delay(300);
      await browser.keys(["Alt", "ArrowLeft"]);
      await waitSlowImg("SlowImgShort", null, "v=2");
      await delay(300);
      const reqs = slowReqs - beforeReqs;
      return `back-slow-img reqs=${reqs}${reqs < 1 ? " shown=false" : ""}`;
    }, { settle: 60 });

    // H9: slow image above (> 500 ms) with every saved row replaced while away -> scrollTop must still hold.
    await page("SlowImgDel", 1450, 2, () => waitSlowImg("SlowImgDel", null, "v=1"));
    try {
      await frames(browser, 6); await delay(400);
      const before = await placeOf(browser, M, "block");
      if (!before) throw new Error("no reader row");
      const beforeReqs = slowReqs;
      await openPageByName(browser, "Away"); await delay(500);
      fs.writeFileSync(path.join(graph, "pages/SlowImgDel.md"),
        `- ![slow](http://127.0.0.1:${slowPort}/slow2.svg?v=2)\n` +
        Array.from({ length: 10 }, (_, i) => line(i, "ReplacedAfterImg")).join(""));
      await delay(300);
      await browser.keys(["Alt", "ArrowLeft"]);
      await waitSlowImg("SlowImgDel", "ReplacedAfterImg 0", "v=2");
      await delay(300); await frames(browser, 60); await delay(150);
      const afterSt = await browser.execute(sel => Math.round(document.querySelector(sel).scrollTop), M);
      const delta = afterSt - before.scrollTop;
      const reqs = slowReqs - beforeReqs;
      rows.push(["restore.back-slow-img-deleted", `st@${before.scrollTop}`, `st@${afterSt}`, delta,
        reqs < 1 ? "error" : Math.abs(delta) <= 1 ? "held" : "moved", `back-slow-del reqs=${reqs}`]);
    } catch (error) { rows.push(["restore.back-slow-img-deleted", "-", "-", "-", "error", String(error.message ?? error).slice(0, 160)]); }

    // H8 & H9: Journals feed Back (fast at Day 2 and deep at Day 6+).
    await openPageByName(browser, "Away");
    await openJournals(browser);
    for (let k = 0, last = -1; k < 10; k++) {
      const h = await browser.execute(sel => document.querySelector(sel).scrollHeight, M);
      if (h === last && h > 4200) break; last = h;
      await browser.execute(sel => { const s = document.querySelector(sel); s.scrollTop = Math.min(s.scrollHeight, 3200); }, M);
      await delay(600);
    }
    await delay(800); await scrollTo(browser, M, 2700);
    opened = true;
    await cell(browser, "restore.back-deep-feed-fast", M, async () => {
      await openPageByName(browser, "Away"); await delay(500);
      await browser.keys(["Alt", "ArrowLeft"]);
      await browser.waitUntil(() => browser.execute(() => !!document.querySelector(".journal-title")), { timeout: 15_000 });
      await delay(400);
      return "back-feed-fast";
    }, { settle: 60 });

    await openPageByName(browser, "Away");
    await openJournals(browser);
    for (let k = 0; k < 20; k++) {
      const st = await browser.execute(sel => {
        const s = document.querySelector(sel);
        s.scrollTop = s.scrollHeight;
        return { days: s.querySelectorAll("[data-feed-day]").length, h: s.scrollHeight };
      }, M);
      if (st.days >= 9 && st.h > 6400) break;
      await delay(600);
    }
    await delay(800); await scrollTo(browser, M, 5200);
    opened = true;
    await cell(browser, "restore.back-deep-feed", M, async () => {
      await openPageByName(browser, "Away"); await delay(500);
      await browser.keys(["Alt", "ArrowLeft"]);
      await browser.waitUntil(() => browser.execute(() => !!document.querySelector(".journal-title")), { timeout: 15_000 });
      const end = Date.now() + 5000;
      while (Date.now() < end) {
        const ok = await browser.execute(sel => document.querySelector(sel).scrollTop >= 4800, M);
        if (ok) break;
        await delay(150);
      }
      await delay(300);
      return `back-deep-feed days=${await browser.execute(() => document.querySelectorAll("[data-feed-day]").length)}`;
    }, { settle: 60 });
  }
  if (mode === "main") {
  // Page outline.
  await page("Reading", 2400);
  await cell(browser, "page.external-prepend", M, async () => {
    fs.writeFileSync(path.join(graph, "pages/Reading.md"), Array.from({ length: 12 }, (_, i) => line(i, "Inserted")).join("") + READING);
    await browser.waitUntil(() => browser.execute(() => document.body.textContent.includes("Inserted 11")), { timeout: 15_000 }).catch(() => {});
    return "file";
  }, { settle: 30, wait: 300 });
  await page("Reading", 2400);
  await cell(browser, "page.grow", M, () => growAbove(browser, M, 300));
  await cell(browser, "page.shrink", M, () => growAbove(browser, M, 0));
  await cell(browser, "page.pointer-then-grow", M, async () => {
    await browser.execute(sel => { const sc = document.querySelector(sel);
      for (const t of ["pointerdown", "pointerup"]) sc.dispatchEvent(new PointerEvent(t, { bubbles: true })); }, M);
    return growAbove(browser, M, 260);
  });
  await cell(browser, "page.user-scroll", M, async () => { await userScroll(browser, M, 400); return "scrolled 400"; });
  await cell(browser, "page.after-user-scroll.grow", M, () => growAbove(browser, M, 220));
  await cell(browser, "page.late-grow-2s", M, async () => { await delay(2000); return growAbove(browser, M, 180); });

  // Editor open in the view.
  await page("Reading", 3000);
  await cell(browser, "editor.open", M, () => clickRowText(browser, M, "first").then(() => "click"));
  rows.push(["# document.hasFocus with an editor open", String(await browser.execute(() => document.hasFocus()))]);
  await cell(browser, "editor.user-scroll", M, () => userScroll(browser, M, 60).then(() => "wheel+60"));
  await cell(browser, "editor.program-scroll", M, () => browser.execute(sel => { document.querySelector(sel).scrollTop += 120; return "scrollTop+120"; }, M));
  await cell(browser, "editor.grow", M, () => growAbove(browser, M, 300));
  await cell(browser, "editor.late-grow-2s", M, async () => { await delay(2000); return growAbove(browser, M, 150); });
  await esc();
  await cell(browser, "caret.bottom-click", M, () => clickRowText(browser, M, "last").then(() => "click near bottom"));
  await cell(browser, "caret.grow-during-reveal", M, async () => { await esc(); await clickRowText(browser, M, "last"); return growAbove(browser, M, 240); }, { wait: 50 });
  await esc();

  // An editor opened at the very top of a short page, then a late image above it (develop: its 10 s caret watch).
  await page("Short", 0, 0);
  if (opened) await clickRowText(browser, M, "last").catch(error => { opened = false; rows.push(["open editor on Short", "-", "-", "-", "error", String(error.message ?? error)]); });
  await cell(browser, "editor.top.image-above", M, async () => {
    return browser.execute(sel => { const sc = document.querySelector(sel);
      const content = sc.querySelector('[data-block-id] .block-content');
      const image = document.createElement("img"); image.style.cssText = "display:block;width:10px;height:600px";
      image.src = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="10" height="600"/>');
      content.append(image); return `image st=${sc.scrollTop}`; }, M);
  }, { visible: true, settle: 30 });
  await esc();

  // Route: leave and come back.
  await page("Reading", 2000);
  await cell(browser, "route.back", M, async () => {
    await openPageByName(browser, "Away"); await delay(500);
    await browser.keys(["Alt", "ArrowLeft"]);
    await browser.waitUntil(() => browser.execute(() => document.querySelector("h1.page-title")?.textContent?.includes("Reading")), { timeout: 10_000 });
    return "away+back";
  }, { settle: 60 });
  await cell(browser, "route.back.grow", M, () => growAbove(browser, M, 200));

  // Linked references and query results.
  await page("Topic", 2600, 2.5);
  await cell(browser, "refs.external-new-ref", M, async () => {
    return fresh("Topic");
  }, { settle: 30 });
  await page("Topic", 2600, 2.5);
  await cell(browser, "refs.grow", M, () => growAbove(browser, M, 300));
  await page("Tasks", 1800, 2.5);
  await cell(browser, "query.external-new-task", M, async () => {
    fs.writeFileSync(path.join(graph, "pages/Task 0.md"), Array.from({ length: 14 }, (_, j) => `- TODO Task 0/${j} with words to read\n`).join(""));
    await browser.waitUntil(() => browser.execute(() => document.body.textContent.includes("Task 0/13")), { timeout: 15_000 }).catch(() => {});
    return "file";
  }, { settle: 30 });
  await page("Tasks", 1800, 2.5);
  await cell(browser, "query.grow", M, () => growAbove(browser, M, 300));

  // A shrink near the bottom (H3): the browser clamps scrollTop before any observer runs.
  await page("Reading", 2400);
  if (opened) { await nearBottom(); await frames(browser, 10); await growAbove(browser, M, 600); await frames(browser, 10); await delay(300); await nearBottom(); }
  await cell(browser, "page.shrink-near-bottom", M, async () => `${await growAbove(browser, M, 0)}`);

  // Search (H1): a refresh adds hits above the reader's hit.
  await search();
  await cell(browser, "search.external-new-hits", M, async () => {
    fs.writeFileSync(path.join(graph, "pages/Needle 00.md"), needle(0, 13));
    const seen = await browser.waitUntil(() => browser.execute(() => document.querySelectorAll(".main-content [data-query-result]").length >= 85), { timeout: 15_000 }).catch(() => false);
    return `file shown=${seen}`;
  }, { settle: 30, kind: "hit" });
  await search();
  await cell(browser, "search.grow", M, () => growAbove(browser, M, 300, "[data-query-result]"), { kind: "hit" });

  // Unlinked references (H1): reference excerpt rows.
  await unlinked();
  await cell(browser, "unlinked.external-new-mention", M, async () => {
    return fresh("Quokka");
  }, { settle: 30, kind: "excerpt" });
  await unlinked();
  await cell(browser, "unlinked.grow", M, () => growAbove(browser, M, 300, ".reference-excerpt-row"), { kind: "excerpt" });

  // Journals feed.
  await feed();
  await cell(browser, "feed.external-day-above", M, async () => {
    const lastDay = await browser.execute(sel => { const sc = document.querySelector(sel); const top = sc.getBoundingClientRect().top;
      return [...sc.querySelectorAll('h1.journal-title, .journal-title')].filter(h => h.getBoundingClientRect().bottom < top).length; }, M);
    const k = Math.max(0, lastDay - 2);
    fs.writeFileSync(path.join(graph, "journals", dayFile(days[k])), Array.from({ length: 30 }, (_, j) => line(j, `Day${k} note`)).join(""));
    await browser.waitUntil(() => browser.execute(k => document.body.textContent.includes(`Day${k} note 29`), k), { timeout: 15_000 });
    return `file day ${k}`;
  }, { settle: 30 });
  await feed();
  await cell(browser, "feed.grow", M, () => growAbove(browser, M, 300));
  await cell(browser, "feed.late-grow-2s", M, async () => { await delay(2000); return growAbove(browser, M, 150); });

  // The right sidebar (H2): closed at startup, opened by a Shift-click, then closed and opened again.
  await sidebar(false);
  await cell(browser, "sidebar.opened-after-start.grow", S, () => growAbove(browser, S, 300));
  await sidebar(true);
  await cell(browser, "sidebar.reopened.grow", S, () => growAbove(browser, S, 300));
  }
  console.log(`# ua=${await browser.execute(() => navigator.userAgent)} nativeAnchor=${native}`);
} catch (error) {
  rows.push(["harness", "-", "-", "-", "error", String(error.message ?? error).slice(0, 200)]);
} finally {
  for (const r of rows) console.log(r.map(x => String(x).replace(/[\r\n\t]/g," ")).join("\t"));
  if (rows.some(r => r[4] === "error")) process.exitCode = 1;
  try { await browser?.deleteSession(); } catch {}
  try { slowServer?.close(); } catch {}
  driver.kill();
  stopWebdriverApplication(launcher);
  fixture.close?.();
  try { fixture.verify(); } catch (e) { console.log(`# fixture.verify: ${e.message}`); }
  fs.closeSync(log);
}
