// Hosted macOS evidence for Export to PDF (GH discussion #1105): run the real
// app on a fixture graph, export a page, save it from the system's print dialog
// and read the PDF. macOS has no WebDriver, so this uses System Events only, and
// poppler (pdfinfo, pdftotext, pdffonts, pdfimages, pdftoppm) for the file.
// It also records, without judging, what Edit > Undo and Cmd+Z take back.
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const out = path.resolve(root, "test-results/hosted-macos-print");
const graph = path.join(out, "graph");
for (const dir of ["pages", "journals", "assets"]) fs.mkdirSync(path.join(graph, dir), { recursive: true });
fs.copyFileSync(path.join(root, "src-tauri/icons/128x128.png"), path.join(graph, "assets", "picture.png"));
fs.writeFileSync(path.join(graph, "pages", "PrintMe.md"), [
  "- FIRSTLINE of the printed page",
  "- formula $$E = mc^2$$",
  "- ![picture](../assets/picture.png)",
  "- folded parent",
  "  collapsed:: true",
  "\t- FOLDEDCHILD",
  ...Array.from({ length: 120 }, (_, i) => `- filler line number ${i + 1} of a page longer than one sheet`),
  "- LASTLINE of the printed page",
].join("\n") + "\n");
const UNDO_PAGE = path.join(graph, "pages", "UndoMe.md");
fs.writeFileSync(UNDO_PAGE, "- start\n");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const results = {};
const log = (line) => { console.log(line); fs.appendFileSync(path.join(out, "steps.log"), `${line}\n`); };

function run(command, args, extraEnv = {}) {
  const res = spawnSync(command, args, { env: { ...process.env, ...extraEnv }, encoding: "utf8", timeout: 60_000, maxBuffer: 64 << 20 });
  if (res.status !== 0) throw new Error(`${command} failed: ${res.error ?? ""}${res.stderr ?? ""}`.trim());
  return res.stdout;
}
const osa = (script) => run("osascript", ["-e", script]).trim();

async function until(fn, ms, message) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try { const value = await fn(); if (value) return value; } catch (error) { last = error; }
    await sleep(500);
  }
  throw new Error(`${message}${last ? ` (${last.message})` : ""}`);
}

const app = path.resolve(process.env.TINE_APP || path.join(root, "target/debug/tine"));
const child = spawn(app, [], {
  cwd: out,
  env: { ...process.env, TINE_GRAPH: graph, TINE_GPU: "0" },
  stdio: ["ignore", fs.openSync(path.join(out, "app.stdout"), "w"), fs.openSync(path.join(out, "app.stderr"), "w")],
});
const PROC = `(first process whose unix id is ${child.pid})`;
const inApp = (body) => osa(`tell application "System Events" to tell ${PROC}\n${body}\nend tell`);
const windowNames = () => inApp("return name of every window");
const front = () => inApp("set frontmost to true");

const keys = (text) => osa(`tell application "System Events" to keystroke ${JSON.stringify(text)}`);
const chord = (letter, mods = "command down") => osa(`tell application "System Events" to keystroke "${letter}" using {${mods}}`);
const code = (key) => osa(`tell application "System Events" to key code ${{ enter: 36, escape: 53 }[key]}`);

let shot = 0;
function screenshot(name) {
  try { run("screencapture", ["-x", path.join(out, `${String(++shot).padStart(2, "0")}-${name}.png`)]); }
  catch (error) { log(`screenshot ${name} failed: ${error.message}`); }
}
function dumpUi(name) {
  try { fs.writeFileSync(path.join(out, `${name}-ui.txt`), inApp("return entire contents of window 1")); }
  catch (error) { log(`ui dump ${name} failed: ${error.message}`); }
}

async function check(id, fn) {
  try {
    results[id] = { status: "pass", detail: await fn() };
    log(`pass ${id}: ${results[id].detail}`);
  } catch (error) {
    results[id] = { status: "fail", detail: String(error.message ?? error) };
    log(`FAIL ${id}: ${results[id].detail}`);
    screenshot(`fail-${id}`);
    dumpUi(`fail-${id}`);
  }
}

async function openPage(name) {
  front();
  chord("k");
  await sleep(1000);
  keys(name);
  await sleep(1500);
  code("enter");
  await sleep(2500);
}

const sheetOpen = () => inApp("return (count of sheets of window 1) > 0") === "true";

/** Command palette, then the options dialog, then Export: by Enter, or by
 * clicking the named option buttons and Export. */
async function exportDialog(buttons = []) {
  front();
  chord("p", "command down, shift down");
  await sleep(1000);
  keys("Export current page to PDF");
  await sleep(1500);
  code("enter");
  await sleep(1500);
  screenshot("options-dialog");
  for (const name of buttons.length ? [...buttons, "Export"] : []) {
    inApp(`repeat with element in (entire contents of window 1)
  try
    if class of element is button and name of element is ${JSON.stringify(name)} then
      click element
      return
    end if
  end try
end repeat
error "no button ${name}"`);
    await sleep(500);
  }
  if (!buttons.length) code("enter");
  await until(sheetOpen, 45_000, "no print dialog appeared");
  await sleep(2000);
  screenshot("print-dialog");
  dumpUi("print-dialog");
}

/** The print sheet's PDF menu, "Save as PDF…", then the save panel. */
async function savePdf(file) {
  inApp(`repeat with element in (entire contents of sheet 1 of window 1)
  try
    if class of element is menu button and (name of element is "PDF" or description of element is "PDF") then
      click element
      delay 1
      click (first menu item of menu 1 of element whose name starts with "Save as PDF")
      return
    end if
  end try
end repeat
error "no PDF menu button in the print dialog"`);
  await sleep(2000);
  chord("g", "command down, shift down");
  await sleep(1000);
  keys(path.dirname(file));
  await sleep(1000);
  code("enter");
  await sleep(1500);
  chord("a");
  keys(path.basename(file));
  await sleep(500);
  screenshot("save-panel");
  code("enter");
  await until(() => fs.existsSync(file) && fs.statSync(file).size > 1000, 60_000, `no PDF at ${file}`);
  await until(() => !sheetOpen(), 30_000, "the print dialog stayed open");
  await sleep(1000);
}

function readPdf(file) {
  const pages = Number(/^Pages:\s+(\d+)/m.exec(run("pdfinfo", [file]))[1]);
  const text = run("pdftotext", ["-layout", file, "-"]);
  const fonts = run("pdffonts", [file]);
  const images = run("pdfimages", ["-list", file]).trim().split("\n").length - 2;
  const bbox = run("pdftotext", ["-bbox", "-f", "1", "-l", "1", file, "-"]);
  const left = Math.min(...[...bbox.matchAll(/<word xMin="([\d.]+)"/g)].map((m) => Number(m[1])));
  const prefix = file.replace(/\.pdf$/, "-page");
  run("pdftoppm", ["-r", "30", "-f", "1", "-l", "1", file, prefix]);
  const ppm = fs.readFileSync(path.join(out, fs.readdirSync(out).find((n) => n.startsWith(path.basename(prefix)) && n.endsWith(".ppm"))));
  // P6: three header lines, then RGB bytes.
  let at = 0;
  for (let lines = 0; lines < 3; at++) if (ppm[at] === 10) lines++;
  const pixels = ppm.subarray(at);
  const brightness = pixels.reduce((sum, value) => sum + value, 0) / pixels.length;
  return { pages, text, fonts, images, left, brightness };
}

await check("launch", async () => {
  await until(() => /Tine — /.test(windowNames()), 120_000, "the graph window never appeared");
  await sleep(4000);
  return windowNames();
});

await check("dark-system", async () => {
  // The printout has to be light also on a dark system.
  osa('tell application "System Events" to tell appearance preferences to set dark mode to true');
  await sleep(3000);
  return "system set to dark";
});

let pdf;
await check("print-dialog", async () => {
  await openPage("PrintMe");
  await exportDialog();
  return "the system print dialog opened";
});
await check("save-pdf", async () => {
  const file = path.join(out, "page.pdf");
  await savePdf(file);
  pdf = readPdf(file);
  fs.writeFileSync(path.join(out, "page.txt"), pdf.text);
  fs.writeFileSync(path.join(out, "page-fonts.txt"), pdf.fonts);
  return `${fs.statSync(file).size} bytes, ${pdf.pages} pages, ${pdf.images} images, left ${pdf.left} pt, brightness ${pdf.brightness.toFixed(0)}`;
});
await check("content", async () => {
  if (!pdf) throw new Error("no PDF");
  const missing = [
    ["text", pdf.text.includes("FIRSTLINE")],
    ["last line", pdf.text.includes("LASTLINE")],
    ["expanded child", pdf.text.includes("FOLDEDCHILD")],
    ["typeset formula", /KaTeX/.test(pdf.fonts)],
    ["image", pdf.images > 0],
    ["more than one sheet", pdf.pages > 1],
    ["light background", pdf.brightness > 220],
  ].filter(([, ok]) => !ok).map(([name]) => name);
  if (missing.length) throw new Error(`missing: ${missing.join(", ")}`);
  return "text, formula, image, several sheets, light";
});

await check("options", async () => {
  if (!pdf) throw new Error("no PDF");
  await exportDialog(["Keep folded", "Wide"]);
  const file = path.join(out, "options.pdf");
  await savePdf(file);
  const other = readPdf(file);
  if (other.text.includes("FOLDEDCHILD")) throw new Error("keep folded did not count");
  // 16 mm to 24 mm is 22.7 pt on each side.
  const moved = other.left - pdf.left;
  if (moved < 15 || moved > 31) throw new Error(`margin moved the text by ${moved} pt, expected about 23`);
  return `folded child left out; text moved ${moved.toFixed(1)} pt`;
});

await check("cancel", async () => {
  await exportDialog();
  code("escape");
  await until(() => !sheetOpen(), 15_000, "Escape did not close the print dialog");
  await sleep(2000);
  screenshot("after-cancel");
  if (child.exitCode !== null) throw new Error("the app exited");
  return "cancelled; see the after-cancel screenshot for no error message";
});

// Recorded only: what one Edit > Undo and one Cmd+Z take back after typing.
try {
  await openPage("UndoMe");
  const record = [];
  const disk = () => JSON.stringify(fs.readFileSync(UNDO_PAGE, "utf8"));
  const note = (step) => { record.push(`${step}: file ${disk()}`); log(record.at(-1)); screenshot(`undo-${step.replace(/\W+/g, "-")}`); };
  code("escape"); await sleep(600); code("enter"); await sleep(600); code("enter"); await sleep(800);
  keys(" typed");
  await sleep(4000);
  note("typed");
  front();
  inApp('click menu item "Undo" of menu 1 of menu bar item "Edit" of menu bar 1');
  await sleep(4000);
  note("after menu Undo");
  keys(" again");
  await sleep(4000);
  note("typed again");
  chord("z");
  await sleep(4000);
  note("after Cmd+Z");
  results["undo-record"] = { status: "record", detail: record };
} catch (error) {
  results["undo-record"] = { status: "record", detail: `not recorded: ${error.message}` };
  log(results["undo-record"].detail);
}

child.kill();
fs.writeFileSync(path.join(out, "result.json"), JSON.stringify(results, null, 2));
console.log(JSON.stringify(results, null, 2));
if (Object.values(results).some((r) => r.status === "fail")) process.exitCode = 1;
