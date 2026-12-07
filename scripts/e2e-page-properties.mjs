// Real Tauri/WebKit and disk round-trip for GH #163. The literal reporter
// samples travel through page load -> page actions -> properties panel -> reactive store -> debounced
// native save; helper-only string tests cannot prove this boundary.
import { spawn, spawnSync } from "node:child_process";
import { remote } from "webdriverio";
import { setTimeout as sleep } from "node:timers/promises";
import fs from "node:fs";
import { editorSelector, editorText, withEditor, withEditors, selectEditor, blurEditor } from "./lib/e2e-block-editor.mjs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  startWebdriverApplication,
  stopWebdriverApplication,
  tauriCapabilities,
  webdriverServerArgs,
} from "./e2e-capabilities.mjs";
import { ensureMainWindow } from "./lib/e2e-main-window.mjs";
import { openPageByName } from "./lib/e2e-navigation.mjs";
import { waitForFileText } from "./e2e-file-poll.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const APP = process.env.TINE_APP || path.join(ROOT, process.platform === "win32" ? "target/release/tine.exe" : "target/release/tine");
const TD = process.env.TAURI_DRIVER || "tauri-driver";
const DRIVER = Number(process.env.E2E_DRIVER_PORT || 4592);
const NATIVE = Number(process.env.E2E_NATIVE_PORT || 4593);
const TMP = path.join(os.tmpdir(), `tine-page-properties-e2e-${process.pid}`);
const GRAPH = path.join(TMP, "graph");

fs.rmSync(TMP, { recursive: true, force: true });
for (const dir of ["pages", "journals", "logseq", "assets"]) fs.mkdirSync(`${GRAPH}/${dir}`, { recursive: true });
for (const dir of ["data", "config", "cache"]) fs.mkdirSync(`${TMP}/xdg/${dir}`, { recursive: true });
fs.writeFileSync(`${GRAPH}/logseq/config.edn`, "{}\n");
const detailed = [
  "alias:: Test Record",
  "ai-prompt:: [[Prompt-Test]]",
  "usage-frequency:: [[Frequency-High]]",
  "",
  "page-level:: [[Level-Two]]",
  "layout:: [[Layout-Top-Collapsed]]",
  "component-state:: [[Component-Wide]]",
  "",
  "timestamp:: 20250707092601",
  "observation-target:: [[Object-Test-Page]]",
  "external-impact::",
  "--:: --",
  "methods:: [[Method-A]] [[Method-B]]",
  "key-conclusion:: [[Conclusion-A]] [[Conclusion-B]]",
  "",
  "- Example content block",
  "",
].join("\n");
const simple = "A:: XX\r\nB:: XX\r\nC:: XX\r\n";
const deletion = "alias:: Delete Me\ncustom/key:: transient\n\n- Body survives\n";
fs.writeFileSync(`${GRAPH}/pages/Property detailed.md`, detailed);
fs.writeFileSync(`${GRAPH}/pages/Property simple.md`, simple);
const filterPage = "filters:: {}\nowner:: Reader\n\n- Body\n";
fs.writeFileSync(`${GRAPH}/pages/Property filters.md`, filterPage);
// The graph uses the legacy file-name format ({} config), so the namespace comes from title::.
fs.writeFileSync(`${GRAPH}/pages/Property filters child.md`, "title:: Property filters/Child\n\n- Child body\n");
fs.writeFileSync(`${GRAPH}/pages/Property deletion.md`, deletion);
// An Org page drawer with an entry named like its opener: removing that entry
// from the form must keep `:PROPERTIES:`, `:END:` and the other entry.
const orgDrawer = ":PROPERTIES:\n:ready: false\n:properties: true\n:END:\n\n* Body\n";
fs.writeFileSync(`${GRAPH}/pages/Property drawer.org`, orgDrawer);
// GH #210: a table block whose view is set before its title is typed, first on a
// page with no page properties.
const tableConfig = "tine.view:: table\n  tine.table-widths:: prop%3Atest=171";
fs.writeFileSync(`${GRAPH}/pages/Property table.md`, `- ${tableConfig}\n- Other block\n`);
// GH #210 F1: Enter at the start of a page's properties.
const headEnter = "tags:: reading\nicon:: 📚\n\n- Body block\n";
fs.writeFileSync(`${GRAPH}/pages/Property head enter.md`, headEnter);
// GH #210 F1 follow-up (D-20261019-H210F2): a keyboard move above the page properties.
const moveAbove = "tags:: reading\nicon:: 📚\n\n- First block\n- Second block\n";
fs.writeFileSync(`${GRAPH}/pages/Property move above.md`, moveAbove);
const now = new Date();
const journal = `${now.getFullYear()}_${String(now.getMonth() + 1).padStart(2, "0")}_${String(now.getDate()).padStart(2, "0")}`;
fs.writeFileSync(`${GRAPH}/journals/${journal}.md`, "- [[Property detailed]]\n- [[Property simple]]\n- [[Property deletion]]\n- [[Property table]]\n- [[Property head enter]]\n- [[Property move above]]\n- [[Property drawer]]\n");

const env = {
  ...process.env,
  TINE_GRAPH: GRAPH,
  XDG_DATA_HOME: `${TMP}/xdg/data`,
  XDG_CONFIG_HOME: `${TMP}/xdg/config`,
  XDG_CACHE_HOME: `${TMP}/xdg/cache`,
  APPDATA: path.join(TMP, "appdata"),
  LOCALAPPDATA: path.join(TMP, "localappdata"),
  WEBKIT_DISABLE_DMABUF_RENDERER: "1",
  WEBKIT_DISABLE_COMPOSITING_MODE: "1",
  LIBGL_ALWAYS_SOFTWARE: "1",
  GDK_BACKEND: "x11",
};

if (process.platform === "win32" && process.env.CI === "true") {
  spawnSync("taskkill", ["/IM", path.basename(APP), "/T", "/F"], { stdio: "ignore" });
}
const webviewTarget = await startWebdriverApplication(APP, env, NATIVE);
const log = fs.openSync(path.join(process.env.E2E_ARTIFACT_DIR || TMP, "tauri-driver.log"), "w");
const driverArgs = webdriverServerArgs(
  DRIVER,
  NATIVE,
  process.env.WEBKIT_DRIVER || "/usr/bin/WebKitWebDriver",
);
const driver = spawn(TD, driverArgs, {
  env: webviewTarget.env,
  stdio: ["ignore", log, log],
  detached: process.platform !== "win32",
});
await sleep(2500);
let browser;

async function openPageProperties() {
  await browser.$("[data-page-actions-trigger]").click();
  const item = await browser.$('[data-page-action-id="page-properties"]');
  await item.waitForExist({ timeout: 5_000 });
  await item.click();
  await browser.$(".page-props-panel").waitForExist({ timeout: 5_000 });
}

async function setPagePropertyField(label, value) {
  await openPageProperties();
  const index = await browser.execute((wanted) => {
    const fields = [...document.querySelectorAll(".page-props-panel .pp-field")];
    return fields.findIndex((field) => field.querySelector(".pp-label")?.textContent?.trim() === wanted);
  }, label);
  if (index < 0) throw new Error(`missing page property field ${label}`);
  const input = (await browser.$$(".page-props-panel .pp-field .pp-input"))[index];
  await input.setValue(value);
  await browser.keys("Enter");
  await browser.$(".page-props-panel").waitForExist({ reverse: true, timeout: 5_000 });
}

async function nativeTab({ shift = false } = {}) {
  const actions = shift
    ? [{ type: "keyDown", value: "\uE008" }, { type: "keyDown", value: "\uE004" }, { type: "keyUp", value: "\uE004" }, { type: "keyUp", value: "\uE008" }]
    : [{ type: "keyDown", value: "\uE004" }, { type: "keyUp", value: "\uE004" }];
  await browser.performActions([{ type: "key", id: "page-properties-keyboard", actions }]);
  await browser.releaseActions();
}

async function nativeSelectAll() {
  await browser.performActions([{
    type: "key",
    id: "page-properties-select-all",
    actions: [
      { type: "keyDown", value: "\uE009" },
      { type: "keyDown", value: "a" },
      { type: "keyUp", value: "a" },
      { type: "keyUp", value: "\uE009" },
    ],
  }]);
  await browser.releaseActions();
}

async function nativeArrowDown() {
  // The form traversal above uses a modifier-bearing W3C source. Reset every
  // remote input source before this semantic editor action: a leaked Shift
  // makes the editor correctly leave native selection navigation untouched.
  await browser.releaseActions();
  await browser.performActions([{
    type: "key",
    id: "page-properties-arrow-down",
    actions: [
      { type: "keyDown", value: "\uE015" },
      { type: "keyUp", value: "\uE015" },
    ],
  }]);
  await browser.releaseActions();
}

async function pageArrowDownCapsule(phase) {
  return withEditors(browser, ".page-blocks", (editors, failurePhase) => {
    const describeEditor = (editor) => {
      if (!editor) return null;
      const element = editor.element;
      const block = element.closest("[data-block-id]");
      const surface = element.closest("[data-pane-id], [data-sidebar-surface], [data-surface-id]");
      return {
        value: editor.value,
        selection: [editor.start, editor.end],
        blockId: block?.getAttribute("data-block-id") ?? null,
        surfaceId: surface?.getAttribute("data-pane-id")
          ?? surface?.getAttribute("data-sidebar-surface")
          ?? surface?.getAttribute("data-surface-id")
          ?? null,
      };
    };
    const active = document.activeElement;
    return {
      phase: failurePhase,
      preKey: window.__tinePageArrowDownPreKey ?? null,
      keyWitness: window.__tinePageArrowDownKeyWitness ?? null,
      active: {
        tag: active?.tagName ?? null,
        editor: describeEditor(editors.find(editor => editor.focused)),
      },
      editors: editors.map(describeEditor),
    };
  }, phase);
}

async function preparePageHeaderArrowDown(expectedValue) {
  return withEditor(browser, ".page-blocks", (header, expected) => {
    if (header) header.select(header.value.length);
    const active = document.activeElement;
    const preKey = {
      isPageHeader: active === header?.element,
      value: header?.focused ? header.value : null,
      selection: header?.focused ? [header.start, header.end] : null,
      expectedValue: expected,
      expectedSelection: [expected.length, expected.length],
    };
    window.__tinePageArrowDownPreKey = preKey;
    window.__tinePageArrowDownKeyWitness = null;
    document.addEventListener("keydown", (event) => {
      const target = event.target;
      const textarea = target === header?.element ? target : null;
      const block = textarea?.closest("[data-block-id]");
      const surface = textarea?.closest("[data-pane-id], [data-sidebar-surface], [data-surface-id]");
      const witness = {
        key: event.key,
        flags: {
          shift: event.shiftKey,
          ctrl: event.ctrlKey,
          alt: event.altKey,
          meta: event.metaKey,
          repeat: event.repeat,
          composing: event.isComposing,
          bubbles: event.bubbles,
          cancelable: event.cancelable,
        },
        target: textarea ? {
          value: header.value,
          blockId: block?.getAttribute("data-block-id") ?? null,
          surfaceId: surface?.getAttribute("data-pane-id")
            ?? surface?.getAttribute("data-sidebar-surface")
            ?? surface?.getAttribute("data-surface-id")
            ?? null,
        } : null,
      };
      queueMicrotask(() => {
        window.__tinePageArrowDownKeyWitness = { ...witness, defaultPrevented: event.defaultPrevented };
      });
    }, { capture: true, once: true });
    return preKey;
  }, expectedValue);
}

async function replaceHeaderLikeUser(editor, replacement, selection = null) {
  // WebdriverIO's setValue() first clears the editor as a separate WebDriver
  // command. Clearing an existing header and blurring is a real delete action,
  // so Tine correctly removes that transient editor before setValue() can issue
  // its second (send-keys) command. A user replaces text in one edit session:
  // select it, then type. Exercise that native sequence and prove there was no
  // artificial empty input between the two actions.
  await withEditor(browser, ".page-blocks", editor => {
    window.__tinePageHeaderInputTrace = [];
    editor?.element.addEventListener("input", (event) => {
      window.__tinePageHeaderInputTrace.push({
        inputType: event.inputType,
        data: event.data,
        value: editor.value,
      });
    }, { capture: true });
  });
  await editor.click();
  if (selection) {
    await selectEditor(browser, selection.start, selection.end, ".page-blocks");
  } else {
    await nativeSelectAll();
  }
  await editor.addValue(replacement);
  const trace = await browser.execute(() => window.__tinePageHeaderInputTrace ?? []);
  if (
    trace.length === 0
    || trace[0].data !== replacement[0]
    || trace[0].value === ""
    || trace.some((entry) => entry.value === "")
  ) {
    throw new Error(`native page-header replacement emitted an empty intermediate input: ${JSON.stringify(trace)}`);
  }
  return trace;
}

async function deleteHeaderLikeUser(editor) {
  await editor.click();
  await nativeSelectAll();
  await browser.keys(["Backspace"]);
  if (await editorText(browser, ".page-blocks") !== "") {
    throw new Error(`native page-header deletion did not empty the editor: ${JSON.stringify(await editorText(browser, ".page-blocks"))}`);
  }
  await blurEditor(browser, ".page-blocks");
  await editor.waitForExist({ reverse: true, timeout: 5_000 });
}

async function activePagePropertyControl() {
  return browser.execute(() => {
    const panel = document.querySelector(".page-props-panel");
    const active = document.activeElement;
    if (!panel || !active || !panel.contains(active)) return null;
    if (active.classList.contains("pp-input")) {
      return active.closest(".pp-field")?.querySelector(".pp-label")?.textContent?.trim() ?? null;
    }
    if (active.matches(".pp-bool input")) return active.closest(".pp-field")?.querySelector(".pp-label")?.textContent?.trim() ?? null;
    return active.classList.contains("pp-done") ? "Done" : null;
  });
}

async function exerciseNativeFormTabTraversal(aliasValue) {
  // Pointer-open the actual routed named-page panel; the key actions below are
  // W3C native actions, not synthetic DOM events, so WebKit performs its focus
  // default action if the capture handler leaves it alone.
  await openPageProperties();
  const aliases = (await browser.$$(".page-props-panel .pp-input"))[0];
  await aliases.click();
  await aliases.setValue(aliasValue);

  await nativeTab();
  if (await activePagePropertyControl() !== "Tags") {
    throw new Error(`native Tab did not leave Aliases for Tags; active=${JSON.stringify(await activePagePropertyControl())}`);
  }
  await waitForFileText(
    `${GRAPH}/pages/Property detailed.md`,
    (text) => text.includes(`alias:: ${aliasValue}`),
    { timeoutMs: 10_000 },
  );

  await nativeTab({ shift: true });
  if (await activePagePropertyControl() !== "Aliases") {
    throw new Error(`native Shift+Tab did not return to Aliases; active=${JSON.stringify(await activePagePropertyControl())}`);
  }

  // Every user-editable property and the add-row participate in native form
  // traversal. Derive the controls from this panel rather than assuming that
  // the five presets are its entire contents (GH #164).
  const tabState = () => browser.execute(() => {
    const panel = document.querySelector(".page-props-panel");
    const controls = [...panel.querySelectorAll("input, button")]
      .filter((control) => !control.disabled && control.tabIndex >= 0);
    return {
      active: controls.indexOf(document.activeElement),
      done: controls.findIndex((control) => control.classList.contains("pp-done")),
      labels: controls.map((control) => control.getAttribute("title")
        || control.closest(".pp-field")?.querySelector(".pp-label")?.textContent?.trim()
        || control.textContent?.trim()),
    };
  });
  const initial = await tabState();
  if (initial.active !== 0 || initial.done !== initial.labels.length - 1) {
    throw new Error(`property form did not expose Aliases through Done: ${JSON.stringify(initial)}`);
  }
  for (let expected = 1; expected <= initial.done; expected++) {
    await nativeTab();
    const state = await tabState();
    if (state.active !== expected) {
      throw new Error(`native Tab did not reach property control ${initial.labels[expected]}: ${JSON.stringify(state)}`);
    }
  }
  // Done owns native focus after traversal; activate it from the keyboard.
  await browser.keys(["Enter"]);
  await browser.$(".page-props-panel").waitForExist({ reverse: true, timeout: 5_000 });
}

try {
  browser = await remote({
    hostname: "127.0.0.1",
    port: DRIVER,
    path: "/",
    logLevel: "error",
    connectionRetryCount: 1,
    connectionRetryTimeout: 60_000,
    capabilities: tauriCapabilities(APP, "default", process.platform, webviewTarget.debuggerAddress),
  });
  await ensureMainWindow(browser);
  // This fixture starts on today's journal so it has a durable navigation
  // source for the seeded pages. Journals render blocks (and a journal title),
  // not a named-page `.page-title`; waiting for the latter prevented navigation
  // from ever exercising the routed page-properties journey on WebView2.
  await browser.$(".ls-block, .journal-title, .page-title").waitForExist({ timeout: 20_000 });
  // GH #730/#738: the page header hides filters, raw editing retains it,
  // and the Hierarchy title supports native keyboard disclosure.
  await openPageByName(browser, "Property filters", { entry: process.platform === "win32" ? "button" : "shortcut" });
  const filterKeys = await browser.$$(".page-properties .prop-key").map(async el => el.getText());
  if (JSON.stringify(filterKeys) !== JSON.stringify(["owner"])) throw new Error(`unexpected filter page keys: ${JSON.stringify(filterKeys)}`);
  await browser.$(".page-properties .prop-row").click();
  const filterEditor = await browser.$(editorSelector(".page-blocks"));
  await filterEditor.waitForExist({ timeout: 5_000 });
  if (!(await editorText(browser, ".page-blocks")).includes("filters:: {}")) throw new Error("raw header editor lost filters");
  await blurEditor(browser, ".page-blocks");
  const hierarchyTitle = await browser.$(".page-hierarchy button[aria-expanded]");
  await hierarchyTitle.waitForExist({ timeout: 5_000 });
  if (await hierarchyTitle.getAttribute("aria-expanded") !== "true") throw new Error("Hierarchy did not start expanded");
  await hierarchyTitle.click();
  if ((await browser.$$(".page-hierarchy .ns-hier-row")).length) throw new Error("Hierarchy did not fold");
  await browser.keys("Enter");
  await browser.$(".page-hierarchy .ns-hier-row").waitForExist({ timeout: 5_000 });
  await browser.keys(" ");
  if ((await browser.$$(".page-hierarchy .ns-hier-row")).length) throw new Error("Space did not fold Hierarchy");
  if (fs.readFileSync(`${GRAPH}/pages/Property filters.md`, "utf8") !== filterPage) throw new Error("display/edit entry changed filter page bytes");
  await openPageByName(browser, "Property detailed", { entry: process.platform === "win32" ? "button" : "shortcut" });
  await exerciseNativeFormTabTraversal("Test Record, Alternate");
  const customRow = await browser.execute(() => {
    const rows = [...document.querySelectorAll(".page-properties .prop-row")];
    const row = rows.find((element) => element.querySelector(".prop-key")?.textContent?.trim() === "ai-prompt");
    if (!row) return false;
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if (!customRow) throw new Error("missing rendered custom page property authoring target");
  let headerEditor = await browser.$(editorSelector(".page-blocks"));
  await headerEditor.waitForExist({ timeout: 5_000 });
  const originalHeader = await editorText(browser, ".page-blocks");
  // A Markdown page's properties are Logseq's: the first run of property
  // lines, up to the first blank line (d62e4203e, REG-CM-HEADER-BOUNDARY; mldoc
  // oracle row `a:: x\n\nb:: y` in crates/tine-outline/src/page_preamble/og_page_header.json).
  // The reporter's later groups are the page's opening text: shown in their own
  // row below the header, never folded into the header editor or dropped.
  const firstGroup = "alias:: Test Record, Alternate\nai-prompt:: [[Prompt-Test]]\nusage-frequency:: [[Frequency-High]]";
  if (originalHeader !== firstGroup) {
    throw new Error(`page-header ordinary editor did not hold exactly the first property group: ${JSON.stringify(originalHeader)}`);
  }
  const openingText = await browser.execute((name) => document
    .querySelector(`.page-blocks [data-page-preamble="${CSS.escape(name)}"]`)?.textContent ?? null, "Property detailed");
  const openingWords = [
    "page-level", "Level-Two", "layout", "Layout-Top-Collapsed", "component-state", "Component-Wide",
    "timestamp", "20250707092601", "observation-target", "Object-Test-Page", "external-impact",
    "methods", "Method-A", "Method-B", "key-conclusion", "Conclusion-A", "Conclusion-B",
  ];
  const missingOpening = openingWords.filter((word) => !openingText?.includes(word));
  if (missingOpening.length) {
    throw new Error(`opening-text row lost later property groups: ${JSON.stringify({ missingOpening, openingText })}`);
  }
  // While the header is edited, the opening text is not read as a header again
  // (D-20261119-PG): no later key in the properties box, and the header editor
  // stays above the opening-text row.
  const duringEdit = await browser.execute((name, selector) => {
    const keys = [...document.querySelectorAll(".page-properties .prop-key")].map((key) => key.textContent?.trim());
    const editor = document.querySelector(selector);
    const row = document.querySelector(`.page-blocks [data-page-preamble="${CSS.escape(name)}"]`);
    return { keys, editorFirst: !!editor && !!row && !!(editor.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING) };
  }, "Property detailed", editorSelector(".page-blocks"));
  if (duringEdit.keys.some((key) => ["page-level", "timestamp"].includes(key)) || !duringEdit.editorFirst) {
    throw new Error(`header edit re-read the opening text: ${JSON.stringify(duringEdit)}`);
  }
  const editedHeader = originalHeader.replace("ai-prompt:: [[Prompt-Test]]", "ai-prompt:: [[Prompt-Edited]]");
  const oldPromptStart = originalHeader.indexOf("Prompt-Test");
  const replacementTrace = await replaceHeaderLikeUser(headerEditor, "Prompt-Edited", {
    start: oldPromptStart,
    end: oldPromptStart + "Prompt-Test".length,
  });
  if ((await editorText(browser, ".page-blocks")) !== editedHeader) {
    throw new Error(`native page-header replacement did not preserve the intended value: ${JSON.stringify({ replacementTrace, actual: await editorText(browser, ".page-blocks") })}`);
  }
  const arrowDownPreKey = await preparePageHeaderArrowDown(editedHeader);
  if (
    !arrowDownPreKey.isPageHeader
    || arrowDownPreKey.value !== editedHeader
    || arrowDownPreKey.selection?.[0] !== editedHeader.length
    || arrowDownPreKey.selection?.[1] !== editedHeader.length
  ) {
    throw new Error(JSON.stringify(await pageArrowDownCapsule("pre-key")));
  }
  try {
    await nativeArrowDown();
    await browser.waitUntil(() => withEditor(browser, ".page-blocks", active => {
      return active?.focused && active.value === "Example content block";
    }), {
      timeout: 5_000,
    });
  } catch {
    throw new Error(JSON.stringify(await pageArrowDownCapsule("post-key")));
  }
  await selectEditor(browser, 2, 2, ".page-blocks");
  await browser.keys(["ArrowUp"]);
  await browser.waitUntil(async () => (await editorText(browser, ".page-blocks")).includes("Prompt-Edited"), {
    timeout: 5_000,
    timeoutMsg: "Arrow Up did not cross from the first body block back into the page header",
  });
  await blurEditor(browser, ".page-blocks");
  const detailedAfter = await waitForFileText(
    `${GRAPH}/pages/Property detailed.md`,
    (text) => text.includes("alias:: Test Record, Alternate") && text.includes("ai-prompt:: [[Prompt-Edited]]"),
    { timeoutMs: 10_000 },
  );
  const detailedExpected = detailed
    .replace("alias:: Test Record", "alias:: Test Record, Alternate")
    .replace("ai-prompt:: [[Prompt-Test]]", "ai-prompt:: [[Prompt-Edited]]");
  // The header-edit save leaves every byte of the opening text (groups 2 and 3) as it was.
  if (detailedAfter !== detailedExpected) {
    throw new Error(`detailed page changed outside the edited line\nEXPECTED:\n${detailedExpected}\nACTUAL:\n${detailedAfter}`);
  }

  await openPageByName(browser, "Property simple", { entry: process.platform === "win32" ? "button" : "shortcut" });
  await setPagePropertyField("Icon", "★");
  const simpleAfter = await waitForFileText(
    `${GRAPH}/pages/Property simple.md`,
    (text) => text.includes("icon:: ★"),
    { timeoutMs: 10_000 },
  );
  const simpleExpected = "icon:: ★\r\nA:: XX\r\nB:: XX\r\nC:: XX\r\n";
  if (simpleAfter !== simpleExpected) {
    throw new Error(`simple CRLF page changed outside OG's prepended property line\nEXPECTED:\n${JSON.stringify(simpleExpected)}\nACTUAL:\n${JSON.stringify(simpleAfter)}`);
  }
  const lines = simpleAfter.trimEnd().split(/\r?\n/);
  if (lines.some((line) => /^\s*-\s/.test(line) || /^\s{2,}\S/.test(line))) {
    throw new Error(`header properties became outline content: ${JSON.stringify(lines)}`);
  }
  if (!lines.includes("A:: XX") || !lines.includes("B:: XX") || !lines.includes("C:: XX") || !lines.includes("icon:: ★")) {
    throw new Error(`simple page properties were lost or merged: ${JSON.stringify(lines)}`);
  }
  await openPageByName(browser, "Property drawer", { entry: process.platform === "win32" ? "button" : "shortcut" });
  await openPageProperties();
  const drawerField = await browser.execute(() => [...document.querySelectorAll(".page-props-panel .pp-field")]
    .findIndex((field) => field.querySelector(".pp-label")?.textContent?.trim() === "properties"));
  if (drawerField < 0) throw new Error("missing the Org drawer's properties field");
  await (await browser.$$(".page-props-panel .pp-field"))[drawerField].$(".pp-remove").click();
  const drawerAfter = await waitForFileText(
    `${GRAPH}/pages/Property drawer.org`,
    (text) => !text.includes(":properties: true"),
    { timeoutMs: 10_000 },
  );
  const drawerExpected = orgDrawer.replace(":properties: true\n", "");
  if (drawerAfter !== drawerExpected) {
    throw new Error(`removing the properties entry changed the drawer\nEXPECTED:\n${JSON.stringify(drawerExpected)}\nACTUAL:\n${JSON.stringify(drawerAfter)}`);
  }
  await browser.keys("Escape");
  await browser.$(".page-props-panel").waitForExist({ reverse: true, timeout: 5_000 });
  await openPageByName(browser, "Property detailed", { entry: process.platform === "win32" ? "button" : "shortcut" });
  const reopenedCustom = await browser.execute(() => [...document.querySelectorAll(".page-properties .prop-row")]
    .find((row) => row.querySelector(".prop-key")?.textContent?.trim() === "ai-prompt")
    ?.querySelector(".prop-value")?.textContent?.trim() ?? null);
  if (!reopenedCustom?.includes("Prompt-Edited")) {
    throw new Error(`reopened page did not parse the edited custom header: ${JSON.stringify(reopenedCustom)}`);
  }
  await openPageByName(browser, "Property deletion", { entry: process.platform === "win32" ? "button" : "shortcut" });
  const deleteTarget = await browser.execute(() => {
    const rows = [...document.querySelectorAll(".page-properties .prop-row")];
    const row = rows.find((element) => element.querySelector(".prop-key")?.textContent?.trim() === "custom/key");
    if (!row) return false;
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if (!deleteTarget) throw new Error("missing rendered page-header deletion target");
  headerEditor = await browser.$(editorSelector(".page-blocks"));
  await headerEditor.waitForExist({ timeout: 5_000 });
  const selectAllTrace = await replaceHeaderLikeUser(headerEditor, "alias:: Delete Me Later");
  if ((await editorText(browser, ".page-blocks")) !== "alias:: Delete Me Later") {
    throw new Error(`Ctrl+A page-header replacement did not preserve the intended value: ${JSON.stringify({ traceLength: selectAllTrace.length, actual: await editorText(browser, ".page-blocks") })}`);
  }
  await blurEditor(browser, ".page-blocks");
  const replacementAfter = await waitForFileText(
    `${GRAPH}/pages/Property deletion.md`,
    (text) => text.startsWith("alias:: Delete Me Later\n\n"),
    { timeoutMs: 10_000 },
  );
  if (replacementAfter !== "alias:: Delete Me Later\n\n- Body survives\n") {
    throw new Error(`Ctrl+A page-header replacement changed body bytes: ${JSON.stringify(replacementAfter)}`);
  }
  await openPageByName(browser, "Property deletion", { entry: process.platform === "win32" ? "button" : "shortcut" });
  const replacedTarget = await browser.execute(() => {
    const row = [...document.querySelectorAll(".page-aliases, .page-properties .prop-row")]
      .find((element) => element.textContent?.includes("Delete Me Later"));
    if (!row) return false;
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if (!replacedTarget) throw new Error("missing replaced page-header deletion target");
  headerEditor = await browser.$(editorSelector(".page-blocks"));
  await headerEditor.waitForExist({ timeout: 5_000 });
  await deleteHeaderLikeUser(headerEditor);
  const deletionAfter = await waitForFileText(
    `${GRAPH}/pages/Property deletion.md`,
    (text) => !text.includes("alias::") && !text.includes("custom/key::"),
    { timeoutMs: 10_000 },
  );
  if (deletionAfter !== "- Body survives\n") {
    throw new Error(`deleting the page header changed body bytes: ${JSON.stringify(deletionAfter)}`);
  }
  await openPageByName(browser, "Property deletion", { entry: process.platform === "win32" ? "button" : "shortcut" });
  if ((await browser.$$(".page-properties .prop-row")).length !== 0) {
    throw new Error("deleted page-header properties reappeared after real-app reopen");
  }
  // GH #210: the table block stays a block through a save, and its title (typed
  // next) neither raises the page-header toast nor stops the page saving.
  await openPageByName(browser, "Property table", { entry: process.platform === "win32" ? "button" : "shortcut" });
  // The title-less table block is an ordinary block (no page-properties row).
  const openTableBlock = () => browser.execute(() => {
    const content = document.querySelector(".page-blocks .ls-block .block-content");
    if (!content) return false;
    content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if ((await browser.$$(".page-properties .prop-row")).length !== 0) {
    throw new Error("the table block was shown as page properties");
  }
  if (!await openTableBlock()) throw new Error("missing rendered first-bullet table block");
  headerEditor = await browser.$(editorSelector(".page-blocks"));
  await headerEditor.waitForExist({ timeout: 5_000 });
  const tableHeader = await editorText(browser, ".page-blocks");
  const widthAt = tableHeader.indexOf("171");
  await replaceHeaderLikeUser(headerEditor, "200", { start: widthAt, end: widthAt + 3 });
  await blurEditor(browser, ".page-blocks");
  const tableSaved = await waitForFileText(
    `${GRAPH}/pages/Property table.md`,
    (text) => text.includes("prop%3Atest=200"),
    { timeoutMs: 10_000 },
  );
  if (!tableSaved.startsWith("- tine.view:: table") || !tableSaved.includes("- Other block")) {
    throw new Error(`the table block was rewritten as page properties: ${JSON.stringify(tableSaved)}`);
  }
  if (!await openTableBlock()) throw new Error("missing table block for the title edit");
  headerEditor = await browser.$(editorSelector(".page-blocks"));
  await headerEditor.waitForExist({ timeout: 5_000 });
  // The reporter typed the title on its own line above the config: text at
  // offset 0, then Shift+Enter (a newline inside the block, not a new block).
  // (browser.keys goes to the focused editor without moving its caret, unlike
  // addValue, which jumps a collapsed caret to the end.)
  await headerEditor.click();
  await browser.keys(["Control", "Home"]);
  await browser.keys("test table");
  await browser.keys(["Shift", "Enter"]);
  await blurEditor(browser, ".page-blocks");
  const titled = await waitForFileText(
    `${GRAPH}/pages/Property table.md`,
    (text) => text.startsWith("- test table\n  tine.view:: table"),
    { timeoutMs: 10_000 },
  );
  if (!titled.includes("- Other block")) throw new Error(`the table page lost its other block: ${JSON.stringify(titled)}`);
  const tableToasts = await browser.execute(() => [...document.querySelectorAll(".toast-error .toast-msg")].map((node) => node.textContent ?? ""));
  if (tableToasts.length) throw new Error(`typing a table block's title raised an error toast: ${JSON.stringify(tableToasts)}`);
  await browser.$(".page-blocks .sheet-table").waitForExist({
    timeout: 5_000,
    timeoutMsg: "the titled table block no longer renders as a table",
  });
  // GH #210 F1: click the page properties, caret to the start, Enter. OG takes
  // it as a newline in the properties field and its save drops it; before the
  // fix the page stopped saving (the header draft started with a blank line,
  // or a split put an empty block above it, which the store refuses). The
  // page's later edits must still reach the disk.
  await openPageByName(browser, "Property head enter", { entry: process.platform === "win32" ? "button" : "shortcut" });
  const headTarget = await browser.execute(() => {
    const row = [...document.querySelectorAll(".page-properties .prop-row")]
      .find((element) => element.querySelector(".prop-key")?.textContent?.trim() === "tags");
    if (!row) return false;
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if (!headTarget) throw new Error("missing rendered page-properties row on the head-enter page");
  headerEditor = await browser.$(editorSelector(".page-blocks"));
  await headerEditor.waitForExist({ timeout: 5_000 });
  await headerEditor.click();
  await browser.keys(["Control", "Home"]);
  await browser.keys(["Enter"]);
  const afterEnter = await withEditors(browser, ".page-blocks", editors => ({
    editors: editors.map((t) => t.value),
    blocks: [...document.querySelectorAll(".page-blocks .ls-block")].length,
  }));
  if (afterEnter.editors.length !== 1 || afterEnter.editors[0] !== "\ntags:: reading\nicon:: 📚") {
    throw new Error(`Enter at the start of the page properties did not stay a newline in them: ${JSON.stringify(afterEnter)}`);
  }
  await blurEditor(browser, ".page-blocks");
  // A later edit on the same page: the body block.
  const openBody = await browser.execute(() => {
    const block = [...document.querySelectorAll(".page-blocks .ls-block")]
      .find((element) => element.textContent?.includes("Body block"));
    const content = block?.querySelector(".block-content");
    if (!content) return false;
    content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if (!openBody) throw new Error("missing body block on the head-enter page");
  const bodyEditor = await browser.$(editorSelector(".page-blocks"));
  await bodyEditor.waitForExist({ timeout: 5_000 });
  await browser.keys(["Control", "End"]);
  await browser.keys(" edited");
  await blurEditor(browser, ".page-blocks");
  const headSaved = await waitForFileText(
    `${GRAPH}/pages/Property head enter.md`,
    (text) => text.includes("- Body block edited"),
    { timeoutMs: 10_000 },
  );
  if (headSaved !== "tags:: reading\nicon:: 📚\n\n- Body block edited\n") {
    throw new Error(`Enter at the start of the page properties changed the page: ${JSON.stringify(headSaved)}`);
  }
  const headToasts = await browser.execute(() => [...document.querySelectorAll(".toast-error .toast-msg")].map((node) => node.textContent ?? ""));
  if (headToasts.length) throw new Error(`Enter at the start of the page properties raised an error toast: ${JSON.stringify(headToasts)}`);
  // `icon::` decorates the title and is not a header row (OG
  // hidden-editable-page-properties, VT3), so the header is the tags row.
  const headerKeys = await browser.execute(() => [...document.querySelectorAll(".page-properties .prop-row .prop-key")]
    .map((key) => key.textContent));
  if (JSON.stringify(headerKeys) !== JSON.stringify(["tags"])) {
    throw new Error(`the page properties no longer render as the page header after Enter at their start: ${JSON.stringify(headerKeys)}`);
  }
  // GH #210 F1 follow-up (D-20261019-H210F2): Alt+Shift+Up on the first block
  // under the page properties is refused (it would put a block above them, which
  // the store refuses to save). The refusal says so with a plain info toast,
  // leaves the file alone, and the page still saves a later edit.
  await openPageByName(browser, "Property move above", { entry: process.platform === "win32" ? "button" : "shortcut" });
  // The properties become the page's first block once they have been opened for
  // editing (before that they are not part of the outline and there is nothing
  // above the first block to move past).
  const openedProps = await browser.execute(() => {
    const row = [...document.querySelectorAll(".page-properties .prop-row")]
      .find((element) => element.querySelector(".prop-key")?.textContent?.trim() === "tags");
    if (!row) return false;
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if (!openedProps) throw new Error("missing rendered page-properties row on the move-above page");
  await (await browser.$(editorSelector(".page-blocks"))).waitForExist({ timeout: 5_000 });
  await blurEditor(browser, ".page-blocks");
  const openFirst = await browser.execute(() => {
    const block = [...document.querySelectorAll(".page-blocks .ls-block")]
      .find((element) => element.textContent?.includes("First block"));
    const content = block?.querySelector(".block-content");
    if (!content) return false;
    content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    return true;
  });
  if (!openFirst) throw new Error("missing first block on the move-above page");
  const firstEditor = await browser.$(editorSelector(".page-blocks"));
  await firstEditor.waitForExist({ timeout: 5_000 });
  await browser.releaseActions();
  await browser.performActions([{
    type: "key",
    id: "page-properties-move-up",
    actions: [
      { type: "keyDown", value: "" },
      { type: "keyDown", value: "" },
      { type: "keyDown", value: "" },
      { type: "keyUp", value: "" },
      { type: "keyUp", value: "" },
      { type: "keyUp", value: "" },
    ],
  }]);
  await browser.releaseActions();
  await browser.waitUntil(async () => browser.execute(() => [...document.querySelectorAll(".toast-info .toast-msg")]
    .some((node) => node.textContent === "Page properties stay at the top of the page")), {
    timeout: 5_000,
    timeoutMsg: "no toast after moving a block above the page properties",
  });
  const moveToasts = await browser.execute(() => [...document.querySelectorAll(".toast .toast-msg")].map((node) => ({
    text: node.textContent ?? "",
    kind: node.closest(".toast")?.className ?? "",
  })));
  const whyToasts = moveToasts.filter((toast) => toast.text === "Page properties stay at the top of the page");
  if (whyToasts.length !== 1 || !whyToasts[0].kind.includes("toast-info") || moveToasts.some((toast) => toast.kind.includes("toast-error"))) {
    throw new Error(`moving a block above the page properties did not raise the plain info toast: ${JSON.stringify(moveToasts)}`);
  }
  // The tags row only: `icon::` decorates the title (VT3, as above).
  const moveProps = await browser.execute(() => [...document.querySelectorAll(".page-properties .prop-row .prop-key")]
    .map((key) => key.textContent));
  if (JSON.stringify(moveProps) !== JSON.stringify(["tags"])) {
    throw new Error(`the page properties are no longer the page header after the refused move: ${JSON.stringify(moveProps)}`);
  }
  await nativeTab();
  await browser.waitUntil(async () => browser.execute(() => [...document.querySelectorAll(".toast-info .toast-msg")]
    .some(node => node.textContent === "A block can't be indented under the page properties")), {
    timeout: 5_000, timeoutMsg: "Tab under page properties did not explain the indent refusal",
  });
  await browser.keys(["Control", "End"]);
  await browser.keys(" edited");
  await blurEditor(browser, ".page-blocks");
  const moveSaved = await waitForFileText(
    `${GRAPH}/pages/Property move above.md`,
    (text) => text.includes("- First block edited"),
    { timeoutMs: 10_000 },
  );
  if (moveSaved !== "tags:: reading\nicon:: 📚\n\n- First block edited\n- Second block\n") {
    throw new Error(`the refused move above the page properties changed the page: ${JSON.stringify(moveSaved)}`);
  }
  // GH #317: notes are available even when a sections page replaces config queries.
  // The title format names one day (so it is in use) and has an unsupported part (`ww`).
  fs.writeFileSync(`${GRAPH}/pages/Journal sections.md`, "tine.journal-sections:: true\n\n- My sections\n");
  fs.writeFileSync(`${GRAPH}/logseq/config.edn`, '{:journal/page-title-format "yyyy-MM-dd-ww" :journal/file-name-format "yyyy_MM_dd"}\n');
  await browser.$('button[title^="Settings"]').click();
  await browser.$(".settings-modal").waitForExist({ timeout: 5_000 });
  await browser.execute(() => [...document.querySelectorAll(".settings-nav-item")].find(n => n.textContent?.trim() === "Journals")?.click());
  const notes = () => browser.execute(() => [...document.querySelectorAll(".settings-modal .config-diagnostic")].map(n => n.textContent));
  await browser.waitUntil(async () => (await notes()).some(n => n.includes(":journal/page-title-format") && n.includes("ww")), {
    timeout: 15_000, timeoutMsg: "Settings did not show the backend journal pattern note",
  });
  await browser.waitUntil(() => browser.execute(() => [...document.querySelectorAll(".settings-hint")]
    .some(n => n.textContent?.includes("Today's sections are defined"))), { timeout: 15_000 });
  await browser.execute(() => {
    const select = [...document.querySelectorAll(".settings-modal select")].find(s => s.value === "yyyy-MM-dd-ww");
    if (!select) throw new Error("missing journal title format picker");
    select.value = "yyyy-MM-dd";
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await waitForFileText(`${GRAPH}/logseq/config.edn`, text => text.includes('"yyyy-MM-dd"'), { timeoutMs: 10_000 });
  await browser.waitUntil(async () => (await notes()).length === 0, { timeout: 10_000, timeoutMsg: "Settings kept the old note after choosing a supported format" });
  fs.writeFileSync(`${GRAPH}/logseq/config.edn`, '{:journal/page-title-format "yyyy-MM-dd" :journal/file-name-format "yyyy_ww"}\n');
  await browser.waitUntil(async () => (await notes()).some(n => n.includes(":journal/file-name-format") && n.includes("ww")), {
    timeout: 15_000, timeoutMsg: "Settings did not update the file format note after an external config edit",
  });
  // A title format that names no day is refused: the default titles apply, Settings says why, and the
  // refused pattern, being unused, gets no unsupported-part note.
  fs.writeFileSync(`${GRAPH}/logseq/config.edn`, '{:journal/page-title-format "yyyy-ww" :journal/file-name-format "yyyy_ww"}\n');
  await browser.waitUntil(async () => {
    const current = await notes();
    return current.some(n => n.includes("is missing a month or a day of the month. Tine is using MMM do, yyyy."))
      && current.some(n => n.includes(":journal/file-name-format") && n.includes("ww"))
      && !current.some(n => n.includes(":journal/page-title-format"));
  }, { timeout: 15_000, timeoutMsg: "Settings did not explain the refused day-less title format after an external config edit" });
  console.log(`PASS: page-header click/edit/navigation, native replacements (${replacementTrace.length}+${selectAllTrace.length} input events), deletion, disk bytes, real-app reopen, distinct Tab refusal, and live Settings journal pattern notes and refusal`);
} catch (error) {
  const artifacts = process.env.E2E_ARTIFACT_DIR || TMP;
  try { await browser?.saveScreenshot(path.join(artifacts, "page-properties-failure.png")); } catch {}
  try {
    const body = await browser?.execute(() => document.body.innerText);
    fs.writeFileSync(path.join(artifacts, "page-properties-failure.txt"), `${error}\n\n${body ?? "No webview body available"}\n`);
  } catch {}
  throw error;
} finally {
  try { await browser?.deleteSession(); } catch {}
  if (process.platform === "win32") {
    spawnSync("taskkill", ["/PID", String(driver.pid), "/T", "/F"], { stdio: "ignore" });
    if (process.env.CI === "true") {
      spawnSync("taskkill", ["/IM", path.basename(APP), "/T", "/F"], { stdio: "ignore" });
    }
  } else try { process.kill(-driver.pid, "SIGKILL"); } catch {}
  stopWebdriverApplication(webviewTarget);
  fs.closeSync(log);
}
