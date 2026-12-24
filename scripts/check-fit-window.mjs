// Real-layout check (GH #1140, #1056): in a small window every control of a
// dialog or menu can be scrolled to and pressed. First the app's own
// stylesheets, in the app's order, over static markup of each kind of surface;
// then the app itself (browser mock) for what a script places.
// Usage: node scripts/check-fit-window.mjs
import { chromium } from "playwright";
import { createServer } from "vite";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const sheets = [...fs.readFileSync(path.join(root, "src/main.tsx"), "utf8").matchAll(/import "\.\/styles\/([\w-]+\.css)"/g)]
  .map((match) => match[1]);
const css = sheets.map((file) => fs.readFileSync(path.join(root, "src/styles", file), "utf8")).join("\n");

const rows = (n, tag = "button", cls = "") => Array.from({ length: n }, (_, i) => `<${tag} class="${cls}">Row ${i}</${tag}>`).join("");
const surfaces = {
  dialog: `<div class="modal-overlay"><form class="export-modal"><div class="export-head">Clone</div>
    ${rows(6, "p")}<input class="settings-input"><input class="settings-input"><button class="last">Sign in</button></form></div>`,
  prompt: `<div class="modal-overlay"><div class="tine-rename-alias-dialog">${rows(12, "p")}<button class="last">Confirm</button></div></div>`,
  settings: `<div class="modal-overlay"><div class="settings-modal"><div class="settings-nav">${rows(11, "button", "settings-nav-item")}
    <button class="settings-nav-item last">About</button></div><div class="settings-pane"><div class="settings-pane-head">
    <span>Appearance</span><input class="settings-search-input"><button class="icon-btn">max</button><button class="icon-btn close">x</button></div>
    <div class="settings-pane-body">${rows(20, "p")}</div></div></div></div>`,
  help: `<div class="help-corner"><button class="help-corner-btn">?</button><div class="help-menu"><button class="help-menu-item">First</button>
    ${rows(6, "button", "help-menu-item")}<button class="help-menu-item last">Last</button></div></div>`,
  menu: `<div class="ctx-overlay"><div class="ctx-menu" data-tall style="left:6px;top:6px">${rows(20, "div", "ctx-item")}
    <div class="ctx-item last">Delete</div></div></div>`,
};
const sizes = [[540, 600], [375, 629], [844, 390], [600, 400], [375, 330]];

const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage"] });
const failures = [];
try {
  for (const [width, height] of sizes) {
    const page = await browser.newPage({ viewport: { width, height } });
    for (const [name, markup] of Object.entries(surfaces)) {
      await page.setContent(`<!doctype html><style>${css}</style><body>${markup}</body>`);
      const unreachable = await page.evaluate(() => {
        const out = [];
        for (const el of document.querySelectorAll("button.last, .ctx-item.last, button.close, .help-menu-item:first-child")) {
          if (!el.getClientRects().length) continue;
          // Only real scrollers move: a box with `overflow: hidden` cannot be scrolled by the reader.
          for (let box = el.parentElement; box; box = box.parentElement) {
            const { overflowX, overflowY } = getComputedStyle(box);
            if (/(auto|scroll)/.test(overflowX)) el.scrollIntoView({ block: "nearest", inline: "nearest" });
            if (!/(auto|scroll)/.test(overflowY)) continue;
            const outer = box.getBoundingClientRect(), inner = el.getBoundingClientRect();
            if (inner.bottom > outer.bottom) box.scrollTop += inner.bottom - outer.bottom;
            const after = el.getBoundingClientRect();
            if (after.top < outer.top) box.scrollTop -= outer.top - after.top;
          }
          const rect = el.getBoundingClientRect();
          const hit = document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2);
          if (hit !== el) out.push(`${el.textContent} at ${Math.round(rect.top)}..${Math.round(rect.bottom)}`);
        }
        return out;
      });
      for (const item of unreachable) failures.push(`${width}x${height} ${name}: ${item}`);
    }
    await page.close();
  }
  await checkApp();
} finally {
  await browser.close();
}
if (failures.length) {
  console.error(`Unreachable controls:\n${failures.join("\n")}`);
  process.exit(1);
}
console.log("Every dialog and menu control is reachable at every size.");

async function checkApp() {
  const server = await createServer({ root, configFile: path.join(root, "vite.config.ts"), logLevel: "error",
    server: { port: 5263, strictPort: true, fs: { allow: [root, fs.realpathSync(path.join(root, "node_modules"))] } } });
  await server.listen();
  const expect = (ok, what, got) => { if (!ok) failures.push(`${what}: ${JSON.stringify(got)}`); };
  const scenario = async (name, options, run) => {
    const context = await browser.newContext(options);
    try {
      const page = await context.newPage();
      if (name === "keyboard") await page.addInitScript(() => {
        // An iOS-style keyboard: the window keeps its size, the visual viewport shrinks.
        const view = Object.assign(new EventTarget(), { width: 390, height: 812, offsetTop: 0, offsetLeft: 0, scale: 1 });
        Object.defineProperty(window, "visualViewport", { value: view });
        window.keyboard = (height, pan = 0) => {
          Object.assign(view, { height: 812 - height, offsetTop: pan });
          view.dispatchEvent(new Event("resize"));
          view.dispatchEvent(new Event("scroll"));
        };
      });
      await page.goto(`http://localhost:5263/${name === "capture" ? "capture.html" : ""}`);
      await page.waitForSelector("[data-block-id]", { timeout: 60000 });
      await page.waitForTimeout(500);
      await run(page);
    } catch (error) {
      failures.push(`${name}: ${String(error).split("\n")[0]}`);
    } finally {
      await context.close();
    }
  };
  // Calls the app's own opener on its first block (or the first with children).
  const openOn = async (page, what, at) => {
    await page.evaluate(async ([what, at]) => {
      const ui = await import("/src/ui.ts");
      const own = (await import("/src/document/index.ts")).node;
      const first = document.querySelector("[data-block-id]").getAttribute("data-block-id");
      const parent = document.querySelector(".ls-block[data-block-id]:has(.block-children [data-block-id])");
      if (what === "menu") ui.openContextMenu(at.x, at.y, parent?.getAttribute("data-block-id") ?? first);
      if (what === "props") ui.openPageProps(own(first).page, at.x, at.y);
      if (what === "date") ui.openDatePicker(first, "scheduled", at.x, at.y);
      if (what === "formula") ui.openFormulaEditor({ mode: "add", ownerId: first, x: at.x, y: at.y, expr: at.expr ?? "", formulas: [], fields: ["state", "priority"] });
    }, [what, at]);
    await page.waitForTimeout(400);
  };
  const box = (page, selector) => page.locator(selector).first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, height: r.height, scroll: el.scrollHeight, client: el.clientHeight };
  });
  try {
    await scenario("properties", { viewport: { width: 1280, height: 800 } }, async (page) => {
      await openOn(page, "props", { x: 300, y: 420 });
      const panel = await box(page, ".page-props-panel");
      expect(panel.scroll <= panel.client + 1 && panel.bottom <= 800, "properties opened low are lifted whole", panel);
    });
    await scenario("keyboard", { viewport: { width: 390, height: 812 } }, async (page) => {
      await openOn(page, "formula", { x: 20, y: 500 });
      await page.evaluate(() => window.keyboard(336));
      await page.waitForTimeout(300);
      const form = await box(page, ".formula-editor");
      expect(form.height >= 300 && form.bottom <= 812 - 336, "formula editor stands above the keyboard", form);
    });
    for (const [what, selector] of [["props", ".page-props-panel"], ["formula", ".formula-editor"]]) {
      await scenario("keyboard", { viewport: { width: 390, height: 812 } }, async (page) => {
        await openOn(page, what, { x: 20, y: 500 });
        // A 570px form in the 476px the keyboard leaves, its last control at the end.
        await page.locator(selector).evaluate((el) => {
          const last = el.appendChild(document.createElement("button"));
          last.className = "check-last";
          last.textContent = "last";
          last.style.flexShrink = "0";
          last.style.marginTop = `${Math.max(0, 570 - el.scrollHeight - last.offsetHeight)}px`;
        });
        for (const pan of [0, 100, 250]) {
          await page.evaluate((pan) => window.keyboard(336, pan), pan);
          await page.waitForTimeout(300);
          const got = await page.locator(selector).evaluate((el) => {
            el.scrollTop = el.scrollHeight;
            return { top: el.getBoundingClientRect().top, height: el.getBoundingClientRect().height,
              last: el.querySelector(".check-last").getBoundingClientRect().bottom };
          });
          expect(got.top >= pan && got.last <= pan + 476 && got.height >= 300, `${what} panned by ${pan}: all of it is reachable`, got);
        }
      });
    }
    await scenario("picker-rtl", { viewport: { width: 1280, height: 800 } }, async (page) => {
      await page.evaluate(() => { document.documentElement.dir = "rtl"; });
      for (const x of [0, 420, 1280]) {
        await openOn(page, "formula", { x, y: 20, expr: "state" });
        const chip = page.locator(".formula-builder-value-wrap > button").first();
        await chip.click();
        await page.waitForTimeout(300);
        const at = await chip.boundingBox();
        const got = await page.locator(".formula-builder-picker").evaluate((el) => {
          const r = el.getBoundingClientRect();
          return { left: r.left, right: r.right, width: r.width };
        });
        const beside = Math.abs(got.right - (at.x + at.width)) <= 1 || got.left <= 9;
        expect(got.width < 400 && beside, `right-to-left picker at x=${x} stands at its chip`, { got, at });
        await page.evaluate(async () => (await import("/src/ui.ts")).closeFormulaEditor());
      }
    });
    await scenario("picker", { viewport: { width: 1280, height: 800 } }, async (page) => {
      await openOn(page, "formula", { x: 100, y: 20, expr: "state" });
      await page.locator(".formula-builder-value-wrap > button").first().click();
      await page.waitForTimeout(300);
      const free = await page.locator(".formula-builder-picker").evaluate((el) => {
        const r = el.getBoundingClientRect();
        return el.contains(document.elementFromPoint(r.left + 20, r.bottom - 8));
      });
      expect(free, "a value picker is not clipped by the formula editor", free);
    });
    await scenario("capture", { viewport: { width: 640, height: 360 } }, async (page) => {
      await openOn(page, "date", { x: 40, y: 80 });
      const style = await page.locator(".date-picker").evaluate((el) => [getComputedStyle(el).maxHeight, getComputedStyle(el).overflowY]);
      expect(style[0] !== "none" && style[1] === "auto", "Quick Capture's date picker is capped and scrolls", style);
    });
    for (const [width, height] of [[330, 660], [330, 700], [330, 740], [330, 780], [390, 150]]) {
      for (const where of ["nearest", "start", "center"]) {
        await scenario("tap", { viewport: { width, height }, hasTouch: true, isMobile: true }, async (page) => {
          await openOn(page, "menu", { x: 80, y: Math.min(300, height - 50) });
          const row = page.locator(".ctx-submenu", { hasText: "Show children as" }).last();
          await row.evaluate((el, block) => el.scrollIntoView({ block }), where);
          await page.waitForTimeout(200);
          const over = await row.evaluate((el) => {
            const head = el.getBoundingClientRect(), list = el.querySelector(".ctx-submenu-menu").getBoundingClientRect();
            const x = Math.min(head.right, list.right) - Math.max(head.left, list.left);
            const y = Math.min(head.bottom, list.bottom) - Math.max(head.top, list.top);
            return x > 1 && y > 1 ? { head: [head.top, head.bottom], list: [list.top, list.bottom] } : null;
          });
          expect(!over, `${width}x${height} ${where}: a submenu leaves its row uncovered`, over);
          const at = await row.boundingBox();
          await page.touchscreen.tap(at.x + 40, at.y + at.height / 2);
          await page.waitForTimeout(400);
          const open = await page.locator(".ctx-menu").count();
          expect(open === 1, `${width}x${height} ${where}: one tap on a submenu row runs none of its entries`, open);
        });
      }
    }
    // Rows that change under an open submenu shut it: Undo takes the "Use for new journals" row
    // away, Redo puts it back above "Show children as".
    for (const [height, key, before] of [[660, "Control+z", true], [560, "Control+z", true], [660, "Control+Shift+z", false]]) {
      await scenario("rows", { viewport: { width: 330, height }, hasTouch: true, isMobile: true }, async (page) => {
        const name = `330x${height} ${key}`;
        await page.addStyleTag({ content: ".toast { display: none !important; }" });
        const id = await page.evaluate(async () => {
          const doc = await import("/src/document/index.ts");
          const id = document.querySelector(".ls-block[data-block-id]:has(.block-children [data-block-id])").getAttribute("data-block-id");
          doc.setBlockProperty(id, "template", "check");
          return id;
        });
        if (!before) await page.keyboard.press("Control+z");
        await page.waitForTimeout(300);
        await openOn(page, "menu", { x: 80, y: 300 });
        const view = () => page.evaluate(async (id) => (await import("/src/document/index.ts")).blockProperty(id, "tine.view") ?? null, id);
        const row = page.locator(".ctx-submenu", { hasText: "Show children as" }).last();
        const open = () => page.locator(".ctx-submenu-menu").evaluateAll((els) => els.filter((el) => getComputedStyle(el).visibility === "visible").length);
        const tap = async () => {
          const at = await row.boundingBox();
          await page.touchscreen.tap(at.x + 40, at.y + at.height / 2);
          await page.waitForTimeout(400);
        };
        await row.evaluate((el) => el.scrollIntoView({ block: "end" }));
        await page.waitForTimeout(200);
        await tap();
        expect(await open() === 1, `${name}: a tap opens the submenu`, await open());
        const rows = () => page.locator(".ctx-menu > *").count();
        const count = await rows();
        await page.keyboard.press(key);
        await page.waitForTimeout(400);
        expect(await rows() !== count, `${name}: the key changes the menu's rows`, { count });
        expect(await open() === 0, `${name}: no submenu stays open when rows change`, await open());
        await row.evaluate((el) => el.scrollIntoView({ block: "nearest" }));
        await page.waitForTimeout(200);
        await tap();
        expect(await open() === 1 && await page.locator(".ctx-menu").count() === 1 && await view() === null,
          `${name}: one tap opens the submenu again and changes nothing`, { open: await open(), view: await view() });
        const beside = await row.evaluate((el) => {
          const head = el.getBoundingClientRect(), list = el.querySelector(".ctx-submenu-menu").getBoundingClientRect();
          return Math.min(Math.abs(list.bottom - head.top), Math.abs(list.top - head.bottom));
        });
        expect(beside <= 1, `${name}: the reopened submenu is at its row`, beside);
      });
    }
    for (const [width, height] of [[844, 390], [390, 660]]) {
      await scenario("hover", { viewport: { width, height } }, async (page) => {
        await openOn(page, "menu", { x: 200, y: 100 });
        const tops = () => page.locator(".ctx-menu > *").evaluateAll((els) => els.map((el) => Math.round(el.getBoundingClientRect().top)));
        const row = page.locator(".ctx-submenu").first();
        await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
        await page.waitForTimeout(200);
        const before = await tops();
        await row.hover({ position: { x: 20, y: 8 } });
        await page.waitForTimeout(300);
        const after = await tops();
        expect(before.join() === after.join(), `${width}x${height}: opening a submenu moves no row`, { before, after });
        // While the rows stay as they are, no submenu shuts: hover away and back, then move focus.
        const shown = () => row.locator(".ctx-submenu-menu").evaluate((el) => getComputedStyle(el).visibility === "visible");
        const states = [await shown()];
        await page.locator(".ctx-menu > .ctx-item:not(.ctx-submenu)").first().hover();
        states.push(await shown());
        await row.hover({ position: { x: 20, y: 8 } });
        await page.waitForTimeout(300);
        states.push(await shown());
        await page.mouse.move(1, 1);
        await row.evaluate((el) => { el.tabIndex = -1; el.focus(); });
        await page.waitForTimeout(300);
        states.push(await shown(), await page.locator("[data-shut]").count());
        expect(states.join() === "true,false,true,true,0", `${width}x${height}: hover and focus open and close as before`, states);
      });
    }
  } finally {
    await server.close();
  }
}
