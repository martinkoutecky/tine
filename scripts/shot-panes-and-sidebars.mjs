// Panes, sidebars and the selection in a real layout (GH #1092, #1123, #1128, #499, #995):
// the browser build with the mock backend, no native backend or personal graph.
//
//   node scripts/shot-panes-and-sidebars.mjs                    # the working tree; asserts
//   PANES_BASE=HEAD node scripts/shot-panes-and-sidebars.mjs    # the base; reports and shoots only
//
// PANES_ONLY=sidebar,start,sticky,panes,selection,icon limits the run.
import { chromium } from "playwright";
import { createServer } from "vite";
import solid from "vite-plugin-solid";
import { mkdirSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";

const base = process.env.PANES_BASE;
const label = base ? "before" : "after";
const out = process.env.PANES_OUT ?? "artifacts/panes-and-sidebars";
const only = process.env.PANES_ONLY?.split(",");
mkdirSync(out, { recursive: true });

// Only the files that differ from the base are taken from it.
const changed = base ? new Set(execFileSync("git", ["diff", "--name-only", base, "--", "src"], { encoding: "utf8" }).split("\n").filter(Boolean)) : new Set();
const basePlugin = {
  name: "panes-base", enforce: "pre",
  load(id) {
    const relative = id.replace(process.cwd() + "/", "").split("?")[0];
    if (!changed.has(relative)) return;
    try { return execFileSync("git", ["show", `${base}:${relative}`], { encoding: "utf8", maxBuffer: 16 * 1024 * 1024, stdio: ["ignore", "pipe", "ignore"] }); }
    catch { return; }
  },
};

// A page of real blocks with the app's own styles, for the outline cases.
writeFileSync(`${out}/fixture.html`, `<html data-theme="light"><meta name="viewport" content="width=device-width,initial-scale=1"><body style="margin:0"><div id="root"></div><script type="module" src="/${out}/fixture.tsx"></script></body></html>`);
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
import "/src/styles/comments.css";
import { blockRegions, initParser } from "/src/text/parse";
import { loadSingle } from "/src/document/workingSet";
import "/src/shell/installRenderSlots";
import { Block } from "/src/render";

import { installMainViewportLayout } from "/src/navigation/viewportClass";
import * as selection from "/src/actions/selection";
import { startEditing } from "/src/document/editorController";
import { CommentGroup } from "/src/comments/view/CommentGroup";
await initParser();
installMainViewportLayout();
let dispose;
const block = (id, raw, children = [], collapsed = false) => ({ id, raw, collapsed, children, properties: blockRegions(raw, "md").properties.filter((p) => p.primary).map((p) => [p.key, p.value]) });
window.selection = selection;
window.edit = (id) => startEditing(id, 0);
window.mount = ({ kind, sidebar, rtl }) => {
  dispose?.();
  let blocks;
  if (kind === "deep") {
    let chain = Array.from({ length: 40 }, (_, i) => block("leaf" + i, "Deep text " + i));
    for (let d = 7; d >= 0; d--) chain = [block("p" + d, "Parent " + d, chain)];
    blocks = chain;
  } else if (kind === "comments") {
    const card = (id, author, replies = []) => block(id, "A comment\\ntine.quote:: passage" + (author ? "\\ntine.author:: " + author : ""), replies);
    blocks = [
      block("o", "A passage with an own comment", [card("mine", "", [block("r", "A reply\\ntine.author:: claude")])]),
      block("p", "A passage with an agent comment", [card("theirs", "claude")]),
      block("q", "A passage with two comments", [card("g1", ""), card("g2", "claude")]),
      block("s", "A passage with a comment drawn on its own", [card("alone", "claude")]),
    ];
  } else if (kind === "cards") {
    blocks = [block("x", "Selected parent of filled blocks", [
      block("x1", "Written by someone else\\ntine.author:: claude"),
      block("x2", "Commented passage", [block("x21", "A comment\\nquote:: Commented\\ntine.author:: ada", [block("x211", "A reply\\ntine.author:: claude")])]),
      block("x3", "\\u0060\\u0060\\u0060js\\nconst a = 1;\\n\\u0060\\u0060\\u0060"),
      block("x4", "A table\\ntine.view:: table", [block("x41", "row one"), block("x42", "row two")]),
    ])];
  } else {
    blocks = [
      block("a", "Selected parent", [block("a1", "Child one", [block("a11", "Grandchild")]), block("a2", "Child two, **bold** and [[a link]]")]),
      block("b", "Second selected tree", [block("b1", "Its child\\nwith a second line")]),
      block("c", "Folded and selected", [block("c1", "hidden")], true),
      block("d", "Not selected", [block("d1", "Not selected child")]),
    ];
  }
  loadSingle({ name: "Shot", title: "Shot", kind: "page", pre_block: null, format: "md", blocks });
  dispose = render(() => <main dir={rtl ? "rtl" : "ltr"} class={sidebar ? "right-sidebar" : "main-content"}
    style={sidebar ? "width:100%;max-width:none;height:100vh;overflow:auto" : "height:100vh;overflow:auto;padding:0;margin:0"}>
    <div style="padding:0 12px 100vh">{kind === "comments"
      // Comment cards as the margin column and the thread popup draw them, and one on its own.
      ? [["mine"], ["theirs"], ["g1", "g2"]].map(ids => <CommentGroup ids={ids} />).concat(<Block id="alone" />)
      : blocks.map(b => <Block id={b.id} />)}</div></main>, document.getElementById("root"));
};
`);

const server = await createServer({ configFile: false, plugins: [basePlugin, solid()],
  define: { __BUILD_TIME__: JSON.stringify("1970-01-01T00:00:00Z"), __GIT_COMMIT__: JSON.stringify("panes-proof"), __TINE_COMMUNITY_REGISTRY__: "true" },
  server: { port: 0, fs: { allow: [process.cwd(), process.cwd() + "/node_modules"] } } });
await server.listen();
const url = server.resolvedUrls.local[0];
const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-dev-shm-usage"] });
const failures = [];

async function open({ width, height, touch = false, mobile = false, init, path = "" }) {
  const context = await browser.newContext({ viewport: { width, height }, screen: { width, height }, hasTouch: touch, isMobile: mobile });
  const page = await context.newPage();
  page.setDefaultTimeout(15000);
  page.setDefaultNavigationTimeout(90000);
  page.on("pageerror", (error) => console.error(String(error.stack)));
  if (init) await page.addInitScript(init.run, init.arg);
  await page.goto(url + path);
  return page;
}
// The app stops waiting for a slow session restore and draws; let the restore land before acting.
async function appReady(page) {
  await page.locator("[data-search-trigger]").first().waitFor({ timeout: 90000 });
  await page.waitForLoadState("networkidle");
  await page.waitForTimeout(2000);
}
const shot = (page, name) => page.screenshot({ path: `${out}/${label}-${name}.png` });
function expect(name, actual, wanted) {
  const ok = JSON.stringify(actual) === JSON.stringify(wanted);
  console.log(`${ok ? "ok  " : "DIFF"} ${label} ${name}: ${JSON.stringify(actual)}${ok ? "" : ` (wanted ${JSON.stringify(wanted)})`}`);
  if (!ok) failures.push(name);
}

async function touchDrag(page, from, to) {
  const cdp = await page.context().newCDPSession(page);
  const point = (x, y) => [{ x, y, id: 1 }];
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: point(...from) });
  for (let i = 1; i <= 12; i++) await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: point(from[0] + (to[0] - from[0]) * i / 12, from[1] + (to[1] - from[1]) * i / 12) });
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await page.waitForTimeout(250);
  await cdp.detach();
}
async function penDrag(page, from, to) {
  const cdp = await page.context().newCDPSession(page);
  const send = (type, [x, y], buttons) => cdp.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, pointerType: "pen", clickCount: 1 });
  await send("mousePressed", from, 1);
  for (let i = 1; i <= 12; i++) await send("mouseMoved", [from[0] + (to[0] - from[0]) * i / 12, from[1]], 1);
  await send("mouseReleased", to, 0);
  await page.waitForTimeout(250);
  await cdp.detach();
}

const cases = {
  async sidebar() {
    const page = await open({ width: 1280, height: 800, touch: true });
    await appReady(page);
    await page.evaluate(async () => {
      const ui = await import("/src/ui.ts");
      for (let i = 0; i < 14; i++) ui.openSidebarTarget({ kind: "page", name: "Tine", pageKind: "page" });
      ui.openSidebarTarget({ kind: "page", name: "Welcome", pageKind: "page" });
    });
    const panel = page.locator(".right-sidebar");
    await panel.waitFor();
    await page.waitForTimeout(800);
    const width = async (sel) => Math.round((await page.locator(sel).boundingBox()).width);
    const lineAt = async (sel) => { const box = await page.locator(sel).boundingBox(); return [box.x + box.width / 2, 400]; };
    for (const [side, line, panelSel, sign] of [["right", ".rs-resizer", ".right-sidebar", -1], ["left", ".sidebar-resizer", ".left-sidebar", 1]]) {
      for (const [input, drag] of [["finger", touchDrag], ["pen", penDrag], ["mouse", async (p, from, to) => {
        await p.mouse.move(...from); await p.mouse.down(); await p.mouse.move(...to, { steps: 8 }); await p.mouse.up();
      }]]) {
        const before = await width(panelSel);
        const from = await lineAt(line);
        await shot(page, `sidebar-${side}-${input}-1`);
        await drag(page, from, [from[0] + sign * 80, from[1]]);
        await shot(page, `sidebar-${side}-${input}-2`);
        // As it always has: the width is the distance from the window's edge to the pointer.
        const after = await width(panelSel);
        const wanted = side === "left" ? from[0] + 80 : 1280 - (from[0] - 80);
        console.log(`     ${label} ${side} ${input}: ${before} -> ${after}px, pointer at ${Math.round(wanted)} from the edge`);
        expect(`${side} line follows the ${input}`, Math.abs(after - wanted) <= 2 && after > before + 60, true);
        const grown = after - before;
        const back = await lineAt(line);
        await drag(page, back, [back[0] - sign * grown, back[1]]);
      }
    }
    const before = await width(".right-sidebar");
    const [x] = await lineAt(".rs-resizer");
    await panel.evaluate((el) => { el.scrollTop = 0; });
    await touchDrag(page, [x + 40, 600], [x + 40, 250]);
    expect("a finger beside the line scrolls the sidebar", await panel.evaluate((el) => el.scrollTop > 0), true);
    expect("...and does not move the line", (await width(".right-sidebar")) === before, true);
    await touchDrag(page, [x - 40, 600], [x - 40, 250]);
    expect("a finger beside the line on the page side does not move it", (await width(".right-sidebar")) === before, true);
    await page.context().close();
  },

  async start() {
    // Records every frame in which the right sidebar takes room on screen, from the first one.
    const watch = (open) => {
      if (open) localStorage.setItem("logseq-claude.rightSidebarOpen", "1");
      else localStorage.removeItem("logseq-claude.rightSidebarOpen");
      localStorage.setItem("logseq-claude.rightSidebarItems", JSON.stringify([{ kind: "page", name: "Tine", pageKind: "page" }]));
      window.__seen = false;
      const look = () => {
        const el = document.querySelector(".right-sidebar");
        if (el) { const box = el.getBoundingClientRect(); if (box.width > 0 && box.left < innerWidth && box.right > 0 && getComputedStyle(el).visibility !== "hidden") window.__seen = true; }
        requestAnimationFrame(look);
      };
      requestAnimationFrame(look);
    };
    for (const [name, width, height] of [["phone", 390, 844], ["desktop", 1280, 800]]) {
      for (const open_ of [false, true]) {
        const page = await open({ width, height, touch: name === "phone", mobile: name === "phone", init: { run: watch, arg: open_ } });
        await appReady(page);
        await page.waitForTimeout(1200);
        await shot(page, `start-${name}-${open_ ? "open" : "closed"}`);
        expect(`${name}: a sidebar saved ${open_ ? "open" : "closed"} is seen at the start`, await page.evaluate(() => window.__seen), open_);
        await page.context().close();
      }
    }
  },

  async sticky() {
    for (const [name, width, height, keyboard, wanted] of [["phone", 390, 844, 420, 3], ["phone-landscape", 844, 390, 230, 3], ["tablet", 820, 1180, 700, 8], ["desktop", 1280, 800, 0, 8]]) {
      const touch = name !== "desktop";
      const page = await open({ width, height, touch, mobile: touch, path: `${out}/fixture.html` });
      await page.waitForFunction(() => !!window.mount);
      await page.evaluate(() => window.mount({ kind: "deep" }));
      await page.waitForTimeout(200);
      const pins = () => page.evaluate(() => [...document.querySelectorAll(".sticky-ancestor button:not([hidden])")]
        .map((el) => [el.parentElement.dataset.stickyBlock, Math.round(el.getBoundingClientRect().top - document.querySelector("main").getBoundingClientRect().top)]));
      await page.evaluate(() => { document.querySelector("main").scrollTop = 700; });
      await page.waitForTimeout(300);
      await shot(page, `sticky-${name}`);
      const shown = await pins();
      console.log(`     ${label} ${name} pins: ${JSON.stringify(shown)}`);
      expect(`${name}: parent rows that stay`, shown.length, wanted);
      expect(`${name}: they are the nearest ones, one under another`, shown.map((p) => p[0]).join() === Array.from({ length: wanted }, (_, i) => `p${8 - wanted + i}`).join()
        && shown.every((p, i) => Math.abs(p[1] - shown[0][1] - i * 30) <= 1), true);
      if (keyboard) {
        // The keyboard takes the bottom of the window; the screen stays.
        await page.setViewportSize({ width, height: keyboard });
        // The block to edit starts behind the parent rows; opening it has to bring it out under them.
        await page.evaluate(() => {
          const main = document.querySelector("main"), row = document.querySelector('[data-block-id="leaf20"] > .block-main');
          main.scrollTop += row.getBoundingClientRect().top - main.getBoundingClientRect().top - 20;
        });
        await page.waitForTimeout(300);
        await page.evaluate(() => window.edit("leaf20"));
        await page.waitForTimeout(800);
        const clear = await page.evaluate(() => {
          const row = document.querySelector('[data-block-id="leaf20"] > .block-main');
          if (!row.contains(document.activeElement)) return "no editor";
          const covered = Math.max(0, ...[...document.querySelectorAll(".sticky-ancestor button:not([hidden])")].map((el) => el.getBoundingClientRect().bottom));
          const box = row.getBoundingClientRect();
          return box.top >= covered - 2 && box.bottom <= innerHeight + 1 ? true : `row ${box.top}..${box.bottom}, pins to ${covered}, window ${innerHeight}`;
        });
        await shot(page, `sticky-${name}-keyboard`);
        expect(`${name}, keyboard up: the edited deep block is in view under the pins`, clear, true);
        expect(`${name}, keyboard up: pins`, (await pins()).length <= wanted, true);
      }
      await page.context().close();
    }
  },

  async panes() {
    const page = await open({ width: 3840, height: 2160 });
    await appReady(page);
    const ids = await page.evaluate(async () => {
      const panes = await import("/src/navigation/panes.ts");
      const go = async (pane, name) => { panes.setFocusedPaneId(pane); panes.paneRouter(pane).openPageTarget({ name, pageKind: "page" }); };
      await go("main", "A");
      const c = panes.splitPane("main", "col");
      await go(c, "C");
      const b = panes.splitPane("main", "row");
      await go(b, "B");
      panes.paneRouter("main").openInNewTab({ kind: "page", name: "D", pageKind: "page" }, false);
      return { b, c };
    });
    await page.waitForTimeout(800);
    const boxOf =(id) => page.locator(`[data-pane-id="${id}"]`).boundingBox();
    const c = await boxOf(ids.c);
    const tab = page.locator('[data-pane-id="main"] .tab', { hasText: "D" });
    const from = await tab.boundingBox();
    const hover = async (x, y) => {
      await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
      await page.mouse.down();
      await page.mouse.move(x, y, { steps: 10 });
      await page.waitForTimeout(150);
      return page.evaluate(() => document.querySelector("[class*=pane-tab-split-preview-]")?.className.match(/pane-tab-split-preview-(\w+)/)?.[1] ?? "none");
    };
    console.log(`     ${label} pane C is ${Math.round(c.width)}x${Math.round(c.height)}`);
    const nearRight = await hover(c.x + c.width - 400, c.y + c.height / 2);
    await shot(page, "panes-4k-hover");
    expect("4K: 400px from the right edge of C splits it", nearRight, "right");
    await page.mouse.move(c.x + c.width / 2, c.y + c.height / 2);
    await page.waitForTimeout(100);
    expect("4K: the middle of C is still the pane", await page.evaluate(() => !document.querySelector("[class*=pane-tab-split-preview-]")), true);
    await page.mouse.move(c.x + c.width - 400, c.y + c.height / 2);
    await page.mouse.up();
    await page.waitForTimeout(400);
    await shot(page, "panes-4k-dropped");
    const layout = await page.evaluate(async () => {
      const panes = await import("/src/navigation/panes.ts");
      const read = (node) => node.kind === "pane"
        ? panes.paneRouter(node.paneId).snapshot().tabs.length && panes.paneRouter(node.paneId).route().name
        : { [node.dir]: node.children.map(read) };
      return read(panes.layoutRoot());
    });
    expect("4K: A | B over C | D", layout, { col: [{ row: ["A", "B"] }, { row: ["C", "D"] }] });
    await page.context().close();
  },

  async selection() {
    const variants = [["light", {}], ["dark", { theme: "dark" }], ["sidebar", { sidebar: true }], ["rtl", { rtl: true }], ["custom-css", { css: ":root { --block-select-bg: rgba(255, 140, 0, 0.35); }" }]];
    for (const [name, v] of variants) {
      const page = await open({ width: 640, height: 420, path: `${out}/fixture.html` });
      await page.waitForFunction(() => !!window.mount);
      await page.evaluate((v) => {
        document.documentElement.dataset.theme = v.theme ?? "light";
        if (v.css) { const style = document.createElement("style"); style.textContent = v.css; document.head.append(style); }
        window.mount({ kind: "select", sidebar: v.sidebar, rtl: v.rtl });
      }, v);
      await page.waitForTimeout(200);
      await page.evaluate(() => { window.selection.selectBlock("a"); window.selection.extendSelectionTo("c"); });
      await page.waitForTimeout(300);
      await shot(page, `selection-${name}`);
      const boxes = await page.evaluate(() => {
        const painted = (el) => getComputedStyle(el).backgroundColor !== "rgba(0, 0, 0, 0)";
        return [...document.querySelectorAll(".ls-block, .ls-block > .block-main")].filter(painted)
          .map((el) => el.matches(".ls-block") ? el.dataset.blockId : `row ${el.parentElement.dataset.blockId}`);
      });
      expect(`${name}: what draws the selection`, boxes, ["a", "b", "c"]);
      expect(`${name}: what is selected`, await page.evaluate(() => [...window.selection.selectedIds()]), ["a", "a1", "a11", "a2", "b", "b1", "c", "c1"]);
      await page.context().close();
    }
    for (const theme of ["light", "dark"]) {
      const page = await open({ width: 640, height: 520, path: `${out}/fixture.html` });
      await page.waitForFunction(() => !!window.mount);
      await page.evaluate((theme) => { document.documentElement.dataset.theme = theme; window.mount({ kind: "cards" }); }, theme);
      await page.waitForTimeout(400);
      await page.evaluate(() => window.selection.selectBlock("x"));
      await page.waitForTimeout(300);
      await shot(page, `selection-filled-${theme}`);
      expect(`${theme}: no row or card inside the box draws over it`, await page.evaluate(() => [...document.querySelectorAll(".ls-block, .ls-block .block-main, .sheet-cell-line")]
        .filter((el) => getComputedStyle(el).backgroundColor !== "rgba(0, 0, 0, 0)").map((el) => el.dataset.blockId ?? el.className)), ["x"]);
      await page.context().close();
    }
    // A selected comment card shows the selection, over its card, author and resolved fills: in the
    // outline and in the thread box the margin column and the popup draw.
    for (const theme of ["light", "dark"]) {
      const page = await open({ width: 640, height: 640, path: `${out}/fixture.html` });
      await page.waitForFunction(() => !!window.mount);
      await page.evaluate((theme) => { document.documentElement.dataset.theme = theme; window.mount({ kind: "comments" }); }, theme);
      await page.waitForTimeout(400);
      const ids = await page.evaluate(() => [...document.querySelectorAll(".ls-block.comment-card")].map((el) => el.dataset.blockId));
      expect(`${theme}: comment cards drawn`, ids, ["mine", "theirs", "g1", "g2", "alone"]);
      for (const [name, selected] of [["own card", ["mine"]], ["another author's card", ["theirs"]], ["cards of a group", ["g1", "g2"]], ["a card on its own", ["alone"]]]) {
        await page.evaluate(([first, last]) => { window.selection.selectBlock(first); if (last) window.selection.extendSelectionTo(last); }, selected);
        await page.waitForTimeout(200);
        await shot(page, `selection-${theme}-${name.replaceAll(/\W+/g, "-")}`);
        expect(`${theme}: ${name} shows the selection colour`, await page.evaluate((selected) => {
          const probe = document.body.appendChild(document.createElement("div"));
          probe.style.background = "var(--block-select-bg)";
          const colour = getComputedStyle(probe).backgroundColor;
          probe.remove();
          return selected.map((id) => getComputedStyle(document.querySelector(`.ls-block[data-block-id="${id}"]`)).backgroundColor === colour);
        }, selected), selected.map(() => true));
      }
      await page.context().close();
    }
  },

  async icon() {
    for (const width of [320, 375]) {
      const page = await open({ width, height: 640, touch: true, mobile: true, init: { run: () => { globalThis.__TINE_PLATFORM__ = "ios"; } } });
      await appReady(page);
      await page.waitForTimeout(500);
      await shot(page, `icon-${width}`);
      const settings = page.locator('.topbar [data-toolbar-action="settings"]');
      const box = await settings.boundingBox();
      expect(`${width}px iPhone: Settings is inside the screen`, box.x >= 0 && box.x + box.width <= width, true);
      await settings.tap();
      await page.locator(".settings-modal").waitFor();
      expect(`${width}px iPhone: a tap opens Settings`, true, true);
      await page.context().close();
    }
  },
};

try {
  for (const [name, run] of Object.entries(cases)) {
    if (only && !only.includes(name)) continue;
    try { await run(); }
    catch (error) { console.error(`FAIL ${label} ${name}: ${error}`); failures.push(name); }
  }
} finally {
  await browser.close();
  await server.close();
}
console.log(`${label}: ${failures.length} differences`);
if (!base) assert.deepEqual(failures, []);
