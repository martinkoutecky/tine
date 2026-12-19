// Daily journal template cold & warm launch journey on a realistic 10k graph:
// - First (cold) launch: Journals paints immediately while initial load is held
//   (E2E_HOLD_LOAD=1, .tine-test-pause-load), template is neither shown nor
//   written during the hold, then applies and saves once after Ready releases.
// - Second (warm) launch: template is edited on disk while closed and launch
//   diff is held (.tine-test-pause-launch-diff); Journals paints immediately
//   from the checkpoint without applying the stale checkpoint template, then
//   applies and saves disk's updated template once after Ready releases.
// Run under xvfb-run. E2E_HOLD_LOAD=1 needs a tine-store/test-faults binary.
import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { remote } from "webdriverio";
import { generateRealisticGraph } from "./generate-realistic-graph.mjs";

const app = path.resolve(process.env.TINE_APP || "target/debug/tine");
const out = path.resolve(process.env.E2E_ARTIFACT_DIR || "artifacts/journal-template-cold/native");
fs.mkdirSync(out, { recursive: true });
const trial = fs.mkdtempSync(path.join(out, "trial-"));
const graph = path.join(trial, "graph");
const manifest = await generateRealisticGraph({ root: graph, pages: 7000, journals: 3000, seed: 543 });
const now = new Date();
const stem = `${now.getFullYear()}_${String(now.getMonth() + 1).padStart(2, "0")}_${String(now.getDate()).padStart(2, "0")}`;
const today = path.join(graph, "journals", `${stem}.md`);
fs.rmSync(today);
const SENTINEL = "BQBEQ-TEMPLATE-SENTINEL";
const UPDATED_SENTINEL = "BQBEQ-TEMPLATE-UPDATED-WHILE-CLOSED";
const templateFile = path.join(graph, "pages", "Daily templates.md");
const writeTemplate = (sentinel) => fs.writeFileSync(templateFile,
  `- Daily\n  template:: BqbeQ Daily\n  template-including-parent:: false\n  - ${sentinel} <%today%>\n  - Second row\n`);
writeTemplate(SENTINEL);
fs.writeFileSync(path.join(graph, "logseq/config.edn"), '{:tine/guide-announced? true :default-templates {:journals "BqbeQ Daily"}}\n');
const hold = process.env.E2E_HOLD_LOAD === "1";
const HOLD_MS = 5000;
for (const name of ["data", "config", "cache"]) fs.mkdirSync(path.join(trial, name));
const env = { ...process.env, TINE_GRAPH: graph,
  XDG_DATA_HOME: path.join(trial, "data"), XDG_CONFIG_HOME: path.join(trial, "config"), XDG_CACHE_HOME: path.join(trial, "cache"),
  WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_COMPOSITING_MODE: "1", LIBGL_ALWAYS_SOFTWARE: "1", GDK_BACKEND: "x11" };
const port = Number(process.env.E2E_DRIVER_PORT || 4891);
const proof = { commit: execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim(),
  binarySha256: createHash("sha256").update(fs.readFileSync(app)).digest("hex"), manifest, hold, loadavg: os.loadavg(),
  journey: "cold and warm Journals with a configured daily template on an empty today (Ready-owned, non-blocking feed)",
  expected: "Journals paints immediately during hold without applying template; disk's Ready template fills today and saves once after release", launches: [] };

async function launch(label, { pauseFile, expectedSentinel, forbiddenSentinel = null }) {
  const log = fs.openSync(path.join(trial, `driver-${label}.log`), "w");
  const driver = spawn("dbus-run-session", ["--", process.env.TAURI_DRIVER || path.join(process.env.CARGO_HOME, "bin/tauri-driver"),
    "--port", String(port), "--native-port", String(port + 1), "--native-driver", process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver"],
    { env, stdio: ["ignore", log, log], detached: true });
  await sleep(500);
  const pause = pauseFile ? path.join(graph, pauseFile) : null;
  if (hold && pause) fs.writeFileSync(pause, "");
  let browser;
  const started = performance.now();
  const step = { label, pauseFile: hold ? pauseFile : null, expectedSentinel };
  try {
    browser = await remote({ hostname: "127.0.0.1", port, path: "/", logLevel: "error", connectionRetryCount: 1, connectionRetryTimeout: 60000,
      capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true, "tauri:options": { application: app } } });
    step.sessionMs = performance.now() - started;
    await browser.waitUntil(() => browser.execute(() => !!document.querySelector(".journal-feed-day h1.page-title")),
      { timeout: 60000, interval: 50, timeoutMsg: `${label}: Journals feed did not paint` });
    step.feedMs = performance.now() - started;
    if (hold && pause) {
      if (!fs.existsSync(pause)) throw new Error(`${label}: pause file disappeared before hold check`);
      await sleep(HOLD_MS);
      const renderedWhileHeld = await browser.execute((needles) => [...document.querySelectorAll(".main-content .block-content-wrapper")]
        .some((el) => needles.some((needle) => el.textContent.includes(needle))),
      forbiddenSentinel ? [expectedSentinel, forbiddenSentinel] : [expectedSentinel]);
      if (renderedWhileHeld) throw new Error(`${label}: template rendered while load/launch-diff was held`);
      if (fs.existsSync(today)) throw new Error(`${label}: today's journal file was created while load/launch-diff was held`);
      step.heldMs = performance.now() - started;
      fs.unlinkSync(pause);
    }
    await browser.waitUntil(() => browser.execute((needle) => [...document.querySelectorAll(".main-content .block-content-wrapper")]
      .some((el) => el.textContent.includes(needle)), expectedSentinel), { timeout: 180000, interval: 50,
      timeoutMsg: `${label}: the daily template (${expectedSentinel}) did not fill today after Ready` });
    step.templateMs = performance.now() - started;
    await browser.saveScreenshot(path.join(trial, `${label}-template.png`));
    // The save is the audited host write; wait for its bytes, never a sleep.
    const deadline = Date.now() + 60000;
    while (!(fs.existsSync(today) && fs.readFileSync(today, "utf8").includes(expectedSentinel))) {
      if (Date.now() > deadline) throw new Error(`${label}: today's template was not saved`);
      await sleep(100);
    }
    const text = fs.readFileSync(today, "utf8");
    if (text.split(expectedSentinel).length !== 2) throw new Error(`${label}: template applied more than once: ${JSON.stringify(text)}`);
    if (forbiddenSentinel && text.includes(forbiddenSentinel)) throw new Error(`${label}: stale checkpoint template leaked into today: ${JSON.stringify(text)}`);
    if (text.includes("<%")) throw new Error(`${label}: template variables were not resolved`);
    step.savedBytes = text.length;
    if (label === "first") {
      // Let the first launch leave its launch checkpoint (written a few
      // seconds after the cold build), so the second launch is warm.
      const dir = path.join(trial, "data");
      const found = () => fs.readdirSync(dir, { recursive: true }).some((rel) => String(rel).includes("launch-checkpoints") && String(rel).endsWith(".bin"));
      const by = Date.now() + 180000;
      while (!found()) {
        if (Date.now() > by) throw new Error("the first launch left no launch checkpoint");
        await sleep(250);
      }
      step.checkpoint = true;
    }
    proof.launches.push(step);
  } catch (error) {
    step.observed = String(error);
    proof.launches.push(step);
    if (browser) {
      await browser.saveScreenshot(path.join(trial, `${label}-failure.png`)).catch(() => {});
      fs.writeFileSync(path.join(trial, `${label}-failure-dom.html`), await browser.execute(() => document.body.innerHTML).catch(() => ""));
    }
    throw error;
  } finally {
    if (hold && pause && fs.existsSync(pause)) fs.unlinkSync(pause);
    try { await browser?.deleteSession(); } catch {}
    try { process.kill(-driver.pid, "SIGTERM"); } catch {}
    fs.closeSync(log);
    await sleep(1000);
  }
}

try {
  await launch("first", { pauseFile: ".tine-test-pause-load", expectedSentinel: SENTINEL });
  // Edit the template on disk while closed and remove today so the second
  // (warm) launch proves disk's updated template wins over the launch checkpoint.
  fs.rmSync(today);
  writeTemplate(UPDATED_SENTINEL);
  await launch("second", {
    pauseFile: ".tine-test-pause-launch-diff",
    expectedSentinel: UPDATED_SENTINEL,
    forbiddenSentinel: SENTINEL,
  });
  console.log("PASS", JSON.stringify(proof));
} finally {
  fs.writeFileSync(path.join(trial, "proof.json"), JSON.stringify(proof, null, 2));
}
