// Native Quick Capture activation regression. The second `tine --capture`
// process exercises the same single-instance handoff as a desktop global
// shortcut. xdotool proves the native X11 focus without clicking; WebDriver then
// inspects the real WebKit document and sends keys to its already-active element.
// The saved journal proves that input landed in the capture editor.
import { execFileSync, spawn } from "node:child_process";
import { remote } from "webdriverio";
import { setTimeout as sleep } from "node:timers/promises";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { APP_ID } from "./lib/app-identity.mjs";
import { ensurePrivateSessionBus } from "./lib/e2e-session-bus.mjs";
import { watchErrorToasts } from "./lib/e2e-toasts.mjs";
import { openPageByName } from "./lib/e2e-navigation.mjs";
import { waitForFileText } from "./e2e-file-poll.mjs";
import { withEditor, withEditors } from "./lib/e2e-block-editor.mjs";
import { installAccountHome } from "./lib/e2e-account-home.mjs";

ensurePrivateSessionBus();

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const COLD_CAPTURE = process.env.E2E_CAPTURE_COLD === "1";
const APP = process.env.TINE_APP || path.join(ROOT, "target/release/tine");
const XDOTOOL = process.env.E2E_XDOTOOL || "xdotool";
const TD = process.env.TAURI_DRIVER || "tauri-driver";
const WD = process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver";
const DRIVER_PORT = Number(process.env.E2E_DRIVER_PORT || 4456);
const NATIVE_PORT = Number(process.env.E2E_NATIVE_PORT || 4457);
const TMP = process.env.E2E_TMP_DIR || "/tmp/tine-capture-e2e";
const GRAPH = `${TMP}/graph`;
// Avoid adjacent duplicate characters: WebKitWebDriver coalesces identical
// synthetic key-downs on some Linux versions even though a physical keyboard
// supplies the missing key-up transition.
const PROOF = "capture-focus-ok";
const ARTIFACT_DIR = process.env.E2E_ARTIFACT_DIR || TMP;

fs.rmSync(TMP, { recursive: true, force: true });
for (const dir of ["pages", "journals", "logseq", "assets"]) fs.mkdirSync(`${GRAPH}/${dir}`, { recursive: true });
for (const dir of ["data", "config", "cache", "state"]) fs.mkdirSync(`${TMP}/xdg/${dir}`, { recursive: true });
const appData = `${TMP}/xdg/data/${APP_ID}`;
fs.mkdirSync(appData, { recursive: true });
const settingsPath = `${appData}/tine-settings.json`;
// Capture is an independent WebView: begin with a persisted non-default mode
// so its cold start cannot accidentally inherit the main WebView's default.
fs.writeFileSync(settingsPath, '{"link_autocomplete_policy":"existing","space_after_ref_completion":true}\n');
// The one-time Guide announcement is a sticky toast in the main window's
// bottom-right corner; it is not this journey's subject and can cover the
// Settings controls below (other journeys set the same key).
fs.writeFileSync(`${GRAPH}/logseq/config.edn`, "{:preferred-workflow :todo :tine/guide-announced? true}\n");
fs.writeFileSync(`${GRAPH}/pages/Home.md`, "- capture focus fixture\n");
fs.writeFileSync(`${GRAPH}/pages/Fuzzy Existing.md`, "- completion target\n");
const now = new Date();
const journal = `${now.getFullYear()}_${String(now.getMonth() + 1).padStart(2, "0")}_${String(now.getDate()).padStart(2, "0")}`;
const journalPath = `${GRAPH}/journals/${journal}.md`;
fs.writeFileSync(journalPath, "- open [[Home]]\n");

// Run on its own (a gate, by hand) as under the suite runner: the app needs its
// owner lease, and app data that is not under the temp directory. Without
// either, a sticky notice in the main window's bottom-right corner covers the
// Settings controls below. The suite runner's fixture is reused when present.
installAccountHome(TMP, ARTIFACT_DIR);
fs.mkdirSync(`${TMP}/app-tmp`, { recursive: true });
const env = {
  ...process.env,
  TMPDIR: `${TMP}/app-tmp`,
  TINE_GRAPH: GRAPH,
  XDG_DATA_HOME: `${TMP}/xdg/data`,
  XDG_CONFIG_HOME: `${TMP}/xdg/config`,
  XDG_CACHE_HOME: `${TMP}/xdg/cache`,
  XDG_STATE_HOME: `${TMP}/xdg/state`,
  // GitHub runners may set host-specific XDG search paths. Openbox must still
  // find its system config and theme after the test isolates the user's XDG
  // homes, otherwise it starts without EWMH activation support.
  XDG_CONFIG_DIRS: process.env.XDG_CONFIG_DIRS || "/etc/xdg",
  XDG_DATA_DIRS: process.env.XDG_DATA_DIRS || "/usr/local/share:/usr/share",
  WEBKIT_DISABLE_DMABUF_RENDERER: "1",
  WEBKIT_DISABLE_COMPOSITING_MODE: "1",
  LIBGL_ALWAYS_SOFTWARE: "1",
  GDK_BACKEND: "x11",
};
fs.mkdirSync(ARTIFACT_DIR, { recursive: true });
const wmLogPath = `${ARTIFACT_DIR}/window-manager.log`;
const wmLog = fs.openSync(wmLogPath, "w");
const wm = process.env.E2E_WINDOW_MANAGER
  ? spawn(process.env.E2E_WINDOW_MANAGER, ["--sm-disable"], { env, stdio: ["ignore", wmLog, wmLog], detached: true })
  : null;
if (wm) await sleep(600);
if (wm?.exitCode != null) {
  fs.closeSync(wmLog);
  throw new Error(`window manager exited before the app launched: ${fs.readFileSync(wmLogPath, "utf8")}`);
}
const xdo = (...args) => execFileSync(XDOTOOL, args, {
  encoding: "utf8",
  env: process.env.E2E_XDOTOOL_LIB
    ? { ...env, LD_LIBRARY_PATH: process.env.E2E_XDOTOOL_LIB }
    : env,
}).trim();
const allowFocusWhenEwmhIsUnavailable = process.env.E2E_ALLOW_SYNTHETIC_FOCUS === "1";
const describeWindow = (selector) => {
  try {
    const id = xdo(selector);
    return { id, name: xdo("getwindowname", id), error: "" };
  } catch (error) {
    return {
      id: "",
      name: "",
      error: error?.stderr?.toString().trim() || error?.message || String(error),
    };
  }
};
const matchesWindowName = (actual, wanted) => actual === wanted || actual.startsWith(`${wanted} —`);
const namedWindows = (wanted) => {
  try {
    return xdo("search", "--name", wanted).split(/\s+/).filter(Boolean).map((id) => ({
      id,
      name: xdo("getwindowname", id),
    }));
  } catch (error) {
    return [{ error: error?.stderr?.toString().trim() || error?.message || String(error) }];
  }
};
const windowState = () => ({
  active: describeWindow("getactivewindow"),
  focus: describeWindow("getwindowfocus"),
});
const waitForWindow = async (wanted, timeoutMs) => {
  const deadline = Date.now() + timeoutMs;
  let state;
  // Always look at least once: reading the state spawns xdotool several times,
  // which on a busy host can outlast a short timeout, and a loop guarded by the
  // clock alone then reports "never received focus" without ever checking the
  // state it prints (it printed the focused window).
  do {
    state = windowState();
    if (matchesWindowName(state.active.name, wanted)) return state;
    // Openbox under GitHub's nested Xvfb occasionally leaves
    // _NET_ACTIVE_WINDOW pointing at a just-destroyed frame even though the
    // real X input focus has already moved to Quick Capture. The hosted gate
    // explicitly allows that EWMH-only defect, but still requires the target
    // window to own actual keyboard focus before injecting any input.
    if (allowFocusWhenEwmhIsUnavailable && state.active.error && matchesWindowName(state.focus.name, wanted)) {
      return state;
    }
    await sleep(50);
  } while (Date.now() < deadline);
  throw new Error(`${wanted} never received native focus; state=${JSON.stringify(state)} windows=${JSON.stringify(namedWindows(wanted))}`);
};
const waitForForwarderExit = (child, timeoutMs) => new Promise((resolve, reject) => {
  const timeout = setTimeout(() => reject(new Error(`secondary --capture process did not exit within ${timeoutMs}ms`)), timeoutMs);
  child.once("error", (error) => {
    clearTimeout(timeout);
    reject(error);
  });
  child.once("exit", (code, signal) => {
    clearTimeout(timeout);
    if (code === 0) resolve();
    else reject(new Error(`secondary --capture process exited with code=${code} signal=${signal}`));
  });
});

const driverLog = fs.openSync(`${ARTIFACT_DIR}/tauri-driver.log`, "w");
let td = spawn(
  TD,
  ["--port", String(DRIVER_PORT), "--native-port", String(NATIVE_PORT), "--native-driver", WD],
  { env, stdio: ["ignore", driverLog, driverLog], detached: true },
);
await sleep(2500);

let browser;
try {
  browser = await remote({
    hostname: "127.0.0.1",
    port: DRIVER_PORT,
    path: "/",
    capabilities: {
      browserName: "wry",
      "wdio:enforceWebDriverClassic": true,
      "tauri:options": { application: APP, ...(COLD_CAPTURE ? { args: ["--capture"] } : {}) },
    },
    logLevel: "error",
    connectionRetryCount: 1,
    connectionRetryTimeout: 60_000,
  });
  await waitForWindow(COLD_CAPTURE ? "Quick Capture" : "Tine", 20_000);
  if (!COLD_CAPTURE) {
    const initial = await browser.getWindowHandles();
    if (initial.length !== 1) throw Error("expected only main before first capture");
    await browser.switchToWindow(initial[0]);
    // This scenario exercises the normal global-shortcut path: hand off to an
    // app that is already running. GitHub's cold WebKit/portal startup can expose
    // a titled main window before its native surfaces have settled; launching the
    // second process during that unrelated cold-start race can leave Openbox
    // focused on its root window. Require one stable turn before the handoff.
    await sleep(1500);
    await waitForWindow("Tine", 5000);

    const second = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
    // The single-instance callback runs in the primary while this short-lived
    // forwarding process still owns GTK/X11 resources. On slower hosted runners,
    // probing native focus during that teardown observes a destroyed transient
    // frame rather than the final user-visible state. Require the forwarder to
    // exit successfully, then prove that Quick Capture owns focus without clicks.
    await waitForForwarderExit(second, 5000);
    second.unref();
    await waitForWindow("Quick Capture", 10_000);

  }

  const handles = await browser.getWindowHandles();
  if (handles.length !== 2) throw new Error(`expected main + requested capture WebViews, got ${handles.length}`);
  let mainHandle;
  let captureHandle;
  const webviews = [];
  for (const handle of handles) {
    await browser.switchToWindow(handle);
    const title = await browser.getTitle();
    webviews.push({ handle, title, url: await browser.getUrl() });
    if (matchesWindowName(title, "Quick Capture")) captureHandle = handle;
    else mainHandle = handle;
  }
  if (!mainHandle || !captureHandle) {
    throw new Error(`could not identify Tine WebViews: ${JSON.stringify({ webviews, mainHandle, captureHandle })}`);
  }
  // Model the short interval between seeing the newly painted window and a
  // human's first keystroke, while still proving that focus remains native.
  await sleep(300);
  const quickCapture = await waitForWindow("Quick Capture", 100);
  const afterHandoffHandles = await browser.getWindowHandles();
  const captureWindows = namedWindows("Quick Capture");
  if (afterHandoffHandles.length !== 2 || captureWindows.length !== 1) {
    throw new Error(`capture handoff created duplicate windows: ${JSON.stringify({ afterHandoffHandles, captureWindows })}`);
  }
  if (!matchesWindowName(quickCapture.focus.name, "Quick Capture")) {
    throw new Error(`Quick Capture lacked X input focus; state=${JSON.stringify(quickCapture)}`);
  }
  if (quickCapture.active.name && quickCapture.active.id !== quickCapture.focus.id) {
    throw new Error(`Quick Capture was EWMH-active but lacked X input focus; state=${JSON.stringify(quickCapture)}`);
  }
  // Switching WebDriver's browsing context does not click or focus a native
  // surface. Verify that it did not disturb the X focus established above,
  // then inspect the WebKit document before sending any input. This separates
  // an actual application focus defect from Xvfb/XTest refusing synthetic text
  // in a never-clicked WebKitGTK child.
  await browser.switchToWindow(captureHandle);
  const afterContextSwitch = windowState();
  if (!matchesWindowName(afterContextSwitch.focus.name, "Quick Capture")) {
    throw new Error(`WebDriver context inspection disturbed native focus: ${JSON.stringify(afterContextSwitch)}`);
  }
  // The capture bullet is the shared block editor (textarea or CodeMirror,
  // whichever the editor setting mounts); its driver reads focus, text and caret.
  const CAPTURE = ".capture-shell";
  const readDomFocus = () => withEditor(browser, CAPTURE, editor => ({
    documentHasFocus: document.hasFocus(),
    editorExists: Boolean(editor),
    editorKind: editor?.kind ?? "",
    editorIsActive: Boolean(editor?.focused),
    activeTag: document.activeElement?.tagName ?? "",
    activeClass: document.activeElement?.getAttribute("class") ?? "",
    shellExists: Boolean(document.querySelector(".capture-shell")),
  }));
  const domFocus = await readDomFocus();
  if (!domFocus.documentHasFocus || !domFocus.editorExists || !domFocus.editorIsActive) {
    throw new Error(`Quick Capture bullet lacked first-show DOM focus: ${JSON.stringify({ webviews, captureWindows, domFocus })}`);
  }
  // Let WebKit finish its first tile paint before capturing visual evidence;
  // the focus assertion above intentionally happens before this cosmetic wait.
  await sleep(150);
  const settledDomFocus = await readDomFocus();
  if (!settledDomFocus.documentHasFocus || !settledDomFocus.editorIsActive) {
    throw new Error(`Quick Capture bullet did not retain focus after first paint: ${JSON.stringify(settledDomFocus)}`);
  }
  // Value and caret are read only from the focused capture editor: an
  // unfocused one reports null, as the active-element read always did.
  const activeAutocomplete = () => withEditor(browser, CAPTURE, editor => ({
    active: document.querySelector(".autocomplete .ac-item.active .ac-label")?.textContent?.trim() ?? "",
    labels: [...document.querySelectorAll(".autocomplete .ac-label")].map((node) => node.textContent?.trim() ?? ""),
    value: editor?.focused ? editor.value : null,
    selectionStart: editor?.focused ? editor.start : null,
    selectionEnd: editor?.focused ? editor.end : null,
  }));
  const expectActiveAutocomplete = async (expected, message) => {
    let last = null;
    const deadline = Date.now() + 10_000;
    while (Date.now() < deadline) {
      last = await activeAutocomplete();
      if (last.active === expected) return;
      await sleep(50);
    }
    // WebDriverIO interpolates timeoutMsg when waitUntil is created, so its
    // previous message always reported `last=null`. Keep the assertion equally
    // strict while exposing the actual capture popup/value for a policy failure.
    throw new Error(`${message}; last=${JSON.stringify(last)}`);
  };
  const expectAutocompleteValue = async (expected, message) => {
    let last = null;
    const deadline = Date.now() + 5_000;
    while (Date.now() < deadline) {
      last = await activeAutocomplete();
      if (last.value === expected) return;
      await sleep(50);
    }
    throw new Error(`${message}; expected=${JSON.stringify(expected)} actual=${JSON.stringify(last)}`);
  };
  const typePageQueryFromEmpty = async (query) => {
    // Keep every physical key in its own WebDriver command and observe the
    // editor between the repeated delimiters. WebKitGTK can otherwise deliver
    // a queued second `[` after the following text (`[Fz[`), which is an XTest
    // transport artefact rather than the user's literal ordering.
    await browser.keys(["["]);
    let first = null;
    const firstDeadline = Date.now() + 5_000;
    while (Date.now() < firstDeadline) {
      first = await activeAutocomplete();
      // The fresh-profile default pairs this opener. Observe its insertion
      // point before sending the next key, as in master's capture journey.
      if (first.value === "[]" &&
          first.selectionStart === 1 && first.selectionEnd === 1) break;
      await sleep(50);
    }
    if (first?.value !== "[]" ||
        first.selectionStart !== 1 || first.selectionEnd !== 1) {
      throw new Error(`Quick Capture did not receive the first page-ref delimiter at its insertion point; actual=${JSON.stringify(first)}`);
    }
    await browser.keys(["["]);
    let opener = null;
    const deadline = Date.now() + 5_000;
    while (Date.now() < deadline) {
      opener = await activeAutocomplete();
      // The second opener upgrades the fresh-profile pair to a page reference;
      // its settled value and caret prove both ordering and pairing.
      if (opener.value === "[[]]" &&
          opener.selectionStart === 2 && opener.selectionEnd === 2) break;
      await sleep(50);
    }
    if (opener?.value !== "[[]]" ||
        opener.selectionStart !== 2 || opener.selectionEnd !== 2) {
      throw new Error(`Quick Capture did not receive the second page-ref delimiter; actual=${JSON.stringify(opener)}`);
    }
    for (const key of query) await browser.keys([key]);
  };
  const expectWorkflow = async (markers) => {
    for (const key of "buy milk") await browser.keys([key]);
    for (const marker of [...markers, "DONE", ""]) {
      await browser.keys(["Control", "Enter"]);
      const expected = `${marker ? `${marker} ` : ""}buy milk`;
      await browser.waitUntil(() => withEditor(browser, CAPTURE, (editor, wanted) =>
        Boolean(editor?.focused) && editor.value.split("\n")[0] === wanted, expected), {
        timeout: 5_000, timeoutMsg: `Quick Capture workflow did not reach ${expected}`,
      });
    }
    await browser.keys(["Control", "a"]);
    await browser.keys(["Backspace"]);
    await expectAutocompleteValue("", "workflow probe did not clear the capture editor");
  };
  await expectWorkflow(["TODO", "DOING"]);
  // A fuzzy-only query distinguishes existing-first from adaptive/Create-first.
  // Exercise both page and tag acceptance in the cold, independently initialized
  // capture WebView using literal keys.
  await typePageQueryFromEmpty("Fz");
  await expectActiveAutocomplete("Fuzzy Existing", "cold Quick Capture ignored persisted existing-first page policy");
  await browser.keys(["Enter"]);
  // Existing page acceptance keeps Tine's configured GH #35 continuation space.
  // Do not type another separator before the following tag query: that would
  // conceal a doubled-space regression instead of proving the actual edit.
  await expectAutocompleteValue("[[Fuzzy Existing]] ", "cold Quick Capture did not accept the existing page with its configured continuation space");
  for (const key of "#Fz") await browser.keys([key]);
  await expectActiveAutocomplete("#Fuzzy Existing", "cold Quick Capture ignored persisted existing-first tag policy");
  await browser.keys(["Enter"]);
  await expectAutocompleteValue("[[Fuzzy Existing]] #[[Fuzzy Existing]] ", "cold Quick Capture did not accept the existing multiword tag with its configured continuation space");
  // Send keyboard input to the already-active element without clicking or
  // calling focus(). Xvfb's XTest transport is rejected by a never-clicked
  // WebKitGTK child on some runners, so WebDriver supplies the keystrokes only
  // after the independent X11 + DOM assertions above have proved application
  // focus. Saving the marker proves the focused editor is live, not decorative.
  await browser.keys([...PROOF]);
  await sleep(150);
  await browser.saveScreenshot(path.join(ARTIFACT_DIR, "quick-capture-typed.png"));
  // UI-CAPTURE-NO-PAGE-INVENTORY: completing page references in the capture
  // window must not raise an error (it once asked for the page inventory the
  // capture WebView is refused, and showed "Couldn't refresh the page list").
  // UI-CAPTURE-NO-GRAPH-READ-TOASTS: nor for the page icons of the references
  // the editor renders ("Could not load page icons").
  const captureErrors = await watchErrorToasts(browser, 1_000);
  if (captureErrors.length) throw new Error(`Quick Capture showed error toasts: ${JSON.stringify(captureErrors)}`);
  if (process.env.E2E_CAPTURE_REFUSAL === "1") {
    // Rebind the native graph slot while leaving the shown capture WebView on
    // its original generation. Reload only the receiver so it takes the new
    // lease; the real stale request must then be refused without insertion.
    const otherGraph = `${TMP}/rebind-graph`;
    for (const dir of ["pages", "journals", "logseq", "assets"]) fs.mkdirSync(`${otherGraph}/${dir}`, { recursive: true });
    await browser.switchToWindow(mainHandle);
    const rebind = await browser.execute(async (other, original) => {
      await globalThis.__TAURI_INTERNALS__.invoke("load_graph", { path: other });
      return globalThis.__TAURI_INTERNALS__.invoke("load_graph", { path: original });
    }, otherGraph, GRAPH);
    if (!Number.isSafeInteger(rebind?.binding_generation)) throw new Error(`native graph rebind failed: ${JSON.stringify(rebind)}`);
    await browser.refresh();
    await browser.$(".ls-block").waitForExist({ timeout: 20_000 });
    await browser.switchToWindow(captureHandle);
    await browser.keys(["Control", "Shift", "Enter"]);
    await browser.waitUntil(() => browser.execute(() => document.body.textContent.includes("text kept")), {
      timeout: 10_000, timeoutMsg: "stale capture did not report retained text",
    });
    if (fs.readFileSync(journalPath, "utf8").includes(PROOF)) throw new Error("refused capture reached the journal");
    await browser.keys(["Escape"]);
    const reopen = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
    await waitForForwarderExit(reopen, 5000);
    reopen.unref();
    await waitForWindow("Quick Capture", 10_000);
    await browser.switchToWindow(captureHandle);
    await browser.waitUntil(() => withEditors(browser, CAPTURE, editors => editors.some(editor => editor.value.includes("capture-focus-ok"))), {
      timeout: 10_000, timeoutMsg: "Escape discarded refused capture text",
    });
    await browser.saveScreenshot(path.join(ARTIFACT_DIR, "quick-capture-refused-kept.png"));
  }
  await browser.keys(["Control", "Shift", "Enter"]);

  const deadline = Date.now() + 10_000;
  while (Date.now() < deadline && !fs.readFileSync(journalPath, "utf8").includes(PROOF)) await sleep(100);
  if (!fs.readFileSync(journalPath, "utf8").includes(PROOF)) {
    throw new Error(`keyboard input did not reach the graph despite proven native + DOM focus; dom=${JSON.stringify(domFocus)} journal=${JSON.stringify(fs.readFileSync(journalPath, "utf8"))}`);
  }
  if (fs.readFileSync(journalPath, "utf8").split(PROOF).length !== 2) throw new Error("retry duplicated the capture in the journal");
  if (process.env.E2E_CAPTURE_REFUSAL === "1") console.log("PASS: stale delivery was refused, Escape kept the text, and retry saved it exactly once");
  // Change the policy through the main Settings UI while the persistent capture
  // window is hidden. Reopening that exact WebView must refresh before Enter can
  // choose a completion; otherwise it would retain the cold existing-first signal.
  await browser.switchToWindow(mainHandle);
  // The graph window confirms the save with a transient toast in its
  // bottom-right corner, which is where the Settings modal's Advanced policy
  // select lands once WebDriver scrolls it into view: a click there while the
  // toast lives is intercepted (seen on develop, 2026-11-02). Assert the
  // confirmation, then close it as a user would before going on.
  const confirmation = await browser.$("//div[contains(concat(' ', normalize-space(@class), ' '), ' toast ')][contains(., \"Captured to today's journal\")]");
  await confirmation.waitForExist({ timeout: 5_000, timeoutMsg: "the graph window did not confirm the capture" });
  // It may expire on its own (3.2 s) between these two commands; either way it must be gone.
  try { await confirmation.$(".toast-close").click(); } catch (error) { if (await confirmation.isExisting()) throw error; }
  await confirmation.waitForExist({ timeout: 5_000, reverse: true, timeoutMsg: "the capture confirmation did not close" });
  await browser.$('button[title^="Settings"]').click();
  // The settings launcher opens its default tab, while this policy deliberately
  // lives under Editor → Advanced. Follow that visible flow rather than reaching
  // into the collapsed setting or mutating its persisted value directly.
  const settingsState = () => browser.execute(() => ({
    modalOpen: Boolean(document.querySelector(".settings-modal")),
    tabs: [...document.querySelectorAll(".settings-nav-item")].map((tab) => ({
      label: tab.textContent?.trim() ?? "",
      active: tab.classList.contains("active"),
    })),
    advanced: [...document.querySelectorAll(".settings-advanced-toggle")].map((toggle) => ({
      label: toggle.textContent?.trim() ?? "",
      expanded: toggle.getAttribute("aria-expanded"),
    })),
    policyVisible: Boolean(document.querySelector('select[aria-label="Link autocomplete default"]')),
  }));
  const waitForSettingsState = async (matches, message) => {
    let last = null;
    const deadline = Date.now() + 5_000;
    while (Date.now() < deadline) {
      last = await settingsState();
      if (matches(last)) return last;
      await sleep(50);
    }
    throw new Error(`${message}; settings=${JSON.stringify(last)}`);
  };
  const openedSettings = await waitForSettingsState((state) => state.modalOpen, "Settings UI did not open");
  if (!openedSettings.tabs.some((tab) => tab.label === "Editor")) {
    throw new Error(`Settings UI lacks its Editor tab; settings=${JSON.stringify(openedSettings)}`);
  }
  const journalsTab = await browser.$("//button[contains(concat(' ', normalize-space(@class), ' '), ' settings-nav-item ') and normalize-space(.)='Journals']");
  await journalsTab.click();
  await browser.$("//button[normalize-space(.)='NOW / LATER']").click();
  await waitForFileText(`${GRAPH}/logseq/config.edn`, text => text.includes(":preferred-workflow :now"));
  const editorTab = await browser.$("//button[contains(concat(' ', normalize-space(@class), ' '), ' settings-nav-item ') and normalize-space(.)='Editor']");
  await editorTab.click();
  let currentSettings = await waitForSettingsState(
    (state) => state.tabs.some((tab) => tab.label === "Editor" && tab.active),
    "Settings UI did not activate the Editor tab",
  );
  if (!currentSettings.advanced.some((section) => section.expanded === "true")) {
    if (!currentSettings.advanced.length) {
      throw new Error(`Editor Settings lacks an Advanced disclosure; settings=${JSON.stringify(currentSettings)}`);
    }
    const advanced = await browser.$(".settings-advanced-toggle");
    await advanced.click();
    currentSettings = await waitForSettingsState(
      (state) => state.advanced.some((section) => section.expanded === "true"),
      "Settings UI did not reveal Editor Advanced",
    );
  }
  await waitForSettingsState((state) => state.policyVisible, "Editor Advanced did not reveal Link autocomplete default");
  const policy = await browser.$('select[aria-label="Link autocomplete default"]');
  await policy.selectByAttribute("value", "typed");
  await browser.waitUntil(() => fs.existsSync(settingsPath) && fs.readFileSync(settingsPath, "utf8").includes('"link_autocomplete_policy": "typed"'), {
    timeout: 5_000, timeoutMsg: "Settings UI did not persist typed completion policy",
  });
  await browser.keys(["Escape"]);
  const reopen = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
  await waitForForwarderExit(reopen, 5_000);
  reopen.unref();
  await waitForWindow("Quick Capture", 10_000);
  await browser.switchToWindow(captureHandle);
  // Filing resets the scratch editor. Ctrl+A on its already-empty text exits
  // into outline selection, so clearing again destroys this test's input owner.
  // Assert the reset and type into the editor the application focused.
  await expectAutocompleteValue("", "reopened Quick Capture did not retain its empty focused editor after filing");
  await expectWorkflow(["LATER", "NOW"]);
  await typePageQueryFromEmpty("Fz");
  await expectActiveAutocomplete('Create "Fz"', "reopened Quick Capture retained the hidden existing-first policy");
  await browser.keys(["Escape"]);
  // Repeat from a fresh process with the same XDG home. This is distinct from
  // reopening the hidden window above: it proves persisted policy initialization
  // before a cold Capture WebView can accept a page completion.
  await browser.deleteSession();
  browser = undefined;
  try { process.kill(-td.pid, "SIGKILL"); } catch {}
  await sleep(700);
  td = spawn(
    TD,
    ["--port", String(DRIVER_PORT), "--native-port", String(NATIVE_PORT), "--native-driver", WD],
    { env, stdio: ["ignore", driverLog, driverLog], detached: true },
  );
  await sleep(2_500);
  browser = await remote({
    hostname: "127.0.0.1", port: DRIVER_PORT, path: "/",
    capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true, "tauri:options": { application: APP } },
    logLevel: "error", connectionRetryCount: 1, connectionRetryTimeout: 60_000,
  });
  const restartedHandles = await browser.getWindowHandles();
  // Startup graph loading belongs to the visible WebView. Establish the graph
  // fixture before asking the still-cold Capture WebView for page candidates;
  // native window creation alone does not prove the graph has opened.
  let restartedMain = null;
  for (const handle of restartedHandles) {
    await browser.switchToWindow(handle);
    if (matchesWindowName(await browser.getTitle(), "Tine")) restartedMain = handle;
  }
  if (!restartedMain) throw new Error("fresh process lacked its graph window");
  await browser.switchToWindow(restartedMain);
  await browser.$(".ls-block").waitForExist({ timeout: 20_000 });
  await browser.waitUntil(async () => (await browser.getWindowHandles()).length === 2, {
    timeout: 10_000, timeoutMsg: "first successful use did not prepare Capture at restart",
  });
  const restartedCapture = await (async () => {
    for (const handle of await browser.getWindowHandles()) {
      await browser.switchToWindow(handle);
      if (matchesWindowName(await browser.getTitle(), "Quick Capture")) return handle;
    }
    return null;
  })();
  if (!restartedCapture) throw new Error("fresh process lacked the pre-created Quick Capture WebView");
  const coldReopen = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
  await waitForForwarderExit(coldReopen, 5_000);
  coldReopen.unref();
  await waitForWindow("Quick Capture", 10_000);
  await browser.switchToWindow(restartedCapture);
  await expectWorkflow(["LATER", "NOW"]);
  await typePageQueryFromEmpty("Fz");
  await expectActiveAutocomplete('Create "Fz"', "cold restarted Quick Capture did not initialize persisted typed policy");
  await browser.keys(["Escape"]);
  // Set the reported preference through Settings, with a real page routed in
  // the graph window, then prove capture adopts it without an app restart.
  await browser.switchToWindow(restartedMain);
  await openPageByName(browser, "Home");
  // The cold restart above follows this journey's own kill, so the isolated
  // state directory correctly reports an unclean shutdown in a sticky toast
  // over the Settings controls. Dismiss only that one (as e2e-calm-query does).
  await browser.execute(() => document.querySelectorAll(".toast-stack .toast").forEach(toast => {
    if (toast.textContent?.includes("did not close cleanly")) toast.querySelector(".toast-close")?.click();
  }));
  await browser.$('button[title^="Settings"]').click();
  await browser.$("//button[contains(concat(' ', normalize-space(@class), ' '), ' settings-nav-item ') and normalize-space(.)='Journals']").click();
  await browser.$("//button[normalize-space(.)='TODO / DOING']").click();
  await waitForFileText(`${GRAPH}/logseq/config.edn`, text => text.includes(":preferred-workflow :todo"));
  await browser.keys(["Escape"]);
  await browser.$("//div[contains(@class, 'block-content') and normalize-space(.)='capture focus fixture']").click();
  for (const marker of ["TODO", "DOING", "DONE"]) {
    await browser.keys(["Control", "Enter"]);
    await browser.waitUntil(() => withEditor(browser, "", (editor, wanted) =>
      Boolean(editor?.focused) && editor.value.split("\n")[0] === `${wanted} capture focus fixture`, marker), {
      timeout: 5_000, timeoutMsg: `routed Home page did not cycle to ${marker}`,
    });
  }
  await browser.keys(["Escape"]);
  await waitForFileText(`${GRAPH}/pages/Home.md`, text => text.includes("DONE capture focus fixture"));
  const workflowReopen = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
  await waitForForwarderExit(workflowReopen, 5_000);
  workflowReopen.unref();
  await waitForWindow("Quick Capture", 10_000);
  await browser.switchToWindow(restartedCapture);
  // The prior page-completion probe left an unfiled query. Select its text
  // before replacing it, rather than letting it contaminate the marker check.
  await browser.waitUntil(() => withEditor(browser, CAPTURE, editor => Boolean(editor?.focused)), {
    timeout: 5_000, timeoutMsg: "reopened capture did not focus its editor",
  });
  await browser.keys(["Control", "a"]);
  await browser.keys(["Backspace"]);
  await expectWorkflow(["TODO", "DOING"]);
  console.log("PASS: capture uses both workflows after Settings changes, reopen and process restart");

  // UI-OG-L9-18-IME-BLUR-ABANDONED in Quick Capture, in the real webview. A real
  // IME cannot be driven on Xvfb: the composition events below are synthetic
  // (compositionstart, a composing beforeinput, the preedit text, compositionupdate,
  // a composing input) and no compositionend ever follows. The focus loss is real:
  // another window takes native X11 focus, so Quick Capture dismisses itself (it
  // keeps the draft). Reopened, ordinary typing and File capture must still work.
  const CANCELLED = "ime-abandon-ok";
  const PREEDIT = "việt"; // as a Telex IME composes it (the host has no CJK font for the screenshots)
  const AFTER = "xyz";
  const captureVisible = () => {
    try { return xdo("search", "--onlyvisible", "--name", "Quick Capture").length > 0; } catch { return false; }
  };
  const mainWindowId = namedWindows("Tine").find(window => matchesWindowName(window.name ?? "", "Tine"))?.id;
  if (!mainWindowId) throw new Error(`no main window to take focus: ${JSON.stringify(namedWindows("Tine"))}`);
  await browser.switchToWindow(restartedCapture);
  // The earlier restart stage left its "did not close cleanly" notice over the
  // text; close it so the screenshots below show the whole line.
  await browser.execute(() => document.querySelectorAll(".toast-stack .toast").forEach(toast => {
    if (toast.textContent?.includes("did not close cleanly")) toast.querySelector(".toast-close")?.click();
  }));
  await expectAutocompleteValue("", "the capture editor was not empty before the cancelled composition");
  for (const key of CANCELLED) await browser.keys([key]);
  await expectAutocompleteValue(CANCELLED, "Quick Capture did not take the text typed before the composition");
  const inserted = await browser.execute((preedit) => {
    const el = document.activeElement;
    // Evidence for the receipt: which DOM focus events the webview delivers
    // when another window takes native focus.
    window.__imeFocusLog = [];
    for (const type of ["focusin", "focusout", "blur", "focus", "visibilitychange"]) {
      (type === "visibilitychange" ? document : window).addEventListener(type, (event) => {
        window.__imeFocusLog.push(`${type}:${event.target?.tagName ?? event.target?.nodeName ?? "?"}:hasFocus=${document.hasFocus()}`);
      }, true);
    }
    el.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
    el.dispatchEvent(new InputEvent("beforeinput", { bubbles: true, inputType: "insertCompositionText", data: preedit, isComposing: true }));
    const done = document.execCommand("insertText", false, preedit);
    el.dispatchEvent(new CompositionEvent("compositionupdate", { bubbles: true, data: preedit }));
    el.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertCompositionText", data: preedit, isComposing: true }));
    return done;
  }, PREEDIT);
  if (!inserted) throw new Error("the webview did not support composition DOM insertion");
  await expectAutocompleteValue(`${CANCELLED}${PREEDIT}`, "the preedit is not in the capture editor");
  await browser.saveScreenshot(path.join(ARTIFACT_DIR, "quick-capture-ime-1-preedit.png"));
  // The user switches to another window. No compositionend is sent.
  xdo("windowactivate", mainWindowId);
  await waitForWindow("Tine", 10_000);
  const hideDeadline = Date.now() + 10_000;
  while (captureVisible() && Date.now() < hideDeadline) await sleep(50);
  if (captureVisible()) throw new Error("Quick Capture stayed visible after another window took native focus");
  const imeReopen = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
  await waitForForwarderExit(imeReopen, 5_000);
  imeReopen.unref();
  await waitForWindow("Quick Capture", 10_000);
  await browser.switchToWindow(restartedCapture);
  await expectAutocompleteValue(`${CANCELLED}${PREEDIT}`, "the draft was not kept when Quick Capture was dismissed mid-composition");
  console.log(`INFO: DOM focus events seen across the native dismissal: ${JSON.stringify(await browser.execute(() => window.__imeFocusLog ?? null))}`);
  // UI-CAPTURE-WM-CLOSE-967: the window manager's close request (Alt+F4 under
  // openbox, the same request a close button or Cmd+W sends) must hide Quick
  // Capture with its draft instead of destroying it. Hidden proves the request
  // arrived (nothing else dismisses a focused window); a destroyed window
  // would make the reopen below time out.
  xdo("key", "alt+F4");
  const wmCloseDeadline = Date.now() + 10_000;
  while (captureVisible() && Date.now() < wmCloseDeadline) await sleep(50);
  if (captureVisible()) throw new Error("Quick Capture stayed visible after a window-manager close request");
  const wmReopen = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
  const forwarded = waitForForwarderExit(wmReopen, 5_000);
  await waitForWindow("Quick Capture", 10_000);
  xdo("type", "--delay", "14", AFTER);
  await forwarded;
  wmReopen.unref();
  await waitForWindow("Quick Capture", 10_000);
  await browser.switchToWindow(restartedCapture);
  // The whole retained draft and the immediate native burst must both survive.
  await expectAutocompleteValue(`${CANCELLED}${PREEDIT}${AFTER}`, "ordinary typing after the cancelled composition did not reach Quick Capture");
  await browser.saveScreenshot(path.join(ARTIFACT_DIR, "quick-capture-ime-2-reopened-typed.png"));
  // A page that does not answer (suspended or hung) is stood in for by a busy
  // loop. Native still closes the window on a close request and still opens it
  // on the next --capture; the page catches up afterwards with its draft.
  const BUSY_MS = 6_000;
  const busyPage = () => browser.execute((ms) => {
    setTimeout(() => { const until = Date.now() + ms; while (Date.now() < until) { /* busy */ } }, 0);
  }, BUSY_MS);
  const whileBusy = async (what, done) => {
    const deadline = Date.now() + BUSY_MS - 2_000;
    while (!done()) {
      if (Date.now() > deadline) throw new Error(`${what} while the Quick Capture page was busy`);
      await sleep(50);
    }
  };
  // A script runs on the page's main thread, so this returns once it is free.
  const recovered = () => browser.execute(() => 0);
  await busyPage();
  xdo("key", "alt+F4");
  await whileBusy("a close request did not hide Quick Capture", () => !captureVisible());
  await recovered();
  await busyPage();
  const busyReopen = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
  await waitForForwarderExit(busyReopen, 5_000);
  busyReopen.unref();
  await whileBusy("--capture did not open Quick Capture", () => captureVisible());
  await recovered();
  await waitForWindow("Quick Capture", 10_000);
  await expectAutocompleteValue(`${CANCELLED}${PREEDIT}${AFTER}`, "the draft did not survive closing and opening an unresponsive Quick Capture");
  console.log("PASS: an unresponsive Quick Capture page was closed by a close request and opened again by --capture, keeping its draft");
  await browser.keys(["Control", "Shift", "Enter"]);
  const filed = await waitForFileText(journalPath, text => text.includes(`${CANCELLED}${PREEDIT}${AFTER}`)).catch(async (error) => {
    const page = await browser.execute(() => document.body.innerText).catch(() => "?");
    throw new Error(`${error.message}; capture window text: ${JSON.stringify(page)}`);
  });
  if (filed.split(CANCELLED).length !== 2) throw new Error("the capture after a cancelled composition was filed more than once");
  console.log("PASS: Quick Capture filed its text after a composition cancelled by losing native focus (synthetic composition events, real focus loss)");

  // UI-CAPTURE-TYPED-SPELLING: a title typed in another spelling of an
  // existing page's name (`home` for pages/Home.md) files into that page's
  // file, as a link with that text opens it, and creates no second file.
  const SPELLED = "spelled-title-ok";
  const homePath = `${GRAPH}/pages/Home.md`;
  const spelledReopen = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
  await waitForForwarderExit(spelledReopen, 5_000);
  spelledReopen.unref();
  await waitForWindow("Quick Capture", 10_000);
  await browser.switchToWindow(restartedCapture);
  await expectAutocompleteValue("", "the capture editor was not empty after the last filing");
  await browser.$(".capture-title").click();
  for (const key of "home") await browser.keys([key]);
  await browser.waitUntil(() => browser.execute(() => document.querySelector(".capture-title")?.value === "home"), {
    timeout: 5_000, timeoutMsg: "the capture title did not take the typed spelling",
  });
  await browser.keys(["Enter"]);
  for (const key of SPELLED) await browser.keys([key]);
  await expectAutocompleteValue(SPELLED, "the capture editor did not take the text after the title");
  await browser.keys(["Control", "Shift", "Enter"]);
  const home = await waitForFileText(homePath, text => text.includes(SPELLED)).catch(async (error) => {
    const page = await browser.execute(() => document.body.innerText).catch(() => "?");
    throw new Error(`${error.message}; capture window text: ${JSON.stringify(page)}`);
  });
  if (home.split(SPELLED).length !== 2) throw new Error("the capture to another spelling of Home was filed more than once");
  if (!home.includes("DONE capture focus fixture")) throw new Error("the capture to another spelling of Home lost the page's earlier text");
  const strays = fs.readdirSync(`${GRAPH}/pages`).filter(name => name !== "Home.md" && name.toLowerCase() === "home.md");
  if (strays.length) throw new Error(`the capture to another spelling created a second file: ${JSON.stringify(strays)}`);
  console.log("PASS: a capture titled with another spelling of an existing page filed into that page's file");

  // UI-CAPTURE-UNPROVED-RETRY: a capture lands in a
  // page whose file changed outside, so its save is refused and the text stays
  // in the capture window. The user takes the disk version, which drops the
  // captured block. Filing the same capture again must not report it saved:
  // the window keeps the text, says it cannot confirm, and offers a new
  // capture, which then files the text exactly once.
  {
    const UNPROVED = "unproved-capture-ok";
    const OUTSIDE = "written outside the app";
    const captureText = () => browser.execute(() => document.querySelector(".capture-shell")?.textContent ?? "");
    const showCapture = async () => {
      const again = spawn(APP, ["--capture"], { env, stdio: ["ignore", driverLog, driverLog], detached: true });
      await waitForForwarderExit(again, 5_000);
      again.unref();
      await waitForWindow("Quick Capture", 10_000);
      await browser.switchToWindow(restartedCapture);
    };
    await browser.switchToWindow(restartedMain);
    await openPageByName(browser, "Home");
    const outside = `${fs.readFileSync(homePath, "utf8").trimEnd()}\n- ${OUTSIDE}\n`;
    await browser.$(".main-content .ls-block .block-content-wrapper").click();
    await browser.keys(["End"]);
    for (const key of " typed") await browser.keys([key]);
    fs.writeFileSync(homePath, outside);
    await browser.$(".conflict-banner").waitForExist({ timeout: 15_000, timeoutMsg: "the outside write under typing did not conflict" });
    await browser.keys(["Escape"]);

    await showCapture();
    await browser.$(".capture-title").click();
    await browser.keys(["Control", "a"]);
    for (const key of "Home") await browser.keys([key]);
    await browser.waitUntil(() => browser.execute(() => document.querySelector(".capture-title")?.value === "Home"), {
      timeout: 5_000, timeoutMsg: "the capture title did not take the page name",
    });
    await browser.keys(["Enter"]);
    for (const key of UNPROVED) await browser.keys([key]);
    await expectAutocompleteValue(UNPROVED, "the capture editor did not take the text");
    await browser.keys(["Control", "Shift", "Enter"]);
    await browser.waitUntil(async () => (await captureText()).includes("text kept"), {
      timeout: 15_000, timeoutMsg: "a capture into a conflicted page did not report its text kept",
    });
    if (fs.readFileSync(homePath, "utf8") !== outside) throw new Error("a capture into a conflicted page changed its file");

    await browser.switchToWindow(restartedMain);
    // A page with a file is resolved in its in-page review: keep the disk side everywhere, then apply.
    const review = '.main-content .page-conflict[data-source="live-save"]';
    if (!(await browser.$(review).isExisting())) await browser.$(".conflict-banner button").click();
    // The review may have been read before the capture reached the page's draft: then the first Apply only
    // refreshes the comparison, and the choice is made again.
    let applies = 0;
    for (; applies < 3 && await browser.$(".conflict-banner").isExisting(); applies++) {
      await browser.$(`${review} .sync-merge-toolbar-actions`).waitForExist({ timeout: 15_000, timeoutMsg: "the conflict review offered no choices" });
      await browser.$(`${review} .page-conflict-foot .settings-btn-primary`).waitForEnabled({ timeout: 15_000, timeoutMsg: "the conflict review never became ready" });
      const sides = await browser.$$(`${review} .sync-merge-toolbar-actions button`);
      if (sides.length !== 4) throw new Error(`the conflict review offers ${sides.length} whole-page choices, expected 4`);
      await sides[3].click();
      await browser.$(`${review} .page-conflict-foot .settings-btn-primary`).click();
      try { await browser.$(".conflict-banner").waitForExist({ timeout: 8_000, reverse: true }); } catch {}
    }
    if (await browser.$(".conflict-banner").isExisting()) throw new Error(`taking the disk version left the conflict after ${applies} applies`);
    console.log(`UNPROVED: the disk version was taken after ${applies} apply(s)`);
    await browser.waitUntil(() => browser.execute((gone, kept) => {
      const text = document.querySelector(".main-content .page-blocks")?.textContent ?? "";
      return !text.includes(gone) && text.includes(kept);
    }, UNPROVED, OUTSIDE), { timeout: 10_000, timeoutMsg: "the page did not show the disk version" });

    await showCapture();
    await browser.$(".capture-title").click();
    await browser.keys(["Control", "Shift", "Enter"]);
    await browser.waitUntil(async () => (await captureText()).includes("can't confirm this capture was saved"), {
      timeout: 15_000, timeoutMsg: `the retried capture did not say it is unconfirmed; window=${JSON.stringify(await captureText())} file=${JSON.stringify(fs.readFileSync(homePath, "utf8"))}`,
    });
    if (!(await withEditors(browser, CAPTURE, (editors, wanted) => editors.some(editor => editor.value.includes(wanted)), UNPROVED))
      && !(await captureText()).includes(UNPROVED)) throw new Error("the unconfirmed capture lost its text");
    if (fs.readFileSync(homePath, "utf8") !== outside) throw new Error("the unconfirmed retry changed the file");
    await browser.saveScreenshot(path.join(ARTIFACT_DIR, "quick-capture-unproved.png"));
    await browser.$("[data-testid=capture-start-new]").click();
    await browser.waitUntil(async () => (await captureText()).includes("Text kept for a new capture"), {
      timeout: 5_000, timeoutMsg: "Start a new capture did not explain itself",
    });
    await browser.$(".capture-title").click();
    await browser.keys(["Control", "Shift", "Enter"]);
    const refiled = await waitForFileText(homePath, text => text.includes(UNPROVED));
    if (refiled.split(UNPROVED).length !== 2) throw new Error("the new capture was filed more than once");
    if (!refiled.includes(OUTSIDE)) throw new Error("the new capture lost the text written outside");
    console.log("PASS: a capture dropped by taking the disk version stayed in the capture window, said it is unconfirmed, and a new capture filed it once");
  }
  console.log("PASS: a window-manager close request hid Quick Capture with its draft and the next --capture showed it again");
  console.log(`PASS: cold Quick Capture exposed a focused bullet and saved keyboard input without a click; dom=${JSON.stringify(domFocus)}`);
} catch (error) {
  try { await browser?.saveScreenshot(path.join(ARTIFACT_DIR, "failure.png")); } catch {}
  fs.writeFileSync(path.join(ARTIFACT_DIR, "failure.json"), JSON.stringify({
    testedBase: execFileSync("git", ["rev-parse", "HEAD"], { cwd: ROOT, encoding: "utf8" }).trim(),
    candidate: "working diff",
    journey: "scripts/e2e-capture.mjs",
    expected: "capture activates, saves once, and follows the selected task workflow across Settings, reopen and restart",
    observed: error?.message || String(error),
    classification: "ambiguous; inspect driver log and failure screenshot",
  }, null, 2));
  throw error;
} finally {
  try { await browser?.deleteSession(); } catch {}
  try { process.kill(-td.pid, "SIGKILL"); } catch {}
  try { if (wm) process.kill(-wm.pid, "SIGKILL"); } catch {}
  fs.closeSync(driverLog);
  fs.closeSync(wmLog);
}
