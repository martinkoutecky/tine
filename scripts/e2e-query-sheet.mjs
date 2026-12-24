// Linux real-WebKit journey for the og query block (batch 14q4a, ported in
// meaning from master's scripts/e2e-query-sheet.mjs): a query block rests as
// calm content (title, count, results; controls in one ⋯ menu) and answers
// with blocks or pages, a query the engine cannot read
// shows its diagnostics instead of "no results" (I-9), an empty answer explains
// itself, and a query created with /query and saved from the sheet's text pane
// lands on disk as an ordinary query block that reopens after a restart.
//
// A real engine is the point: every reading and every print here goes through
// Rust (parseQuery / printQuery / queryRun / queryExplainEmpty), which jsdom
// tests can only mock.
import { spawn } from "node:child_process";
import { remote } from "webdriverio";
import { setTimeout as sleep } from "node:timers/promises";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { openPageByName } from "./lib/e2e-navigation.mjs";
import { editorSelector } from "./lib/e2e-block-editor.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const APP = process.env.TINE_APP || path.join(ROOT, "target/release/tine");
const TD = process.env.TAURI_DRIVER || (process.env.CARGO_HOME ? path.join(process.env.CARGO_HOME, "bin", "tauri-driver") : "tauri-driver");
const DRIVER_BASE = Number(process.env.E2E_DRIVER_PORT || 4496);
const NATIVE_BASE = Number(process.env.E2E_NATIVE_PORT || 4497);
const TMP_ROOT = path.resolve(process.env.E2E_TMP_ROOT || process.env.TMPDIR || "/tmp");
fs.mkdirSync(TMP_ROOT, { recursive: true });
const TMP = fs.mkdtempSync(path.join(TMP_ROOT, "tine-og-query-sheet-e2e-"));
const GRAPH = `${TMP}/graph`;
const ARTIFACTS = process.env.E2E_ARTIFACT_DIR || `${TMP}/artifacts`;

for (const dir of ["pages", "journals", "logseq"]) fs.mkdirSync(`${GRAPH}/${dir}`, { recursive: true });
for (const dir of ["data", "config", "cache"]) fs.mkdirSync(`${TMP}/xdg/${dir}`, { recursive: true });
fs.mkdirSync(ARTIFACTS, { recursive: true });
fs.writeFileSync(`${GRAPH}/logseq/config.edn`, "{}\n");
const now = new Date();
const journal = `${now.getFullYear()}_${String(now.getMonth() + 1).padStart(2, "0")}_${String(now.getDate()).padStart(2, "0")}`;
fs.writeFileSync(`${GRAPH}/journals/${journal}.md`, "- Open [[Queries]]\n");
fs.writeFileSync(`${GRAPH}/pages/Tasks.md`, "- TODO alpha task\n- TODO beta task\n- DONE finished task\n");
fs.writeFileSync(`${GRAPH}/pages/Window.md`, `- {{query (and (task TODO) (between scheduled today +7d))}}\n- TODO scheduled window hit\n  SCHEDULED: <${journal.replaceAll("_", "-")}>\n- TODO unscheduled window miss\n`);
fs.writeFileSync(`${GRAPH}/pages/Book A.md`, "type:: book\nowner:: Ada\n\n- A book page\n");
fs.writeFileSync(`${GRAPH}/pages/Notes.md`, "type:: note\n\n- Not a book\n");
// GH #619 item 9: a page and a block that both carry `type:: book`, so ONE `(property type book)`
// query has a page answer (Book A, Library) and a block answer (the shelf item).
fs.writeFileSync(`${GRAPH}/pages/Library.md`, "type:: book\n\n- {{query (property type book)}}\n- shelf item\n  type:: book\n");
// GH #619 items 1, 4, 5: two TODOs under ONE parent, and a query made of builder-shaped planning dates.
fs.writeFileSync(`${GRAPH}/pages/Shots.md`, [
  "- Parent A",
  "  - TODO one",
  "  - TODO two",
  "- {{query (task TODO)}}",
  "- {{query (and (task TODO) (or (between scheduled today +7d) (between deadline today +7d)))}}",
  "- {{query (and \"journalmark\" (between -2000y +2000y))}}",
  "",
].join("\n"));
// GH #619 item 3: "In a journal page" writes (between -2000y +2000y); it must match ONLY blocks on a journal page.
fs.writeFileSync(`${GRAPH}/journals/2025_03_04.md`, "- journalmark on a journal\n");
fs.writeFileSync(`${GRAPH}/pages/Plain.md`, "- journalmark on a plain page\n");
const LIBRARY_FILE = `${GRAPH}/pages/Library.md`;
const QUERIES_FILE = `${GRAPH}/pages/Queries.md`;
// Order matters: the journey finds each query block by its position.
const INITIAL = [
  "- {{query (task TODO)}}",
  "- {{query (page-property type book)}}",
  "- {{tine-query @block and nosuchfield('x')}}",
  "- {{query (and (task TODO) (priority C))}}",
  "",
].join("\n");
fs.writeFileSync(QUERIES_FILE, INITIAL);
// Kalem parity K4: an advanced pull returns the page entity, not its blocks.
fs.writeFileSync(`${GRAPH}/pages/Advanced Pages.md`, '- #+BEGIN_QUERY\n  {:query [:find (pull ?p [*]) :where (page-property ?p :type "book")]}\n  #+END_QUERY\n');

const env = {
  ...process.env,
  TINE_GRAPH: GRAPH,
  XDG_DATA_HOME: `${TMP}/xdg/data`,
  XDG_CONFIG_HOME: `${TMP}/xdg/config`,
  XDG_CACHE_HOME: `${TMP}/xdg/cache`,
  WEBKIT_DISABLE_DMABUF_RENDERER: "1",
  WEBKIT_DISABLE_COMPOSITING_MODE: "1",
  LIBGL_ALWAYS_SOFTWARE: "1",
  GDK_BACKEND: "x11",
};

async function withApp(index, fn) {
  if (process.env.E2E_D18_BETWEEN_ONLY === "1" && index < 8) return;
  if (process.env.E2E_KALEM_K4_ONLY === "1" && index >= 8) return;
  // Allow the bounded Kalem regression to run without the unrelated builder journeys.
  if (process.env.E2E_KALEM_K4_ONLY === "1" && index < 6) return;
  const driverPort = DRIVER_BASE + index * 2;
  const nativePort = NATIVE_BASE + index * 2;
  const log = fs.openSync(`${TMP}/tauri-driver-${index}.log`, "w");
  const td = spawn(TD, ["--port", String(driverPort), "--native-port", String(nativePort), "--native-driver", process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"], {
    env, stdio: ["ignore", log, log], detached: true,
  });
  await sleep(2500);
  let browser;
  try {
    browser = await remote({
      hostname: "127.0.0.1", port: driverPort, path: "/", logLevel: "error",
      connectionRetryCount: 1, connectionRetryTimeout: 60_000,
      capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true, "tauri:options": { application: APP } },
    });
    try {
      await browser.$(".ls-block, .page-title").waitForExist({ timeout: 20_000 });
      await fn(browser);
    } catch (error) {
      const state = await browser.execute(() => ({
        text: document.body.innerText,
        // The DOM of every query block: a group header without its row is diagnosed from this, not from the text.
        queryBlocks: [...document.querySelectorAll(".page-blocks .query-block")].map((b) => b.outerHTML.slice(0, 6000)),
        scroller: (() => {
          const pane = document.querySelector(".main-content");
          const r = pane?.getBoundingClientRect();
          return pane ? { top: Math.round(r.top), bottom: Math.round(r.bottom), scrollTop: pane.scrollTop, scrollHeight: pane.scrollHeight } : null;
        })(),
        // Each query block's group shells against the pane's visible edge: a dormant group sits below `bottom`.
        groups: [...document.querySelectorAll(".page-blocks .query-block .query-group")].map((g) => ({ top: Math.round(g.getBoundingClientRect().top), mounted: g.childElementCount > 0 })),
      })).catch(() => ({}));
      fs.writeFileSync(`${ARTIFACTS}/failure-state-${index}.json`, `${JSON.stringify(state, null, 2)}\n`);
      try { await browser.saveScreenshot(`${ARTIFACTS}/failure-${index}.png`); } catch {}
      throw error;
    }
    // Let the debounced save and session write settle before the orderly exit.
    await sleep(1_500);
  } finally {
    try { await browser?.deleteSession(); } catch {}
    try { process.kill(-td.pid, "SIGKILL"); } catch {}
    fs.closeSync(log);
  }
}

/** The text of the Nth query block on the routed page (document order). */
const queryText = (browser, index) => browser.execute((i) => {
  const block = document.querySelectorAll(".page-blocks .query-block")[i];
  return block ? (block.textContent ?? "").replace(/\s+/g, " ") : null;
}, index);

async function waitForQuery(browser, index, predicate, what) {
  // Query results hydrate when approached. Observing an offscreen group's
  // reserved-height shell does not prove whether its answer rendered.
  await browser.waitUntil(() => browser.execute((i) => {
    const block = document.querySelectorAll(".page-blocks .query-block")[i];
    if (!block) return false;
    block.scrollIntoView({ block: "center" });
    return true;
  }, index), { timeout: 10_000, interval: 100, timeoutMsg: `query block ${index} did not mount` });
  let last = null;
  await browser.waitUntil(async () => {
    // The block grows when its builder and answer land, which moves its result group back below the scroller's
    // visible edge. A group only hydrates while it intersects the scroll pane (rootMargin does not extend past a
    // scroll container's clip), so a single scroll before the answer lands can leave the row dormant: DOM dumps of
    // the failing step-6 runs showed the group 30-100 px under the pane with the row absent, and scrollIntoView
    // alone made it appear. Keep the block in view for as long as we are waiting, as a reader would.
    await browser.execute((i) => {
      document.querySelectorAll(".page-blocks .query-block")[i]?.scrollIntoView({ block: "center" });
    }, index);
    last = await queryText(browser, index);
    return last !== null && predicate(last);
  }, { timeout: 20_000, interval: 150, timeoutMsg: "timed out" }).catch(() => {
    throw new Error(`query block ${index}: ${what}; its text was ${JSON.stringify(last)}`);
  });
  return last;
}

const disk = () => fs.readFileSync(QUERIES_FILE, "utf8");

/** The calm query block keeps its controls in one ⋯ disclosure: open the Nth
 * query's menu the way a user does and choose a named action. */
async function queryAction(browser, index, label) {
  const marked = await browser.execute((i) => {
    document.querySelector('[data-e2e-query-menu]')?.removeAttribute("data-e2e-query-menu");
    const summary = document.querySelectorAll(".page-blocks .query-block")[i]?.querySelector(".qc-actions > summary");
    if (!summary) return false;
    summary.setAttribute("data-e2e-query-menu", "1");
    summary.scrollIntoView({ block: "center" });
    return true;
  }, index);
  if (!marked) throw new Error(`query block ${index} has no actions menu`);
  await browser.$('[data-e2e-query-menu="1"]').click();
  await browser.waitUntil(() => browser.execute((wanted) => {
    const id = document.querySelector('[data-e2e-query-menu="1"]')?.getAttribute("aria-controls");
    const button = [...(id ? document.getElementById(id)?.querySelectorAll("button") ?? [] : [])].find((b) => b.textContent === wanted);
    if (!button || button.disabled) return false;
    button.setAttribute("data-e2e-query-action", "1");
    return true;
  }, label), { timeout: 10_000, interval: 100, timeoutMsg: `query block ${index} offered no ${label} action` });
  await browser.$('[data-e2e-query-action="1"]').click();
}

let createdLine = null;

await withApp(0, async (browser) => {
  await openPageByName(browser, "Queries");

  // 1. A block query rests as content (calm query design, roadmap R2): its
  // title/count and answers, with no sentence or builder until the user reaches
  // for the ⋯ menu; it answers with blocks.
  await waitForQuery(browser, 0, (t) => t.includes("alpha task") && t.includes("beta task"), "block answers never landed");
  const first = await queryText(browser, 0);
  if (first.includes("finished task")) throw new Error("a DONE block answered a (task TODO) query");
  const rest = await browser.execute(() => {
    const block = document.querySelectorAll(".page-blocks .query-block")[0];
    return { count: block?.querySelector(".query-count")?.textContent?.trim(), sentence: !!block?.querySelector(".qs-sentence"),
      sheet: !!block?.querySelector(".qs-sheet, .qc-panel"), menu: !!block?.querySelector(".qc-actions > summary") };
  });
  if (!/^[1-9][0-9]*$/.test(rest.count ?? "") || rest.sentence || rest.sheet || !rest.menu) {
    throw new Error(`the block query did not rest as content with its count and one actions menu: ${JSON.stringify(rest)}`);
  }

  // 2. A page-level filter answers with pages.
  await waitForQuery(browser, 1, (t) => t.includes("Book A"), "page answers never landed");
  const pages = await browser.execute(() => [...document.querySelectorAll(".page-blocks .query-block")[1]
    .querySelectorAll(".query-page-link")].map((link) => (link.textContent ?? "").trim()));
  if (!pages.includes("Book A") || pages.includes("Notes")) throw new Error(`page answers were ${JSON.stringify(pages)}`);

  // 3. A query the engine cannot read shows its diagnostics, never a bare "No results" (I-9).
  await waitForQuery(browser, 2, (t) => t.includes("didn't understand part of this query"), "the unreadable query showed no diagnostics");

  // 4. An empty answer explains itself.
  await waitForQuery(browser, 3, (t) => /why empty\?/.test(t), "the empty query offered no why-empty");
  await browser.execute(() => {
    const button = document.querySelectorAll(".page-blocks .query-block")[3]?.querySelector(".query-why-empty");
    if (button instanceof HTMLElement) button.click();
  });
  await browser.waitUntil(() => browser.execute(() => {
    const table = document.querySelectorAll(".page-blocks .query-block")[3]?.querySelector(".query-why-empty-table");
    return !!table && table.querySelectorAll("tbody tr").length >= 2;
  }), { timeout: 15_000, interval: 150, timeoutMsg: "why-empty never listed the query's conditions" });

  if (disk() !== INITIAL) throw new Error(`reading queries wrote the page:\n${disk()}`);

  // 5. Create a query: /query opens the sheet; the text pane saves it.
  // The sheet anchors near the viewport bottom, where the sticky first-run
  // Guide toast sits; dismiss sticky toasts as a user would before using it.
  await browser.execute(() => {
    for (const close of document.querySelectorAll(".toast-sticky .toast-close")) {
      if (close instanceof HTMLElement) close.click();
    }
  });
  await browser.waitUntil(() => browser.execute(() => !document.querySelector(".toast-sticky")), {
    timeout: 5_000, interval: 100, timeoutMsg: "sticky toasts did not dismiss",
  });
  await browser.execute(() => {
    const target = document.querySelector(".page-trailing-block-target");
    if (target instanceof HTMLElement) target.click();
  });
  const editor = await browser.$(editorSelector(".page-blocks"));
  await editor.waitForExist({ timeout: 10_000 });
  // The sheet anchors below this sentence. Leave room for its controls after
  // the preceding probes have scrolled through the query answers.
  await editor.scrollIntoView({ block: "start", inline: "nearest" });
  await editor.addValue("/query");
  await browser.waitUntil(() => browser.execute(() =>
    [...document.querySelectorAll(".autocomplete-item, .ac-item, [role='option']")]
      .some((item) => (item.textContent ?? "").trim().startsWith("Query"))), {
    timeout: 10_000, interval: 100, timeoutMsg: "the /query command was not offered",
  });
  await browser.keys(["Enter"]);
  // The calm query block edits inline: /query opens the new block's editor
  // panel on the empty condition list.
  await browser.$(".page-blocks .qc-panel .qs-sheet").waitForExist({ timeout: 15_000 });
  // GH #619 item 4: the query text is behind "Edit as text" (one ⋯ action in
  // the calm design), closed when the editor opens.
  if (await browser.execute(() => !!document.querySelector(".page-blocks .query-text-pane-input"))) {
    throw new Error("the query text was open by default; it should sit behind Edit as text");
  }
  // `/query` opens the sheet on the empty condition list. The field chooser is an explicit user action
  // (Martin 2026-10-03, GH #619 comment 2), so it must stay closed and no condition rows exist yet. Give a
  // late auto-open time to happen before asserting it did not.
  await browser.pause(600);
  const chooserOpen = () => browser.execute(() => document.querySelector(".qs-sheet .qs-add")?.getAttribute("aria-expanded") === "true");
  if (await chooserOpen()) throw new Error("/query opened the field chooser by itself");
  const rows = await browser.execute(() => document.querySelectorAll(".qs-sheet .qs-row").length);
  if (rows !== 0) throw new Error(`/query produced ${rows} condition rows; expected an empty list`);
  await queryAction(browser, 4, "Edit as text");
  const pane = await browser.$(".page-blocks .qc-panel .query-text-pane-input");
  await pane.waitForExist({ timeout: 15_000 });
  await pane.scrollIntoView({ block: "center", inline: "nearest" });
  await pane.waitForClickable({ timeout: 10_000 });
  await browser.execute(() => {
    const input = document.querySelector(".page-blocks .qc-panel .query-text-pane-input");
    if (input instanceof HTMLElement) input.focus();
  });
  // GH #619 item 7 in the calm design: the block's own results below the
  // editor are its live answer. A typed text draft writes nothing until it is
  // saved. Whether the results should also follow an UNSAVED text draft is an
  // open product question (RECEIPT-queries-journeys.md, Q2); this journey
  // asserts only the settled part until it is answered.
  await pane.setValue("@block and content like '%beta%'");
  await pane.setValue("@block and content like '%alpha%'");
  if (disk().includes("alpha") || disk().includes("beta")) throw new Error(`a query text draft wrote the page before Save:\n${disk()}`);
  const save = await browser.$(".page-blocks .qc-panel .query-text-pane-save");
  await browser.waitUntil(async () => save.isEnabled(), { timeout: 15_000, interval: 150, timeoutMsg: "Save query text never enabled" });
  await save.click();
  await browser.waitUntil(() => /\{\{(tine-)?query [^\n]*alpha[^\n]*\}\}/i.test(disk()), {
    timeout: 15_000, interval: 150, timeoutMsg: "the saved query never reached the file",
  });
  try { await browser.saveScreenshot(`${ARTIFACTS}/item7-saved-results.png`); } catch {}
  // Done is the inline editor's close control.
  await browser.execute(() => document.querySelectorAll(".page-blocks .query-block")[4]?.querySelector(".qc-done")?.click());
  await browser.waitUntil(() => browser.execute(() => !document.querySelector(".page-blocks .qc-panel")), {
    timeout: 10_000, interval: 100, timeoutMsg: "Done did not close the query editor",
  });
  const created = await waitForQuery(browser, 4, (t) => t.includes("alpha task"), "the created query never answered");
  if (created.includes("beta task")) throw new Error(`the created query did not filter: ${created}`);
  const lines = disk().split("\n");
  createdLine = lines.find((line) => /alpha/.test(line) && /\{\{(tine-)?query /i.test(line)) ?? null;
  if (lines.slice(0, 4).join("\n") !== INITIAL.split("\n").slice(0, 4).join("\n")) {
    throw new Error(`creating a query changed the other query blocks:\n${disk()}`);
  }
});

// 6. After a restart the created query reopens as the same query.
await withApp(1, async (browser) => {
  await openPageByName(browser, "Queries");
  const created = await waitForQuery(browser, 4, (t) => t.includes("alpha task"), "the created query did not answer after a restart");
  if (created.includes("beta task")) throw new Error(`the created query lost its filter after a restart: ${created}`);
  if (!disk().includes(createdLine)) throw new Error(`the created query's bytes changed across a restart:\n${disk()}`);
});

// 7. GH #619 item 9: the sheet's selector offers "pages and blocks"; choosing it shows a Pages section
// above a Blocks section for the one query, stores the choice on the block, and survives a restart.
const bothSections = (browser) => browser.execute(() => {
  const block = document.querySelector(".page-blocks .query-block");
  if (!block) return null;
  const sections = [...block.querySelectorAll("[data-query-result-kind]")];
  return sections.map((section) => ({
    kind: section.getAttribute("data-query-result-kind"),
    text: (section.textContent ?? "").replace(/\s+/g, " "),
  }));
});
await withApp(2, async (browser) => {
  await openPageByName(browser, "Library");
  await waitForQuery(browser, 0, (t) => t.includes("shelf item"), "the block answer never landed");
  if ((await bothSections(browser))?.length) throw new Error("an ordinary query showed result sections");
  await browser.execute(() => {
    for (const close of document.querySelectorAll(".toast-sticky .toast-close")) {
      if (close instanceof HTMLElement) close.click();
    }
  });
  await queryAction(browser, 0, "Edit");
  const anchor = await browser.$(".page-blocks .qc-panel .qs-sheet .qs-anchor-button");
  await anchor.waitForExist({ timeout: 15_000 });
  await anchor.click();
  const picked = await browser.execute(() => {
    const option = [...document.querySelectorAll(".qs-option")].find((o) => (o.textContent ?? "").trim().startsWith("pages and blocks"));
    if (!(option instanceof HTMLElement)) return false;
    option.click();
    return true;
  });
  if (!picked) throw new Error("the anchor menu did not offer Pages and blocks");
  let sections = null;
  await browser.waitUntil(async () => {
    sections = await bothSections(browser);
    return !!sections && sections.length === 2 && sections[0].text.includes("Book A") && sections[1].text.includes("shelf item");
  }, { timeout: 20_000, interval: 150 }).catch(() => {
    throw new Error(`Pages and blocks never showed both families: ${JSON.stringify(sections)}`);
  });
  if (sections[0].kind !== "page" || sections[1].kind !== "block") throw new Error(`Pages must sit above Blocks: ${JSON.stringify(sections)}`);
  try { await browser.saveScreenshot(`${ARTIFACTS}/item9-pages-and-blocks.png`); } catch {}
  await browser.waitUntil(() => /tine\.result-kinds:: pages-and-blocks/.test(fs.readFileSync(LIBRARY_FILE, "utf8")), {
    timeout: 15_000, interval: 150, timeoutMsg: "the choice never reached the file",
  });
  // Done is the inline editor's close control (the stored choice may already
  // have remounted the block with its editor closed).
  await browser.execute(() => document.querySelector(".page-blocks .query-block .qc-done")?.click());
  await browser.waitUntil(() => browser.execute(() => !document.querySelector(".page-blocks .qc-panel")), {
    timeout: 10_000, interval: 100, timeoutMsg: "Done did not close the query editor",
  });
  // The closed-sheet view is recorded as text: a WebKit screenshot of it times out under this driver.
  fs.writeFileSync(`${ARTIFACTS}/item9-sections.json`, `${JSON.stringify(await bothSections(browser), null, 2)}\n`);
});
await withApp(3, async (browser) => {
  await openPageByName(browser, "Library");
  let sections = null;
  await browser.waitUntil(async () => {
    sections = await bothSections(browser);
    return !!sections && sections.length === 2 && sections[0].text.includes("Book A");
  }, { timeout: 20_000, interval: 150 }).catch(() => {
    throw new Error(`the Pages and blocks choice did not survive a restart: ${JSON.stringify(sections)}`);
  });
});

// 8. GH #619 items 1, 4 and 5 against the real engine and renderer.
await withApp(4, async (browser) => {
  await openPageByName(browser, "Shots");
  // Item 1: two matches under one parent show that parent's breadcrumb once, not once per match.
  await waitForQuery(browser, 0, (t) => t.includes("one") && t.includes("two"), "the grouped answer never landed");
  const crumbs = await browser.execute(() => [...document.querySelectorAll(".page-blocks .query-block")[0]
    .querySelectorAll(".ref-breadcrumb")].map((c) => (c.textContent ?? "").replace(/\s+/g, " ").trim()).filter((t) => t.includes("Parent A")));
  if (crumbs.length !== 1) throw new Error(`Parent A's breadcrumb should show once for its two matches; saw ${JSON.stringify(crumbs)}`);
  try { await browser.saveScreenshot(`${ARTIFACTS}/item1-group-by-parent.png`); } catch {}
  // Item 3: the wide journal range keeps journal blocks and drops the same text on an ordinary page.
  await waitForQuery(browser, 2, (t) => t.includes("journalmark"), "the journal-range answer never landed");
  const journalText = await browser.execute(() => document.querySelectorAll(".page-blocks .query-block")[2]?.textContent ?? "");
  if (!/journalmark on a journal/.test(journalText) || /plain page/.test(journalText)) {
    throw new Error(`the journal range should answer journal blocks only; saw ${journalText}`);
  }
  // Items 4 and 5: the sheet on a builder-shaped planning query has no "advanced" chip and keeps the text closed.
  await browser.execute(() => {
    for (const close of document.querySelectorAll(".toast-sticky .toast-close")) {
      if (close instanceof HTMLElement) close.click();
    }
  });
  await waitForQuery(browser, 1, (t) => t.length > 0, "the planning query never mounted");
  await queryAction(browser, 1, "Edit");
  await browser.$(".page-blocks .qc-panel .qs-sheet").waitForExist({ timeout: 15_000 });
  const sheet = await browser.execute(() => ({
    text: (document.querySelector(".page-blocks .qc-panel .qs-sheet")?.textContent ?? "").replace(/\s+/g, " "),
    textOpen: !!document.querySelector(".page-blocks .qc-panel .query-text-pane-input"),
  }));
  if (/advanced/i.test(sheet.text)) throw new Error(`a builder-made planning condition read as advanced: ${sheet.text}`);
  // Item 4 in the calm design: Edit opens the condition rows with the query
  // text closed; the text is the separate "Edit as text" action, not a
  // remembered toggle (the approved calm mockup made it a panel tab).
  if (sheet.textOpen) throw new Error("Edit opened the query text instead of the condition rows");
  await queryAction(browser, 1, "Edit as text");
  await browser.$(".page-blocks .qc-panel .query-text-pane-input").waitForExist({ timeout: 10_000 });
  await browser.execute(() => document.querySelectorAll(".page-blocks .query-block")[1]?.querySelector(".qc-done")?.click());
  await browser.waitUntil(() => browser.execute(() => !document.querySelector(".page-blocks .qc-panel")), {
    timeout: 10_000, interval: 100, timeoutMsg: "Done did not close the query editor",
  });
  if (!/scheduled/i.test(sheet.text)) throw new Error(`the scheduled condition did not show in plain words: ${sheet.text}`);
  try { await browser.saveScreenshot(`${ARTIFACTS}/item45-plain-chips-text-closed.png`); } catch {}
});

// 9. GH #619 item 8 / follow-up B: a page result row lets the user EDIT the page's properties from the row.
// Since UI-OG-QBV-QUERY-DISPLAY (Martin, 2026-10-04) Search/List page rows show the title only and keep the
// properties one click away behind the pencil. The row only carries the answer, so the pencil loads the page and
// opens the existing properties panel; the write is the ordinary guarded page-property write. The file and the
// row's properties agree.
const BOOK_FILE = `${GRAPH}/pages/Book A.md`;
const openRowProperties = (browser) => browser.execute(() => {
  const block = document.querySelectorAll(".page-blocks .query-block")[1];
  const li = [...block.querySelectorAll(".query-results-list > li")].find((item) => (item.textContent ?? "").includes("Book A"));
  const pencil = li?.querySelector(".query-page-props-edit");
  if (!(pencil instanceof HTMLElement)) return false;
  pencil.scrollIntoView({ block: "center" });
  pencil.click();
  return true;
});
const panelOwner = (browser) => browser.execute(() => {
  const field = [...document.querySelectorAll(".page-props-panel .pp-field")].find((f) => f.querySelector(".pp-label")?.textContent?.trim() === "owner");
  const input = field?.querySelector(".pp-input");
  return input ? (input.value ?? input.textContent ?? "").trim() : null;
});
await withApp(5, async (browser) => {
  await openPageByName(browser, "Queries");
  await waitForQuery(browser, 1, (t) => t.includes("Book A"), "the Book A page row never showed");
  const edit = await openRowProperties(browser);
  if (!edit) throw new Error("the Book A result row offered no way to edit its properties");
  await browser.$(".page-props-panel").waitForExist({ timeout: 10_000 });
  const marked = await browser.execute(() => {
    const field = [...document.querySelectorAll(".page-props-panel .pp-field")].find((f) => f.querySelector(".pp-label")?.textContent?.trim() === "owner");
    const input = field?.querySelector(".pp-input");
    if (!(input instanceof HTMLElement)) return false;
    input.setAttribute("data-e2e-target", "1");
    return true;
  });
  if (!marked) throw new Error("the properties panel did not list the page's owner property");
  const input = await browser.$('.page-props-panel [data-e2e-target="1"]');
  await input.setValue("Grace");
  await browser.keys("Enter");
  await browser.$(".page-props-panel").waitForExist({ reverse: true, timeout: 10_000 });
  await browser.waitUntil(() => /owner:: Grace/.test(fs.readFileSync(BOOK_FILE, "utf8")), {
    timeout: 15_000, interval: 150, timeoutMsg: `the edited property never reached the file:\n${fs.readFileSync(BOOK_FILE, "utf8")}`,
  });
  const onDisk = fs.readFileSync(BOOK_FILE, "utf8");
  if (/Ada/.test(onDisk) || !/type:: book/.test(onDisk) || !/- A book page/.test(onDisk)) throw new Error(`the property edit damaged the page:\n${onDisk}`);
  // The row's properties (one click away) show the new value: the query answered again after the save and the
  // pencil reads the saved page, not a stale copy.
  await waitForQuery(browser, 1, (t) => t.includes("Book A"), "the Book A page row disappeared after the edit");
  await browser.waitUntil(async () => {
    if (!(await browser.execute(() => !!document.querySelector(".page-props-panel")))) await openRowProperties(browser);
    return (await panelOwner(browser)) === "Grace";
  }, { timeout: 15_000, interval: 300, timeoutMsg: "the row's properties did not show the edited value" });
  try { await browser.saveScreenshot(`${ARTIFACTS}/item8-edit-from-row.png`); } catch {}
});

// The same authored advanced query returns page links before and after restart.
for (const index of [6, 7]) {
  await withApp(index, async (browser) => {
    await openPageByName(browser, "Advanced Pages");
    await browser.waitUntil(() => browser.execute(() => {
      const links = [...document.querySelectorAll(".page-blocks .query-page-link")].map((link) => link.textContent.trim()).sort();
      return JSON.stringify(links) === JSON.stringify(["Book A", "Library"]);
    }), { timeout: 15_000, interval: 150, timeoutMsg: "advanced page-property pull did not return the two page links" });
    const blockRows = await browser.$$(".page-blocks .query-group");
    if (blockRows.length) throw new Error("advanced page-property pull rendered block rows");
    const state = await browser.execute(() => ({
      pages: [...document.querySelectorAll(".page-blocks .query-page-link")].map((link) => ({
        name: link.textContent.trim(), path: link.getAttribute("data-page-path"),
      })),
      count: document.querySelector(".page-blocks .query-count")?.textContent,
      blockGroups: document.querySelectorAll(".page-blocks .query-group").length,
    }));
    fs.writeFileSync(`${ARTIFACTS}/kalem-k4-pages-${index}.json`, JSON.stringify(state, null, 2));
  });
}
// D-18 has its own durable journey so unrelated query-sheet tests cannot
// prevent the window save/restart capability from being verified.
for (const index of [8, 9]) {
  await withApp(index, async (browser) => {
    await openPageByName(browser, "Window");
    const windowFile = `${GRAPH}/pages/Window.md`;
    const legacyWindow = "{{query (and (task TODO) (between scheduled today +7d))}}";
    if (index === 8) {
      const before = fs.readFileSync(windowFile, "utf8");
      await browser.waitUntil(() => browser.execute(() => document.querySelector(".page-blocks .query-og-hint")?.textContent.includes("Logseq ignores scheduled/deadline date windows")), { timeout: 15_000 });
      if (await browser.$(".page-blocks .query-group").isExisting()) throw new Error("refused query returned rows");
      if (fs.readFileSync(windowFile, "utf8") !== before) throw new Error("refusal silently rewrote the block");
      await browser.$('.page-blocks [data-rewrite="convert"]').click();
    }
    await browser.waitUntil(() => !fs.readFileSync(windowFile, "utf8").includes(legacyWindow) && fs.readFileSync(windowFile, "utf8").includes("{{tine-query "), { timeout: 15_000 });
    await browser.waitUntil(() => browser.execute(() => document.querySelector(".page-blocks .query-group")?.textContent.includes("scheduled window hit")), { timeout: 15_000 });
    fs.writeFileSync(`${ARTIFACTS}/d18-convert-${index}.md`, fs.readFileSync(windowFile));
    await openPageByName(browser, "Shots");
    // Before Convert the Logseq-window notice names both dates; afterwards the
    // calm block rests on its answer (no sentence), which includes the hit.
    await waitForQuery(browser, 1, (t) => index === 8 ? /scheduled/i.test(t) && /deadline/i.test(t) : t.includes("scheduled window hit"), "the planning window did not mount");
    const shotsFile = `${GRAPH}/pages/Shots.md`;
    const legacy = "{{query (and (task TODO) (or (between scheduled today +7d) (between deadline today +7d)))}}";
    if (index === 8) {
      if (!fs.readFileSync(shotsFile, "utf8").includes(legacy)) throw new Error("opening the legacy window silently rewrote it");
      await browser.$('.page-blocks [data-rewrite="convert"]').click();
    }
    await browser.waitUntil(() => {
      const authored = fs.readFileSync(shotsFile, "utf8");
      return authored.includes("{{tine-query ") && authored.includes("scheduled between") && authored.includes("deadline between") && !authored.includes(legacy);
    }, { timeout: 15_000, timeoutMsg: "the scheduled/deadline window did not persist as tine-query" });
    fs.writeFileSync(`${ARTIFACTS}/d18-window-${index}.md`, fs.readFileSync(shotsFile));
  });
}
console.log(process.env.E2E_D18_BETWEEN_ONLY === "1"
  ? "PASS D-18 scheduled/deadline window save and restart"
  : process.env.E2E_KALEM_K4_ONLY === "1"
  ? "PASS Kalem K4 page pulls before and after restart"
  : `PASS query sheet journey (${createdLine}; Kalem K4 page pulls)`);
if (process.env.E2E_D18_BETWEEN_ONLY !== "1") fs.rmSync(TMP, { recursive: true, force: true });
