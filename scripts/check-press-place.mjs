// Where a press on a finished block puts the caret, in a real layout and in both editors: on the character pressed, else
// at the place nearest to it. The browser build with the mock backend; no native backend or personal graph.
//
//   node scripts/check-press-place.mjs                       # the working tree; asserts
//   PRESS_BASE=<commit> node scripts/check-press-place.mjs   # an older one; reports only
import { chromium } from "playwright";
import { createServer } from "vite";
import solid from "vite-plugin-solid";
import { mkdirSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";

const base = process.env.PRESS_BASE;
const out = "artifacts/press-place";
mkdirSync(out, { recursive: true });

// Only the files that differ from the base are taken from it.
const changed = base ? new Set(execFileSync("git", ["diff", "--name-only", base, "--", "src"], { encoding: "utf8" }).split("\n").filter(Boolean)) : new Set();
const basePlugin = {
  name: "press-base", enforce: "pre",
  load(id) {
    const relative = id.replace(process.cwd() + "/", "").split("?")[0];
    if (changed.has(relative)) return execFileSync("git", ["show", `${base}:${relative}`], { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  },
};

const blocks = {
  plain: "The quick brown fox jumps over the lazy dog",
  lines: "First line of the text\nSecond line of the text\nThird line of the text",
  wrapped: "Words that go on and on until the row is full and the rest of them has to continue on the next row, which is also quite long, and then on one more",
  bold: "Some **emphasised** words after it",
  link: "Some [labelled text](https://example.org/a/long/address) words after it",
  todo: "TODO call the plumber about the kitchen",
  heading: "## A heading with several words",
  priority: "[#A] pay the invoice before the end of the month",
  calc: "```calc\nalpha = 1200 + 34\nbeta = alpha * 2\ngamma = beta - 100\n```",
  math: "$$\n\\frac{a+b}{c+d} + \\frac{e+f}{g+h}\n$$",
  html: "<div>Raw markup drawn as a page would draw it</div>",
  macro: "{{unknownmacro with, some, arguments}}",
  query: "{{query (page-property nothing-has-this)}}",
  code: "```js\nconst first = 1;\nconst second = 2;\nconst third = 3;\n```",
  rtl: "\u05e9\u05dc\u05d5\u05dd \u05e2\u05d5\u05dc\u05dd \u05d8\u05d5\u05d1\n\u05e9\u05d5\u05e8\u05d4 \u05e9\u05e0\u05d9\u05d4",
  mixed: "Text before\n$$\na+b+c+d+e+f\n$$\ntext after it",
};
// What the backend sends with a block; without it the task, heading and priority are not drawn as in the app.
const facets = { todo: { marker: "TODO" }, heading: { heading_level: 2 }, priority: { priority: "A" } };
writeFileSync(`${out}/fixture.html`, `<html data-theme="light"><body style="margin:0"><div id="root"></div><script type="module" src="/${out}/fixture.tsx"></script></body></html>`);
// A module of its own: imports run in order, and some modules ask for the backend as they load.
writeFileSync(`${out}/backend.ts`, `
import { installBackend } from "/src/interface/backend";
import { browserMockBackend, loadBrowserMock } from "/src/backends/browserMock";
const mock = browserMockBackend();
installBackend(() => mock, async () => []);
await loadBrowserMock();
`);
writeFileSync(`${out}/fixture.tsx`, `
import "./backend.ts";
import { render } from "solid-js/web";
import "/src/styles/theme.css";
import "/src/styles/ls-shim.css";
import "/src/styles/app.css";
import "katex/dist/katex.min.css";
import { initParser } from "/src/text/parse";
import { loadSingle } from "/src/document/workingSet";
import "/src/shell/installRenderSlots";
import { Block } from "/src/render";
import { endEdit } from "/src/document/editorController";
import { preloadCm6Editor } from "/src/editor/EditorGate";
import { setCm6EditorEnabled } from "/src/editor/cm6Setting";
await initParser();
await preloadCm6Editor();
const blocks = ${JSON.stringify(blocks)}, facets = ${JSON.stringify(facets)};
loadSingle({ name: "Press", title: "Press", kind: "page", pre_block: null, format: "md",
  blocks: Object.entries(blocks).map(([id, raw]) => ({ id, raw, collapsed: false, children: [], properties: [], ...facets[id] })) });
window.engine_ = setCm6EditorEnabled;
window.close_ = () => endEdit("page-navigation");
render(() => <main class="main-content" style="height:100vh;overflow:auto;padding:0;margin:0">
  <div style="padding:0 12px 60vh">{Object.keys(blocks).map(id => <Block id={id} />)}</div></main>, document.getElementById("root"));
window.ready = true;
`);

const server = await createServer({ configFile: false, plugins: [basePlugin, solid()],
  define: { __BUILD_TIME__: JSON.stringify("1970-01-01T00:00:00Z"), __GIT_COMMIT__: JSON.stringify("press-check"), __TINE_COMMUNITY_REGISTRY__: "true" },
  server: { port: 0, fs: { allow: [process.cwd(), process.cwd() + "/node_modules"] } } });
await server.listen();
const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-dev-shm-usage"] });
const failures = [];
function expect(name, ok, seen) {
  console.log(`${ok ? "ok  " : "DIFF"} ${name}: ${JSON.stringify(seen)}`);
  if (!ok) failures.push(name);
}

try {
  const page = await browser.newPage({ viewport: { width: 720, height: 1600 } });
  page.setDefaultTimeout(10000);
  page.on("pageerror", (error) => console.error(String(error.stack)));
  await page.goto(`${server.resolvedUrls.local[0]}${out}/fixture.html`, { timeout: 90000 });
  await page.waitForFunction(() => window.ready, undefined, { timeout: 90000 });

  /** The left edge and middle of character `offset` of `word`, as the block draws it now. */
  const at = (id, word, offset = 0) => page.evaluate(([id, word, offset]) => {
    const walker = document.createTreeWalker(document.querySelector(`[data-block-id="${id}"] .block-content`), NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const i = n.data.indexOf(word);
      if (i < 0) continue;
      const range = document.createRange();
      range.setStart(n, i + offset - (offset === word.length ? 1 : 0));
      range.setEnd(n, i + offset + (offset === word.length ? 0 : 1));
      const box = range.getBoundingClientRect();
      return { x: offset === word.length ? box.right - 0.5 : box.left + 0.5, y: box.top + box.height / 2 };
    }
    throw new Error(`${id} does not draw ${word}`);
  }, [id, word, offset]);
  const boxOf = (id, selector) => page.locator(`[data-block-id="${id}"] ${selector}`).first().boundingBox();
  const content = (id) => boxOf(id, ".block-content");
  const row = (id) => boxOf(id, ".block-content-wrapper");
  // The caret after a plain press, in both editors: on a character there, else at the place nearest the press.
  const lines = (id) => page.evaluate((id) => {
    const node = document.createTreeWalker(document.querySelector(`[data-block-id="${id}"] .block-content`), NodeFilter.SHOW_TEXT).nextNode();
    const range = document.createRange(), rows = [];
    for (let i = 0; i < node.length; i++) {
      range.setStart(node, i); range.setEnd(node, i + 1);
      const box = range.getClientRects()[0];
      if (!box?.width) continue;
      if (rows.at(-1)?.y === box.top + box.height / 2) rows.at(-1).end = i + 1;
      else rows.push({ start: i, end: i + 1, y: box.top + box.height / 2 });
    }
    return rows;
  }, id);
  const middle = (box) => ({ x: box.x + box.width / 2, y: box.y + box.height / 2 });
  const padding = async (id, y, side) => { const box = await row(id); return { x: side === "left" ? box.x + 1 : box.x + box.width - 2, y }; };
  const part = async (id, selector, fx, fy) => { const box = await boxOf(id, selector); return { x: box.x + box.width * fx, y: box.y + box.height * fy }; };
  const caret = [];
  const lineAt = (id, n) => blocks[id].split("\n").slice(0, n).join("\n").length + (n ? 1 : 0);
  for (const [n, word] of ["First", "Second", "Third"].entries()) {
    const { y } = await at("lines", word);
    caret.push([`left of line ${n + 1}`, "lines", await padding("lines", y, "left"), lineAt("lines", n)]);
    caret.push([`right of line ${n + 1}`, "lines", await padding("lines", y, "right"), lineAt("lines", n + 1) - 1 + (n === 2 ? 1 : 0)]);
  }
  for (const [n, { start, end, y }] of (await lines("wrapped")).entries()) {
    caret.push([`left of wrapped row ${n + 1}`, "wrapped", await padding("wrapped", y, "left"), start]);
    caret.push([`right of wrapped row ${n + 1}`, "wrapped", await padding("wrapped", y, "right"), end]);
  }
  for (const id of ["todo", "heading", "priority", "bold", "link", "plain"]) {
    const { y } = middle(await content(id));
    // The task's box and its label are buttons; the heading's first letter is what the line starts with.
    if (id !== "todo") caret.push([`left of ${id}`, id, await padding(id, y, "left"), id === "heading" ? 3 : 0]);
    caret.push([`right of ${id}`, id, await padding(id, y, "right"), blocks[id].length]);
  }
  for (const [n, word] of ["\u05d8\u05d5\u05d1", "\u05e9\u05e0\u05d9\u05d4"].entries()) {
    const { y } = await at("rtl", word);
    caret.push([`right of right-to-left line ${n + 1}`, "rtl", await padding("rtl", y, "right"), lineAt("rtl", n)]);
    caret.push([`left of right-to-left line ${n + 1}`, "rtl", await padding("rtl", y, "left"), lineAt("rtl", n + 1) - 1 + n]);
  }
  for (const [name, id, selector, start, end] of [["calculator", "calc", ".calc-block", 0, blocks.calc.length], ["formula", "math", ".katex-html .base", 0, blocks.math.length],
    ["raw HTML", "html", ".raw-html", 0, blocks.html.length], ["macro", "macro", ".macro", 0, blocks.macro.length], ["query", "query", ".block-content", 0, blocks.query.length],
    ["formula between lines", "mixed", ".katex-html", 12, 12 + "$$\na+b+c+d+e+f\n$$".length]]) {
    const tall = id === "calc" || id === "query";
    caret.push([`first part of ${name}`, id, await part(id, selector, 0.15, tall ? 0.15 : 0.5), start]);
    caret.push([`last part of ${name}`, id, await part(id, selector, 0.85, tall ? 0.85 : 0.5), end]);
  }
  caret.push(["left of code line 2", "code", { x: (await row("code")).x + 1, y: (await at("code", "second")).y }, lineAt("code", 2)]);
  caret.push(["first part of priority label", "priority", await part("priority", ".block-priority", 0.2, 0.5), 0]);
  caret.push(["last part of priority label", "priority", await part("priority", ".block-priority", 0.9, 0.5), 5]);
  caret.push(["in a word", "plain", await at("plain", "brown", 2), blocks.plain.indexOf("brown") + 2]);
  caret.push(["below all lines", "lines", { x: (await at("lines", "Third", 3)).x, y: (await row("lines")).y + (await row("lines")).height - 0.5 }, blocks.lines.length]);
  for (const cm6 of [true, false]) {
    await page.evaluate((on) => window.engine_(on), cm6);
    for (const [name, id, point, wanted] of caret) {
      await page.evaluate(() => window.close_());
      await page.mouse.click(point.x, point.y);
      const seen = await page.evaluate(() => {
        const area = document.querySelector("textarea.block-editor"), view = document.querySelector('[data-block-editor="cm6"] .cm-content')?.cmTile?.root?.view;
        return area ? { text: area.value, at: [area.selectionStart, area.selectionEnd] } : view ? { text: view.state.doc.toString(), at: [view.state.selection.main.from, view.state.selection.main.to] } : null;
      });
      // An editor that hides the fences counts from the first line it shows.
      const hidden = seen ? blocks[id].indexOf(seen.text) : 0, offset = Math.max(0, Math.min(seen?.text.length, wanted - hidden));
      expect(`${cm6 ? "new" : "old"} editor, ${name}`, seen?.at[0] === offset && seen.at[1] === offset, [seen?.at, offset]);
    }
  }
} finally {
  await browser.close();
  await server.close();
}
console.log(`${base ?? "working tree"}: ${failures.length} differences`);
if (!base) assert.deepEqual(failures, []);
