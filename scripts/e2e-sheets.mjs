// E2E smoke for Sheets Phase 2a: drives the REAL Tine binary (real backend,
// real save path) under Xvfb via tauri-driver. Seeds a journal with a 2x2 grid,
// clicks into a cell, types, Esc-selects, and asserts the on-disk markdown changed
// exactly as expected (cell text kept; structure intact).
// Usage: DISPLAY=:99 node scripts/e2e-sheets.mjs
import { spawn } from "node:child_process";
import { remote } from "webdriverio";
import { setTimeout as sleep } from "node:timers/promises";
import fs from "node:fs";
import { BLOCK_EDITOR, editorSelector, editorState } from "./lib/e2e-block-editor.mjs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { accountHomeFixture, assertAppLease } from "./lib/e2e-account-home.mjs";
import { waitForFileText } from "./e2e-file-poll.mjs";
import { currentPageTitle } from "./lib/e2e-navigation.mjs";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const TMP_ROOT = path.resolve(process.env.E2E_TMP_ROOT || process.env.TMPDIR || "/tmp");
fs.mkdirSync(TMP_ROOT, { recursive: true });
const TMP = fs.mkdtempSync(path.join(TMP_ROOT, "tine-sheets-e2e-"));
const G = `${TMP}/graph`;
const APP = process.env.TINE_APP || `${repo}/target/release/tine`;
const TD =
  process.env.TAURI_DRIVER ||
  (process.env.CARGO_HOME ? `${process.env.CARGO_HOME}/bin/tauri-driver` : "tauri-driver");
const DRIVER_PORT = Number(process.env.E2E_DRIVER_PORT || 4444);
const NATIVE_PORT = Number(process.env.E2E_NATIVE_PORT || 4445);

// Today's journal file name, matching Logseq's YYYY_MM_DD.
const now = new Date();
const jname = `${now.getFullYear()}_${String(now.getMonth() + 1).padStart(2, "0")}_${String(now.getDate()).padStart(2, "0")}`;
const JFILE = `${G}/journals/${jname}.md`;
// Its title in the default format, "MMM do, yyyy".
const ordinal = day => day + (day % 100 >= 11 && day % 100 <= 13 ? "th" : ["th", "st", "nd", "rd"][day % 10] ?? "th");
const dayTitle = `${now.toLocaleString("en-US", { month: "short" })} ${ordinal(now.getDate())}, ${now.getFullYear()}`;

const GRID_MD = [
  "- grid host",
  "  tine.view:: grid",
  "\t-",
  "\t\t- alpha",
  "\t\t- beta",
  "\t-",
  "\t\t- gamma",
  "\t\t- delta",
  "- Drag focus editor",
  "- ## 4 · Task kanban",
  "  {{query (todo TODO DOING DONE)}}",
  "  tine.view:: board",
  "  tine.group-by:: state",
  "- TODO buy milk",
  "- task table",
  "  tine.view:: table",
  "  tine.fields:: state=state;topic=enum:infra,ui;shipped=checkbox;severity=number;occurrence=number;DET=number",
  '  tine.formula.rpn:: severity * occurrence * DET + if(label == "occurrence", formula.occurrence, 0)',
  "  tine.filter:: true || occurrence > 1",
  "  tine.group-by:: prop:occurrence",
  "  tine.col-aggregates:: prop:occurrence=sum;prop:severity=max",
  "\t- TODO row one",
  "\t  topic:: infra",
  "\t  shipped:: false",
  "\t  label:: other",
  "- reading list",
  "  tine.view:: board",
  "  tine.group-by:: tags",
  "\t- paper one #alpha",
  "\t- paper two #alpha #beta",
  "- ## Query filter proof",
  "  {{query (and (todo WAIT) \"score\")}}",
  "  tine.view:: table",
  "  tine.fields:: points=number;tier=text",
  "  tine.group-by:: prop:tier",
  "- WAIT Low score",
  "  points:: 1",
  "  tier:: low",
  "- WAIT High score",
  "  points:: 3",
  "  tier:: high",
  "",
].join("\n");

fs.mkdirSync(`${G}/pages`, { recursive: true });
fs.mkdirSync(`${G}/journals`, { recursive: true });
fs.mkdirSync(`${G}/logseq`, { recursive: true });
// One config write: the board drag needs the TODO/DOING workflow, and the one-time Guide announcement
// toast sits bottom-right and can cover the query panel's Done button.
fs.writeFileSync(`${G}/logseq/config.edn`, "{:preferred-workflow :todo :tine/guide-announced? true}\n");
fs.writeFileSync(JFILE, GRID_MD);

for (const d of ["home", "data", "config", "cache", "state"]) fs.mkdirSync(`${TMP}/xdg/${d}`, { recursive: true });
const fixture = accountHomeFixture(TMP, TMP);
const env = {
  ...fixture.env,
  HOME: `${TMP}/xdg/home`,
  TINE_GRAPH: G,
  XDG_DATA_HOME: `${TMP}/xdg/data`,
  XDG_CONFIG_HOME: `${TMP}/xdg/config`,
  XDG_CACHE_HOME: `${TMP}/xdg/cache`,
  XDG_STATE_HOME: `${TMP}/xdg/state`,
  WEBKIT_DISABLE_DMABUF_RENDERER: "1",
  LIBGL_ALWAYS_SOFTWARE: "1",
  WEBKIT_DISABLE_COMPOSITING_MODE: "1",
  GDK_BACKEND: "x11",
};

const tdLog = fs.openSync(`${TMP}/tauri-driver.log`, "w");
const td = spawn(
  TD,
  ["--port", String(DRIVER_PORT), "--native-port", String(NATIVE_PORT), "--native-driver", process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"],
  { env, stdio: ["ignore", tdLog, tdLog], detached: true }
);
await sleep(3000);

let failures = 0;
let checks = 0;
const check = (name, ok, extra = "") => {
  checks++;
  console.log(`${ok ? "PASS" : "FAIL"}: ${name}${ok ? "" : "  " + extra}`);
  if (!ok) {
    failures++;
    fs.appendFileSync(path.join(TMP, "failure.txt"), `Tested: 0053ba0bc + worktree diff\nJourney: e2e-sheets / ${name}\nExpected: ${name}\nObserved: ${extra || "semantic check returned false"}\nClassification: ambiguous until diagnosed\n\n`);
  }
};

let browser;
try {
  browser = await remote({
    hostname: "127.0.0.1",
    port: DRIVER_PORT,
    path: "/",
    capabilities: {
      browserName: "wry",
      "wdio:enforceWebDriverClassic": true,
      "tauri:options": { application: APP },
    },
    logLevel: "error",
    connectionRetryCount: 1,
    connectionRetryTimeout: 60000,
  });
  await ensureMainWindow(browser);
  await browser.$(".ls-block").waitForExist({ timeout: 20000 });
  await assertAppLease(fixture);

  // The journals feed shows today's journal — the grid should be rendered.
  const cell = await browser.$('.sheet-cell[data-row="0"][data-col="0"]');
  await cell.waitForExist({ timeout: 10000 });
  check("grid renders in real app", true);

  // Click edits; Esc keeps text and selects; Enter edits the selected cell.
  await cell.click();
  await sleep(400);
  let editing = (await editorState(browser))?.focused === true;
  check("clicking a cell enters Edit", editing);
  let selectedCells = await browser.$$(".sheet-cell-selected");
  check("click selected exactly one cell", selectedCells.length === 1);
  const firstColVisible = await browser.execute(() => {
    const el = document.querySelector('.sheet-grid .sheet-cell[data-row="0"][data-col="0"]');
    if (!el) return { ok: false, reason: "missing first-column grid cell" };
    const style = getComputedStyle(el);
    return {
      ok:
        el.classList.contains("sheet-cell-selected") &&
        el.classList.contains("sheet-sticky-left") &&
        el.getAttribute("data-sheet-grid-id") &&
        style.boxShadow.includes("inset"),
      boxShadow: style.boxShadow,
      zIndex: style.zIndex,
      className: el.className,
    };
  });
  check("first-column click selects with visible sticky ring", firstColVisible.ok, JSON.stringify(firstColVisible));

  await browser.keys(["Escape"]);
  await sleep(250);
  editing = (await editorState(browser))?.focused === true;
  selectedCells = await browser.$$(".sheet-cell-selected");
  check("Esc from cell edit returns to selection", !editing && selectedCells.length === 1);

  await browser.keys(["Enter"]);
  await sleep(300);
  editing = (await editorState(browser))?.focused === true;
  check("Enter edits selected cell", editing);

  // Type at the end, then Esc keeps it and selects the cell.
  await browser.keys(["End"]);
  await browser.keys(["-", "e", "d", "i", "t", "e", "d"]);
  await sleep(200);
  await browser.keys(["Escape"]);
  await sleep(300);
  const stillEditing = (await editorState(browser))?.focused === true;
  check("Esc keeps text and closes the editor", !stillEditing);
  const selRing = await browser.$$(".sheet-cell-selected");
  check("Esc returns to cell selection", selRing.length === 1);

  // Wait out the save debounce, then verify the disk state.
  const disk = await waitForFileText(JFILE, text => text.includes("alpha-edited"));
  check("edited text saved to disk", disk.includes("alpha-edited"), JSON.stringify(disk));
  // Esc changes no outline structure.
  const bulletCount = (disk.match(/^\s*-/gm) || []).length;
  check("no block was split/created (18 bullets)", bulletCount === 18, `got ${bulletCount}: ${JSON.stringify(disk)}`);
  check("grid config intact", disk.includes("tine.view:: grid"), JSON.stringify(disk));

  // Esc from selection → outline selection on the grid block (no doc change).
  await browser.keys(["Escape"]);
  await sleep(200);
  check("Esc exits toward outline selection (no crash)", true, "");
  const disk2 = fs.readFileSync(JFILE, "utf8");
  check("Esc changed nothing on disk", disk2 === disk);

  // --- Seam insert + undo (phase 2b write path, real backend) ---------------
  // Re-enter cell (0,0), step down onto the row seam between rows, type → a
  // NEW row materializes with the typed char; then undo removes it fully.
  const cell00 = await browser.$('.sheet-cell[data-row="0"][data-col="0"]');
  await cell00.click();
  await browser.keys(["Escape"]);
  await sleep(300);
  await browser.keys(["ArrowDown"]); // cell -> row seam (seam stepping ON)
  await sleep(200);
  const seamShown = await browser.$$(".sheet-seam-selected");
  check("ArrowDown lands on a seam", seamShown.length === 1);
  await browser.keys(["z"]); // type on seam → insert row + overtype edit
  await sleep(400);
  await browser.keys(["Escape"]); // keep the inserted text; select the cell
  const disk3 = await waitForFileText(JFILE, text => /-\s*z\s*$/m.test(text));
  const bullets3 = (disk3.match(/^\s*-/gm) || []).length;
  check("seam-typing inserted a row on disk (20 bullets: +row +cell)", bullets3 === 20, `got ${bullets3}: ${JSON.stringify(disk3)}`);
  check("inserted cell holds the typed char", /-\s*z\s*$/m.test(disk3), JSON.stringify(disk3));
  // The typed char rides the editor's own undo entry; the structural insert is
  // its own atomic unit — so TWO undos fully revert (text, then structure).
  await browser.keys(["Control", "z"]);
  await sleep(400);
  await browser.keys(["Control", "z"]);
  const disk4 = await waitForFileText(JFILE, text => text === disk2);
  check("two undos fully revert the seam insert (text, then structure)", disk4 === disk2, JSON.stringify(disk4));

  await browser.$('.sheet-grid > .sheet-cell[data-row="0"][data-col="1"]').click();
  await browser.keys(["Escape"]);
  const ladderStart = await browser.$('.sheet-grid > .sheet-cell-selected[data-row="0"][data-col="1"]').isExisting();
  await sleep(200);
  await browser.keys(["ArrowLeft"]);
  await sleep(150);
  const ladderSeam = await browser.execute(() => {
    const grid = document.querySelector(".sheet-grid");
    return !!grid && [...grid.children].some((el) => el.classList.contains("sheet-seam-selected"));
  });
  await browser.keys(["ArrowLeft"]);
  await sleep(150);
  const ladderCell = await browser.execute(() => {
    const selected = document.querySelector(".sheet-grid > .sheet-cell-selected");
    return selected?.getAttribute("data-row") === "0" && selected?.getAttribute("data-col") === "0";
  });
  await browser.keys(["ArrowLeft"]);
  await sleep(150);
  const ladderBoundary = await browser.execute(() => {
    const grid = document.querySelector(".sheet-grid");
    return !!grid && [...grid.children].some((el) => el.classList.contains("sheet-seam-selected"));
  });
  await browser.keys(["ArrowLeft"]);
  await sleep(150);
  const ladderBoundaryStays = await browser.execute(() => {
    const grid = document.querySelector(".sheet-grid");
    return !!grid && [...grid.children].some((el) => el.classList.contains("sheet-seam-selected"));
  });
  check("seam ladder starts from §1 grid cell", ladderStart);
  check("seam ladder cell-to-seam renders", ladderSeam);
  check("seam ladder seam-to-cell renders", ladderCell);
  check("seam ladder left boundary seam renders", ladderBoundary);
  check("seam ladder boundary stays visible", ladderBoundaryStays);

  // --- Fill down (phase 2c) --------------------------------------------------
  const cellA = await browser.$('.sheet-cell[data-row="0"][data-col="1"]');
  await cellA.click();
  await browser.keys(["Escape"]);
  await sleep(300);
  await browser.keys(["Shift", "ArrowDown"]); // range (0,1)-(1,1)... shift over seam? range extension skips seams
  await sleep(150);
  await browser.keys(["Control", "d"]); // fill down
  const disk5 = await waitForFileText(JFILE, text => (text.match(/- beta/g) || []).length === 2);
  const betaCount = (disk5.match(/- beta/g) || []).length;
  check("Ctrl+D filled beta into the row below", betaCount === 2, JSON.stringify(disk5));

  // --- Typed cells (phase 6b): checkbox toggle + enum popup write ------------
  // Seed has a schema'd table: columns title=0, state=1, topic(enum)=2, shipped(checkbox)=3.
  const tableNavStart = await browser.$('.sheet-table .sheet-cell[data-row="0"][data-col="0"]');
  if (await tableNavStart.isExisting()) {
    await tableNavStart.click();
    await sleep(200);
    await browser.keys(["ArrowRight"]);
    await sleep(200);
    const tableNav = await browser.execute(() => {
      const selected = document.querySelector('.sheet-table .sheet-cell-selected');
      return selected ? { row: selected.getAttribute("data-row"), col: selected.getAttribute("data-col") } : null;
    });
    check("Table ArrowRight uses the real global key path", tableNav?.row === "0" && tableNav?.col === "1", JSON.stringify(tableNav));
  } else {
    check("Table ArrowRight uses the real global key path", false, "no Table cell (0,0)");
  }

  const cbCell = await browser.$('.sheet-table .sheet-cell[data-row="0"][data-col="3"]');
  if (await cbCell.isExisting()) {
    await browser.execute(() => {
      const el = document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="3"] input.sheet-checkbox');
      el?.click();
    });
    await sleep(2400);
    const diskCb = fs.readFileSync(JFILE, "utf8");
    check("checkbox single-click wrote shipped:: true", diskCb.includes("shipped:: true"), JSON.stringify(diskCb));

    await browser.execute(() => {
      const el = document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="2"] .sheet-tag-chip');
      el?.click();
    });
    await sleep(400);
    const items = await browser.execute(() =>
      [...document.querySelectorAll(".ctx-item")].map((el) => (el.textContent ?? "").trim())
    );
    check("enum popup lists declared values + Clear",
      items.includes("infra") && items.includes("ui") && items.includes("Clear"), JSON.stringify(items));
    const clicked = await browser.execute(() => {
      const item = [...document.querySelectorAll(".ctx-item")].find((el) => (el.textContent ?? "").trim() === "ui");
      if (!item) return false;
      item.click();
      return true;
    });
    if (clicked) {
      await sleep(2400);
      const diskEnum = fs.readFileSync(JFILE, "utf8");
      check("enum pick wrote topic:: ui", diskEnum.includes("topic:: ui"), JSON.stringify(diskEnum));
    } else {
      check("enum popup item clickable", false, JSON.stringify(items));
    }
  } else {
    check("schema'd table rendered", false, "no table cell (0,2) found");
  }

  // GH #176: Tab from a native typed-cell input must commit before advancing
  // the sheet selection. Before the fix, blur saved `severity:: 2` but left
  // selection on severity, so typing 3 immediately overtyped it.
  const severityCell = await browser.$('.sheet-table .sheet-cell[data-row="0"][data-col="4"]');
  if (await severityCell.isExisting()) {
    await browser.execute(() => {
      const el = document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="4"]');
      el?.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, button: 0 }));
    });
    await sleep(250);
    await browser.keys(["2"]);
    await browser.keys(["Tab"]);
    await sleep(250);
    const afterSeverityTab = await browser.execute(() => {
      const selected = document.querySelector('.sheet-table .sheet-cell-selected');
      return selected ? { row: selected.getAttribute("data-row"), col: selected.getAttribute("data-col") } : null;
    });
    check("typed Table Tab commits then advances", afterSeverityTab?.row === "0" && afterSeverityTab?.col === "5", JSON.stringify(afterSeverityTab));

    await browser.keys(["3"]);
    await sleep(150);
    const occurrenceDraft = await browser.execute(() =>
      document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="5"] input.sheet-prop-input')?.value ?? null
    );
    check("typing after Tab targets the next cell", occurrenceDraft === "3", JSON.stringify(occurrenceDraft));
    await browser.keys(["Tab"]);
    await sleep(250);
    const afterOccurrenceTab = await browser.execute(() => {
      const selected = document.querySelector('.sheet-table .sheet-cell-selected');
      return selected ? { row: selected.getAttribute("data-row"), col: selected.getAttribute("data-col") } : null;
    });
    check("repeated typed Table Tab keeps advancing", afterOccurrenceTab?.row === "0" && afterOccurrenceTab?.col === "6", JSON.stringify(afterOccurrenceTab));

    await browser.keys(["4"]);
    await sleep(150);
    const detectionDraft = await browser.execute(() =>
      document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="6"] input.sheet-prop-input')?.value ?? null
    );
    check("typing after repeated Tab targets the third cell", detectionDraft === "4", JSON.stringify(detectionDraft));
    await browser.keys(["Enter"]);
    await sleep(500);

    const formulaValue = await browser.execute(() =>
      document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="7"]')?.textContent?.replace("⋮", "").trim() ?? null
    );
    check("formula observes all Tab-committed values", formulaValue === "24", JSON.stringify(formulaValue));
    await sleep(2500);
    const diskTyped = fs.readFileSync(JFILE, "utf8");
    check("typed Table values survive the next edit and save",
      diskTyped.includes("severity:: 2") && diskTyped.includes("occurrence:: 3") && diskTyped.includes("DET:: 4"), JSON.stringify(diskTyped));
  } else {
    check("typed Table Tab commits then advances", false, "no Table cell (0,4)");
  }

  // GH #754: type into a property and literally double-click its neighbor.
  // Assert the first value reaches the graph file while the second editor is open.
  const amountCell = await browser.$('.sheet-table .sheet-cell[data-row="0"][data-sheet-column-id="prop:severity"]');
  const adjacentCell = await browser.$('.sheet-table .sheet-cell[data-row="0"][data-sheet-column-id="prop:occurrence"]');
  // The persistent temp-storage toast (red toasts stay until dismissed) sits bottom-right and, once the
  // page above got shorter (UI-LP-FIX folded the Grouped-by summary), covered the neighbouring cell.
  await browser.execute(() => document.querySelectorAll(".toast-stack .toast-close").forEach((b) => b.click()));
  await amountCell.scrollIntoView({ block: "center", inline: "nearest" });
  await amountCell.doubleClick();
  const amountInput = await amountCell.$("input.sheet-prop-input");
  await amountInput.waitForExist({ timeout: 5000 });
  await browser.keys(["Control", "a"]);
  await browser.keys(["7.5"]);
  await adjacentCell.doubleClick();
  await adjacentCell.$("input.sheet-prop-input").waitForExist({ timeout: 5000 });
  await browser.waitUntil(() => fs.readFileSync(JFILE, "utf8").includes("severity:: 7.5"),
    { timeout: 10_000, timeoutMsg: "GH #754: first cell draft did not reach the file after double-clicking its neighbor" });
  check("double-clicking another cell saves the first draft to disk",
    fs.readFileSync(JFILE, "utf8").includes("severity:: 7.5"));
  await browser.saveScreenshot(`${TMP}/gh754-cell-handoff.png`);
  await browser.keys(["Escape"]);
  // Restore the formula fixture for the rename/undo/reload journey below.
  await amountCell.doubleClick();
  await amountCell.$("input.sheet-prop-input").waitForExist({ timeout: 5000 });
  await browser.keys(["Control", "a"]);
  await browser.keys(["2"]);
  await browser.keys(["Enter"]);
  await browser.waitUntil(() => fs.readFileSync(JFILE, "utf8").includes("severity:: 2"), { timeout: 10_000 });

  // GH #175: a declared, children-backed property field is a local schema
  // identity. Rename it through the literal header menu and prove that every
  // local dependency (schema, row keys, formula field refs, filter field AST,
  // group-by and aggregates) moves together as one persisted Undo unit. String
  // literals and non-field formula member names deliberately stay byte-stable.
  const renameMenuOpened = await browser.execute(() => {
    const header = [...document.querySelectorAll(".sheet-table .sheet-field-header")]
      .find((el) => (el.textContent ?? "").trim() === "occurrence");
    if (!header) return false;
    header.dispatchEvent(new MouseEvent("contextmenu", {
      bubbles: true, cancelable: true, clientX: 420, clientY: 260,
    }));
    return true;
  });
  await sleep(250);
  const renameMenuClicked = renameMenuOpened && await browser.execute(() => {
    const item = [...document.querySelectorAll(".ctx-item")]
      .find((el) => (el.textContent ?? "").trim() === "Rename field…");
    if (!item) return false;
    item.click();
    return true;
  });
  await sleep(250);
  const renameInputFilled = renameMenuClicked && await browser.execute(() => {
    const input = document.querySelector(".sheet-header-rename-input");
    if (!(input instanceof HTMLInputElement)) return false;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, "OCC");
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.focus();
    return true;
  });
  check("declared Table field opens the inline rename editor", !!renameInputFilled);
  if (renameInputFilled) {
    await browser.keys(["Enter"]);
    await sleep(2600);
    const renamedView = await browser.execute(() => {
      const headers = [...document.querySelectorAll(".sheet-table .sheet-field-header")]
        .map((el) => (el.textContent ?? "").trim());
      const formula = document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="7"]')
        ?.textContent?.replace("⋮", "").trim() ?? null;
      return { headers, formula };
    });
    const renamedDisk = fs.readFileSync(JFILE, "utf8");
    check("rename produces exactly one OCC header and keeps the formula live",
      renamedView.headers.filter((h) => h === "OCC").length === 1 &&
      !renamedView.headers.includes("occurrence") && renamedView.formula === "24",
      JSON.stringify(renamedView));
    const renamedDependencies =
      renamedDisk.includes("tine.fields:: state=state;topic=enum:infra,ui;shipped=checkbox;severity=number;OCC=number;DET=number") &&
      renamedDisk.includes('tine.formula.rpn:: severity * OCC * DET + if(label == "occurrence", formula.occurrence, 0)') &&
      renamedDisk.includes("tine.filter:: true || OCC > 1") &&
      renamedDisk.includes("tine.group-by:: prop:OCC") &&
      renamedDisk.includes("tine.col-aggregates:: prop:OCC=sum;prop:severity=max") &&
      renamedDisk.includes("OCC:: 3") && !renamedDisk.includes("occurrence::") &&
      !renamedDisk.includes("occurrence=number") &&
      !renamedDisk.includes("severity * occurrence * DET") &&
      !renamedDisk.includes("true || occurrence > 1") &&
      !renamedDisk.includes("prop:occurrence");
    check("rename persists every dependency with no old field identity", renamedDependencies,
      JSON.stringify(renamedDisk));
    check("rename preserves string literals and non-field formula member names",
      renamedDisk.includes('if(label == "occurrence", formula.occurrence, 0)'), JSON.stringify(renamedDisk));

    await browser.keys(["Control", "z"]);
    await sleep(2400);
    const undoneDisk = fs.readFileSync(JFILE, "utf8");
    check("one Undo restores every field dependency together",
      undoneDisk.includes("occurrence=number") && undoneDisk.includes("occurrence:: 3") &&
      undoneDisk.includes('severity * occurrence * DET + if(label == "occurrence", formula.occurrence, 0)') &&
      undoneDisk.includes("tine.filter:: true || occurrence > 1") &&
      undoneDisk.includes("tine.group-by:: prop:occurrence") &&
      undoneDisk.includes("tine.col-aggregates:: prop:occurrence=sum;prop:severity=max") &&
      !undoneDisk.includes("OCC=number") && !undoneDisk.includes("OCC:: 3") &&
      !undoneDisk.includes("severity * OCC * DET") && !undoneDisk.includes("true || OCC > 1") &&
      !undoneDisk.includes("prop:OCC"),
      JSON.stringify(undoneDisk));

    await browser.keys(["Control", "Shift", "z"]);
    await sleep(2400);
    const redoneDisk = fs.readFileSync(JFILE, "utf8");
    check("one Redo reapplies every field dependency",
      redoneDisk.includes("OCC=number") && redoneDisk.includes("OCC:: 3") &&
      redoneDisk.includes('severity * OCC * DET + if(label == "occurrence", formula.occurrence, 0)') &&
      redoneDisk.includes("tine.filter:: true || OCC > 1") &&
      redoneDisk.includes("tine.group-by:: prop:OCC") &&
      redoneDisk.includes("tine.col-aggregates:: prop:OCC=sum;prop:severity=max") &&
      !redoneDisk.includes("occurrence=number") && !redoneDisk.includes("occurrence:: 3") &&
      !redoneDisk.includes("severity * occurrence * DET") && !redoneDisk.includes("true || occurrence > 1") &&
      !redoneDisk.includes("prop:occurrence"),
      JSON.stringify(redoneDisk));

    const beforeReload = await browser.execute(() => performance.timeOrigin);
    await browser.refresh();
    // WebKit can briefly answer with the old document, then the new table's
    // empty shell. Observe the new document and hydrated values together.
    let reloaded;
    await browser.waitUntil(async () => {
      reloaded = await browser.execute(() => {
        const headers = [...document.querySelectorAll(".sheet-table .sheet-field-header")]
          .map((el) => (el.textContent ?? "").trim());
        const formula = document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="7"]')
          ?.textContent?.replace("⋮", "").trim() ?? null;
        return { headers, formula, timeOrigin: performance.timeOrigin };
      });
      return reloaded.timeOrigin !== beforeReload && reloaded.headers.includes("OCC") && reloaded.formula === "24";
    }, { timeout: 15_000, timeoutMsg: "renamed table did not hydrate after reload" });
    const reloadedDisk = fs.readFileSync(JFILE, "utf8");
    check("renamed field and every dependency survive a real app reload",
      reloaded.headers.filter((h) => h === "OCC").length === 1 && reloaded.formula === "24" &&
      reloadedDisk.includes("OCC=number") && reloadedDisk.includes("OCC:: 3") &&
      reloadedDisk.includes('severity * OCC * DET + if(label == "occurrence", formula.occurrence, 0)') &&
      reloadedDisk.includes("tine.filter:: true || OCC > 1") &&
      reloadedDisk.includes("tine.group-by:: prop:OCC") &&
      reloadedDisk.includes("tine.col-aggregates:: prop:OCC=sum;prop:severity=max") &&
      !reloadedDisk.includes("occurrence=number") && !reloadedDisk.includes("occurrence:: 3") &&
      !reloadedDisk.includes("severity * occurrence * DET") && !reloadedDisk.includes("true || occurrence > 1") &&
      !reloadedDisk.includes("prop:occurrence"),
      JSON.stringify({ reloaded, reloadedDisk }));
  }

  // --- Formula editor (phase 7c): add a formula, value computed not stored ---
  const tableEl = await browser.$(".sheet-table");
  if (await tableEl.isExisting()) {
    await browser.execute(() => {
      const el = document.querySelector(".sheet-table");
      el?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 400, clientY: 300 }));
    });
    await sleep(400);
    const addClicked = await browser.execute(() => {
      const item = [...document.querySelectorAll(".ctx-item")].find((el) => /Add formula/.test(el.textContent ?? ""));
      if (!item) return false;
      item.click();
      return true;
    });
    check("Add formula… menu entry opens", addClicked);
    await sleep(400);
    const filled = await browser.execute(() => {
      const name = document.querySelector("[class*=formula-editor] input[type=text], [class*=formula-editor] input");
      const expr = document.querySelector("[class*=formula-editor] textarea");
      if (!name || !expr) return false;
      const set = (el, v) => {
        const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        Object.getOwnPropertyDescriptor(proto, "value").set.call(el, v);
        el.dispatchEvent(new Event("input", { bubbles: true }));
      };
      set(name, "extra");
      set(expr, "1 + 1");
      return true;
    });
    check("formula editor fields filled", filled);
    await sleep(300);
    const saved = await browser.execute(() => {
      const btn = [...document.querySelectorAll("[class*=formula-editor] button, button")].find(
        (b) => /save/i.test(b.textContent ?? "") && !b.disabled
      );
      if (!btn) return false;
      btn.click();
      return true;
    });
    check("formula editor save enabled + clicked", saved);
    await sleep(2400);
    const disk8 = fs.readFileSync(JFILE, "utf8");
    check("formula property written to disk", disk8.includes("tine.formula.extra:: 1 + 1"), JSON.stringify(disk8));
    check("computed value NOT stored on disk", !/extra:: 2/.test(disk8), JSON.stringify(disk8));
    const cellShows = await browser.execute(() => {
      const table = document.querySelector(".sheet-table");
      const headers = [...(table?.querySelectorAll(".sheet-field-header") ?? [])].map((h) => h.textContent?.trim() ?? "");
      const cells = [...(table?.querySelectorAll(".sheet-field-cell") ?? [])].map((c) => c.textContent?.replace("⋮", "").trim());
      return { hasHeader: headers.some((h) => h.includes("extra")), hasValue: cells.includes("2") };
    });
    check("computed column renders with value 2", cellShows.hasHeader && cellShows.hasValue, JSON.stringify(cellShows));
  } else {
    check("table for formula editor", false, "no .sheet-table");
  }

  // --- Board card-move (phase 3): flip a task marker via Ctrl+ArrowRight ----
  // The seeded journal also carries a board query + one TODO task (see seed).
  const card = await browser.$(".sheet-board-card");
  if (await card.isExisting()) {
    // The first click leaves the journals feed for the day's own page, and a selection ends with the view it was
    // made in. On that page the board and the card's block are together, so a click there only selects.
    await card.click();
    await browser.waitUntil(async () => (await currentPageTitle(browser)) === dayTitle,
      { timeout: 15000, interval: 100, timeoutMsg: `a board card's first click never opened ${dayTitle}` });
    await sleep(300);
    const opened = await browser.execute(selector => ({
      selected: document.querySelectorAll(".sheet-cell-selected").length,
      editing: document.activeElement?.matches(selector) === true,
    }), BLOCK_EDITOR);
    check("a board card's first click opens its day without editing or leaving a selection", opened.selected === 0 && !opened.editing, JSON.stringify(opened));
    await browser.$(".sheet-board-card").click();
    await sleep(300);
    const cardClick = await browser.execute(selector => ({
      selected: document.querySelectorAll(".sheet-board-card.sheet-cell-selected").length,
      editing: document.activeElement?.matches(selector) === true,
    }), BLOCK_EDITOR);
    check("clicking a board card selects without editing", cardClick.selected === 1 && !cardClick.editing, JSON.stringify(cardClick));

    // GH #756: a genuine block-editor focus transfer happens after the card's
    // pointerdown has armed its drag. That element blur must not cancel it.
    const editorBlockId = await browser.execute(() => {
      const content = [...document.querySelectorAll(".block-content")].find((el) => el.textContent?.trim() === "Drag focus editor");
      return content?.closest(".ls-block")?.getAttribute("data-block-id");
    });
    if (!editorBlockId) throw new Error("GH #756: missing focus editor fixture");
    await browser.$(`.ls-block[data-block-id="${editorBlockId}"] .block-content`).click();
    await browser.$(editorSelector()).waitForDisplayed({ timeout: 5000 });
    check("GH #756: block editor has focus before card drag", (await editorState(browser))?.focused === true);
    const dragPoints = await browser.execute(() => {
      const source = [...document.querySelectorAll(".sheet-board-card")].find((el) => el.textContent?.includes("buy milk"));
      const board = source?.closest(".sheet-board");
      board?.scrollIntoView({ block: "center" });
      const target = [...(board?.querySelectorAll(".sheet-board-column") ?? [])].find((el) => el.querySelector(".sheet-board-header")?.textContent?.startsWith("DOING"));
      if (!source || !target) return { missing: true, boards: [...document.querySelectorAll(".sheet-board")].map((b) => ({
        columns: [...b.querySelectorAll(".sheet-board-header")].map((h) => h.textContent?.trim()),
        cards: [...b.querySelectorAll(".sheet-board-card")].map((c) => c.textContent?.trim().slice(0, 40)) })) };
      const a = source.getBoundingClientRect(), b = target.getBoundingClientRect();
      return { x: Math.round(a.left + a.width / 2), y: Math.round(a.top + a.height / 2), toX: Math.round(b.left + b.width / 2), toY: Math.round(b.top + Math.min(b.height / 2, 65)) };
    });
    if (!dragPoints || dragPoints.missing) throw new Error(`GH #756: missing card/drop column ${JSON.stringify(dragPoints)}`);
    await browser.performActions([{ type: "pointer", id: "board-card", parameters: { pointerType: "mouse" }, actions: [
      { type: "pointerMove", duration: 0, origin: "viewport", x: dragPoints.x, y: dragPoints.y },
      { type: "pointerDown", button: 0 },
      { type: "pointerMove", duration: 400, origin: "viewport", x: dragPoints.toX, y: dragPoints.toY },
      { type: "pointerUp", button: 0 },
    ] }]);
    await browser.releaseActions();
    await browser.waitUntil(() => fs.readFileSync(JFILE, "utf8").includes("DOING buy milk"), { timeout: 10000, timeoutMsg: "GH #756: card did not save DOING after dragging from editor focus" });
    check("GH #756: dragging from block-editor focus writes the card marker", fs.readFileSync(JFILE, "utf8").includes("DOING buy milk"));
    check("GH #756: the outside editor closed and drag cleanup restored selection", await browser.execute(selector => !document.querySelector(`${selector}, .sheet-board-drag-ghost`) && !document.documentElement.classList.contains("drag-selection-suppressed"), BLOCK_EDITOR));
    await browser.$('//article[contains(@class,"sheet-board-card")][contains(.,"buy milk")]').click();

    await browser.execute(() => {
      const block = [...document.querySelectorAll(".ls-block")].find((el) =>
        (el.querySelector(".heading-text")?.textContent ?? "").includes("Task kanban")
      );
      block?.scrollIntoView({ block: "center", inline: "nearest" });
    });
    await sleep(300);
    await browser.saveScreenshot(path.join(TMP_ROOT, "sheets-e2e-query-board.png"));
    const queryBoardContainment = await browser.execute(() => {
      const visible = (el) => {
        const r = el.getBoundingClientRect();
        const s = getComputedStyle(el);
        return r.width > 0 && r.height > 0 && s.display !== "none" && s.visibility !== "hidden";
      };
      const rectObj = (r) => ({ left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height });
      const block = [...document.querySelectorAll(".ls-block")].find((el) =>
        (el.querySelector(".heading-text")?.textContent ?? "").includes("Task kanban")
      );
      if (!block) return { found: false, reason: "missing Task kanban block" };
      const boards = [...block.querySelectorAll(".sheet-board")].filter(visible);
      const container = block.querySelector(".block-sheet-container");
      const heading = block.querySelector(".heading-text");
      if (!container || boards.length === 0) return { found: true, boards: boards.length, reason: "missing container or board" };
      // WebDriver scrolls the selected card into view before clicking it. Since
      // block-owned sheets overflow through their internal scroller (GH #473),
      // that expected scroll moves the board's raw rect left of its viewport.
      // Measure containment at the viewport's origin, as master does.
      const scroller = container.querySelector(":scope > .sheet-scroll");
      const priorScrollLeft = scroller?.scrollLeft ?? 0;
      if (scroller) scroller.scrollLeft = 0;
      const boardRect = boards[0].getBoundingClientRect();
      const containerRect = container.getBoundingClientRect();
      const headingRect = heading?.getBoundingClientRect() ?? null;
      const next = block.nextElementSibling;
      const nextRect = next?.getBoundingClientRect() ?? null;
      const contained =
        boardRect.left >= containerRect.left - 2 &&
        boardRect.right <= containerRect.right + 2 &&
        boardRect.top >= containerRect.top - 2 &&
        boardRect.bottom <= containerRect.bottom + 2;
      const noHeadingOverlap =
        !headingRect || containerRect.top >= headingRect.bottom - 2 || containerRect.bottom <= headingRect.top + 2;
      const noNextOverlap =
        !nextRect || containerRect.bottom <= nextRect.top + 2 || containerRect.top >= nextRect.bottom - 2;
      return {
        found: true,
        boards: boards.length,
        contained,
        noHeadingOverlap,
        noNextOverlap,
        priorScrollLeft,
        board: rectObj(boardRect),
        container: rectObj(containerRect),
        heading: headingRect ? rectObj(headingRect) : null,
        next: nextRect ? rectObj(nextRect) : null,
      };
    });
    check("one-block query board renders exactly one visible board", queryBoardContainment.found && queryBoardContainment.boards === 1, JSON.stringify(queryBoardContainment));
    check("one-block query board stays inside its SheetContainer", !!queryBoardContainment.contained, JSON.stringify(queryBoardContainment));
    check("one-block query board container has no vertical bleed", !!queryBoardContainment.noHeadingOverlap && !!queryBoardContainment.noNextOverlap, JSON.stringify(queryBoardContainment));

    // Column order comes from the marker workflow and the board re-groups after
    // every move, so step one column at a time toward DOING, re-reading the
    // card's position each step (a precomputed step count goes stale).
    const readPos = () => browser.execute(() => {
      const card = [...document.querySelectorAll(".sheet-board-card")].find((el) => el.textContent?.includes("buy milk"));
      const board = card?.closest(".sheet-board");
      const headers = [...(board?.querySelectorAll(".sheet-board-header") ?? [])].map((h) => h.textContent ?? "");
      const cardCol = card?.closest(".sheet-board-column");
      const cols = [...(board?.querySelectorAll(".sheet-board-column") ?? [])];
      // The duplicate-board regression guard: the QUERY block must render one
      // board (the seed's tags board is a separate block — exclude it by content).
      const boards = [...document.querySelectorAll(".sheet-board")].filter((b) =>
        [...b.querySelectorAll(".sheet-board-card")].some((c) => (c.textContent ?? "").includes("buy milk"))
      ).length;
      return { boards, from: cols.indexOf(cardCol), to: headers.findIndex((h) => h.startsWith("DONE")) };
    });
    for (let i = 0; i < 8; i++) {
      const pos = await readPos();
      if (i === 0) check("exactly one board renders for the query block", pos.boards === 1, `got ${pos.boards}`);
      if (pos.from === pos.to || pos.from < 0 || pos.to < 0) break;
      await browser.keys(["Control", pos.to > pos.from ? "ArrowRight" : "ArrowLeft"]);
      await sleep(350);
    }
    await sleep(2400);
    const disk6 = fs.readFileSync(JFILE, "utf8");
    check("card-move flipped TODO to DONE on disk", disk6.includes("DONE buy milk"), JSON.stringify(disk6));
    check("card-move touched only the marker (no reparent)", (disk6.match(/buy milk/g) || []).length === 1);
  } else {
    check("board card rendered", false, "no .sheet-card found — check board seed/selector");
  }

  // --- Tags board (phase 6c): multi-column membership + span-guided move -----
  // Seed: "reading list" children board grouped by tags; paper one #alpha,
  // paper two #alpha #beta.
  const paperTwoCount = await browser.execute(
    () => [...document.querySelectorAll(".sheet-board-card")].filter((c) => (c.textContent ?? "").includes("paper two")).length
  );
  check("2-tag card renders in both tag columns", paperTwoCount === 2, `got ${paperTwoCount}`);

  const paperOneClicked = await browser.execute(() => {
    const card = [...document.querySelectorAll(".sheet-board-card")].find((c) => (c.textContent ?? "").includes("paper one"));
    if (!card) return false;
    card.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    card.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if (paperOneClicked) {
    await sleep(300);
    // Move alpha → beta: re-read position each step within paper one's board.
    const readTagPos = () => browser.execute(() => {
      const card = [...document.querySelectorAll(".sheet-board-card")].find((c) => (c.textContent ?? "").includes("paper one"));
      const cols = [...document.querySelectorAll(".sheet-board-column")];
      const headers = [...document.querySelectorAll(".sheet-board-header")].map((h) => h.textContent ?? "");
      return {
        from: cols.indexOf(card?.closest(".sheet-board-column") ?? null),
        to: headers.findIndex((h) => h.startsWith("beta")),
      };
    });
    for (let i = 0; i < 6; i++) {
      const pos = await readTagPos();
      if (pos.from === pos.to || pos.from < 0 || pos.to < 0) break;
      await browser.keys(["Control", pos.to > pos.from ? "ArrowRight" : "ArrowLeft"]);
      await sleep(350);
    }
    await sleep(2400);
    const disk7 = fs.readFileSync(JFILE, "utf8");
    check("tag move rewrote exactly the tag token", /- paper one #beta\s*$/m.test(disk7), JSON.stringify(disk7));
    check("tag move left the 2-tag sibling untouched", disk7.includes("paper two #alpha #beta"), JSON.stringify(disk7));
  } else {
    check("tags board card rendered", false, "no paper one card found");
  }

  const markerClick = await browser.execute(selector => {
    const cell = document.querySelector('.sheet-table .sheet-cell[data-row="0"][data-col="1"]');
    const marker = cell?.querySelector(".block-marker");
    if (!cell || !marker) return { clicked: false };
    marker.click();
    return {
      clicked: true,
      selected: cell.classList.contains("sheet-cell-selected"),
      editing: document.activeElement?.matches(selector) === true,
    };
  }, BLOCK_EDITOR);
  await sleep(2400);
  const diskMarker = fs.readFileSync(JFILE, "utf8");
  check("marker pill single-click toggled the open pair", markerClick.clicked && diskMarker.includes("- DOING row one"), JSON.stringify({ markerClick, diskMarker }));
  check("marker pill click selected without editing", markerClick.selected && !markerClick.editing, JSON.stringify(markerClick));

  // --- N27: aggregate picker is an in-DOM menu (a native <select>'s WebKitGTK
  // popup is a separate GTK window that blurs + collapses it). Pin the footer
  // via the corner Σ, open the picker, pick Sum, verify value + disk write.
  const aggSetup = await browser.execute(() => {
    const grid = document.querySelector(".sheet-grid");
    const container = grid?.closest(".block-sheet-container");
    if (!container) return { ok: false, reason: "no grid container" };
    grid.scrollIntoView({ block: "center" });
    container.dispatchEvent(new Event("pointerenter", { bubbles: false }));
    return { ok: true };
  });
  await sleep(300);
  const aggToggle = await browser.$(".sheet-aggregate-corner-toggle");
  check("corner Σ toggle appears on hover", aggSetup.ok && (await aggToggle.isExisting()));
  if (await aggToggle.isExisting()) {
    await aggToggle.click();
    await sleep(300);
    const addBtn = await browser.$(".sheet-grid .sheet-footer-cell .sheet-aggregate-add");
    check("pinned footer shows Σ add buttons", await addBtn.isExisting());
    if (await addBtn.isExisting()) {
      await addBtn.click();
      await sleep(300);
      const menuState = await browser.execute(() => {
        const items = [...document.querySelectorAll(".ctx-item")].map((el) => el.textContent?.trim() ?? "");
        return { count: items.length, hasSum: items.includes("Sum"), items: items.slice(0, 5) };
      });
      check("aggregate picker opens as in-DOM menu with fns", menuState.hasSum, JSON.stringify(menuState));
      const picked = await browser.execute(() => {
        const sum = [...document.querySelectorAll(".ctx-item")].find((el) => el.textContent?.trim() === "Sum");
        if (!sum) return false;
        sum.click();
        return true;
      });
      await sleep(2400);
      const diskAgg = fs.readFileSync(JFILE, "utf8");
      check("picking Sum writes tine.col-aggregates to disk", picked && /tine\.col-aggregates:: .*=sum/.test(diskAgg), JSON.stringify(diskAgg.match(/tine\.col-aggregates.*/)?.[0] ?? "missing"));
      const aggOverflow = await browser.execute(() => {
        const sc = document.querySelector(".sheet-grid")?.closest(".block-sheet-container")?.querySelector(".sheet-scroll");
        if (!sc) return { ok: false, reason: "no scroller" };
        return { ok: sc.scrollHeight <= sc.clientHeight + 1, sh: sc.scrollHeight, ch: sc.clientHeight };
      });
      check("aggregate row adds no vertical scroller overflow", aggOverflow.ok, JSON.stringify(aggOverflow));
    }
  }

  // GH #92: refine a REAL query result set through the Sheets filter UI. This
  // is intentionally native-WebKit evidence rather than a mocked component
  // proof: the backend must materialize both coarse rows, the formula editor
  // must persist tine.filter, and the same filtered identity must survive the
  // actual Table -> Board view switch without rewriting the coarse query.
  // A block far below the viewport may render as a lightweight stub (raw text,
  // no .heading-text) until it is scrolled near the viewport: scroll to it first.
  await browser.waitUntil(async () => browser.execute(() => {
    const block = [...document.querySelectorAll(".ls-block")].find((el) =>
      (el.querySelector(".heading-text")?.textContent ?? "").includes("Query filter proof") ||
      (el.textContent ?? "").trimStart().startsWith("## Query filter proof")
    );
    block?.scrollIntoView({ block: "center", inline: "nearest" });
    return !!block?.querySelector(".heading-text") && !!block.querySelector(".query-block");
  }), { timeout: 10_000, timeoutMsg: "query-filter block did not render after scrolling to it" });
  const queryFilterBlockId = await browser.execute(() => [...document.querySelectorAll(".ls-block")]
    .find((el) => (el.querySelector(".heading-text")?.textContent ?? "").includes("Query filter proof"))
    ?.getAttribute("data-block-id"));
  if (!queryFilterBlockId) throw new Error("missing query-filter block");
  const queryFilterSelector = `[data-block-id="${queryFilterBlockId}"] .query-block`;
  const openQueryView = async () => {
    await browser.$(`${queryFilterSelector} .qc-actions > summary`).click();
    await browser.$("//*[contains(concat(' ',@class,' '),' qc-menu ')]//button[normalize-space()='View']").click();
    await browser.$(`${queryFilterSelector} .qc-panel [aria-label="Query view"]`).waitForExist({ timeout: 5_000 });
  };
  await openQueryView();
  const queryFilterInitial = await browser.execute(() => {
    const block = [...document.querySelectorAll(".ls-block")].find((el) =>
      (el.querySelector(".heading-text")?.textContent ?? "").includes("Query filter proof")
    );
    if (!block) return { found: false, reason: "missing query-filter block" };
    const titles = [...block.querySelectorAll(".sheet-title-cell .sheet-cell-body")]
      .map((el) => (el.textContent ?? "").trim());
    return {
      found: true,
      active: block.querySelector('.qc-panel [aria-label="Query view"] button.active')?.textContent?.trim() ?? null,
      count: block.querySelector(".query-count")?.textContent?.trim() ?? null,
      titles,
    };
  });
  check(
    "query-sourced Table starts from both coarse numeric rows",
    queryFilterInitial.found && queryFilterInitial.active === "table" &&
      queryFilterInitial.count === "2" &&
      queryFilterInitial.titles.includes("Low score") && queryFilterInitial.titles.includes("High score"),
    JSON.stringify(queryFilterInitial)
  );
  await browser.$(`${queryFilterSelector} .qc-done`).click();
  await browser.$(`${queryFilterSelector} .qc-panel`).waitForExist({ reverse: true, timeout: 5_000 });

  const filterMenuOpened = await browser.execute(() => {
    const block = [...document.querySelectorAll(".ls-block")].find((el) =>
      (el.querySelector(".heading-text")?.textContent ?? "").includes("Query filter proof")
    );
    const table = block?.querySelector(".sheet-table");
    if (!table) return false;
    table.dispatchEvent(new MouseEvent("contextmenu", {
      bubbles: true, cancelable: true, button: 2, clientX: 440, clientY: 320,
    }));
    return true;
  });
  await sleep(250);
  const filterMenuClicked = filterMenuOpened && await browser.execute(() => {
    const item = [...document.querySelectorAll(".ctx-item")]
      .find((el) => (el.textContent ?? "").trim() === "Edit filter…");
    if (!item) return false;
    item.click();
    return true;
  });
  await sleep(250);
  const filterEntered = filterMenuClicked && await browser.execute(() => {
    const textarea = document.querySelector(".formula-editor-textarea");
    if (!(textarea instanceof HTMLTextAreaElement)) return false;
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(textarea, "points > 2");
    textarea.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  });
  check("query Sheet opens the real filter editor", !!filterEntered);
  if (filterEntered) {
    const filterSaved = await browser.execute(() => {
      const save = [...document.querySelectorAll(".formula-editor-btn")]
        .find((el) => (el.textContent ?? "").trim() === "Save");
      if (!(save instanceof HTMLButtonElement) || save.disabled) return false;
      save.click();
      return true;
    });
    check("query Sheet filter expression is accepted by the real editor", filterSaved);
    await browser.waitUntil(async () => browser.execute(() => {
      const block = [...document.querySelectorAll(".ls-block")].find((el) =>
        (el.querySelector(".heading-text")?.textContent ?? "").includes("Query filter proof")
      );
      const titles = [...(block?.querySelectorAll(".sheet-title-cell .sheet-cell-body") ?? [])]
        .map((el) => (el.textContent ?? "").trim());
      return titles.length === 1 && titles[0] === "High score";
    }), { timeout: 10_000, timeoutMsg: "query Table did not apply points > 2" });
    const filteredTable = await browser.execute(() => {
      const block = [...document.querySelectorAll(".ls-block")].find((el) =>
        (el.querySelector(".heading-text")?.textContent ?? "").includes("Query filter proof")
      );
      return {
        count: block?.querySelector(".query-count")?.textContent?.trim() ?? null,
        titles: [...(block?.querySelectorAll(".sheet-title-cell .sheet-cell-body") ?? [])]
          .map((el) => (el.textContent ?? "").trim()),
      };
    });
    check(
      "query-sourced Table filters only the fine-grained subset while retaining coarse count",
      filteredTable.count === "2" && JSON.stringify(filteredTable.titles) === JSON.stringify(["High score"]),
      JSON.stringify(filteredTable)
    );
    await sleep(2400);
    const tableDisk = fs.readFileSync(JFILE, "utf8");
    check(
      "query filter persists without rewriting coarse query membership",
      tableDisk.includes('{{query (and (todo WAIT) "score")}}') &&
        tableDisk.includes("tine.filter:: points > 2") && tableDisk.includes("tine.view:: table"),
      JSON.stringify(tableDisk)
    );

    await openQueryView();
    const viewChoices = await browser.$(`${queryFilterSelector} .qc-panel [aria-label="Query view"]`);
    await viewChoices.$(".//button[normalize-space()='board']").click();
    const boardSelected = await browser.waitUntil(async () => (await browser.$(`${queryFilterSelector} .qc-panel [aria-label="Query view"] button.active`).getText()) === "board",
      { timeout: 5_000, timeoutMsg: "View panel did not select board" });
    check("query filter proof switches through the real Board control", boardSelected);
    await browser.waitUntil(async () => browser.execute(() => {
      const block = [...document.querySelectorAll(".ls-block")].find((el) =>
        (el.querySelector(".heading-text")?.textContent ?? "").includes("Query filter proof")
      );
      const titles = [...(block?.querySelectorAll(".sheet-board-card-title") ?? [])]
        .map((el) => (el.textContent ?? "").trim());
      return titles.length === 1 && titles[0] === "High score";
    }), { timeout: 10_000, timeoutMsg: "query Board did not retain points > 2" });
    const filteredBoard = await browser.execute(() => {
      const block = [...document.querySelectorAll(".ls-block")].find((el) =>
        (el.querySelector(".heading-text")?.textContent ?? "").includes("Query filter proof")
      );
      return {
        active: block?.querySelector('.qc-panel [aria-label="Query view"] button.active')?.textContent?.trim() ?? null,
        count: block?.querySelector(".query-count")?.textContent?.trim() ?? null,
        titles: [...(block?.querySelectorAll(".sheet-board-card-title") ?? [])]
          .map((el) => (el.textContent ?? "").trim()),
      };
    });
    check(
      "query-sourced Board retains the same filtered subset and coarse count",
      filteredBoard.active === "board" && filteredBoard.count === "2" &&
        JSON.stringify(filteredBoard.titles) === JSON.stringify(["High score"]),
      JSON.stringify(filteredBoard)
    );
    await browser.$(`${queryFilterSelector} .qc-done`).click();
    await browser.$(`${queryFilterSelector} .qc-panel`).waitForExist({ reverse: true, timeout: 5_000 });
    await sleep(2400);
    const boardDisk = fs.readFileSync(JFILE, "utf8");
    check(
      "Board switch preserves query, filter, fields, and grouping on disk",
      boardDisk.includes('{{query (and (todo WAIT) "score")}}') &&
        boardDisk.includes("tine.filter:: points > 2") &&
        boardDisk.includes("tine.view:: board") &&
        boardDisk.includes("tine.fields:: points=number;tier=text") &&
        boardDisk.includes("tine.group-by:: prop:tier"),
      JSON.stringify(boardDisk)
    );
  }
} catch (e) {
  failures++;
  console.error("E2E error:", e && e.message);
  console.error("E2E artifacts:", TMP);
  fs.writeFileSync(path.join(TMP, "failure.txt"), `Tested: 0053ba0bc + worktree diff\nJourney: e2e-sheets\nExpected: grid Edit/Selection journey and existing table/board outcomes\nObserved: ${e.stack ?? e}\nClassification: ambiguous until diagnosed\n`);
  try { await browser?.saveScreenshot(path.join(TMP_ROOT, "sheets-e2e-failure.png")); } catch {}
} finally {
  try { await browser?.deleteSession(); } catch {}
  try { process.kill(-td.pid, "SIGKILL"); } catch {}
  fixture.close?.();
  if (failures === 0 && process.env.E2E_KEEP_TMP !== "1") fs.rmSync(TMP, { recursive: true, force: true });
}
console.log(failures === 0 ? `\nALL PASS (${checks} checks)` : `\n${failures} FAILURES (${checks} checks)`);
process.exit(failures === 0 ? 0 : 1);
