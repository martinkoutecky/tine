// Real-layout check of the notices (toasts), in the app itself (browser mock): whatever a notice says, it stands whole
// inside the window, all of its text can be read, and its buttons and its × can be pressed.
// jsdom lays nothing out, so none of this can be seen there.
// Usage: source scripts/env.sh && node scripts/check-notices.mjs
//   NOTICES_PICTURES=<dir>  also writes a picture of each notice
import { chromium } from "playwright";
import { createServer } from "vite";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pictures = process.env.NOTICES_PICTURES;
if (pictures) fs.mkdirSync(pictures, { recursive: true });
const port = Number(process.env.NOTICES_PORT ?? 5284);
const failures = [];
let checks = 0;
const expect = (ok, what, got) => {
  checks += 1;
  if (!ok) failures.push(`${what}: ${JSON.stringify(got)}`);
};

const server = await createServer({ root, configFile: path.join(root, "vite.config.ts"), logLevel: "error",
  optimizeDeps: { entries: ["index.html", "capture.html"] },
  server: { port, strictPort: true, hmr: false, fs: { allow: [root, fs.realpathSync(path.join(root, "node_modules"))] } } });
await server.listen();
const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage"] });

const LONG_PATH = `/storage/emulated/0/Documents/${"anothernameofafolder".repeat(9)}`.slice(0, 200);
const moved = { id: "graph-move-done", args: { path: LONG_PATH } };
const button = "graph-home-delete-old";
const NOTICES = {
  "no button": { text: moved, kind: "success" },
  "one button": { text: moved, kind: "success", action: button },
  "two buttons": { text: moved, kind: "error", action: button },
  "very long": { text: `${LONG_PATH} and more words to read. `.repeat(30), kind: "error", action: button },
};

const clear = (page) => page.evaluate(async () => (await import("/src/toasts.ts")).setToasts([]));
/** Put one notice up and tell where its parts stand, in pixels of the window. */
const show = async (page, notice) => {
  await clear(page);
  await page.evaluate(async ({ text, kind, action, clearOfDock }) => {
    const { pushToast } = await import("/src/toasts.ts"), { msg } = await import("/src/i18n/index.ts");
    pushToast(text.id ? msg(text.id, text.args) : text, kind, { sticky: true, clearOfDock, action: action && { label: msg(action), run() {} } });
  }, notice);
  await page.waitForTimeout(250); // it slides in for 150 ms
  return page.evaluate(() => {
    const toast = document.querySelector(".toast"), msg = toast.querySelector(".toast-msg"), body = msg.parentElement;
    const box = (el) => { const { left, top, right, bottom } = el.getBoundingClientRect(); return { left, top, right, bottom }; };
    const within = (a, b) => a.left >= b.left - 1 && a.right <= b.right + 1 && a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
    const screen = { left: 0, top: 0, right: window.innerWidth, bottom: window.innerHeight };
    const pressable = (el) => {
      const r = box(el), at = document.elementFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2);
      return within(r, screen) && within(r, box(toast)) && !!at && el.contains(at);
    };
    const words = document.createRange();
    words.selectNodeContents(msg);
    const lines = () => [...words.getClientRects()];
    const close = toast.querySelector(".toast-close");
    const out = { toast: box(toast), screen, close: box(close), inside: within(box(toast), screen), closes: pressable(close) };
    // What does not fit is scrolled to, as a finger does: only a box that scrolls moves.
    const scrolls = /auto|scroll/.test(getComputedStyle(body).overflowY);
    const reach = (el, end) => { if (scrolls) el.scrollIntoView({ block: end ? "end" : "start" }); };
    out.first = within(lines()[0], box(body)) && within(lines()[0], screen);
    out.sideways = lines().every((r) => r.left >= box(body).left - 1 && r.right <= box(body).right + 1 && r.left >= 0 && r.right <= screen.right);
    reach(msg, true);
    out.last = within(lines().at(-1), box(body)) && within(lines().at(-1), screen);
    out.closesAtTheEnd = pressable(close);
    out.buttons = [...toast.querySelectorAll(".toast-action")].map((el) => {
      reach(el, true);
      return { text: el.textContent, ...box(el), pressable: pressable(el) };
    });
    reach(msg, false);
    return out;
  });
};

const judge = (name, got, buttons) => {
  expect(got.inside, `${name}: the notice stands inside the window`, got);
  expect(got.closes && got.closesAtTheEnd, `${name}: its × can be pressed`, got);
  expect(got.first && got.last && got.sideways, `${name}: all of its text can be read`, got);
  expect(got.buttons.length === buttons && got.buttons.every((b) => b.pressable), `${name}: its ${buttons} buttons can be pressed`, got);
};
const buttonsOf = ({ kind, action }) => (action ? 1 : 0) + (kind === "error" ? 1 : 0);

async function open(url, size, phone) {
  const context = await browser.newContext({ viewport: size, ...(phone ? { hasTouch: true, isMobile: true } : {}) });
  const page = await context.newPage();
  page.on("pageerror", (error) => failures.push(`${url}: ${String(error.stack).slice(0, 300)}`));
  await page.goto(`http://localhost:${port}/${url}`, { timeout: 90000 });
  await page.waitForSelector("[data-block-id], .capture-shell", { timeout: 60000 });
  await page.waitForTimeout(800);
  return page;
}
const all = async (page, where) => {
  for (const [name, notice] of Object.entries(NOTICES)) {
    judge(`${where}, ${name}`, await show(page, notice), buttonsOf(notice));
    if (pictures) await page.screenshot({ path: path.join(pictures, `${where}-${name}.png`.replaceAll(/[ ,%]+/g, "-")) });
  }
};

try {
  const sizes = [[320, 568], [360, 616], [412, 660], [660, 320], [1280, 800]];
  const inWindow = async ([width, height]) => {
    const page = await open("", { width, height }, width < 1000);
    for (const language of ["en", "zh-CN"]) {
      await page.evaluate(async (l) => (await import("/src/i18n/index.ts")).setActiveLocale(l), language);
      // 300 % is the largest size the settings offer.
      for (const zoom of [1, 1.5, 3]) {
        await page.evaluate(async (z) => (await import("/src/prefs/zoom.ts")).applyAndroidInterfaceZoom(z), zoom);
        await all(page, `${width}x${height} ${language} ${zoom * 100}%`);
      }
      await page.evaluate(async () => (await import("/src/prefs/zoom.ts")).applyAndroidInterfaceZoom(1));
    }
    await page.evaluate(async () => (await import("/src/i18n/index.ts")).setActiveLocale("en"));
    // The one notice that leaves the bottom for the top while the editing dock is up.
    await page.evaluate(() => document.documentElement.setAttribute("data-mobile-editing-dock", ""));
    judge(`${width}x${height} beside the dock`, await show(page, { ...NOTICES["one button"], clearOfDock: true }), 1);
    await page.evaluate(() => document.documentElement.removeAttribute("data-mobile-editing-dock"));
    if (width === 1280) {
      const short = await show(page, { text: "Block deleted", kind: "warn", action: "toasts-undo" });
      const { toast, close, buttons: [undo] } = short;
      expect(toast.right === width - 18 && toast.right - toast.left < 260 && toast.bottom - toast.top < 50
        && undo.right < close.left && close.left - undo.right <= 11 && undo.top < close.bottom, "a short notice is one row in the corner", short);
    }
    await page.context().close();
  };
  const inCapture = async () => all(await open("capture.html", { width: 600, height: 140 }, false), "Quick Capture");
  // Each window is a browser context of its own, so they are looked at side by side.
  await Promise.all([...sizes.map(inWindow), inCapture()]);
} finally {
  await browser.close();
  await server.close();
}
for (const failure of failures) console.log(`FAIL ${failure}`);
console.log(`${checks} checks, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
