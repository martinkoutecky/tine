// Real-layout check (GH #1140, #1056): in a small window every control of a
// dialog or menu can be scrolled to and pressed. Loads the app's own
// stylesheets, in the app's order, over static markup of each kind of surface.
// Usage: node scripts/check-fit-window.mjs
import { chromium } from "playwright";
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
} finally {
  await browser.close();
}
if (failures.length) {
  console.error(`Unreachable controls:\n${failures.join("\n")}`);
  process.exit(1);
}
console.log("Every dialog and menu control is reachable at every size.");
