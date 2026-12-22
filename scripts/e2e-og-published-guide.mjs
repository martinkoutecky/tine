// Browser smoke for the generated live Guide: reviewed permalink, live query,
// parser file, read-only controls, and static fallback. Run after `npm run docs:build` (writes target/guide/demo).
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const queryFixture = Boolean(process.env.TINE_PUBLISHED_ROOT);
const exportRoot = process.env.TINE_PUBLISHED_ROOT ?? process.env.TINE_GUIDE_PUBLISHED_ROOT;
const root = path.resolve(exportRoot ??
  path.dirname(fileURLToPath(import.meta.url)), ...(exportRoot ? [] : ["../target/guide/demo"]));
const mime = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css",
  ".json": "application/json", ".wasm": "application/wasm", ".svg": "image/svg+xml" };
const server = http.createServer(async (request, response) => {
  const pathname = decodeURIComponent(new URL(request.url ?? "/", "http://localhost").pathname);
  const relative = (pathname.endsWith("/") ? `${pathname}index.html` : pathname).replace(/^\/+/, "");
  const file = path.resolve(root, relative);
  if (!file.startsWith(root + path.sep)) { response.writeHead(403).end(); return; }
  try {
    const bytes = await fs.readFile(file);
    response.setHeader("Content-Type", mime[path.extname(file)] ?? "application/octet-stream");
    response.end(bytes);
  } catch { response.writeHead(404).end(); }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const address = server.address();
const origin = `http://127.0.0.1:${address.port}`;
// The parser is a file beside the app chunk: the pinned module, byte for byte.
const assets = path.join(root, "app/assets");
const parsers = (await fs.readdir(assets)).filter((name) => /^parser-.*\.wasm$/.test(name));
assert.equal(parsers.length, 1);
const vendored = await fs.readFile(new URL("../src/interface/wasm/lsdoc_wasm_bytes.ts", import.meta.url), "utf8");
const pinned = Buffer.from(vendored.match(/^export const WASM_B64 = "(.*)";$/m)[1], "base64");
assert.ok(pinned.equals(await fs.readFile(path.join(assets, parsers[0]))), "the exported parser is the pinned module");
let browser;
try {
  browser = await chromium.launch({ args: ["--no-sandbox"] });
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(`${origin}/#/page/${queryFixture ? "Selected%20tasks" : "Features%2FQueries"}`);
  // The visible match: a parent block's text also renders, hidden until it
  // sticks, in its sticky-ancestor label (StickyAncestor.tsx, GH #643).
  await page.getByText(queryFixture ? "Selected tasks" : "A query in action").filter({ visible: true }).first().waitFor();
  assert.equal(new URL(page.url()).pathname, "/app/");
  await page.waitForFunction(() => document.documentElement.dataset.lsdocParser === "ready");
  if (queryFixture) {
    await page.locator(".query-results-region").getByText("Ship the M0 vertical slice", { exact: false }).first().waitFor();
  } else {
    assert.match(await page.locator("body").innerText(), /Every open task in this graph/);
  }
  assert.equal(await page.locator(".new-page-btn:visible").count(), 0);
  assert.equal(await page.getByTitle("Settings (t s)").count(), 0);
  assert.deepEqual(errors, []);
  await page.goto(`${origin}/index.html?static=1`);
  await page.getByText(queryFixture ? "Jun 14th, 2026" : "Welcome to Tine").first().waitFor();
  assert.equal(new URL(page.url()).pathname, "/index.html");
  console.log(`PASS: ${queryFixture ? "query" : "Guide"} permalink, live query, parser file, read-only controls, static fallback`);
} finally {
  await browser?.close();
  server.close();
}
