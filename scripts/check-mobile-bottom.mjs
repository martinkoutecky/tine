// Real-layout check of the bottom of a phone window, in the app itself (browser mock): with the editing dock up, whatever
// stands at the bottom stands above it, a control nobody told about the dock too, and the caret's line stays in sight.
// jsdom lays nothing out, so none of this can be seen there.
// Usage: source scripts/env.sh && node scripts/check-mobile-bottom.mjs
//   BOTTOM_PICTURES=<dir>  also writes pictures and a table of where everything stands
import { chromium } from "playwright";
import { createServer } from "vite";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pictures = process.env.BOTTOM_PICTURES;
if (pictures) fs.mkdirSync(pictures, { recursive: true });
const port = Number(process.env.BOTTOM_PORT ?? 5274);
const failures = [], table = {};
let checks = 0;
const expect = (ok, what, got) => {
  checks += 1;
  if (!ok) failures.push(`${what}: ${JSON.stringify(got)}`);
};

const server = await createServer({ root, configFile: path.join(root, "vite.config.ts"), logLevel: "error",
  optimizeDeps: { entries: ["index.html"] },
  server: { port, strictPort: true, hmr: false, fs: { allow: [root, fs.realpathSync(path.join(root, "node_modules"))] } } });
await server.listen();
const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage"] });

const KEYBOARD = { portrait: 320, landscape: 170 };
const sizes = { portrait: { width: 390, height: 844 }, landscape: { width: 844, height: 390 } };

/** An iOS-style keyboard: the window keeps its size and the visual viewport shrinks. */
function fakeKeyboard() {
  const listeners = [], add = window.visualViewport.addEventListener.bind(window.visualViewport);
  window.visualViewport.addEventListener = (type, listener, how) => { listeners.push([type, listener]); add(type, listener, how); };
  window.keyboard = (height) => {
    const size = { width: innerWidth, height: innerHeight - height, offsetTop: 0, offsetLeft: 0, scale: 1 };
    if (window.visualViewport.fake) Object.assign(window.visualViewport, size);
    else {
      const view = Object.assign(new EventTarget(), size, { fake: true });
      Object.defineProperty(window, "visualViewport", { configurable: true, value: view });
      for (const [type, listener] of listeners) view.addEventListener(type, listener);
    }
    window.visualViewport.dispatchEvent(new Event("resize"));
  };
}

/** What stands at the bottom, by name. The last three are controls nothing in the app knows about. */
async function furnish(page) {
  await page.evaluate(async () => {
    const add = (parent, className, style, text) => {
      const el = Object.assign(document.createElement("div"), { className, textContent: text });
      el.style.cssText = style;
      return parent.appendChild(el);
    };
    const toasts = await import("/src/toasts.ts");
    toasts.pushToast({ id: "command-app-quit" }, "warn", { sticky: true });
    add(document.querySelector(".unsaved-sign"), "probe-sign", "height:28px;width:100%", "not saved");
    add(document.querySelector(".app-container"), "focus-refresh-status probe-status", "", "refreshing");
    add(document.querySelector(".main-container"), "probe-flow", "flex:0 0 auto;height:30px;background:#c33", "in the column");
    add(document.querySelector(".app-container"), "probe-fixed", "position:fixed;bottom:0;left:40px;width:90px;height:30px;background:#3c3;z-index:90", "fixed");
    add(document.body, "probe-body", "position:fixed;bottom:0;left:150px;width:90px;height:30px;background:#33c;z-index:90", "at the end");
  });
}
const NAMES = { help: ".help-corner", toast: ".toast", sign: ".unsaved-sign", status: ".probe-status",
  flow: ".probe-flow", fixed: ".probe-fixed", body: ".probe-body" };

const measure = (page) => page.evaluate((names) => {
  const bar = document.querySelector(".mobile-keyboard-toolbar")?.getBoundingClientRect();
  const out = { dockTop: bar && bar.height ? Math.round(bar.top) : null, at: {} };
  for (const [name, selector] of Object.entries(names)) {
    const el = document.querySelector(selector);
    if (!el) continue;
    const r = el.getBoundingClientRect();
    const x = r.left + Math.min(r.width / 2, 20), probe = /probe-(flow|fixed|body)/.test(el.className);
    // A control nobody knows about must be hit itself, or lie under a notice, which lies over everything; the app's
    // own may overlap one another, but not be under the dock.
    const hit = (y) => {
      const at = document.elementFromPoint(x, y);
      return probe ? !!at && (el.contains(at) || !!at.closest(".toast")) : !!at && !at.closest(".mobile-keyboard-toolbar");
    };
    out.at[name] = { left: Math.round(r.left), top: Math.round(r.top), right: Math.round(r.right), bottom: Math.round(r.bottom),
      uncovered: r.height > 0 && hit(r.top + 2) && hit(r.bottom - 2) };
  }
  return out;
}, NAMES);

/** The caret's line against the dock and against what its scroller shows. */
const caret = (page) => page.evaluate(() => {
  const editor = document.activeElement, scroller = editor.closest(".main-content");
  const range = window.getSelection().rangeCount ? window.getSelection().getRangeAt(0).getBoundingClientRect() : null;
  const line = range && range.height ? range : editor.getBoundingClientRect();
  return { top: line.top, bottom: line.bottom, shown: scroller.getBoundingClientRect().bottom,
    dock: document.querySelector(".mobile-keyboard-toolbar")?.getBoundingClientRect().top };
});

async function play(orientation, keyboard) {
  const name = `${orientation} ${keyboard}`, size = sizes[orientation], height = KEYBOARD[orientation];
  const context = await browser.newContext({ viewport: size, hasTouch: true, isMobile: true });
  try {
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    page.on("pageerror", (error) => failures.push(`${name}: ${String(error.stack).slice(0, 300)}`));
    await page.addInitScript(fakeKeyboard);
    await page.goto(`http://localhost:${port}/`, { timeout: 90000 });
    await page.waitForSelector("[data-block-id]", { timeout: 30000 });
    await page.addStyleTag({ content: ".toast { display: none !important; }" });
    await page.waitForTimeout(800);
    // Only the notice the check raises itself, once the edit has begun.
    const notices = () => page.addStyleTag({ content: ".toast { display: flex !important; }" });
    if (keyboard === "dock hidden") {
      await notices();
      await furnish(page);
      await page.waitForTimeout(300);
      table[name] = await measure(page);
      expect(table[name].dockTop === null, `${name}: no dock`, table[name].dockTop);
      if (pictures) await page.screenshot({ path: path.join(pictures, `${orientation}-hidden.png`) });
      return;
    }
    // The lowest block in sight, so that the dock and the sign have something to take from it.
    const at = await page.evaluate((limit) => {
      const all = [...document.querySelectorAll(".main-content .block-content")]
        .filter((el) => !el.querySelector(".code-block, a, table, .sheet-scroll, .block-task-checkbox, .block-marker, .date-chip")).map((el) => el.getBoundingClientRect())
        .filter((r) => r.height > 0 && r.bottom < limit);
      const r = all.at(-1);
      return { x: r.left + 8, y: r.top + r.height / 2 };
    }, size.height - 90);
    await page.touchscreen.tap(at.x, at.y);
    await page.waitForSelector(".mobile-keyboard-toolbar");
    await notices();
    await furnish(page);
    if (keyboard === "keyboard over the window") await page.evaluate((h) => window.keyboard(h), height);
    if (keyboard === "keyboard shrinks the window") {
      await page.setViewportSize({ width: size.width, height: size.height - height });
      await page.evaluate(() => window.dispatchEvent(new CustomEvent("tine-ime", { detail: true })));
    }
    await page.waitForTimeout(700);
    const got = table[name] = await measure(page);
    expect(got.dockTop !== null, `${name}: the dock is up`, got);
    for (const [what, r] of Object.entries(got.at)) {
      expect(r.bottom <= got.dockTop + 0.5, `${name}: ${what} ends above the dock at ${got.dockTop}`, r);
      expect(r.uncovered, `${name}: ${what} is uncovered`, r);
    }
    // The dock hangs below the page's end and is still pressed.
    const dock = await page.evaluate(() => {
      const bar = document.querySelector(".mobile-keyboard-toolbar"), r = bar.getBoundingClientRect();
      return bar.contains(document.elementFromPoint(r.left + 20, r.top + r.height / 2));
    });
    expect(dock, `${name}: the dock is uncovered`, dock);
    const typed = await caret(page);
    expect(typed.bottom <= Math.min(typed.shown, typed.dock) + 0.5, `${name}: the caret's line is in sight`, typed);
    if (pictures) await page.screenshot({ path: path.join(pictures, `${orientation}-${keyboard.replaceAll(" ", "-")}.png`) });
    // A sign that comes up while you type takes room from the page; the line you type in is brought back.
    await page.evaluate(() => {
      const more = document.createElement("div");
      more.style.cssText = "height:36px;width:100%";
      document.querySelector(".unsaved-sign").appendChild(more);
    });
    await page.waitForTimeout(500);
    const after = await caret(page);
    expect(after.bottom <= Math.min(after.shown, after.dock) + 0.5, `${name}: the caret's line is in sight under a new sign`, after);
  } catch (error) {
    failures.push(`${name}: ${String(error).split("\n").slice(0, 3).join(" ")}`);
  } finally {
    await context.close();
  }
}

/** The boxes over an edit, on a phone with a home indicator and an iOS-style keyboard that comes up, or changes,
 *  while they are open: a bottom sheet stands just above the bar, and the completion list stays at its line. */
async function boxes(orientation) {
  const name = `${orientation} boxes`, size = sizes[orientation], height = KEYBOARD[orientation];
  const context = await browser.newContext({ viewport: size, hasTouch: true, isMobile: true });
  try {
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    page.on("pageerror", (error) => failures.push(`${name}: ${String(error.stack).slice(0, 300)}`));
    await page.addInitScript(fakeKeyboard);
    await page.goto(`http://localhost:${port}/`, { timeout: 90000 });
    await page.waitForSelector("[data-block-id]", { timeout: 30000 });
    await page.addStyleTag({ content: ".toast { display: none !important; } :root { --system-inset-bottom: 34px; }" });
    await page.waitForTimeout(800);
    await page.evaluate(async () => {
      const doc = await import("/src/document/index.ts");
      const id = document.querySelector(".main-content .ls-block[data-block-id]:has(.block-children [data-block-id])").getAttribute("data-block-id");
      const comment = doc.node(id).children[0];
      doc.setBlockProperty(comment, "tine.quote", doc.node(id).raw.split("\n")[0]);
    });
    await page.waitForTimeout(400);
    const where = () => page.evaluate(() => {
      const of = (selector) => document.querySelector(selector)?.getBoundingClientRect();
      const sheet = of(".comment-bottom-sheet"), list = of(".autocomplete"), bar = of(".mobile-keyboard-toolbar");
      const range = window.getSelection().rangeCount ? window.getSelection().getRangeAt(0).getBoundingClientRect() : null;
      const line = range && range.height ? range : document.activeElement.getBoundingClientRect();
      return { dock: bar && bar.height ? bar.top : null, sheet: sheet && { top: sheet.top, bottom: sheet.bottom },
        list: list && { top: list.top, bottom: list.bottom }, line: { top: line.top, bottom: line.bottom } };
    });
    // Only a phone's width shows a thread as a bottom sheet.
    if (orientation === "portrait") {
      // A click, not a tap: the sample page puts a triangle over the middle of the marker.
      await page.locator(".margin-marker").first().dispatchEvent("click");
      await page.waitForSelector(".comment-bottom-sheet");
      await page.waitForTimeout(400);
      await page.locator(".comment-bottom-sheet .block-content >> visible=true").first().tap();
      await page.waitForSelector(".mobile-keyboard-toolbar", { state: "visible" });
      for (const [what, keyboard] of [["comes up", height], ["grows", height + 40], ["shrinks", height - 30]]) {
        await page.evaluate((h) => window.keyboard(h), keyboard);
        await page.waitForTimeout(500);
        const got = await where();
        expect(got.sheet && got.sheet.bottom <= got.dock + 0.5 && got.sheet.bottom >= got.dock - 10 && got.sheet.top >= -0.5,
          `${name}: the comment sheet stands just above the bar when the keyboard ${what}`, got);
      }
      if (pictures) await page.screenshot({ path: path.join(pictures, `${orientation}-comment-sheet.png`) });
    }
    await page.evaluate(() => window.keyboard(0));
    // Away from the sheet, and into a block low on the page, where the list opens above its line.
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await page.evaluate(() => document.activeElement?.blur());
    await page.waitForTimeout(500);
    await page.locator(".main-content .block-content >> visible=true").filter({ hasText: /\w{4}/ }).first().tap({ position: { x: 20, y: 8 } });
    await page.waitForSelector(".mobile-keyboard-toolbar", { state: "visible" });
    await page.evaluate((h) => window.keyboard(h), height);
    await page.waitForTimeout(500);
    await page.keyboard.press("End");
    await page.keyboard.press("Space");
    await page.keyboard.press("/");
    await page.waitForSelector(".autocomplete");
    for (const [what, keyboard] of [["opens", height], ["grows", height + 40], ["shrinks", height - 30]]) {
      await page.evaluate((h) => window.keyboard(h), keyboard);
      await page.waitForTimeout(500);
      const got = await where();
      // By its line; or, where neither side has room for it (landscape), over the line and down to the bar.
      const beside = got.list && (Math.abs(got.line.top - got.list.bottom) <= 12 || Math.abs(got.list.top - got.line.bottom) <= 12
        || orientation === "landscape" && got.dock - got.list.bottom <= 16);
      expect(beside && got.list.bottom <= got.dock + 0.5 && got.list.top >= -0.5,
        `${name}: the completion list stays at its line, above the bar, as the keyboard ${what}`, got);
    }
    if (pictures) await page.screenshot({ path: path.join(pictures, `${orientation}-completion-list.png`) });
  } catch (error) {
    failures.push(`${name}: ${String(error).split("\n").slice(0, 3).join(" ")}`);
  } finally {
    await context.close();
  }
}

try {
  for (const orientation of Object.keys(sizes)) await boxes(orientation);
  if (!process.env.BOXES_ONLY) for (const orientation of Object.keys(sizes))
    for (const keyboard of ["dock hidden", "no keyboard", "keyboard over the window", "keyboard shrinks the window"])
      await play(orientation, keyboard);
} finally {
  await browser.close();
  await server.close();
}
if (pictures) fs.writeFileSync(path.join(pictures, "table.json"), JSON.stringify(table, null, 1));
for (const failure of failures) console.log(`FAIL ${failure}`);
console.log(`${checks} checks, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
