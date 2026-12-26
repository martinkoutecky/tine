// Real-layout check of floating boxes, in the app itself (browser mock): a menu or panel stands whole in the visible
// part of its window and on top of the page, does not move while it is open, never lays a submenu over its row, and
// has the keys. jsdom lays nothing out, so none of this can be seen there.
// Usage: source scripts/env.sh && node scripts/check-floating-boxes.mjs [pattern of names]
//   FLOATING_BOXES_ROOT=<another checkout>  looks at that one instead
//   FLOATING_BOXES_TABLE=1                  prints where every other box stands
import { chromium } from "playwright";
import { chromiumPage, closeChromium, sleep, webkitPage } from "./lib/press-browsers.mjs";
import { createServer } from "vite";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = process.env.FLOATING_BOXES_ROOT ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const table = process.env.FLOATING_BOXES_TABLE ? {} : null;
const port = Number(process.env.FLOATING_BOXES_PORT ?? 5264);
const only = new RegExp(process.argv[2] ?? "");
const failures = [];
let checks = 0;
const expect = (ok, what, got) => {
  checks += 1;
  if (!ok) failures.push(`${what}: ${JSON.stringify(got)}`);
};

const server = await createServer({ root, configFile: path.join(root, "vite.config.ts"), logLevel: "error",
  ...(process.env.FLOATING_BOXES_ROOT ? { cacheDir: path.join(root, ".vite-check") } : {}), optimizeDeps: { entries: ["index.html"] },
  server: { port, strictPort: true, hmr: false, fs: { allow: [root, fs.realpathSync(path.join(root, "node_modules"))] } } });
await server.listen();
const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage"] });

const PANEL = ".page-props-panel", MENU = ".ctx-menu";
const phone = (width, height) => ({ viewport: { width, height }, hasTouch: true, isMobile: true });
const desktop = { viewport: { width: 1280, height: 800 } };

/** Queued here, run six at a time at the end. */
const queue = [];
const scenario = (name, options, run) => { if (only.test(name)) queue.push(() => play(name, options, run)); };
async function play(name, options, run) {
  const context = await browser.newContext(options);
  try {
    const page = await context.newPage();
    page.setDefaultTimeout(6000);
    page.on("pageerror", (error) => failures.push(`${name}: ${String(error.stack).slice(0, 300)}`));
    // An iOS-style keyboard: the window keeps its size, the visual viewport shrinks and may be panned.
    await page.addInitScript(() => {
      window.keyboard = (height, pan = 0) => {
        const view = Object.assign(new EventTarget(), { width: innerWidth, height: innerHeight - height, offsetTop: pan, offsetLeft: 0, scale: 1 });
        if (window.visualViewport.fake) Object.assign(window.visualViewport, { height: view.height, offsetTop: pan });
        else {
          Object.defineProperty(window, "visualViewport", { configurable: true, value: Object.assign(view, { fake: true }) });
          for (const [type, listener] of window.viewListeners) view.addEventListener(type, listener);
        }
        window.visualViewport.dispatchEvent(new Event("resize"));
        window.visualViewport.dispatchEvent(new Event("scroll"));
      };
      /** Scrolls only what a user can scroll: `scrollIntoView` also scrolls a box whose overflow is hidden. Then null
       *  when the middle of `el` is in the window and can be pressed, else where it stands. */
      window.reach = (el) => {
        const user = (flow) => flow === "auto" || flow === "scroll";
        const by = (from, to, low, high) => from < low ? from - low : Math.max(0, Math.min(to - high, from - low));
        for (let pass = 0; pass < 8; pass += 1) for (let holder = el.parentElement; holder; holder = holder.parentElement) {
          const flow = getComputedStyle(holder), a = el.getBoundingClientRect(), b = holder.getBoundingClientRect();
          if (user(flow.overflowY)) holder.scrollTop += by(a.top, a.bottom, b.top, b.bottom);
          if (user(flow.overflowX)) holder.scrollLeft += by(a.left, a.right, b.left, b.right);
        }
        const r = el.getBoundingClientRect();
        const inside = r.left >= -1 && r.top >= -1 && r.right <= innerWidth + 1 && r.bottom <= innerHeight + 1;
        return inside && el.contains(document.elementFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2))
          ? null : [r.left, r.top, r.right, r.bottom].map(Math.round);
      };
      window.viewListeners = [];
      const add = window.visualViewport.addEventListener.bind(window.visualViewport);
      window.visualViewport.addEventListener = (type, listener, how) => { window.viewListeners.push([type, listener]); add(type, listener, how); };
    });
    await page.goto(`http://localhost:${port}/`, { timeout: 90000 });
    await page.waitForSelector("[data-block-id]", { timeout: 20000 });
    await page.addStyleTag({ content: ".toast { display: none !important; }" });
    await page.waitForTimeout(500);
    await run(page, name);
  } catch (error) {
    failures.push(`${name}: ${String(error).split("\n").slice(0, 3).join(" ")}`);
  } finally {
    await context.close();
  }
}

/** Opens a box through the app's own opener: on the first block with children, or on its page. */
async function open(page, what, x, y, custom = 0) {
  await page.evaluate(async ([what, x, y, custom]) => {
    const ui = await import("/src/ui.ts"), doc = await import("/src/document/index.ts");
    const id = window.checkBlock ??= document.querySelector(".ls-block[data-block-id]:has(.block-children [data-block-id])").getAttribute("data-block-id");
    for (let i = 0; i < custom; i += 1) doc.setBlockProperty(id, `prop${i}`, `v${i}`);
    if (what === "menu") ui.openContextMenu(x, y, id);
    if (what === "page-menu") ui.openPageContextMenu(x, y, doc.node(id).page, doc.loadedPage(doc.node(id).page).kind, true);
    if (what === "props") ui.openBlockProps(id, x, y);
    if (what === "page-props") ui.openPageProps(doc.node(id).page, x, y);
    if (what === "sheet-menu") ui.setContextMenu({ x, y, kind: "sheet", ownerId: id, surface: "board", read: () => ({ rowSource: "query", groupBy: "state", groupFields: ["state", "priority"] }) });
  }, [what, x, y, custom]);
  await page.waitForTimeout(250);
}
const close = (page) => page.evaluate(async () => {
  const ui = await import("/src/ui.ts");
  ui.closeContextMenu(); ui.closePageProps();
});
const raw = (page) => page.evaluate(async () => {
  const doc = await import("/src/document/index.ts");
  const text = (id) => { const n = doc.node(id); return n ? [n.raw, n.children.map(text)] : null; };
  return JSON.stringify(doc.loadedPage(doc.node(window.checkBlock).page).roots.map(text));
});
const rect = (page, selector) => page.locator(selector).first().evaluate((el) => {
  const r = el.getBoundingClientRect();
  return { left: r.left, top: r.top, right: r.right, bottom: r.bottom, scrolls: el.scrollHeight > el.clientHeight + 1 };
});
const shownSubmenus = (page) => page.locator(".ctx-submenu-menu").evaluateAll((els) => els.filter((el) => getComputedStyle(el).visibility === "visible").length);

/** Inside `view`, nothing of the page over it, and its last control can be scrolled to and pressed. */
async function stands(page, selector, view, what) {
  const got = await page.locator(selector).first().evaluate((el, view) => {
    const r = el.getBoundingClientRect(), out = [];
    if (r.left < view.left - 1 || r.top < view.top - 1 || r.right > view.right + 1 || r.bottom > view.bottom + 1)
      out.push(`stands at ${[r.left, r.top, r.right, r.bottom].map(Math.round)} in ${[view.left, view.top, view.right, view.bottom]}`);
    // A box that lets the mouse through is hit only for this look at what lies over it.
    const through = getComputedStyle(el).pointerEvents === "none";
    if (through) el.style.pointerEvents = "auto";
    for (const [x, y] of [[r.left + 6, r.top + 6], [r.right - 6, r.top + 6], [(r.left + r.right) / 2, (r.top + r.bottom) / 2], [r.left + 6, r.bottom - 6], [r.right - 6, r.bottom - 6]]) {
      const hit = document.elementFromPoint(x, y);
      if (!el.contains(hit)) out.push(`covered at ${Math.round(x)},${Math.round(y)} by ${hit?.className || hit?.tagName}`);
    }
    if (through) el.style.pointerEvents = "";
    const controls = [...el.querySelectorAll("button, .ctx-item, input")].filter((c) => !c.closest(".ctx-submenu-menu") && c.getClientRects().length);
    const last = controls.at(-1);
    if (!last || el.matches(".peek-popup, .lightbox-overlay")) return out;
    const lost = window.reach(last), at = last.getBoundingClientRect();
    if (lost || at.bottom > view.bottom + 1) out.push(`last control "${last.textContent.slice(0, 20)}" at ${Math.round(at.top)}..${Math.round(at.bottom)} cannot be pressed`);
    return out;
  }, view);
  expect(!got.length, what, got);
}

/** What the two engines do by themselves with a press and with a key: the second half of a double-click, a press after
 *  the box is gone, and what is left of the Enter or Space that closed one. */
async function bothEngines() {
  const url = `http://localhost:${port}/`, size = { width: 1280, height: 800 };
  for (const [engine, start] of [["chromium", chromiumPage], ["webkit", webkitPage]]) {
    const page = await start(url, size, { ready: () => !!document.querySelector("[data-block-id]") });
    if (!page) { console.log("WebKitGTK is not installed: its engine was not looked at"); continue; }
    try {
      await sleep(700);
      const open = () => page.eval(() => [...document.querySelectorAll(".floating-box")].map((el) => el.className));
      const middle = (selector) => page.eval((selector) => {
        const r = document.querySelector(selector).getBoundingClientRect();
        return [r.left + r.width / 2, r.top + r.height / 2];
      }, selector);
      const press = async (selector) => { await page.move(...await middle(selector)); await page.down(1); await page.up(1); };
      const escape = async () => { await page.key("Escape"); await sleep(700); };
      const trigger = "[data-page-actions-trigger]";
      await press(trigger);
      await sleep(60);
      await page.key("Escape");
      await sleep(60);
      await press(trigger);
      await sleep(300);
      expect((await open()).some((name) => name.includes("ctx-menu")), `${engine}: press, Escape, press at once: the menu is open`, await open());
      await escape();
      await page.move(...await middle(trigger));
      // WebKitGTK counts the clicks of one request only; it leaves the button down.
      if (page.clicks) { await page.clicks(2); await page.up(2); } else for (const n of [1, 2]) { await page.down(n); await page.up(n); }
      await sleep(300);
      expect((await open()).some((name) => name.includes("ctx-menu")), `${engine}: a double-click leaves the menu open`, await open());
      await escape();
      for (const key of ["Enter", " "]) {
        await press(trigger);
        await sleep(300);
        await press('[data-page-action-id="page-properties"]');
        await sleep(300);
        await page.eval((key) => {
          const field = document.querySelector(".page-props-panel .pp-input");
          field.focus();
          if (key === " ") field.addEventListener("keydown", (event) => {
            if (event.key === " ") import("/src/ui.ts").then((ui) => ui.closePageProps());
          });
        }, key);
        await page.key(key);
        await sleep(500);
        const left = await open();
        expect(!left.length, `${engine}: ${JSON.stringify(key)} closes the panel and nothing opens`, left);
        await escape();
      }
    } finally {
      await page.close();
    }
  }
  await closeChromium();
}

const sizes = [["desktop", 1280, 800, {}], ["split", 600, 400, {}], ["small phone", 375, 629, phone(375, 629)],
  ["landscape", 844, 390, phone(844, 390)], ["reporter", 540, 600, { deviceScaleFactor: 2 }], ["narrow", 330, 660, phone(330, 660)]];
try {
  for (const [name, width, height, options] of sizes) {
    scenario(`whole ${name}`, { viewport: { width, height }, ...options }, async (page, name) => {
      const view = { left: 0, top: 0, right: width, bottom: height };
      for (const [what, selector] of [["menu", MENU], ["page-menu", MENU], ["sheet-menu", MENU], ["props", PANEL], ["page-props", PANEL]]) {
        for (const [x, y] of [[2, 2], [width - 3, 3], [width / 2, height / 2], [3, height - 3], [width - 3, height - 3]]) {
          await open(page, what, x, y);
          await stands(page, selector, view, `${name}: ${what} opened at ${x},${y}`);
          await close(page);
        }
      }
    });
  }

  // Every other box, each opened the way the app opens it, near the lower right corner where it can choose.
  const click = (selector) => async (page) => { await page.locator(`${selector} >> visible=true`).first().click(); };
  const ui = (call) => (page, width, height) => page.evaluate(async ([call, x, y]) => {
    const ui = await import("/src/ui.ts"), doc = await import("/src/document/index.ts"), nav = await import("/src/navigation/index.ts");
    const id = document.querySelector(".ls-block[data-block-id]:has(.block-children [data-block-id])").getAttribute("data-block-id");
    const all = { ui, doc, nav, id, x, y, at: (path) => import(path) };
    await new Function(...Object.keys(all), `return (async () => { ${call} })()`)(...Object.values(all));
  }, [call, width - 20, height - 40]);
  const type = (...keys) => async (page) => {
    await page.locator(".block-content >> visible=true").filter({ hasText: /\w{4}/ }).first().click({ position: { x: 20, y: 8 } });
    await page.waitForTimeout(300);
    for (const key of keys) await page.keyboard.press(key);
  };
  const sidebar = async (page) => { await ui(`nav.open(id, "sidebar"); nav.open({ name: "Sheets demo", pageKind: "page" }, "sidebar"); ui.setRightSidebarOpen(true);`)(page, 0, 0); await page.waitForTimeout(400); };
  const queryMenu = async (page) => {
    await ui(`nav.open({ name: "Sheets demo", pageKind: "page" });`)(page, 0, 0);
    for (let i = 0; i < 25 && !await page.locator(".query-block .qc-actions").count(); i += 1) {
      await page.evaluate(() => [...document.querySelectorAll("[data-block-id]")].at(-1).scrollIntoView());
      await page.waitForTimeout(150);
    }
    const query = page.locator(".query-block:has(.qc-actions)").first();
    await query.scrollIntoViewIfNeeded();
    await query.hover();
    await query.locator(".qc-actions summary").click();
  };
  const picture = `ui.openLightbox("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='300' height='200'/%3E");`;
  const others = [
    ["share", ".share-dialog", ui(`(await at("/src/shareState.ts")).openShareDialog({ page: doc.node(id).page });`)],
    ["unsaved changes", ".unsaved-recovery-panel", ui(`(await at("/src/unsavedRecovery.ts")).openUnsavedRecovery();`)],
    ["comment name", ".comment-name-prompt", ui(`const { setCommentNameRequest: ask } = await at("/src/comments/commentNamePrompt.ts"); ask({ finish: () => ask(null) });`)],
    ["bullet note", ".bullet-tooltip", async (page) => { await page.mouse.move(2, 2); await page.locator(".bullet-container >> visible=true").first().hover(); }],
    ["date picker", ".date-picker", ui(`ui.openDatePicker(id, "scheduled", x, y);`)],
    ["calendar", ".calendar-jump-pop", click(".topbar [data-toolbar-action=calendar], .topbar .icon-btn[title*='date']")],
    ["formula form", ".formula-editor", ui(`ui.openFormulaEditor({ mode: "add", ownerId: id, x, y, expr: "", formulas: [], fields: ["state"] });`)],
    ["completion list", ".autocomplete", type("End", "Space", "/")],
    ["marking toolbar", ".sel-toolbar", type("End", "Shift+Home")],
    ["preview", ".peek-popup", async (page) => page.locator(".page-ref >> visible=true").first().hover()],
    ["all tabs", ".tab-overview", async (page) => {
      await ui(`for (let i = 0; i < 14; i += 1) nav.open({ name: "A page with a long name " + i, pageKind: "page" }, "background");`)(page, 0, 0);
      await page.waitForTimeout(300);
      await click("[data-tab-overview-trigger]")(page);
    }],
    ["sidebar menu", ".rs-actions-menu", async (page) => { await sidebar(page); await click("[data-right-sidebar-actions]")(page); }],
    ["sidebar item menu", ".rs-actions-menu", async (page) => { await sidebar(page); await click("[data-right-sidebar-item-actions]")(page); }],
    ["toolbar overflow", ".topbar-overflow-menu", click("[data-topbar-overflow-trigger]")],
    ["workspaces", ".workspace-menu", async (page) => { await ui(`ui.setLeftSidebarOpen(true);`)(page, 0, 0); await page.waitForTimeout(400); await click(".workspace-switcher button")(page); }],
    ["graphs", ".graph-switch-menu", async (page) => { await ui(`ui.setLeftSidebarOpen(true);`)(page, 0, 0); await page.waitForTimeout(400); await click(".graph-switch-btn")(page); }],
    ["help", ".help-menu", ui(`ui.toggleHelpPopup();`)],
    ["search", ".switcher", ui(`ui.openSwitcher();`)],
    ["settings", ".settings-modal", ui(`ui.openSettings();`)],
    ["css editor", ".css-editor, .settings-modal", ui(`(await at("/src/prefs/cssEditor.ts")).openCssEditor(false, () => {});`)],
    ["export", ".export-modal", ui(`ui.openExportModal([id]);`)],
    ["print", ".pdf-export-modal", ui(`ui.openPdfExport(doc.node(id).page);`)],
    ["graph name", ".graph-name-prompt", ui(`void (await at("/src/graphNamePrompt.ts")).askGraphName({ dir: "/parent", inApp: false, suggestion: "notes" }, async () => null);`)],
    ["link question", ".link-scheme-prompt", ui(`void (await at("/src/linkSchemePrompt.ts")).askLinkScheme("zotero", "zotero://select/x", () => true);`)],
    ["picture", ".lightbox-overlay", ui(picture)],
    ["picture menu", ".lightbox-menu", async (page, width, height) => {
      await ui(picture)(page, 0, 0);
      const box = await page.locator(".lightbox-img").boundingBox();
      await page.mouse.click(box.x + box.width - 3, box.y + box.height - 3, { button: "right" });
    }],
    ["sound", ".audio-panel", (page) => page.evaluate(() => window.__tineOpenAudio("data:audio/wav;base64,UklGRg==", "a.wav"))],
    ["query menu", ".qc-menu", async (page) => {
      await queryMenu(page);
    }],
    ["query condition", ".qs-popover, .qs-add-wrap .qs-menu", async (page) => {
      await queryMenu(page);
      await page.locator(".qc-menu button").nth(1).click();
      await page.locator(".qs-add").first().click();
    }],
    ["notice", ".toast", ui(`(await at("/src/toasts.ts")).pushToast("A notice", "error");`)],
  ];
  const short = [["reporter", 540, 600, { deviceScaleFactor: 2 }], ["split", 600, 400, {}], ["landscape", 844, 390, phone(844, 390)],
    ["800x500", 800, 500, {}], ["640x480", 640, 480, {}], ["1024@150", 1024, 600, {}, 1.5], ["1280@150", 1280, 800, {}, 1.5],
    ["1024@150-native", 683, 400, { deviceScaleFactor: 1.5 }], ["1280@150-native", 853, 533, { deviceScaleFactor: 1.5 }]];
  const zoomed = (page, zoom) => zoom && page.evaluate(async (zoom) => (await import("/src/prefs/zoom.ts")).applyAndroidInterfaceZoom(zoom), zoom);
  const speak = (page, language) => page.evaluate(async (language) => {
    (await import("/src/i18n/preference.ts")).setUiLanguage(language);
    if (language === "fa") document.documentElement.dir = "rtl";
    await new Promise((done) => setTimeout(done, 400));
  }, language);

  // Settings: every item of the list and the buttons of the head can be reached and pressed.
  for (const [name, width, height, options, zoom] of short) for (const language of ["en", "zh-CN", "fa"]) {
    scenario(`settings ${name} ${language}`, { viewport: { width, height }, ...options }, async (page, name) => {
      await zoomed(page, zoom);
      await speak(page, language);
      await ui(`ui.openSettings("appearance");`)(page, 0, 0);
      await page.waitForSelector(".settings-close");
      await page.waitForTimeout(300);
      const got = await page.evaluate(() => {
        const all = [...document.querySelectorAll(".settings-nav-item, .settings-search-input, .settings-maximize, .settings-close")].filter((el) => el.getClientRects().length);
        return { count: all.length, lost: all.map((el) => [el.getAttribute("data-settings-tab") ?? el.className, window.reach(el)]).filter(([, at]) => at) };
      });
      expect(got.count > 10 && !got.lost.length, `${name}: everything can be reached`, got);
      if (language === "fa") {
        const [close, title] = [await rect(page, ".settings-close"), await rect(page, ".settings-pane-title")];
        expect(close.right <= title.left + 1, `${name}: the close button is at the end edge`, { close, title });
      }
      const press = async (selector) => {
        const at = await page.locator(selector).last().evaluate((el) => { window.reach(el); const r = el.getBoundingClientRect(); return [(r.left + r.right) / 2, (r.top + r.bottom) / 2]; });
        await page.mouse.click(...at);
        await page.waitForTimeout(200);
      };
      await press(".settings-nav-item");
      expect(await page.locator(".settings-nav-item").last().evaluate((el) => el.classList.contains("active")), `${name}: the last item can be pressed`, null);
      await press(".settings-maximize");
      expect(await page.locator(".settings-maximize").getAttribute("aria-pressed") === "true", `${name}: Maximize can be pressed`, null);
      await press(".settings-maximize");
      await press(".settings-close");
      expect(await page.locator(".settings-modal").count() === 0, `${name}: Close can be pressed`, null);
    });
  }
  for (const [name, width, height, options, zoom] of [...short, ["640@150", 640, 480, {}, 1.5]]) {
    scenario(`css editor ${name}`, { viewport: { width, height }, ...options }, async (page, name) => {
      await zoomed(page, zoom);
      await ui(`(await at("/src/prefs/cssEditor.ts")).openCssEditor(false, () => {});`)(page, 0, 0);
      await page.waitForSelector(".css-editor textarea");
      await page.waitForTimeout(300);
      const got = await page.locator(".css-editor").evaluate((box) => {
        const b = box.getBoundingClientRect();
        return [...box.querySelectorAll("h2, textarea, button")].map((el) => [el.tagName, el.getBoundingClientRect()])
          .filter(([tag, r]) => r.top < b.top - 1 || r.bottom > b.bottom + 1 || r.left < b.left - 1 || r.right > b.right + 1 || tag === "TEXTAREA" && r.height < 20)
          .map(([tag, r]) => [tag, r.top, r.bottom, b.top, b.bottom].map((v) => typeof v === "string" ? v : Math.round(v)));
      });
      expect(!got.length, `${name}: the editor and its buttons lie inside`, got);
    });
  }
  // The first-run page: taller than the window, it still shows its title and close button on the way up.
  for (const [name, width, height, options, zoom] of [["640x442", 640, 442, {}], ...short]) {
    scenario(`welcome ${name}`, { viewport: { width, height }, ...options }, async (page, name) => {
      await zoomed(page, zoom);
      await ui(`ui.openWelcome();`)(page, 0, 0);
      await page.waitForSelector(".welcome-close");
      await page.waitForTimeout(300);
      const got = await page.evaluate(() => [".welcome-title", ".welcome-close"].map((s) => [s, window.reach(document.querySelector(s))]).filter(([, at]) => at));
      expect(!got.length, `${name}: the title and close button can be scrolled to`, got);
      const at = await page.locator(".welcome-close").evaluate((el) => { window.reach(el); const r = el.getBoundingClientRect(); return [(r.left + r.right) / 2, (r.top + r.bottom) / 2]; });
      await page.mouse.click(...at);
      await page.waitForTimeout(200);
      expect(await page.locator(".welcome-overlay").count() === 0, `${name}: Close can be pressed`, null);
    });
  }
  // A wheel or a finger over a dialog, its list or its veil never moves the page behind.
  for (const [width, height, options] of [[640, 480, {}], [375, 629, phone(375, 629)]]) {
    scenario(`page stays ${width}x${height}`, { viewport: { width, height }, ...options }, async (page, name) => {
      const cdp = options.hasTouch ? await page.context().newCDPSession(page) : null;
      const moved = () => page.locator(".main-content").first().evaluate((el) => el.scrollTop);
      const scroll = async (x, y) => {
        for (let i = 0; i < 4; i += 1) {
          if (cdp) {
            const from = y, far = Math.min(300, y - 2), touch = (type, at) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: at === undefined ? [] : [{ x, y: at }] });
            await touch("touchStart", from);
            for (let step = 1; step <= 12; step += 1) { await touch("touchMove", from - far * step / 12); await page.waitForTimeout(16); }
            await touch("touchEnd");
          } else { await page.mouse.move(x, y); await page.mouse.wheel(0, 400); }
          await page.waitForTimeout(100);
        }
      };
      await page.locator(".main-content").first().evaluate((el) => { el.scrollTop = 0; });
      await scroll(width / 2, height / 2);
      expect(await moved() > 0, `${name}: control, the gesture moves the page`, await moved());
      await page.waitForTimeout(1500); // a finger's fling dies out
      for (const [what, selector, call] of [["settings", ".settings-modal", `ui.openSettings("appearance");`], ["export", ".export-modal", `ui.openExportModal([id]);`],
        ["css editor", ".css-editor", `(await at("/src/prefs/cssEditor.ts")).openCssEditor(false, () => {});`]]) {
        await page.locator(".main-content").first().evaluate((el) => { el.scrollTop = 0; });
        await ui(call)(page, 0, 0);
        await page.waitForSelector(selector);
        await page.waitForTimeout(300);
        const box = await rect(page, selector);
        for (const [x, y] of [[(box.left + box.right) / 2, (box.top + box.bottom) / 2], [box.left + 20, box.bottom - 20], [3, height - 3]]) await scroll(x, y);
        expect(await moved() === 0, `${name}: the page stays behind ${what}`, await moved());
        await page.keyboard.press("Escape");
        await page.waitForTimeout(300);
      }
    });
  }
  scenario("clone dialog: Enter", phone(375, 629), async (page) => {
    await page.evaluate(async () => {
      const b = (await import("/src/interface/index.ts")).backend();
      window.calls = { sign: 0, clone: 0 };
      b.pickFolder = async () => "/parent";
      b.gitSetupSignIn = async () => { window.calls.sign += 1; };
      b.gitCloneGraph = async () => (window.calls.clone += 1) === 1 ? { kind: "auth-required" } : { kind: "cloned", root: "/parent/notes" };
      (await import("/src/ui.ts")).openWelcome();
    });
    await page.locator(".welcome-choice").first().click();
    await page.locator("input[type=url]").fill("https://example.com/me/notes.git");
    await page.keyboard.press("Enter");
    await page.locator("input[type=password]").waitFor();
    await page.locator('input[autocomplete="username"]').fill("me");
    await page.locator("input[type=password]").fill("secret");
    await page.keyboard.press("Enter");
    await page.waitForTimeout(500);
    const calls = await page.evaluate(() => window.calls);
    expect(calls.sign === 1 && calls.clone === 2, "Enter in the token field signs in and clones", calls);
  });

  for (const [name, width, height, options, zoom] of [...sizes, ["keyboard", 390, 812, phone(390, 812)],
    ["phone 360", 360, 640, phone(360, 640)], ["800x500", 800, 500, {}], ["640x480", 640, 480, {}],
    ["1024@150", 683, 400, { deviceScaleFactor: 1.5 }], ["1280@150", 853, 533, { deviceScaleFactor: 1.5 }]]) for (let part = 0; part < 5; part += 1)
    scenario(`others ${name} ${part}`, { viewport: { width, height }, ...options }, async (page, name) => {
      const keyboard = name.includes("keyboard") ? 336 : 0;
      if (keyboard) await page.evaluate((height) => window.keyboard(height), keyboard);
      await zoomed(page, zoom);
      for (const [what, selector, opened] of others.filter((_, i) => i % 5 === part)) {
        try {
          if (what === "notice") await page.addStyleTag({ content: ".toast { display: flex !important; }" });
          if (width < 900) await ui(`ui.setLeftSidebarOpen(false); ui.setRightSidebarOpen(false); await new Promise((done) => setTimeout(done, 300));`)(page, 0, 0);
          await opened(page, width, height - keyboard);
          await page.locator(selector).first().waitFor();
        } catch (error) {
          if (table) (table[what] ??= {})[name.split(" ")[1]] = `not opened: ${String(error).split("\n")[0].slice(0, 60)}`;
          else if (width >= 1200 && what !== "toolbar overflow" /* a wide bar has room for all its buttons */) expect(false, `${name}: ${what} opens`, String(error).split("\n")[0]);
          await page.keyboard.press("Escape");
          continue;
        }
        await page.waitForTimeout(250);
        const at = await rect(page, selector);
        await stands(page, selector, // a picture takes the whole window, and no notice stands over a keyboard the window does not know of
          { left: 0, top: 0, right: width, bottom: height - (what === "picture" || what === "notice" ? 0 : keyboard) }, `${name}: ${what}`);
        if (table) (table[what] ??= {})[name.split(" ")[1]] = `${[at.left, at.top, at.right, at.bottom].map(Math.round)}${failures.filter((f) => f.startsWith(`${name}: ${what}: `)).map((f) => ` ✗ ${f.slice(name.length + what.length + 4)}`)}`;
        for (let i = 0; i < 3 && await page.locator(selector).count(); i += 1) { await page.keyboard.press("Escape"); await page.waitForTimeout(150); }
        if (what === "bullet note") await page.mouse.move(2, 2);
        else if (await page.locator(selector).count()) expect(what === "notice", `${name}: ${what}: Escape closes it`, null);
      }
    });

  scenario("over panes and sidebars", { viewport: { width: 1200, height: 600 } }, async (page) => {
    await open(page, "menu", 300, 60);
    await close(page);
    await page.evaluate(async () => {
      const nav = await import("/src/navigation/index.ts");
      nav.open(window.checkBlock, "sidebar");
      nav.splitPane("main", "row");
    });
    await page.waitForTimeout(600);
    const places = await page.evaluate(() => [...document.querySelectorAll("[data-pane-id], .right-sidebar, .left-sidebar")].map((el) => {
      const r = el.getBoundingClientRect();
      return [el.className, r.left, r.top, r.right, r.bottom];
    }).filter(([, left, , right]) => right - left > 50));
    expect(places.length >= 4, "two panes and both sidebars are shown", places);
    for (const [, left, top, right, bottom] of places) for (const [x, y] of [[left + 5, top + 5], [right - 5, (top + bottom) / 2], [left + 5, bottom - 5]])
      for (const [what, selector] of [["menu", MENU], ["props", PANEL]]) {
        await open(page, what, x, y);
        await stands(page, selector, { left: 0, top: 0, right: 1200, bottom: 600 }, `${what} over panes and sidebars at ${x},${y}`);
        await close(page);
      }
    for (const pane of ["[data-pane-id]", ".right-sidebar"]) {
      await page.locator(`${pane} .ls-block[data-block-id]`).first().locator(".bullet-container").first().click({ button: "right" });
      await page.waitForTimeout(200);
      await stands(page, MENU, { left: 0, top: 0, right: 1200, bottom: 600 }, `the menu of a bullet in ${pane}`);
      await close(page);
    }
  });
  scenario("keyboard", phone(390, 812), async (page) => {
    for (const [what, selector] of [["menu", MENU], ["props", PANEL], ["page-props", PANEL]]) {
      for (const pan of [0, 100, 250]) {
        await page.evaluate((pan) => window.keyboard(336, pan), pan);
        await open(page, what, 100, 500);
        await stands(page, selector, { left: 0, top: pan, right: 390, bottom: pan + 476 }, `keyboard up, panned by ${pan}: ${what}`);
        await close(page);
      }
      await page.evaluate(() => window.keyboard(0));
      await open(page, what, 100, 700);
      await page.evaluate(() => window.keyboard(336));
      await page.waitForTimeout(200);
      await stands(page, selector, { left: 0, top: 0, right: 390, bottom: 476 }, `keyboard comes while it is open: ${what}`);
      await close(page);
      await page.evaluate(() => window.keyboard(0));
    }
  });
  scenario("window shrinks", desktop, async (page) => {
    for (const [what, selector] of [["menu", MENU], ["props", PANEL]]) {
      await page.setViewportSize({ width: 1280, height: 800 });
      await open(page, what, 1000, 700);
      await page.setViewportSize({ width: 700, height: 300 });
      await page.waitForTimeout(200);
      await stands(page, selector, { left: 0, top: 0, right: 700, bottom: 300 }, `the window shrinks: ${what}`);
      await close(page);
    }
  });
  scenario("zoom", phone(412, 800), async (page) => {
    for (const zoom of [1.5, 0.8]) {
      await page.evaluate(async (zoom) => (await import("/src/prefs/zoom.ts")).applyAndroidInterfaceZoom(zoom), zoom);
      for (const [what, selector] of [["menu", MENU], ["props", PANEL]]) {
        await open(page, what, 40, 60);
        const at = await rect(page, selector);
        await stands(page, selector, { left: 0, top: 0, right: 412, bottom: 800 }, `zoom ${zoom}: ${what}`);
        if (zoom < 1) expect(Math.abs(at.left - 40) <= 1 && Math.abs(at.top - 60) <= 1, `zoom ${zoom}: ${what} opens at the finger`, at);
        await close(page);
        await open(page, what, 400, 780);
        await stands(page, selector, { left: 0, top: 0, right: 412, bottom: 800 }, `zoom ${zoom}, low: ${what}`);
        await close(page);
      }
    }
  });
  scenario("safe areas", phone(844, 390), async (page) => {
    await page.evaluate(() => { for (const [side, px] of [["left", 47], ["right", 47], ["bottom", 21], ["top", 10]]) document.documentElement.style.setProperty(`--system-inset-${side}`, `${px}px`); });
    for (const [what, selector] of [["menu", MENU], ["props", PANEL]]) for (const [x, y] of [[2, 2], [840, 380]]) {
      await open(page, what, x, y);
      await stands(page, selector, { left: 47, top: 10, right: 797, bottom: 369 }, `safe areas: ${what} at ${x},${y}`);
      await close(page);
    }
  });
  for (const [width, height, options] of [[1280, 800, {}], [375, 629, phone(375, 629)]]) {
    scenario(`right to left ${width}`, { viewport: { width, height }, ...options }, async (page, name) => {
      await page.evaluate(() => { document.documentElement.dir = "rtl"; });
      for (const [what, selector] of [["menu", MENU], ["props", PANEL]]) for (const x of [3, width / 2, width - 3]) {
        await open(page, what, x, 200);
        await stands(page, selector, { left: 0, top: 0, right: width, bottom: height }, `${name}: ${what} at ${x}`);
        await close(page);
      }
    });
  }

  scenario("stays: rows that open", desktop, async (page) => {
    const tops = () => page.locator(`${MENU} > *`).evaluateAll((els) => els.map((el) => el.getBoundingClientRect().top));
    await open(page, "menu", 300, 60);
    const menu = await rect(page, MENU), rows = await tops();
    // The window ends just under the menu, so the form that opens has no room below.
    await page.setViewportSize({ width: 1280, height: Math.ceil(menu.bottom) + 10 });
    await page.waitForTimeout(200);
    await page.locator(".ctx-item", { hasText: "Make a template" }).click();
    await page.waitForTimeout(200);
    const after = await rect(page, MENU), now = await tops();
    expect(after.top === menu.top && after.left === menu.left, "a form that opens leaves the block menu where it is", { menu, after });
    expect(rows.slice(0, -1).every((top, i) => Math.abs(top - now[i]) <= 12), "and its rows too", { rows, now });
    await stands(page, MENU, { left: 0, top: 0, right: 1280, bottom: Math.ceil(menu.bottom) + 10 }, "block menu with the template form open");
  });
  scenario("stays: page icon", desktop, async (page) => {
    await open(page, "page-menu", 300, 80);
    await close(page);
    const icon = () => page.evaluate(async () => {
      const doc = await import("/src/document/index.ts"), ui = await import("/src/ui.ts");
      const name = doc.node(window.checkBlock).page;
      return [doc.pageHeaderProperties(doc.loadedPage(name), null, true).find(([key]) => key === "icon")?.[1] ?? null, !!ui.contextMenu()];
    });
    await page.evaluate(async () => {
      const doc = await import("/src/document/index.ts");
      doc.setPageProperty(doc.node(window.checkBlock).page, "icon", "X");
    });
    for (const y of [60, 101, 300, 700]) {
      await open(page, "page-menu", 300, y);
      const natural = await rect(page, MENU);
      await page.setViewportSize({ width: 1280, height: Math.max(300, Math.ceil(natural.bottom) + 10) });
      await page.waitForTimeout(150);
      const before = await rect(page, MENU);
      await page.locator('[data-page-action-id="set-page-icon"]').dblclick();
      await page.waitForTimeout(200);
      const [value, stillOpen] = await icon();
      expect(value === "X" && stillOpen, `a double-click on Set page icon opens its form and keeps the icon (opened at ${y})`, { value, stillOpen });
      const after = stillOpen ? await rect(page, MENU) : null;
      expect(after?.top === before.top, `the page menu stays when the icon form opens (opened at ${y})`, { before, after });
      await close(page);
      await page.setViewportSize({ width: 1280, height: 800 });
    }
  });
  for (const [name, options] of [["desktop", desktop], ["short", { viewport: { width: 700, height: 420 } }], ["phone", phone(375, 629)]]) {
    scenario(`stays: remove a property, ${name}`, options, async (page, name) => {
      const count = () => page.evaluate(async () => (await import("/src/document/index.ts")).node(window.checkBlock).raw.match(/prop\d+::/g)?.length ?? 0);
      const layout = () => page.locator(`${PANEL}, ${PANEL} .pp-field`).evaluateAll((els) => els.map((el) => el.getBoundingClientRect().top));
      let left = 6;
      await open(page, "props", 200, options.viewport.height - 60, left);
      for (const index of [5, 0, 2]) {
        const button = page.locator(`${PANEL} .pp-remove[title="Remove prop${index}"]`);
        await button.scrollIntoViewIfNeeded();
        const at = await button.boundingBox(), before = await layout();
        const x = at.x + at.width / 2, y = at.y + at.height / 2;
        if (options.hasTouch) { await page.touchscreen.tap(x, y); await page.touchscreen.tap(x, y); }
        else await page.mouse.dblclick(x, y);
        await page.waitForTimeout(250);
        left -= 1;
        expect(await count() === left, `${name}: a double press on Remove prop${index} removes one property`, { left, got: await count() });
        left = await count();
        const after = await layout();
        expect(JSON.stringify(before) === JSON.stringify(after), `${name}: nothing in the panel moves when prop${index} goes`, { before, after });
      }
    });
  }
  scenario("stays: undo", desktop, async (page) => {
    const undo = () => page.evaluate(async () => { const doc = await import("/src/document/index.ts"); await (doc.undo ?? doc.undoEdit)(); });
    const layout = (selector) => page.locator(selector).evaluateAll((els) => els.map((el) => [el.textContent.slice(0, 30), el.getBoundingClientRect().top]));
    await open(page, "menu", 300, 60);
    await close(page);
    await page.evaluate(async () => (await import("/src/document/index.ts")).setBlockProperty(window.checkBlock, "template", "check"));
    await open(page, "menu", 300, 60);
    let before = await layout(`${MENU}, ${MENU} > *`);
    await undo();
    await page.waitForTimeout(250);
    let after = await layout(`${MENU}, ${MENU} > *`);
    expect(JSON.stringify(before) === JSON.stringify(after), "undo elsewhere moves no row of an open block menu", { before, after });
    await close(page);
    await page.evaluate(async () => (await import("/src/document/index.ts")).setBlockProperty(window.checkBlock, "owner", "ann"));
    await open(page, "props", 300, 600);
    before = await layout(`${PANEL}, ${PANEL} .pp-field`);
    await undo();
    await page.waitForTimeout(250);
    after = await layout(`${PANEL}, ${PANEL} .pp-field`);
    expect(JSON.stringify(before) === JSON.stringify(after), "undo elsewhere moves no row of an open properties panel", { before, after });
  });

  for (const [width, height] of [[330, 660], [330, 700], [330, 560], [390, 660], [390, 300], [390, 150]]) {
    scenario(`submenu tap ${width}x${height}`, phone(width, height), async (page, size) => {
      for (const where of ["nearest", "start", "center"]) {
        const name = `${size} ${where}`;
        await open(page, "menu", 80, Math.min(300, height - 50));
        const before = await raw(page);
        const row = page.locator(".ctx-submenu", { hasText: "Show children as" }).last();
        await row.evaluate((el, block) => el.scrollIntoView({ block }), where);
        await page.waitForTimeout(200);
        const at = await row.boundingBox();
        for (const taps of [1, 2]) {
          for (let i = 0; i < taps; i += 1) await page.touchscreen.tap(at.x + 40, at.y + at.height / 2);
          await page.waitForTimeout(300);
          expect(await page.locator(MENU).count() === 1 && await raw(page) === before, `${name}: ${taps} tap(s) on the row choose nothing`, null);
          if (!await page.locator(MENU).count()) return;
        }
        expect(await shownSubmenus(page) === 1, `${name}: a tap opens the submenu`, await shownSubmenus(page));
        const over = await row.evaluate((el) => {
          const head = el.getBoundingClientRect(), list = el.querySelector(".ctx-submenu-menu").getBoundingClientRect();
          const x = Math.min(head.right, list.right) - Math.max(head.left, list.left), y = Math.min(head.bottom, list.bottom) - Math.max(head.top, list.top);
          return x > 1 && y > 1 ? { head: [head.top, head.bottom], list: [list.top, list.bottom] } : null;
        });
        expect(!over, `${name}: the submenu covers no part of its row`, over);
        const tall = height >= 300;
        const last = row.locator(".ctx-submenu-menu > .ctx-item").last();
        if (tall) {
          const reach = await last.evaluate((el) => { el.parentElement.scrollTop = 9999; const r = el.getBoundingClientRect(); return el.contains(document.elementFromPoint(r.left + 10, r.top + r.height / 2)); });
          expect(reach, `${name}: its last choice can be pressed`, reach);
        }
        await page.locator(MENU).evaluate((el) => { el.scrollTop = 0; });
        await page.waitForTimeout(150);
        const moved = await row.evaluate((el, top) => Math.abs(el.getBoundingClientRect().top - top) > 1, at.y);
        if (moved) expect(await shownSubmenus(page) === 0, `${name}: it closes when the menu is scrolled away under it`, null);
        await close(page);
      }
    });
  }
  scenario("submenu hover", desktop, async (page) => {
    for (const [x, side] of [[300, "right"], [1270, "left"]]) {
      await open(page, "menu", x, 60);
      const row = page.locator(".ctx-submenu", { hasText: "Show children as" }).last();
      const states = [await shownSubmenus(page)];
      await row.hover({ position: { x: 20, y: 8 } });
      states.push(await shownSubmenus(page));
      const got = await row.evaluate((el) => {
        const head = el.getBoundingClientRect(), list = el.querySelector(".ctx-submenu-menu").getBoundingClientRect();
        return { head: [head.left, head.top, head.right], list: [list.left, list.top, list.right] };
      });
      expect(Math.abs(side === "right" ? got.list[0] - got.head[2] : got.list[2] - got.head[0]) <= 1 && Math.abs(got.list[1] - got.head[1] + 4) <= 1,
        `the submenu stands at the ${side} of its row`, got);
      await row.locator(".ctx-submenu-menu > .ctx-item").nth(1).hover();
      states.push(await shownSubmenus(page));
      await page.locator(`${MENU} > .ctx-item:not(.ctx-submenu)`).first().hover();
      states.push(await shownSubmenus(page));
      await row.hover({ position: { x: 20, y: 8 } });
      states.push(await shownSubmenus(page));
      await page.keyboard.press("Escape");
      await page.waitForTimeout(100);
      states.push(await shownSubmenus(page), await page.locator(MENU).count());
      await page.keyboard.press("Escape");
      await page.waitForTimeout(100);
      states.push(await page.locator(MENU).count());
      expect(states.join() === "0,1,1,0,1,0,1,0", "hover opens and shuts a submenu, Escape shuts only the topmost box", states);
      await close(page);
    }
  });

  scenario("keys: a selected block", desktop, async (page) => {
    await open(page, "menu", 300, 60);
    await close(page);
    for (const [what, selector] of [["menu", MENU], ["page-menu", MENU], ["props", PANEL]]) {
      await page.evaluate(async () => {
        const doc = await import("/src/document/index.ts");
        doc.setBlockProperty(window.checkBlock, "note", String(Math.random()));
        (await import("/src/actions/index.ts")).selectBlock(window.checkBlock);
        document.activeElement?.blur?.();
      });
      const before = await raw(page);
      await open(page, what, 300, 100);
      for (const key of ["Delete", "Backspace", "Control+z", "Tab", "Shift+Tab", "ArrowDown", "Control+x"]) {
        await page.keyboard.press(key);
        await page.waitForTimeout(60);
        expect(await raw(page) === before, `${key} with an open ${what} leaves the notes alone`, null);
        expect(await page.locator(selector).count() === 1, `${key} leaves the ${what} open`, null);
      }
      await page.keyboard.press("Escape");
      await page.waitForTimeout(100);
      expect(await page.locator(selector).count() === 0, `Escape closes the ${what}`, null);
      expect(await page.evaluate(async () => (await import("/src/actions/index.ts")).hasSelection()), `Escape closes only the ${what}: the block stays selected`, null);
      await close(page);
    }
  });
  scenario("keys: an open editor", desktop, async (page) => {
    await open(page, "menu", 300, 60);
    await close(page);
    await page.evaluate(async () => (await import("/src/document/index.ts")).startEditing(window.checkBlock, 0));
    await page.waitForTimeout(400);
    const inEditor = () => page.evaluate(() => !!document.activeElement?.closest("[data-block-editor], .block-editor"));
    expect(await inEditor(), "the editor has the focus", null);
    const before = await raw(page);
    for (const [what, selector] of [["menu", MENU], ["props", PANEL]]) {
      await open(page, what, 300, 100);
      await page.keyboard.type("xyz");
      await page.keyboard.insertText("inserted");
      await page.keyboard.press("Enter");
      await page.waitForTimeout(150);
      expect(await raw(page) === before, `typing with an open ${what} does not reach the editor behind it`, null);
      await page.keyboard.press("Escape");
      await page.waitForTimeout(200);
      expect(await page.locator(selector).count() === 0 && await inEditor(), `the editor still has the focus after the ${what}`, null);
      await close(page);
    }
    await open(page, "props", 300, 100);
    await page.locator(`${PANEL} .pp-add-key`).click();
    await page.keyboard.type("abc");
    expect(await page.locator(`${PANEL} .pp-add-key`).inputValue() === "abc", "a field of the panel takes what is typed in it", null);
    await page.keyboard.press("Control+z");
    expect(await raw(page) === before, "undo in the panel's field leaves the notes alone", null);
  });
  scenario("focus returns", desktop, async (page) => {
    await open(page, "menu", 300, 60);
    await close(page);
    await page.evaluate(() => {
      const button = document.body.appendChild(document.createElement("button"));
      button.id = "opener";
      document.body.prepend(button);
    });
    const focused = () => page.evaluate(() => document.activeElement?.id);
    for (const what of ["menu", "page-menu", "props"]) for (const how of ["Escape", "outside", "inside then Escape"]) {
      await page.evaluate(() => document.getElementById("opener").focus());
      await open(page, what, 300, 100);
      if (how === "outside") await page.mouse.click(1270, 790);
      else {
        if (how !== "Escape") await page.keyboard.press("Tab");
        await page.keyboard.press("Escape");
      }
      await page.waitForTimeout(150);
      expect(await focused() === "opener", `focus is where it was after ${what} closed by ${how}`, await focused());
      await close(page);
    }
  });
  scenario("scroll", { viewport: { width: 900, height: 300 } }, async (page) => {
    for (const [what, selector] of [["menu", MENU], ["page-props", PANEL]]) {
      await open(page, what, 500, 100);
      const at = await rect(page, selector);
      expect(at.scrolls, `a ${what} taller than the window scrolls`, at);
      const tops = () => page.evaluate(() => [...document.querySelectorAll("*")].filter((el) => el.scrollTop && !el.closest(".floating-veil")).map((el) => el.scrollTop));
      const before = await tops();
      await page.mouse.move((at.left + at.right) / 2, (at.top + at.bottom) / 2);
      for (let i = 0; i < 8; i += 1) { await page.mouse.wheel(0, 400); await page.waitForTimeout(40); }
      await page.waitForTimeout(200);
      expect(JSON.stringify(await tops()) === JSON.stringify(before), `scrolling the ${what} past its end leaves the page`, { before, now: await tops() });
      expect(await page.locator(selector).first().evaluate((el) => el.scrollTop > 0), `the wheel scrolls the ${what}`, null);
      await close(page);
    }
  });
  // What a user does while a box is open must not be lost, and must not go into the notes behind it.
  const block = (page) => page.locator(".ls-block[data-block-id]:has(.block-children [data-block-id])").first();
  const text = (page) => page.evaluate(async () => (await import("/src/document/index.ts")).node(window.checkBlock).raw);
  const edit = async (page) => {
    await open(page, "none", 0, 0);
    await block(page).locator(".block-content").first().click({ position: { x: 20, y: 8 } });
    await page.waitForTimeout(400);
    await page.keyboard.type("ABC");
  };
  const bulletMenu = async (page) => {
    await block(page).locator(".bullet-container").first().click({ button: "right" });
    await page.waitForTimeout(250);
  };
  const menuRow = (page, name) => page.locator(`${MENU} > .ctx-item`).filter({ hasText: name }).first();
  const composed = async (page) => {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Input.imeSetComposition", { text: "ni", selectionStart: 2, selectionEnd: 2 });
    await page.waitForTimeout(100);
    await cdp.send("Input.insertText", { text: "\u4f60" });
    await page.waitForTimeout(300);
  };
  for (const [name, act] of [
    ["a click outside", (page) => page.mouse.click(1270, 790)],
    ["Escape", (page) => page.keyboard.press("Escape")],
    ["a colour", (page) => page.locator(".ctx-color").nth(2).click()],
    ["a heading", (page) => page.locator(".ctx-h", { hasText: "H2" }).click()],
    ["the properties panel", async (page) => {
      await menuRow(page, /^Properties/).click();
      await page.locator(`${PANEL} .pp-add-key`).click();
      await page.keyboard.press("Escape");
    }],
  ]) scenario(`typing goes on after ${name}`, desktop, async (page) => {
    await edit(page);
    await bulletMenu(page);
    await act(page);
    await page.waitForTimeout(400);
    await page.keyboard.type("def");
    await page.waitForTimeout(300);
    expect((await text(page)).includes("ABCdef"), `letters typed after ${name} go in at the caret`, await text(page));
  });
  scenario("an input method", desktop, async (page) => {
    for (const what of ["menu", "props"]) {
      await edit(page);
      await open(page, what, 300, 100);
      const before = await raw(page);
      await composed(page);
      expect(await raw(page) === before, `what an input method writes with an open ${what} stays out of the note`, await text(page));
      await close(page);
      await page.waitForTimeout(150);
    }
  });
  scenario("an editor in a preview", desktop, async (page) => {
    const at = await page.evaluate(() => {
      const link = [...document.querySelectorAll(".ls-block a.page-ref")].find((el) => { const r = el.getBoundingClientRect(); return r.width && el.contains(document.elementFromPoint(r.left + 4, r.top + r.height / 2)); }).getBoundingClientRect();
      return [link.left + 4, link.top + link.height / 2];
    });
    await page.mouse.move(5, 5);
    await page.mouse.move(at[0], at[1], { steps: 4 });
    await page.waitForSelector(".peek-popup [data-block-id]", { timeout: 6000 });
    await page.waitForTimeout(400);
    const peek = await page.locator(".peek-popup").boundingBox();
    await page.mouse.move(peek.x + 40, peek.y + 30, { steps: 6 });
    await page.locator(".peek-popup .block-content").first().click({ position: { x: 15, y: 8 } });
    await page.waitForTimeout(400);
    const now = () => page.evaluate(async () => (await import("/src/document/index.ts")).node(window.peeked)?.raw);
    await page.evaluate(async () => {
      window.peeked = document.activeElement.closest("[data-block-id]").getAttribute("data-block-id");
      (await import("/src/ui.ts")).openContextMenu(300, 100, window.peeked);
    });
    await page.waitForTimeout(250);
    const before = await now();
    await page.keyboard.type("xyz");
    await composed(page);
    expect(before !== undefined && await now() === before, "no letter reaches an editor in a preview behind an open menu", { before, now: await now() });
    expect(await page.locator(".peek-popup").count() === 1, "the preview stays under the menu opened in it", null);
  });
  scenario("copying the chosen block", { ...desktop, permissions: ["clipboard-read", "clipboard-write"] }, async (page) => {
    await open(page, "none", 0, 0);
    await page.evaluate(async () => {
      await navigator.clipboard.writeText("OLD");
      (await import("/src/actions/index.ts")).selectBlock(window.checkBlock);
    });
    await bulletMenu(page);
    await page.keyboard.press("Control+c");
    await page.waitForTimeout(400);
    const got = await page.evaluate(() => navigator.clipboard.readText());
    expect(got !== "OLD" && got.length > 0 && await page.locator(MENU).count() === 1, "Ctrl+C with the menu open copies the chosen block", got);
  });
  // The key that closed a box does nothing more: the button that gets the focus back is not pressed. Held down, closed
  // by a field, by Space too, and closed only after the field has "saved".
  scenario("the key that closes a box", desktop, async (page) => {
    const trigger = page.locator("[data-page-actions-trigger]").first();
    await page.evaluate(async () => { window.ui = await import("/src/ui.ts"); });
    for (const [key, later] of [["Enter", false], [" ", false], ["Enter", true], [" ", true]]) {
      await trigger.click();
      await page.locator('[data-page-action-id="page-properties"]').click();
      await page.locator(".page-props-panel .pp-input").first().focus();
      if (key === " " || later) await page.locator(".page-props-panel .pp-input").first().evaluate((field, [key, later]) => {
        field.addEventListener("keydown", (event) => {
          if (event.key !== key || event.repeat) return;
          event.stopPropagation();
          if (later) setTimeout(() => window.ui.closePageProps(), 30); else window.ui.closePageProps();
        });
      }, [key, later]);
      await page.keyboard.down(key);
      await page.waitForTimeout(150);
      await page.keyboard.down(key); // the key repeats
      await page.keyboard.up(key);
      await page.waitForTimeout(300);
      const left = await page.evaluate(() => [document.querySelectorAll(".floating-box").length, !!document.activeElement?.matches("[data-page-actions-trigger]")]);
      expect(left[0] === 0 && left[1], `${JSON.stringify(key)}${later ? " on a box that closes later" : ""} closes and nothing opens`, left);
      await page.keyboard.press("Escape");
      await page.waitForTimeout(600);
    }
  });
  scenario("a press after the box is gone", desktop, async (page) => {
    const box = await page.locator("[data-page-actions-trigger]").first().boundingBox(), x = box.x + box.width / 2, y = box.y + box.height / 2;
    await page.mouse.click(x, y);
    await page.waitForTimeout(60);
    await page.keyboard.press("Escape");
    await page.waitForTimeout(60);
    await page.mouse.click(x, y);
    await page.waitForTimeout(200);
    expect(await page.locator(MENU).count() === 1, "press, Escape, press at once: the menu is open", null);
  });
  scenario("the box on a bullet", desktop, async (page) => {
    await page.locator(".bullet-container >> visible=true").first().hover();
    const tip = await page.locator(".bullet-tooltip").evaluate((el) => [getComputedStyle(el).pointerEvents, getComputedStyle(el).whiteSpace]);
    expect(tip[0] === "none" && tip[1] === "pre-line", "lets the mouse through and keeps its line break", tip);
  });
  scenario("a double-click opens a box", desktop, async (page) => {
    await open(page, "none", 0, 0);
    await bulletMenu(page);
    const row = await menuRow(page, /^Properties/).boundingBox();
    await page.mouse.dblclick(row.x + 30, row.y + 10);
    await page.waitForTimeout(300);
    expect(await page.locator(PANEL).count() === 1, "a double-click on Properties leaves the panel open", null);
    await close(page);
    const more = page.locator("[data-page-actions-trigger]").first();
    await more.hover({ force: true });
    const at = await more.boundingBox();
    await page.mouse.dblclick(at.x + at.width / 2, at.y + at.height / 2);
    await page.waitForTimeout(300);
    expect(await page.locator(MENU).count() === 1, "a double-click on the page's button leaves its menu open", null);
  });
  scenario("a choice right after the tap that opened its submenu", phone(330, 660), async (page) => {
    for (const [down, wait] of [[0.5, 100], [0.9, 100], [0.9, 650]]) {
      await open(page, "page-menu", 80, 60);
      await page.waitForTimeout(500);
      const row = page.locator('[data-page-action-id="copy-as"]'), at = await row.boundingBox();
      await page.touchscreen.tap(at.x + 60, at.y + at.height * down);
      await page.waitForTimeout(wait);
      const first = await row.locator(".ctx-submenu-menu > .ctx-item").first().boundingBox();
      await page.touchscreen.tap(at.x + 60, first.y + 8);
      await page.waitForTimeout(300);
      expect(await page.locator(MENU).count() === 0, `the choice ${Math.round(first.y + 8 - at.y - at.height * down)} px and ${wait} ms from the tap is taken`, null);
      await close(page);
    }
  });
  scenario("a dialog over an open panel", desktop, async (page) => {
    await open(page, "page-props", 480, 100);
    await page.evaluate(async () => {
      const { openUnsavedRecovery } = await import("/src/unsavedRecovery.ts");
      (await import("/src/toasts.ts")).pushToast("Not saved", "error", { sticky: true, action: { label: "Review", run: openUnsavedRecovery } });
    });
    await page.addStyleTag({ content: ".toast { display: flex !important; }" });
    await page.locator(".toast button", { hasText: "Review" }).click();
    await page.waitForTimeout(600);
    const covered = await page.evaluate(() => [...document.querySelectorAll(".unsaved-recovery-panel button")].filter((button) => {
      const r = button.getBoundingClientRect();
      return !button.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
    }).map((button) => button.textContent));
    expect(!covered.length, "the dialog lies over the panel that was open", covered);
    await page.keyboard.press("Escape");
    await page.waitForTimeout(200);
    expect(await page.locator(".unsaved-recovery-panel").count() === 0 && await page.locator(PANEL).count() === 1, "Escape closes the dialog, not the panel under it", null);
  });
  scenario("the view pans after the keyboard came", phone(390, 812), async (page) => {
    await open(page, "page-props", 60, 700);
    await page.evaluate(() => window.keyboard(336));
    await page.waitForTimeout(150);
    await page.evaluate(() => window.keyboard(336, 250));
    await page.waitForTimeout(200);
    await stands(page, PANEL, { left: 0, top: 250, right: 390, bottom: 726 }, "the panel follows the view to where the keyboard leaves room");
  });
  scenario("marking text in a field", desktop, async (page) => {
    await open(page, "props", 300, 100, 1);
    const field = await page.locator(`${PANEL} .pp-add-key`).boundingBox();
    await page.locator(`${PANEL} .pp-add-key`).fill("abcdef");
    await page.mouse.move(field.x + 40, field.y + 8);
    await page.mouse.down();
    await page.mouse.move(20, field.y + 8, { steps: 4 });
    await page.mouse.up();
    await page.waitForTimeout(150);
    expect(await page.locator(PANEL).count() === 1, "marking text out over the panel's edge leaves it open", null);
    await page.locator(`${PANEL} .pp-add-key`).click({ button: "right" });
    await page.waitForTimeout(150);
    expect(await page.locator(PANEL).count() === 1, "a right-click in a field leaves the panel open", null);
    await close(page);
    await page.evaluate(async () => (await import("/src/document/index.ts")).setBlockProperty(window.checkBlock, "a-very-long-property-name-".repeat(6) + "x", "1"));
    await open(page, "props", 300, 100);
    expect(await page.locator(PANEL).evaluate((el) => el.scrollWidth <= el.clientWidth + 1), "a long property name does not make the panel scroll sideways", null);
  });
  const settings = (page, section) => page.evaluate(async (section) => (await import("/src/ui.ts")).openSettings(section), section);
  scenario("maximize", { viewport: { width: 1280, height: 1000 } }, async (page) => {
    await settings(page, "appearance");
    await page.waitForSelector(".settings-modal");
    const height = async () => { await page.waitForTimeout(400); const r = await rect(page, ".settings-modal"); return Math.round(r.bottom - r.top); };
    const small = await height();
    await page.locator(".settings-maximize").click();
    const large = await height();
    expect(small === 640 && large > 880, "Maximize makes Settings as high as the window", { small, large });
    await page.locator(".settings-maximize").click();
    expect(await height() === small, "Restore gives it its own height back", { small, now: await height() });
    await page.locator(".settings-maximize").click();
    await page.keyboard.press("Escape");
    await settings(page, "appearance");
    expect(await height() === large, "Settings opens maximized again", { large, now: await height() });
    await page.locator(".settings-maximize").click();
    expect(await height() === small, "Restore after opening maximized gives its own height", { small, now: await height() });
  });
  scenario("typing in a preview while the page scrolls", { viewport: { width: 1280, height: 420 } }, async (page) => {
    const at = await page.evaluate(() => {
      const link = [...document.querySelectorAll(".ls-block a.page-ref")].find((el) => { const r = el.getBoundingClientRect(); return r.width && el.contains(document.elementFromPoint(r.left + 4, r.top + r.height / 2)); }).getBoundingClientRect();
      return [link.left + 4, link.top + link.height / 2];
    });
    await page.mouse.move(5, 5);
    await page.mouse.move(at[0], at[1], { steps: 4 });
    await page.waitForSelector(".peek-popup [data-block-id]", { timeout: 6000 });
    await page.waitForTimeout(400);
    const peek = await page.locator(".peek-popup").boundingBox();
    await page.mouse.move(peek.x + 40, peek.y + 30, { steps: 6 });
    await page.locator(".peek-popup .block-content").first().click({ position: { x: 15, y: 8 } });
    await page.waitForTimeout(400);
    const before = await rect(page, ".peek-popup");
    const moved = await page.evaluate(async () => {
      const link = document.querySelector(".ls-block a.page-ref");
      let most = 0;
      for (let el = link.parentElement; el; el = el.parentElement) { el.scrollTop += 3000; most = Math.max(most, el.scrollTop); }
      await new Promise((done) => setTimeout(done, 300));
      return most;
    });
    const now = await page.locator(".peek-popup").evaluate((el) => ({ top: el.getBoundingClientRect().top, visibility: getComputedStyle(el).visibility, typing: el.contains(document.activeElement) }));
    expect(moved > 100, "the page behind the preview scrolled", moved);
    expect(Math.abs(now.top - before.top) < 1 && now.visibility === "visible" && now.typing, "a preview one types in stays where it is while the page scrolls", { before, now });
  });
  scenario("the press that closes the calendar", desktop, async (page) => {
    const box = await page.locator(".ls-block input[type=checkbox], .ls-block .block-marker, .ls-block .task-checkbox").first().boundingBox();
    const at = box ? [box.x + box.width / 2, box.y + box.height / 2] : [500, 400];
    await page.evaluate(() => {
      window.hits = [];
      addEventListener("click", (event) => { if (!event.target.closest(".floating-veil")) window.hits.push(event.target.className || event.target.tagName); }, true);
    });
    await page.locator('[title="Go to date"]').first().click();
    await page.waitForSelector(".calendar-jump-pop");
    await page.waitForTimeout(600);
    await page.evaluate(() => { window.hits.length = 0; });
    await page.mouse.click(...at);
    await page.waitForTimeout(200);
    const hits = await page.evaluate(() => window.hits);
    expect(await page.locator(".calendar-jump-pop").count() === 0 && !hits.length, "closes it and does nothing in the note", { at, hits });
  });
  scenario("more formatting in a narrow editor", phone(330, 660), async (page) => {
    await page.addStyleTag({ content: ".editor-wrap, .cm6-block-editor { width: 200px !important; }" });
    await edit(page);
    await page.keyboard.press("Shift+Home");
    await page.locator(".sel-toolbar-mobile .sel-toolbar-more").click();
    await page.waitForTimeout(300);
    const hidden = await page.locator(".sel-toolbar-overflow button").evaluateAll((all) => all.filter((el) => {
      const r = el.getBoundingClientRect();
      return !el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
    }).length);
    expect(await page.locator(".sel-toolbar-overflow button").count() > 0 && !hidden, "its buttons can be pressed", hidden);
    const actions = await page.locator(".sel-toolbar-overflow button").evaluateAll((all) => all.map((el) => el.dataset.selectionAction));
    expect(["strikethrough", "highlight"].every((action) => actions.includes(action))
      && await page.locator('.sel-toolbar-mobile > [data-selection-action="bold"]').isVisible(), "bold, strikethrough and highlight are offered", actions);
    const state = () => page.evaluate(() => {
      const view = document.querySelector(".cm-content")?.cmTile?.root?.view, box = document.querySelector("textarea.block-editor");
      const range = view ? view.state.selection.main : null;
      return view ? [view.state.doc.toString(), range.from, range.to] : [box?.value, box?.selectionStart, box?.selectionEnd];
    });
    const before = await state();
    await page.keyboard.press("Escape");
    await page.waitForTimeout(300);
    expect(await page.locator(".sel-toolbar-overflow").count() === 0 && before[2] > before[1] && String(await state()) === String(before),
      "Escape closes the menu alone: the editor and its selection stay", { before, now: await state() });
  });
  for (const [section, stop] of [["themes", ".settings-pane .settings-btn"], ["diagnostics", ".help-links summary"]])
    scenario(`Tab through Settings, ${section}`, desktop, async (page) => {
      await settings(page, section);
      await page.waitForSelector(".settings-modal");
      await page.waitForTimeout(500);
      const seen = [];
      for (let i = 0; i < 90; i += 1) {
        await page.keyboard.press("Tab");
        seen.push(await page.evaluate(([stop]) => {
          const el = document.activeElement, all = window.stops ??= [];
          if (!all.includes(el)) all.push(el);
          return { at: all.indexOf(el), box: !!el.closest(".settings-modal"), what: el.outerHTML.slice(0, 90), stop: el === [...document.querySelectorAll(stop)].at(-1) };
        }, [stop]));
      }
      const stuck = seen.findIndex((each, i) => i && each.at === seen[i - 1].at), out = seen.flatMap(({ box }, i) => box ? [] : seen.slice(i - 2, i + 2).map(({ what }) => what));
      expect(stuck < 0 && !out.length, "every Tab goes on, and stays in the dialog", { stuck, out });
      expect(seen.some(({ stop }) => stop), `Tab reaches ${stop}`, null);
      expect(seen.some(({ at }, i) => i > 5 && at === seen[1].at), "Tab comes round", seen.map(({ at }) => at).join());
      await page.evaluate(() => window.stops[0].focus());
      await page.keyboard.press("Shift+Tab");
      expect(await page.evaluate(() => document.activeElement.closest(".settings-modal") && document.activeElement !== window.stops[0]), "Shift+Tab goes round the other way", null);
    });
  // One page first, so that the server has transformed the modules once.
  await queue.shift()?.();
  await Promise.all([1, 2, 3, 4, 5, 6].map(async () => { while (queue.length) await queue.shift()(); }));
  if (only.test("both engines")) await bothEngines();
} finally {
  await browser.close();
  await server.close();
}
if (table) console.log(Object.entries(table).map(([what, sizes]) => `${what}\n${Object.entries(sizes).map(([size, at]) => `  ${size}: ${at}`).join("\n")}`).join("\n"));
if (failures.length) {
  console.error(`${failures.length} of ${checks} checks failed:\n${failures.map((f) => f.slice(0, 900)).join("\n")}`);
  process.exit(1);
}
console.log(`All ${checks} floating-box checks hold.`);
process.exit(0);
