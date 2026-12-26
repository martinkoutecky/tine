// One page over one URL in Chromium or in WebKit, with the same few verbs: real mouse input and script evaluation.
// WebKit is WebKitGTK through its own driver on Linux, and Playwright's WebKit elsewhere (on a Mac).
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import net from "node:net";

export const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
export const freePort = () => new Promise((resolve, reject) => {
  const probe = net.createServer().once("error", reject).listen(0, "127.0.0.1", () => {
    const { port } = probe.address();
    probe.close(() => resolve(port));
  });
});

const browsers = {};
/** `ready` runs in the page: whether it is drawn. */
async function playwrightPage(engine, url, size, { ready = () => !!window.ready, ...options } = {}) {
  browsers[engine] ??= import("playwright").then(playwright => playwright[engine].launch(engine === "chromium" ? { args: ["--no-sandbox", "--disable-dev-shm-usage"] } : {}));
  const context = await (await browsers[engine]).newContext({ viewport: size, ...options }), page = await context.newPage(), errors = [];
  // Not an error of the page: a ResizeObserver with more to report than one frame takes says so, and reports it in the next.
  // A new WebKit hands Playwright that notice as if it had been thrown, with no stack.
  page.on("pageerror", error => { if (!/^ResizeObserver loop /.test(error.message)) errors.push(String(error.stack || error.message).slice(0, 500)); });
  await page.goto(url, { timeout: 120_000 });
  await page.waitForFunction(ready, undefined, { timeout: 120_000 });
  return {
    name: engine, errors, raw: page, eval: (f, a) => page.evaluate(f, a), move: (x, y) => page.mouse.move(x, y),
    down: (clickCount = 1, button = "left") => page.mouse.down({ clickCount, button }),
    up: (clickCount = 1, button = "left") => page.mouse.up({ clickCount, button }),
    key: key => page.keyboard.press(key), keydown: key => page.keyboard.down(key), keyup: key => page.keyboard.up(key), type: text => page.keyboard.type(text),
    shot: async clip => (await page.screenshot({ clip })).toString("base64"), close: () => context.close(),
  };
}
export const closeBrowsers = async () => { for (const browser of Object.values(browsers)) await (await browser).close(); };

const gtk = process.platform === "linux";
export const openPage = (engine, url, size, options) => engine === "webkit" && gtk ? webkitGtkPage(url, size, options) : playwrightPage(engine, url, size, options);

export const missingDriver = engine => engine === "webkit" && gtk && !existsSync("/usr/bin/WebKitWebDriver");

let display = 90 + (process.pid % 400);
async function webkitGtkPage(url, size, { ready = () => !!window.ready } = {}) {
  const at = `:${display++}`, port = await freePort();
  const x = spawn("Xvfb", [at, "-screen", "0", "1280x1500x24", "-nolisten", "tcp"], { stdio: "ignore" });
  await sleep(700);
  const { LD_LIBRARY_PATH: _, ...env } = process.env;
  const driver = spawn("/usr/bin/WebKitWebDriver", [`--port=${port}`], { stdio: "ignore", env: { ...env, DISPLAY: at, GDK_BACKEND: "x11",
    WEBKIT_DISABLE_COMPOSITING_MODE: "1", WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS: "1" } });
  await sleep(700);
  const call = async (method, path, body) => {
    const { value } = await (await fetch(`http://127.0.0.1:${port}${path}`, { method, body: body && JSON.stringify(body) })).json();
    if (value?.error) throw new Error(JSON.stringify(value).slice(0, 400));
    return value;
  };
  const kill = () => { driver.kill(); x.kill(); };
  try {
    const { sessionId } = await call("POST", "/session", { capabilities: { alwaysMatch: { "webkitgtk:browserOptions": {
      binary: "/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser", args: ["--automation"] } } } });
    const session = `/session/${sessionId}`;
    await call("POST", `${session}/window/rect`, { x: 0, y: 0, width: size.width, height: size.height + 90 });
    await call("POST", `${session}/timeouts`, { script: 30_000, pageLoad: 120_000 });
    await call("POST", `${session}/url`, { url });
    const evaluate = async (f, a) => {
      const { v, e } = await call("POST", `${session}/execute/async`, { args: [a ?? null],
        script: `const cb = arguments[arguments.length-1]; Promise.resolve().then(() => (${f})(arguments[0])).then(v => cb({ v: v === undefined ? null : v }), e => cb({ e: String(e) + " " + (e && e.stack) }));` });
      if (e) throw new Error(e);
      return v;
    };
    for (let i = 0; !(await evaluate(ready)); i++) {
      if (i > 500) throw new Error("the page never got ready");
      await sleep(200);
    }
    // Without a window manager the focus comes a while after the window.
    for (let i = 0; i < 50 && !(await evaluate(() => document.hasFocus())); i++) await sleep(100);
    const act = (id, type, actions, parameters) => call("POST", `${session}/actions`, { actions: [{ type, id, actions, ...(parameters && { parameters }) }] });
    const mouse = action => act("mouse", "pointer", [action], { pointerType: "mouse" });
    const button = { left: 0, middle: 1, right: 2 };
    const code = key => ({ Enter: "\uE007", Shift: "\uE008", Backspace: "\uE003", Delete: "\uE017", ArrowRight: "\uE014", ArrowLeft: "\uE012", ArrowUp: "\uE013", ArrowDown: "\uE015", Escape: "\uE00C", F4: "\uE034", " ": "\uE00D" })[key] ?? key;
    const press = key => act("keys", "key", [{ type: "keyDown", value: code(key) }, { type: "keyUp", value: code(key) }]);
    return {
      name: "webkit", errors: [], eval: evaluate, move: (x, y) => mouse({ type: "pointerMove", duration: 0, x: Math.round(x), y: Math.round(y) }),
      // In one request: WebKit counts clicks by the clock, and a busy machine takes too long between two requests.
      clicks: n => act("mouse", "pointer", Array.from({ length: 2 * n - 1 }, (_, i) => ({ type: i % 2 ? "pointerUp" : "pointerDown", button: 0 })), { pointerType: "mouse" }),
      down: (_, which = "left") => mouse({ type: "pointerDown", button: button[which] }), up: (_, which = "left") => mouse({ type: "pointerUp", button: button[which] }),
      key: press, keydown: key => act("keys", "key", [{ type: "keyDown", value: code(key) }]), keyup: key => act("keys", "key", [{ type: "keyUp", value: code(key) }]),
      type: async text => { for (const key of text) await press(key); },
      shot: () => call("GET", `${session}/screenshot`), close: async () => { await call("DELETE", session).catch(() => {}); kill(); },
    };
  } catch (error) { kill(); throw error; }
}
