// Real-layout check of floating boxes, in the app itself (browser mock): a menu or panel stands whole in the visible
// part of its window and on top of the page, does not move while it is open, never lays a submenu over its row, and
// has the keys. jsdom lays nothing out, so none of this can be seen there.
// Usage: source scripts/env.sh && node scripts/check-floating-boxes.mjs [name part]
import { chromium } from "playwright";
import { createServer } from "vite";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const port = Number(process.env.FLOATING_BOXES_PORT ?? 5264);
const only = process.argv[2] ?? "";
const failures = [];
let checks = 0;
const expect = (ok, what, got) => {
  checks += 1;
  if (!ok) failures.push(`${what}: ${JSON.stringify(got)}`);
};

const server = await createServer({ root, configFile: path.join(root, "vite.config.ts"), logLevel: "error",
  server: { port, strictPort: true, hmr: false, fs: { allow: [root, fs.realpathSync(path.join(root, "node_modules"))] } } });
await server.listen();
const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage"] });

const PANEL = ".page-props-panel", MENU = ".ctx-menu";
const phone = (width, height) => ({ viewport: { width, height }, hasTouch: true, isMobile: true });
const desktop = { viewport: { width: 1280, height: 800 } };

/** Queued here, run three at a time at the end. */
const queue = [];
const scenario = (name, options, run) => { if (name.includes(only)) queue.push(() => play(name, options, run)); };
async function play(name, options, run) {
  const context = await browser.newContext(options);
  try {
    const page = await context.newPage();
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
      window.viewListeners = [];
      const add = window.visualViewport.addEventListener.bind(window.visualViewport);
      window.visualViewport.addEventListener = (type, listener, how) => { window.viewListeners.push([type, listener]); add(type, listener, how); };
    });
    await page.goto(`http://localhost:${port}/`, { timeout: 90000 });
    await page.waitForSelector("[data-block-id]", { timeout: 60000 });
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
    if (what === "sheet-menu") ui.setContextMenu({ x, y, kind: "sheet", ownerId: id, surface: "board", rowSource: "query", groupBy: "state", groupFields: ["state", "priority"] });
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
    for (const [fx, fy] of [[.02, .02], [.98, .02], [.5, .5], [.02, .98], [.98, .98]]) {
      const x = r.left + r.width * fx, y = r.top + r.height * fy, hit = document.elementFromPoint(x, y);
      if (!el.contains(hit)) out.push(`covered at ${Math.round(x)},${Math.round(y)} by ${hit?.className || hit?.tagName}`);
    }
    const controls = [...el.querySelectorAll("button, .ctx-item, input")].filter((c) => !c.closest(".ctx-submenu-menu"));
    const last = controls.at(-1);
    el.scrollTop = el.scrollHeight;
    const at = last.getBoundingClientRect(), hit = document.elementFromPoint(at.left + 12, at.top + at.height / 2);
    if (!last.contains(hit) || at.bottom > view.bottom + 1) out.push(`last control "${last.textContent.slice(0, 20)}" at ${Math.round(at.top)}..${Math.round(at.bottom)} cannot be pressed`);
    el.scrollTop = 0;
    return out;
  }, view);
  expect(!got.length, what, got);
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
      const tops = () => page.evaluate(() => [...document.querySelectorAll("*")].filter((el) => el.scrollTop && !el.closest(".ctx-overlay, .pp-overlay")).map((el) => el.scrollTop));
      const before = await tops();
      await page.mouse.move((at.left + at.right) / 2, (at.top + at.bottom) / 2);
      for (let i = 0; i < 8; i += 1) { await page.mouse.wheel(0, 400); await page.waitForTimeout(40); }
      await page.waitForTimeout(200);
      expect(JSON.stringify(await tops()) === JSON.stringify(before), `scrolling the ${what} past its end leaves the page`, { before, now: await tops() });
      expect(await page.locator(selector).first().evaluate((el) => el.scrollTop > 0), `the wheel scrolls the ${what}`, null);
      await close(page);
    }
  });
  // One page first, so that the server has transformed the modules once.
  await queue.shift()?.();
  await Promise.all([1, 2, 3].map(async () => { while (queue.length) await queue.shift()(); }));
} finally {
  await browser.close();
  await server.close();
}
if (failures.length) {
  console.error(`${failures.length} of ${checks} checks failed:\n${failures.map((f) => f.slice(0, 500)).join("\n")}`);
  process.exit(1);
}
console.log(`All ${checks} floating-box checks hold.`);
process.exit(0);
