// Real-layout check of the PDF reader under CSS zoom on the document (Tine's interface zoom), in the app itself
// (browser mock), in Chromium and in WebKitGTK: a text mark covers the selected words, an area mark covers the dragged
// rectangle, the zoom tiles cover the part of the page in view, and a page's offsetTop is its place in the scroller.
// The two engines report rects and the pointer differently, and jsdom lays nothing out.
// Usage: source scripts/env.sh && node scripts/check-pdf-page-space.mjs [chromium|webkit]
//   PDF_SPACE_ROOT=<another checkout>  looks at that one instead
// WebKitGTK needs /usr/bin/WebKitWebDriver, MiniBrowser and Xvfb.
import { chromium } from "playwright";
import { createServer } from "vite";
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = process.env.PDF_SPACE_ROOT ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const port = Number(process.env.PDF_SPACE_PORT ?? 5266);
const url = `http://localhost:${port}/`;
const size = { width: 1280, height: 800 };
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const failures = [];
let checks = 0;

async function chromiumPage() {
  const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage"] });
  const page = await browser.newPage({ viewport: size });
  await page.goto(url, { timeout: 90000 });
  return {
    eval: (fn, arg) => page.evaluate(fn, arg),
    async shiftDrag(from, to) {
      await page.keyboard.down("Shift");
      await page.mouse.move(from.x, from.y);
      await page.mouse.down();
      await page.mouse.move(to.x, to.y, { steps: 4 });
      await page.mouse.up();
      await page.keyboard.up("Shift");
    },
    close: () => browser.close(),
  };
}

async function webkitPage() {
  const display = `:${90 + (process.pid % 400)}`, driverPort = 21000 + (process.pid % 20000);
  const x = spawn("Xvfb", [display, "-screen", "0", "1280x1100x24", "-nolisten", "tcp"], { stdio: "ignore" });
  await sleep(700);
  const { LD_LIBRARY_PATH: _ignored, ...env } = process.env;
  const driver = spawn("/usr/bin/WebKitWebDriver", [`--port=${driverPort}`], { stdio: "ignore", env: { ...env, DISPLAY: display,
    WEBKIT_DISABLE_COMPOSITING_MODE: "1", WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS: "1", GDK_BACKEND: "x11" } });
  await sleep(700);
  const kill = () => { driver.kill(); x.kill(); };
  const call = async (method, at, body) => {
    const response = await fetch(`http://127.0.0.1:${driverPort}${at}`, { method, body: body ? JSON.stringify(body) : undefined });
    const json = await response.json();
    if (json.value?.error) throw new Error(JSON.stringify(json.value).slice(0, 400));
    return json.value;
  };
  try {
    const { sessionId } = await call("POST", "/session", { capabilities: { alwaysMatch: { "webkitgtk:browserOptions": {
      binary: "/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser", args: ["--automation"] } } } });
    const session = `/session/${sessionId}`;
    await call("POST", `${session}/window/rect`, { x: 0, y: 0, width: size.width, height: size.height + 90 });
    await call("POST", `${session}/timeouts`, { script: 60000, pageLoad: 90000 });
    await call("POST", `${session}/url`, { url });
    return {
      async eval(fn, arg) {
        const got = await call("POST", `${session}/execute/async`, { args: [arg ?? null], script:
          `const done = arguments[arguments.length-1]; Promise.resolve((${fn})(arguments[0])).then(v => done({ v: v === undefined ? null : v }), e => done({ e: String(e && e.stack || e) }));` });
        if (got.e) throw new Error(got.e);
        return got.v;
      },
      async shiftDrag(from, to) {
        const move = (p) => ({ type: "pointerMove", duration: 20, x: Math.round(p.x), y: Math.round(p.y) });
        await call("POST", `${session}/actions`, { actions: [
          { type: "key", id: "k", actions: [{ type: "keyDown", value: "\uE008" }, { type: "pause" }, { type: "pause" }, { type: "pause" }, { type: "pause" }, { type: "keyUp", value: "\uE008" }] },
          { type: "pointer", id: "m", parameters: { pointerType: "mouse" }, actions: [{ type: "pause" }, move(from), { type: "pointerDown", button: 0 }, move(to), { type: "pointerUp", button: 0 }] },
        ] });
      },
      close: async () => { await call("DELETE", session).catch(() => {}); kill(); },
    };
  } catch (error) { kill(); throw error; }
}

/** Polls `fn` in the page until it answers something. */
async function until(page, fn, what, arg) {
  for (let i = 0; i < 150; i += 1) {
    const got = await page.eval(fn, arg);
    if (got) return got;
    await sleep(200);
  }
  throw new Error(`timed out: ${what}`);
}

async function open(page, zoom, scale) {
  await until(page, () => !!document.querySelector("[data-block-id]"), "the app");
  await page.eval(async ([zoom, scale]) => {
    const nav = await import("/src/navigation/index.ts"), router = await import("/src/navigation/router.ts");
    document.documentElement.style.zoom = String(zoom);
    nav.current().openRoute(router.makePdfRoute("sample.pdf", "Sample", { scale }));
  }, [zoom, scale]);
  await until(page, () => !!document.querySelector(".pdf-page canvas") && !!document.querySelector(".pdf-page .textLayer span")?.textContent, "the PDF");
  await sleep(800);
}

/** Choose the first colour, and wait for the mark it makes. */
async function mark(page, selector) {
  await until(page, () => !!document.querySelector(".pdf-color-swatch"), "the colour menu");
  await page.eval(() => document.querySelector(".pdf-color-swatch").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true })));
  await until(page, (s) => !!document.querySelector(s), `the mark ${selector}`, selector);
}

const near = (engine, zoom, what, got, want, tolerance = 2) => {
  checks += 1;
  if (got.some((value, i) => Math.abs(value - want[i]) > tolerance))
    failures.push(`${engine} zoom ${zoom}: ${what}: got ${JSON.stringify(got.map(Math.round))}, want ${JSON.stringify(want.map(Math.round))}`);
};

async function textMark(page, engine, zoom) {
  await open(page, zoom, 1);
  const words = await page.eval(() => {
    const span = document.querySelector(".pdf-page .textLayer span");
    const range = document.createRange();
    range.selectNodeContents(span);
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    const r = range.getClientRects()[0];
    span.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    return [r.left, r.top, r.width, r.height];
  });
  await mark(page, ".pdf-hl:not(.pdf-hl-area)");
  const drawn = await page.eval(() => {
    const r = document.querySelector(".pdf-hl:not(.pdf-hl-area)").getBoundingClientRect();
    return [r.left, r.top, r.width, r.height];
  });
  near(engine, zoom, "the text mark is on the selected words", drawn, words);
}

/** Painted points are the pointer's: `elementFromPoint` takes them in both engines. */
async function areaMark(page, engine, zoom) {
  const from = await page.eval((zoom) => {
    const r = document.querySelector(".pdf-page").getBoundingClientRect();
    // The page's painted corner, asked of the browser: the point where hit testing first finds it.
    const inPage = (x, y) => !!document.elementFromPoint(x, y)?.closest(".pdf-page");
    let left = null, top = null;
    for (const k of [1, zoom]) {
      const x = r.left * k + 60, y = r.top * k + 160;
      if (inPage(x, y) && !inPage(r.left * k - 3, y) && !inPage(x, r.top * k - 3)) { left = r.left * k; top = r.top * k; break; }
    }
    return left === null ? null : { x: left + 60, y: top + 160 };
  }, zoom);
  if (!from) throw new Error("no painted corner of the page");
  const to = { x: from.x + 200, y: from.y + 100 };
  await page.shiftDrag(from, to);
  await mark(page, ".pdf-hl-area");
  const edges = await page.eval(([from, to]) => {
    const area = (x, y) => !!document.elementFromPoint(x, y)?.closest(".pdf-hl-area");
    const scan = (start, step, at) => { let v = start; for (let i = 0; i < 400 && at(v); i += 1) v += step; return v; };
    const x = (from.x + to.x) / 2, y = (from.y + to.y) / 2;
    if (!area(x, y)) return [0, 0, 0, 0];
    return [scan(x, -1, (v) => area(v, y)), scan(y, -1, (v) => area(x, v)), scan(x, 1, (v) => area(v, y)), scan(y, 1, (v) => area(x, v))];
  }, [from, to]);
  near(engine, zoom, "the area mark is the dragged rectangle", edges, [from.x, from.y, to.x, to.y], 3);
}

async function tiles(page, engine, zoom) {
  await page.eval(async () => (await import("/src/navigation/index.ts")).current().openRoute({ kind: "journals" }));
  await open(page, zoom, 4);
  await page.eval(() => {
    const scroller = document.querySelector(".pdf-scroll");
    scroller.scrollLeft = 900;
    scroller.scrollTop = 900;
  });
  await sleep(1500);
  const got = await page.eval(() => {
    const scroll = document.querySelector(".pdf-scroll").getBoundingClientRect();
    const page = document.querySelector(".pdf-page").getBoundingClientRect();
    const all = [...document.querySelectorAll(".pdf-tile-layer canvas")].map((c) => c.getBoundingClientRect());
    const view = [Math.max(scroll.left, page.left), Math.max(scroll.top, page.top), Math.min(scroll.right, page.right), Math.min(scroll.bottom, page.bottom)];
    // Every corner of the part in view (just inside) lies on a tile.
    const bare = [[view[0] + 2, view[1] + 2], [view[2] - 2, view[1] + 2], [view[0] + 2, view[3] - 2], [view[2] - 2, view[3] - 2]]
      .filter(([x, y]) => !all.some((t) => x >= t.left && x <= t.right && y >= t.top && y <= t.bottom));
    return { tiles: all.length, bare: bare.length };
  });
  checks += 1;
  if (!got.tiles || got.bare) failures.push(`${engine} zoom ${zoom}: the tiles cover the part of the page in view: ${JSON.stringify(got)}`);
  const top = await page.eval(() => {
    const scroller = document.querySelector(".pdf-scroll"), page = document.querySelector(".pdf-page");
    return [page.offsetTop, parseFloat(getComputedStyle(scroller).paddingTop)];
  });
  near(engine, zoom, "a page's offsetTop is its place in the scroller", [top[0]], [top[1]]);
}

const server = await createServer({ root, configFile: path.join(root, "vite.config.ts"), logLevel: "error",
  ...(process.env.PDF_SPACE_ROOT ? { cacheDir: path.join(root, ".vite-check") } : {}), optimizeDeps: { entries: ["index.html"] },
  server: { port, strictPort: true, hmr: false, fs: { allow: [root, fs.realpathSync(path.join(root, "node_modules"))] } } });
await server.listen();
try {
  const only = process.argv[2];
  for (const [engine, make] of [["chromium", chromiumPage], ["webkit", webkitPage]]) {
    if (only && only !== engine) continue;
    for (const zoom of [1, 1.25]) {
      for (const [name, run] of [["text", textMark], ["area", areaMark], ["tiles", tiles]]) {
        // A fresh window each time: the mock keeps the marks a run made.
        const page = await make();
        try {
          if (name === "area") await open(page, zoom, 1);
          await run(page, engine, zoom);
        } catch (error) {
          failures.push(`${engine} zoom ${zoom} ${name}: ${String(error).split("\n").slice(0, 3).join(" ")}`);
        } finally {
          await page.close();
        }
      }
    }
  }
} finally {
  await server.close();
}
console.log(failures.length ? `FAIL (${failures.length} of ${checks} checks)\n  ${failures.join("\n  ")}` : `ok: ${checks} checks`);
process.exit(failures.length ? 1 : 0);
