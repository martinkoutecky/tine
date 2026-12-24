// Local-only Linux IME journey: XTest -> real IBus Hangul -> WebKitGTK.
// Requires a private X/DBus session, IBus Hangul, xdotool, and tauri-driver.
// See RECEIPT-linux-preedit.md for the isolated environment and exact commands.
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { spawn, execFileSync } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { remote } from "webdriverio";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { startPrivateIbus } from "./lib/e2e-ibus-fixture.mjs";
import { seedClassicEditorProfile } from "./lib/e2e-classic-profile.mjs";

const out = process.env.TINE_IME_OUT;
if (!out || !process.env.IBUS_ADDRESS) throw new Error("Use the private X/DBus IME environment");
if (process.env.TINE_E2E_START_IBUS === "1") {
  const setupStatus = await startPrivateIbus();
  if (setupStatus !== 0) process.exit(setupStatus);
}
const scenarios = [
  ["commit", "commit ", 7],
  ["escape-cancel", "cancel ", 7],
  ["enter", "enter ", 6],
  ["backspace", "backspace ", 10],
  ["page-autocomplete", "[[", 2],
  ["page-autocomplete-cancel", "[[", 2],
  ["block-start", " tail", 0],
  ["wrapped-line", "wrapped words ".repeat(130), 1050],
].filter(([name]) => !process.env.TINE_IME_SCENARIOS || process.env.TINE_IME_SCENARIOS.split(",").includes(name));
const app = path.resolve(process.env.TINE_APP || "target/release/tine");
const report = {
  commit: execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim(),
  app, binarySha256: createHash("sha256").update(fs.readFileSync(app)).digest("hex"),
  ldPreload: process.env.LD_PRELOAD ?? null, engine: "IBus Hangul 1.5.4, two-set keyboard",
  cases: [], failureCapsules: [],
};
let runIndex = 0;
const editors = {
  cm6: '[data-block-editor="cm6"] .cm-content',
  // Old editor: it stays for people until 0.11, with its own IME handling.
  textarea: "textarea.block-editor",
};
for (const mode of (process.env.TINE_IME_MODES ?? "cm6,textarea").split(",")) {
  const selector = editors[mode];
  if (!selector) throw new Error(`Unknown TINE_IME_MODES entry ${mode}`);
  for (const [scenario, base, at] of scenarios) {
    const dir = path.join(out, mode, scenario);
    const graph = path.join(dir, "graph");
    for (const sub of ["journals", "pages", "logseq"]) fs.mkdirSync(path.join(graph, sub), { recursive: true });
    for (const sub of ["data", "config", "cache"]) fs.mkdirSync(path.join(dir, sub), { recursive: true });
    const now = new Date();
    const stamp = `${now.getFullYear()}_${String(now.getMonth() + 1).padStart(2, "0")}_${String(now.getDate()).padStart(2, "0")}`;
    const page = path.join(graph, "journals", `${stamp}.md`);
    const disk = text => `- ${text.replace(/[ \t]+$/, "")}\n- Neighbour stays intact\n`;
    // Only fixture creation writes directly. All subsequent writes are Tine saves.
    fs.writeFileSync(page, `- ${base}\n- Neighbour stays intact\n`);
    fs.writeFileSync(path.join(graph, "pages", "한글.md"), "- Candidate page\n");
    fs.writeFileSync(path.join(graph, "logseq", "config.edn"), "{}\n");
    if (mode === "textarea") seedClassicEditorProfile({ E2E_CLASSIC_PROFILE: "1", XDG_DATA_HOME: path.resolve(dir, "data") });
    const log = fs.openSync(path.join(dir, "driver.log"), "w");
    const port = Number(process.env.TINE_IME_PORT || 4960) + runIndex++ * 2;
    const driver = spawn(process.env.TAURI_DRIVER || `${process.env.CARGO_HOME}/bin/tauri-driver`, ["--port", String(port), "--native-port", String(port + 1), "--native-driver", "/usr/bin/WebKitWebDriver"], {
      detached: true, stdio: ["ignore", log, log], env: { ...process.env, TINE_GRAPH: graph,
        XDG_DATA_HOME: path.join(dir, "data"), XDG_CONFIG_HOME: path.join(dir, "config"), XDG_CACHE_HOME: path.join(dir, "cache"),
        WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_COMPOSITING_MODE: "1", LIBGL_ALWAYS_SOFTWARE: "1", GDK_BACKEND: "x11" },
    });
    const journey = { mode, scenario, base, at, checks: [], keys: [], snapshots: {} };
    report.cases.push(journey);
    const check = (name, pass, detail, policy = false) => {
      journey.checks.push({ name, status: policy ? "engine-policy" : pass ? "pass" : "fail", detail });
      console.log(JSON.stringify({ mode, scenario, ...journey.checks.at(-1) }));
    };
    let browser;
    try {
      await sleep(1200);
      browser = await remote({ hostname: "127.0.0.1", port, path: "/", logLevel: "error", connectionRetryCount: 0,
        connectionRetryTimeout: 30000, capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true, "tauri:options": { application: app } } });
      await ensureMainWindow(browser, { what: "real IME scenarios" });
      await browser.$(".page-title").waitForExist({ timeout: 60000 });
      await browser.$(".main-content .ls-block .block-content-wrapper").waitForExist({ timeout: 60000 });
      await sleep(500);
      journey.runtime = await browser.execute(() => ({ userAgent: navigator.userAgent, platform: navigator.platform,
        url: location.href }));
      // Observe trusted native events before activating the editor.
      await browser.execute(selector => {
        window.__imeEvents = [];
        window.__imeRead = () => {
          const e = document.querySelector(selector);
          const view = e && !(e instanceof HTMLTextAreaElement) ? e.cmTile?.root?.view : null;
          const selection = view?.state.selection.main;
          return { text: (view ? view.state.doc.toString() : e?.value) ?? null,
            anchor: (view ? selection.anchor : e?.selectionStart) ?? null, head: (view ? selection.head : e?.selectionEnd) ?? null,
            focus: !!e && document.activeElement === e,
            blockId: e?.closest(".ls-block")?.dataset.blockId };
        };
        for (const type of ["compositionstart", "compositionupdate", "compositionend", "beforeinput", "input", "keydown", "keyup"]) {
          window.addEventListener(type, e => {
            const item = { n: window.__imeEvents.length, time: performance.now(), type, data: e.data, key: e.key,
              code: e.code, keyCode: e.keyCode, shift: e.shiftKey, isComposing: e.isComposing,
              trusted: e.isTrusted, inputType: e.inputType, before: window.__imeRead() };
            window.__imeEvents.push(item);
            queueMicrotask(() => { item.defaultPrevented = e.defaultPrevented; item.after = window.__imeRead(); });
          }, true);
        }
      }, selector);
      await browser.execute(() => document.querySelector(".main-content .ls-block .block-content-wrapper").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 })));
      await browser.$(selector).waitForExist({ timeout: 10000 });
      execFileSync("ibus", ["engine", "xkb:us::eng"]);
      await browser.execute((selector, at) => {
        const e = document.querySelector(selector);
        if (e instanceof HTMLTextAreaElement) e.setSelectionRange(at, at);
        else e.cmTile.root.view.dispatch({ selection: { anchor: at } });
        e.focus();
      }, selector, at);
      const ids = execFileSync("xdotool", ["search", "--onlyvisible", "--class", "tine"], { encoding: "utf8" }).trim().split("\n");
      execFileSync("xdotool", ["windowfocus", "--sync", ids.at(-1)]);
      const key = async (...keys) => {
        journey.keys.push({ keys, at: new Date().toISOString() });
        execFileSync("xdotool", ["key", "--clearmodifiers", "--delay", "100", ...keys]);
        await sleep(300);
      };
      const state = () => browser.execute(selector => {
        const s = window.__imeRead();
        const e = document.querySelector(selector);
        const rect = r => r && ({ left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height });
        let caret = null, first = null, last = null;
        if (e && !(e instanceof HTMLTextAreaElement)) {
          const measure = at => {
            const r = e.cmTile.root.view.coordsAtPos(at);
            return r && { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.right - r.left, height: r.bottom - r.top };
          };
          caret = measure(s.head); first = measure(0); last = measure(s.text.length);
        } else if (e) {
          // Same-style offscreen mirror, read only; never alter the editor DOM.
          const mirror = document.createElement("div"), cs = getComputedStyle(e);
          for (const p of ["box-sizing", "width", "padding", "border", "font", "letter-spacing", "line-height", "white-space", "word-break", "overflow-wrap", "tab-size", "text-indent"]) mirror.style.setProperty(p, cs.getPropertyValue(p));
          mirror.style.position = "absolute"; mirror.style.top = "0"; mirror.style.left = "-9999px"; mirror.style.visibility = "hidden";
          const text = document.createTextNode(e.value + "\u200b"); mirror.append(text); document.body.append(mirror);
          const origin = mirror.getBoundingClientRect(), box = e.getBoundingClientRect(), range = document.createRange();
          const measure = at => {
            range.setStart(text, at); range.collapse(true);
            const r = range.getClientRects()[0];
            return r && { left: box.left + r.left - origin.left - e.scrollLeft, right: box.left + r.right - origin.left - e.scrollLeft,
              top: box.top + r.top - origin.top - e.scrollTop, bottom: box.top + r.bottom - origin.top - e.scrollTop, width: r.width, height: r.height };
          };
          caret = measure(s.head); first = measure(0); last = measure(e.value.length); mirror.remove();
        }
        const scrollers = [];
        for (let el = e; el; el = el.parentElement) {
          if (el.scrollHeight > el.clientHeight || el.scrollTop) scrollers.push({ tag: el.tagName, class: el.className, top: el.scrollTop, left: el.scrollLeft,
            height: el.clientHeight, scrollHeight: el.scrollHeight, rect: rect(el.getBoundingClientRect()), overflow: getComputedStyle(el).overflowY });
        }
        const popup = document.querySelector(".autocomplete");
        const candidates = Array.from(document.querySelectorAll(".autocomplete .ac-label"), el => el.textContent);
        return { ...s, caret, first, last, viewport: { width: innerWidth, height: innerHeight }, scrollers,
          autocomplete: !!popup,
          candidates, events: window.__imeEvents };
      }, selector);
      const snapshot = async name => {
        const s = await state();
        journey.snapshots[name] = s;
        fs.writeFileSync(path.join(dir, `${name}.json`), JSON.stringify(s, null, 2) + "\n");
        await browser.saveScreenshot(path.join(dir, `${name}.png`));
        return s;
      };
      const saved = async (name, expected) => {
        let actual;
        const deadline = Date.now() + 10000;
        do {
          await sleep(200);
          actual = fs.readFileSync(page, "utf8");
        } while (actual !== expected && Date.now() < deadline);
        fs.writeFileSync(path.join(dir, `${name}-saved.md`), actual);
        check(`${name}:saved-file`, actual === expected, { expected, actual });
      };
      const stable = (name, s, expected, caret) => {
        check(`${name}:text-caret-focus`, s.text === expected && s.anchor === caret && s.head === caret && s.focus,
          { expected, caret, text: s.text, anchor: s.anchor, head: s.head, focus: s.focus });
      };
      const visible = s => !!s.caret && s.caret.top >= 0 && s.caret.bottom <= s.viewport.height && s.caret.left >= 0 && s.caret.right <= s.viewport.width
        && s.scrollers.filter(el => /auto|scroll|hidden/.test(el.overflow)).every(el => s.caret.bottom > el.rect.top && s.caret.top < el.rect.bottom);
      execFileSync("ibus", ["engine", "hangul"]);
      await sleep(250);
      await key("F6");
      const before = await snapshot("before");
      await key("g", "k", "s");
      const preedit = await snapshot("preedit");
      const real = preedit.events.some(e => e.type === "compositionstart" && e.trusted)
        && preedit.events.some(e => e.type === "compositionupdate" && e.trusted && e.data === "한");
      check("trusted-inline-preedit", real, { text: preedit.text, caret: preedit.head });
      stable("preedit", preedit, base.slice(0, at) + "한" + base.slice(at), at + 1);
      if (!real && process.env.TINE_IME_ALLOW_NO_PREEDIT !== "1") throw new Error("No trusted native Hangul preedit");
      let insert = "한";
      const cancel = scenario === "escape-cancel" || scenario === "page-autocomplete-cancel";
      if (cancel) await key("Escape");
      else if (scenario === "enter") await key("Return");
      else if (scenario === "backspace") {
        await key("BackSpace");
        const step = await snapshot("backspace-step");
        stable("backspace-step", step, base.slice(0, at) + "하" + base.slice(at), at + 1);
        await key("Shift+space"); insert = "하";
      } else await key("Shift+space");
      const after = await snapshot("after");
      if (cancel) {
        const ends = after.events.filter(e => e.type === "compositionend" && e.trusted);
        const policyCommit = ends.some(e => e.data === "한");
        insert = policyCommit ? "한" : "";
        check("escape-policy", policyCommit || after.text === base, { policy: policyCommit ? "IBus commits preedit on Escape" : "Escape cancels preedit", compositionEnds: ends }, policyCommit);
      }
      const expected = base.slice(0, at) + insert + base.slice(at);
      if (cancel && after.text === null) {
        // IBus commits then forwards Escape; the textarea may end editing.
        // Keep that immediate outcome visible, verify content on disk, and
        // report the last observed native commit caret without inventing one.
        check("escape:editor-disposition", true, { editorOpen: false, focus: after.focus,
          lastCommit: after.events.filter(e => e.type === "compositionend").at(-1)?.after });
      } else if (scenario === "enter") {
        // IBus Hangul commits first, then forwards an ordinary Enter. The
        // textarea is the reference: that same Enter must split immediately.
        stable("after", after, "", 0);
        check("after:new-block", !!after.blockId && after.blockId !== before.blockId, { before: before.blockId, after: after.blockId });
      } else stable("after", after, expected, at + insert.length);
      await saved("after", scenario === "enter" ? `- ${expected}\n-\n- Neighbour stays intact\n` : disk(expected));
      if (scenario.startsWith("page-autocomplete")) {
        let completion = after;
        if (cancel && !after.candidates.includes("한글")) {
          // Ordinary Escape can close the textarea picker after the engine
          // commits, or end editing entirely. Reenter if needed, then a real
          // Backspace must make completion usable again.
          if (!after.focus) {
            await browser.execute(() => document.querySelector(".main-content .ls-block .block-content-wrapper").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 })));
            await browser.$(selector).waitForExist({ timeout: 10000 });
          }
          await key("BackSpace");
          // Empty page queries intentionally have no textarea candidates.
          // Compose the query again with native input to prove it recovers.
          await key("F6", "g", "k", "s", "Shift+space");
          completion = await snapshot("completion-reopened");
          stable("completion-reopened", completion, "[[한", 3);
          await saved("completion-reopened", disk("[[한"));
        }
        check("completion-usable", completion.autocomplete && completion.candidates.includes("한글"), { open: completion.autocomplete, candidates: completion.candidates });
        // Choose the page through the editor's native mouse-completion path.
        const target = await browser.execute(selector => {
          const el = Array.from(document.querySelectorAll(selector)).find(el => el.textContent.includes("한글"));
          const r = el?.getBoundingClientRect();
          return r && { x: r.left + r.width / 2, y: r.top + r.height / 2, label: el.textContent };
        }, ".autocomplete .ac-item");
        if (target) {
          journey.keys.push({ mouse: target, window: ids.at(-1), at: new Date().toISOString() });
          execFileSync("xdotool", ["mousemove", "--window", ids.at(-1), String(Math.round(target.x)), String(Math.round(target.y)), "click", "1"]);
        }
        await sleep(250);
        const completed = await snapshot("completed");
        const completedText = "[[한글]] ";
        stable("completed", completed, completedText, completedText.length);
        await saved("completed", disk("[[한글]]"));
      }
      if (scenario === "enter") {
        await key("Return");
        const second = await snapshot("second-enter");
        stable("second-enter", second, "", 0);
        check("second-enter:new-block", !!second.blockId && second.blockId !== after.blockId, { before: after.blockId, after: second.blockId });
        await saved("second-enter", `- ${expected}\n-\n-\n- Neighbour stays intact\n`);
      }
      if (scenario === "block-start" || scenario === "wrapped-line") {
        check("caret-visible", visible(before) && visible(preedit) && visible(after), { before: before.caret, preedit: preedit.caret, after: after.caret });
        if (scenario === "wrapped-line") check("interior-visual-row", before.caret?.top > before.first?.top && before.caret?.top < before.last?.top,
          { first: before.first, caret: before.caret, last: before.last, scrollBefore: before.scrollers, scrollAfter: after.scrollers });
      }
    } catch (error) {
      check("journey", false, { error: String(error) });
      if (!String(error).includes("screenshot")) await browser?.saveScreenshot(path.join(dir, "failure.png")).catch(() => {});
      report.failureCapsules.push({ commit: report.commit, mode, scenario, expected: "trusted composition, intact text/caret/neighbour and guarded save", observed: String(error.stack || error), classification: "ambiguous", evidence: path.relative(out, dir) });
    } finally {
      // Each semantic failure also gets a compact capsule, even without a throw.
      const failures = journey.checks.filter(c => c.status === "fail");
      if (failures.length && !report.failureCapsules.some(c => c.mode === mode && c.scenario === scenario)) report.failureCapsules.push({ commit: report.commit, mode, scenario,
        expected: "scenario checks pass", observed: failures, classification: "ambiguous", evidence: path.relative(out, dir) });
      journey.status = failures.length ? "fail" : journey.checks.some(c => c.status === "engine-policy") ? "engine-policy" : "pass";
      fs.writeFileSync(path.join(dir, "journey.json"), JSON.stringify(journey, null, 2) + "\n");
      fs.writeFileSync(path.join(out, "report.json"), JSON.stringify(report, null, 2) + "\n");
      try { await browser?.deleteSession(); } catch {}
      try { process.kill(-driver.pid, "SIGTERM"); } catch {}
      fs.closeSync(log);
    }
  }
}
if (report.cases.some(c => c.status === "fail")) process.exitCode = 1;

