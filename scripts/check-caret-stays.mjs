// Where the caret is after a click, a key or a command that redraws, in the real app over the
// browser mock: real layout, real clicks, keys and composition, in both editors.
//   GH #767   a click right of an emoji (or inline code) lands where it was made
//   GH #1062  maximize and restore pane keep the edit, its selection and a word being composed
//   KNA-1127-8 ArrowDown in a sheet title is not stopped by the property lines below it
// The sections run side by side, each in its own browser context; name some on the command line to
// run only those (windows-click, android-tap, maximize, covered, sheet-down).
// `TINE_CARET_BASE_REF=<commit>` serves the source files that commit holds, for fail-before.
import { execFileSync } from "node:child_process";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { createServer } from "vite";

const root = fileURLToPath(new URL("../", import.meta.url));
const reference = process.env.TINE_CARET_BASE_REF;
const changed = reference
  ? execFileSync("git", ["diff", "--name-only", reference, "--", "src"], { cwd: root, encoding: "utf8" }).split("\n").filter(file => file && !file.includes(".test."))
  : [];
// Vite takes port 0 as its default port, which another checkout may hold: ask the system for a free one.
const port = await new Promise((resolve, reject) => {
  const probe = net.createServer().once("error", reject).listen(0, "127.0.0.1", () => {
    const { port } = probe.address();
    probe.close(() => resolve(port));
  });
});
const server = await createServer({
  root, configFile: path.join(root, "vite.config.ts"), mode: "mock",
  server: { host: "127.0.0.1", port, hmr: false },
  plugins: [{
    name: "caret-base-ref", enforce: "pre",
    load(id) {
      const file = path.relative(root, id.split("?")[0]).replaceAll(path.sep, "/");
      if (changed.includes(file)) return execFileSync("git", ["show", `${reference}:${file}`], { cwd: root, encoding: "utf8" });
    },
  }],
});
await server.listen();
const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-dev-shm-usage"] });
const failures = [];
let checks = 0;
function check(name, actual, expected) {
  checks++;
  if (JSON.stringify(actual) !== JSON.stringify(expected)) failures.push(`${name}: got ${JSON.stringify(actual)}, want ${JSON.stringify(expected)}`);
}

const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120 Safari/537.36 Edg/120";
const ANDROID = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120 Mobile Safari/537.36";

async function open(options, query = "") {
  const context = await browser.newContext(options);
  const page = await context.newPage();
  page.setDefaultTimeout(15_000);
  page.on("pageerror", error => failures.push("page error: " + error.message));
  await page.goto(`http://127.0.0.1:${port}/${query}`, { timeout: 120_000 });
  await page.waitForSelector(".ls-block .block-content", { timeout: 120_000 });
  return { page, context };
}
const only = process.argv.slice(2);
const sections = [];
const section = (name, run) => {
  if (!only.length || only.includes(name)) sections.push(run().catch(error => failures.push(`${name}: ${error.message}`)));
};
const settle = page => page.waitForTimeout(350);
const engine = async (page, cm6) => {
  await page.evaluate(async on => (await import("/src/editor/cm6Setting.ts")).setCm6EditorEnabled(on), cm6);
  await settle(page);
};
const raw = (page, id) => page.evaluate(async id => (await import("/src/document/index.ts")).node(id).raw, id);
const setRaw = (page, id, text) => page.evaluate(async ([id, text]) => (await import("/src/document/index.ts")).setRaw(id, text), [id, text]);
const editing = page => page.evaluate(async () => {
  const id = (await import("/src/document/index.ts")).editingId();
  return document.activeElement?.closest(".cm-content, textarea") ? id : null;
});
const leave = async page => {
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await page.mouse.click(3, 700);
  await settle(page);
};

// ---- GH #767: the click lands where it was made -----------------------------------------------
const LINES = [
  ["reporter's line", "🚩下边的测试排名只能作为参考东有\\*\\*各自的短板和数据局限性**", "排名"],
  ["escaped stars", "plain words \\*\\*then stars** tail", "then"],
  ["emoji", "🚩 hello world tail", "world"],
  ["flag", "🇨🇿 hello world tail", "world"],
  ["joined emoji", "👩🏽‍💻 hello world tail", "world"],
  ["two emojis", "🚩🚩 hello world tail", "world"],
  ["after a marker", "TODO 🚩 hello world tail", "world"],
  ["emoji mid-line", "hello 🚩 world tail", "world"],
  ["inline code first", "`x` hello world tail", "world"],
  ["no emoji", "hello world tail", "world"],
];
// The reporter's screen: Windows, where the emoji is drawn in another face than the reader's text
// face. A face with a shallower descent leaves the emoji's box reaching below the words.
const SHALLOW = `@font-face { font-family: shallow; src: local("DejaVu Sans"), local("Liberation Sans"); ascent-override: 90%; descent-override: 15%; }
  :root { --ls-font-family: shallow !important; } body, .block-content { font-family: shallow !important; }`;
for (const [device, options, query, css] of [
  ["windows-click", { viewport: { width: 1280, height: 800 }, userAgent: WINDOWS }, "", SHALLOW],
  ["android-tap", { viewport: { width: 412, height: 840 }, userAgent: ANDROID, hasTouch: true, isMobile: true }, "?platform=android", ""],
]) section(device, async () => {
  const { page, context } = await open(options, query);
  if (css) await page.addStyleTag({ content: css });
  const id = await page.evaluate(() => document.querySelector(".ls-block").getAttribute("data-block-id"));
  for (const cm6 of [true, false]) {
    await engine(page, cm6);
    for (const [name, text, needle] of LINES) {
      await setRaw(page, id, text);
      await settle(page);
      const point = await page.evaluate(([id, needle]) => {
        const walker = document.createTreeWalker(document.querySelector(`.ls-block[data-block-id="${id}"] .block-content`), NodeFilter.SHOW_TEXT);
        for (let node; (node = walker.nextNode());) {
          const at = node.data.indexOf(needle);
          if (at < 0) continue;
          const range = document.createRange();
          range.setStart(node, at);
          range.setEnd(node, at + 1);
          const box = range.getBoundingClientRect();
          return { x: box.left + 1, y: box.top + box.height / 2 };
        }
        return null;
      }, [id, needle]);
      if (options.hasTouch) await page.touchscreen.tap(point.x, point.y);
      else await page.mouse.click(point.x, point.y);
      await settle(page);
      await page.keyboard.insertText("Ω");
      await settle(page);
      check(`${device}, ${cm6 ? "new" : "classic"} editor, ${name}`, (await raw(page, id)).indexOf("Ω"), text.indexOf(needle));
      await leave(page);
    }
  }
  await context.close();
});

// ---- GH #1062: maximize and restore pane -------------------------------------------------------
section("maximize", async () => {
  const { page, context } = await open({ viewport: { width: 1280, height: 800 } });
  const cdp = await context.newCDPSession(page);
  const state = () => page.evaluate(async () => {
    const id = (await import("/src/document/index.ts")).editingId();
    const el = document.activeElement;
    return { id, focused: !!el?.closest(".cm-content, textarea"), selected: el?.tagName === "TEXTAREA"
      ? el.value.slice(el.selectionStart, el.selectionEnd) : String(getSelection()),
    panes: document.querySelectorAll(".pane-leaf").length };
  });
  // Both panes show the same page; the one being edited is the first, then the second.
  for (const [cm6, pane] of [[true, 0], [true, 1], [false, 0], [false, 1]]) {
    const editor = `pane ${pane + 1}, ${cm6 ? "new" : "classic"}`;
    await engine(page, cm6);
    await page.keyboard.press("Control+Alt+Backslash");
    await page.waitForSelector(".pane-leaf");
    await settle(page);
    const id = await page.evaluate(() => document.querySelector(".pane-leaf .ls-block").getAttribute("data-block-id"));
    await setRaw(page, id, "maximize keeps this");
    await settle(page);
    const content = page.locator(".pane-leaf").nth(pane).locator(`.ls-block[data-block-id="${id}"] > .block-main .block-content`).first();
    await content.click({ position: { x: 4, y: 8 } });
    await settle(page);
    await page.keyboard.press("End");
    for (let i = 0; i < 4; i++) await page.keyboard.press("Shift+ArrowLeft");
    const before = await state();
    check(`${editor} editor, edit before maximize`, [before.id, before.focused, before.selected, before.panes], [id, true, "this", 2]);
    await page.keyboard.press("Control+Alt+m");
    await settle(page);
    check(`${editor} editor, maximized`, await state(), { ...before, panes: 1 });
    await page.keyboard.press("Control+Alt+m");
    await settle(page);
    check(`${editor} editor, restored`, await state(), before);
    // A word being composed lives through both.
    await page.keyboard.press("End");
    await cdp.send("Input.imeSetComposition", { text: "ni", selectionStart: 2, selectionEnd: 2 });
    await page.keyboard.press("Control+Alt+m");
    await settle(page);
    await page.keyboard.press("Control+Alt+m");
    await settle(page);
    await cdp.send("Input.insertText", { text: "你" });
    await settle(page);
    check(`${editor} editor, composed word`, [await raw(page, id), await editing(page)], ["maximize keeps this你", id]);
    await leave(page);
    await page.evaluate(async () => (await import("/src/navigation/panes.ts")).resetPaneLayoutToSingle());
    await settle(page);
  }
  await context.close();
});

// ---- GH #1062: what the maximized pane covers takes no part ------------------------------------
section("covered", async () => {
  const { page, context } = await open({ viewport: { width: 1280, height: 800 } });
  // One picture and one video, in a block that both panes show.
  await page.route("https://example.org/**", route => route.fulfill({ contentType: "image/svg+xml",
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40"/></svg>' }));
  await page.route(/youtube\.com/, route => route.fulfill({ contentType: "text/html", body: "" }));
  await page.keyboard.press("Control+Alt+Backslash");
  await page.waitForSelector(".pane-split");
  await settle(page);
  const id = await page.evaluate(() => document.querySelector(".pane-leaf .ls-block").getAttribute("data-block-id"));
  await setRaw(page, id, "![one](https://example.org/one.svg) {{video https://www.youtube.com/watch?v=aqz-KE-bpKQ}} {{youtube-timestamp 7}}");
  await page.waitForFunction(() => document.querySelectorAll('iframe[src*="youtube.com"]').length === 2
    && document.querySelectorAll("img.inline-image").length === 2);
  // Stand-ins for the two players: the pane to be covered played last, and is at 99 s.
  await page.evaluate(async () => {
    const players = await import("/src/youtubePlayer.ts");
    window.seeks = [];
    const frames = [...document.querySelectorAll('iframe[src*="youtube.com"]')];
    const focused = frame => !!frame.closest(".pane-focused");
    for (const frame of frames.sort((a, b) => Number(focused(b)) - Number(focused(a)))) {
      const name = focused(frame) ? "shown" : "covered";
      players.registerYoutubePlayer(frame.id, { seekTo: () => window.seeks.push(name), getCurrentTime: () => name === "shown" ? 11 : 99 });
      players.recordYoutubePlayback(frame.id);
    }
  });
  await page.keyboard.press("Control+Alt+m");
  await settle(page);
  const shown = page.locator(".pane-focused");
  const at = await page.evaluate(async id => (await import("/src/youtubeTimestamp.ts"))
    .youtubeTimestampMacroFor(document.querySelector(`.pane-focused .ls-block[data-block-id="${id}"]`)), id);
  check("maximized, the time a timestamp is made from", at, "{{youtube-timestamp 11}}");
  await shown.locator(".youtube-ts").first().click();
  check("maximized, a click on a timestamp seeks", await page.evaluate(() => window.seeks), ["shown"]);
  await shown.locator("img.inline-image").first().click();
  await page.waitForSelector(".lightbox-img");
  check("maximized, pictures in the viewer", await page.locator(".lightbox-count").allTextContents(), []);
  await page.keyboard.press("Escape");
  await page.keyboard.press("Control+Alt+m");
  await settle(page);
  // Not maximized: a menu that a pane opens stands above the right sidebar beside it.
  await page.evaluate(async () => (await import("/src/ui.ts")).applySidebarSession({ right: true, items: [{ kind: "page", name: "Tine", pageKind: "page" }] }));
  await page.waitForSelector(".right-sidebar");
  await settle(page);
  check("a pane's menu over the sidebar", await page.evaluate(() => {
    const menu = document.createElement("div");
    menu.className = "pdf-color-menu";
    menu.textContent = "colours";
    const panes = [...document.querySelectorAll(".pane-leaf")];
    panes.at(-1).append(menu);
    const side = document.querySelector(".right-sidebar").getBoundingClientRect();
    Object.assign(menu.style, { left: `${side.left - 20}px`, top: "300px", width: "120px" });
    const hit = document.elementFromPoint(side.left + 40, 310);
    menu.remove();
    return hit === menu;
  }), true);
  await context.close();
});

// ---- KNA-1127-8: ArrowDown in a sheet title ----------------------------------------------------
section("sheet-down", async () => {
  const { page, context } = await open({ viewport: { width: 1280, height: 900 } });
  const sheets = async () => {
    await page.evaluate(async () => (await import("/src/navigation/open.ts")).open({ kind: "page", name: "Sheets demo", pageKind: "page" }));
    await page.waitForSelector(".sheet-title-cell");
  };
  await sheets();
  await settle(page);
  const where = () => page.evaluate(async () => {
    const d = await import("/src/document/index.ts");
    const id = d.editingId();
    return document.activeElement?.closest(".cm-content, textarea") ? d.node(id).raw.split("\n")[0] : null;
  });
  for (const cm6 of [true, false]) {
    const editor = cm6 ? "new" : "classic";
    await engine(page, cm6);
    // A table's title cell whose block carries fields: Down goes to the next row's title.
    // A title short enough not to wrap in its column.
    await page.evaluate(async () => {
      const d = await import("/src/document/index.ts");
      const rows = d.pageRoots("Sheets demo").flatMap(id => d.node(id).children);
      const id = rows.find(id => /^(DOING )?(Build table renderer #sheets|Build)\n/.test(d.node(id).raw));
      d.setRaw(id, "Build\nowner:: Codex\nestimate:: 5h");
    });
    await settle(page);
    const title = page.locator(".sheet-title-cell", { hasText: "Build" });
    await title.scrollIntoViewIfNeeded();
    await title.getByText("Build", { exact: true }).dblclick();
    await settle(page);
    await page.keyboard.press("Control+Home");
    await page.keyboard.press("ArrowDown");
    await settle(page);
    // As from a title without them: the edit ends and the next row's title cell is selected.
    const selected = await page.evaluate(() => document.querySelector(".sheet-title-cell.sheet-cell-selected")?.textContent ?? "");
    check(`${editor} editor, Down from a table title with property lines`, [await where(), selected.includes("Verify screenshots")], [null, true]);
    await leave(page);
    // A grid's own block, edited in the outline, with a property line: Down enters the grid.
    const host = await page.evaluate(async () => {
      const d = await import("/src/document/index.ts");
      const id = d.pageRoots("Sheets demo")
        .find(id => d.node(id).raw.startsWith("Readonly grid demo"));
      if (!d.node(id).raw.includes("note::")) d.setRaw(id, d.node(id).raw + "\nnote:: kept");
      return id;
    });
    await sheets();
    await page.locator(`.block-content[data-rendered-block="${host}"]`).click({ position: { x: 4, y: 8 } });
    check(`${editor} editor, the grid block is in edit`, await editing(page), host);
    await settle(page);
    await page.keyboard.press("Control+Home");
    await page.keyboard.press("ArrowDown");
    await settle(page);
    check(`${editor} editor, Down from a grid block with a property line`, await where(), "Project");
    await leave(page);
  }
  await context.close();
});

await Promise.all(sections);
await browser.close();
await server.close();
console.log(JSON.stringify({ reference: reference || "worktree", checks, failures }, null, 2));
if (failures.length) process.exitCode = 1;
