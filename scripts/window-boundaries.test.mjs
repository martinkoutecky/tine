// The window module boundaries in .dependency-cruiser.cjs catch every form of a deep import.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const cli = path.join(root, "node_modules/dependency-cruiser/bin/dependency-cruiser.mjs");

function violations(files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "window-boundaries-"));
  try {
    fs.writeFileSync(path.join(dir, "tsconfig.json"), "{}");
    for (const [file, text] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
      fs.writeFileSync(path.join(dir, file), text);
    }
    let out;
    try {
      out = execFileSync(process.execPath, [cli, "src", "--config", path.join(root, ".dependency-cruiser.cjs"),
        "--output-type", "json"], { cwd: dir, encoding: "utf8" });
    } catch (error) {
      out = error.stdout;
    }
    return JSON.parse(out).summary.violations.map((v) => `${v.rule.name}: ${v.from} -> ${v.to}`).sort();
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

const documentFolder = {
  "src/document/index.ts": 'export { a } from "./a";\n',
  "src/document/clipboardSlot.ts": "export const publish = 1;\n",
  "src/document/a.ts": "export const a = 1;\nexport type A = number;\n",
  "src/document/b.ts": "export const b = 2;\n",
  "src/document/c.ts": "export const c = 3;\n",
  "src/document/d.ts": "export const d = 4;\n",
  "src/document/e.ts": "export const e = 5;\n",
};

test("src/document is entered through its index only, by every import form", () => {
  assert.deepEqual(violations({
    ...documentFolder,
    "src/through-index.ts": 'import { a } from "./document";\nexport const x = a;\n',
    "src/actions/clipboard.ts": 'import { publish } from "../document/clipboardSlot";\nexport const p = publish;\n',
    "src/document/inside.ts": 'import { b } from "./b";\nexport const y = b;\n',
    "src/mock.ts": 'export { c } from "./document/c";\n',
    "src/deep.test.ts": 'export { c } from "./document/c";\n',
  }), []);
  assert.deepEqual(violations({
    ...documentFolder,
    "src/deep.ts": [
      'import * as a from "./document/a";',
      'import type { A } from "./document/a";',
      'export * from "./document/b";',
      'export type C = typeof import("./document/c");',
      'export const lazy = () => import("./document/d");',
      'export { e } from "./document/e";',
      'import { publish } from "./document/clipboardSlot";',
      "export const z: A = a.a + publish;",
    ].join("\n"),
  }), [
    "document-clipboard-slot-only: src/deep.ts -> src/document/clipboardSlot.ts",
    ...["a", "b", "c", "d", "e"].map((f) => `document-index-only: src/deep.ts -> src/document/${f}.ts`),
  ]);
});

test("src/prefs is entered through its doors only, keeps its storage leaf pure, and keeps controllers clean", () => {
  const prefs = {
    "src/toasts.ts": 'import { msg } from "./i18n";\nexport const toast = msg;\n',
    "src/i18n/index.ts": "export const msg = 1;\n",
    "src/ui.ts": "export const ui = 1;\n",
    "src/document/index.ts": "export const doc = 1;\n",
    "src/prefs/index.ts": 'import { toast } from "../toasts";\nimport { msg } from "../i18n";\nexport { table } from "./settingsFile";\nexport const x = [toast, msg];\n',
    "src/prefs/settingsFile.ts": "export const table = 1;\n",
    "src/prefs/state.ts": 'export { flag } from "./flag";\n',
    "src/prefs/flag.ts": "export const flag = true;\n",
    "src/prefs/settingsForm.ts": 'export { Field } from "./view/settingsField";\n',
    "src/prefs/view/settingsField.tsx": "export const Field = 1;\n",
    "src/prefs/view/Settings.tsx": "export const Settings = 1;\n",
    "src/prefs/door.test.ts": 'import { ui } from "../ui";\nexport const y = ui;\n',
    "src/components/WindowOverlays.tsx": 'export const Settings = () => import("../prefs/view/Settings");\n',
    "src/owner.ts": 'import { table } from "./prefs";\nimport { flag } from "./prefs/state";\nimport { Field } from "./prefs/settingsForm";\nexport const z = [table, flag, Field];\n',
  };
  assert.deepEqual(violations(prefs), []);
  assert.deepEqual(violations({
    ...prefs,
    "src/prefs/index.ts": 'import { ui } from "../ui";\nimport "solid-js";\nexport const x = ui;\n',
    "src/prefs/flag.ts": 'import { doc } from "../document";\nexport const flag = doc;\n',
    "src/deep.ts": 'export { flag } from "./prefs/flag";\nexport { Settings } from "./prefs/view/Settings";\n',
  }), [
    "prefs-controllers-clean: src/prefs/flag.ts -> src/document/index.ts",
    "prefs-entry-only: src/deep.ts -> src/prefs/flag.ts",
    "prefs-leaf: src/prefs/index.ts -> solid-js",
    "prefs-leaf: src/prefs/index.ts -> src/ui.ts",
    "prefs-settings-overlays-only: src/deep.ts -> src/prefs/view/Settings.tsx",
  ]);
});

test("src/navigation is entered through its doors only, and its leaf stays clean", () => {
  const navigation = {
    "src/windowRealm.ts": "export const w = 1;\n",
    "src/ui.ts": "export const ui = 1;\n",
    "src/navigation/index.ts": 'export { open } from "./open";\n',
    "src/navigation/leaf.ts": 'export { route } from "./routeTypes";\n',
    "src/navigation/views.ts": 'export { Dialog } from "./Dialog";\nexport { view } from "./inside";\n',
    "src/navigation/Dialog.tsx": "export const Dialog = () => null;\n",
    "src/navigation/routeTypes.ts": 'import { w } from "../windowRealm";\nexport const route = w;\n',
    "src/navigation/open.ts": "export const open = 1;\n",
    "src/navigation/inside.ts": 'import { open } from "./open";\nexport const view = open;\n',
    "src/navigation/navigation.test.ts": 'import { open } from "./open";\nexport const t = open;\n',
    "src/site.ts": 'import { open } from "./navigation";\nimport { route } from "./navigation/leaf";\nimport { Dialog, view } from "./navigation/views";\nexport const z = [open, route, Dialog, view];\n',
    "src/deep.test.ts": 'export { open } from "./navigation/open";\n',
  };
  assert.deepEqual(violations(navigation), []);
  assert.deepEqual(violations({
    ...navigation,
    "src/navigation/routeTypes.ts": 'import { ui } from "../ui";\nexport const route = ui;\n',
    "src/deep.ts": 'import type { open } from "./navigation/open";\nexport const lazy = () => import("./navigation/inside");\nexport { Dialog } from "./navigation/Dialog";\nexport type O = typeof open;\n',
  }), [
    "navigation-index-only: src/deep.ts -> src/navigation/Dialog.tsx",
    "navigation-index-only: src/deep.ts -> src/navigation/inside.ts",
    "navigation-index-only: src/deep.ts -> src/navigation/open.ts",
    "navigation-leaf-clean: src/navigation/routeTypes.ts -> src/ui.ts",
  ]);
});

test("src/actions is entered through its index only, and src/document never imports it", () => {
  const actions = {
    ...documentFolder,
    "src/actions/index.ts": 'export { select } from "./selection";\n',
    "src/actions/blockLinkCopy.ts": "export const copyBlockLink = 1;\n",
    "src/actions/selection.ts": 'import { a } from "../document";\nexport const select = a;\n',
    "src/actions/carry.ts": "export const carry = 1;\n",
    "src/actions/clipboardImage.ts": "export const img = 1;\n",
    "src/actions/keybindings.ts": "export const kb = 1;\n",
    "src/actions/nearestLink.ts": "export const nl = 1;\n",
    "src/actions/shortcutKey.ts": "export const sk = 1;\n",
    "src/actions/transientLayers.ts": "export const tl = 1;\n",
    "src/actions/selection.test.ts": 'import { select } from "./selection";\nexport const t = select;\n',
    "src/document/door.test.ts": 'import { select } from "../actions/selection";\nexport const t = select;\n',
    "src/keys.ts": 'import { select } from "./actions";\nimport { copyBlockLink } from "./actions/blockLinkCopy";\nexport const k = [select, copyBlockLink];\n',
    "src/components/Page.tsx": 'import { carry } from "../actions/carry";\nexport const p = carry;\n',
    "src/copyImage.ts": 'import { img } from "./actions/clipboardImage";\nexport const ci = img;\n',
    "src/App.tsx": 'import { kb } from "./actions/keybindings";\nexport const app = kb;\n',
    "src/navigation/followLink.ts": 'import { nl } from "../actions/nearestLink";\nexport const fl = nl;\n',
    "src/navigation/navProtocol.ts": 'import { sk } from "../actions/shortcutKey";\nexport const np = sk;\n',
    "src/capture.tsx": 'import { sk } from "./actions/shortcutKey";\nexport const cap = sk;\n',
    "src/mobileDrawers.ts": 'import { tl } from "./actions/transientLayers";\nexport const md = tl;\n',
    "src/components/GraphNamePrompt.tsx": 'import { tl } from "../actions/transientLayers";\nexport const gnp = tl;\n',
    "src/components/LinkSchemePrompt.tsx": 'import { tl } from "../actions/transientLayers";\nexport const lsp = tl;\n',
    "src/deep.test.ts": 'export { select } from "./actions/selection";\n',
  };
  assert.deepEqual(violations(actions), []);
  assert.deepEqual(violations({
    ...actions,
    "src/keys.ts": 'import type { select } from "./actions/selection";\nexport type K = typeof select;\n',
    "src/stray.ts": [
      'import { carry } from "./actions/carry";',
      'import { img } from "./actions/clipboardImage";',
      'import { kb } from "./actions/keybindings";',
      'import { nl } from "./actions/nearestLink";',
      'import { sk } from "./actions/shortcutKey";',
      'import { tl } from "./actions/transientLayers";',
      "export const s = [carry, img, kb, nl, sk, tl];",
    ].join("\n"),
    "src/document/b.ts": 'export const lazy = () => import("../actions");\n',
  }), [
    "actions-carry-only: src/stray.ts -> src/actions/carry.ts",
    "actions-clipboard-image-only: src/stray.ts -> src/actions/clipboardImage.ts",
    "actions-index-only: src/keys.ts -> src/actions/selection.ts",
    "actions-keybindings-only: src/stray.ts -> src/actions/keybindings.ts",
    "actions-nearest-link-only: src/stray.ts -> src/actions/nearestLink.ts",
    "actions-shortcut-key-only: src/stray.ts -> src/actions/shortcutKey.ts",
    "actions-transient-layers-only: src/stray.ts -> src/actions/transientLayers.ts",
    "document-below-actions: src/document/b.ts -> src/actions/index.ts",
  ]);
});

test("a deep import is caught whatever its paths are called; only the real node_modules is skipped", () => {
  assert.deepEqual(violations({
    ...documentFolder,
    "src/document/model.ts": "export const doc = 1;\n",
    "src/document/node_modules_dir/a.ts": "export const a = 1;\n",
    "src/document/left_node_modules.ts": "export const a = 1;\n",
    // The deleted guard test's plant.
    "src/__plant.ts": 'import { doc } from "./document/model";\nexport const x = doc;\n',
    "src/leftnode_modulesright.ts": 'export { a } from "./document/a";\n',
    "src/node_modules_dir/b.ts": 'export { b } from "../document/b";\n',
    "src/c.ts": 'export { a } from "./document/node_modules_dir/a";\n',
    "src/d.ts": 'export { a } from "./document/left_node_modules";\n',
  }), [
    "src/__plant.ts -> src/document/model.ts",
    "src/c.ts -> src/document/node_modules_dir/a.ts",
    "src/d.ts -> src/document/left_node_modules.ts",
    "src/leftnode_modulesright.ts -> src/document/a.ts",
    "src/node_modules_dir/b.ts -> src/document/b.ts",
  ].map((edge) => `document-index-only: ${edge}`));
});

const editorFolder = {
  "src/windowRealm.ts": "export const realm = 1;\n",
  "src/actions/keybindings.ts": "export const run = 1;\n",
  "src/editor/index.ts": 'export { cm6On } from "./cm6Setting";\n',
  "src/editor/leaf.ts": 'export { row } from "./caretRows";\nexport { anchor } from "./scrollAnchor";\n',
  "src/editor/caretRows.ts": 'import { realm } from "../windowRealm";\nexport const row = realm;\n',
  "src/editor/scrollAnchor.ts": 'import { realm } from "../windowRealm";\nexport const anchor = realm;\n',
  "src/editor/cm6Setting.ts": "export const cm6On = true;\nexport type On = boolean;\n",
  "src/editor/ClassicBlockEditor.tsx": "export const Editor = 0;\n",
  "src/editor/FormulaEditor.tsx": "export const FormulaEditor = 0;\n",
  "src/editor/imeTrace.ts": "export const trace = 0;\n",
  "src/editor/EditorGate.tsx": "export const EditorGate = 1;\n",
  "src/editor/Cm6BlockEditor.tsx": "export const Cm6BlockEditor = 2;\n",
  "src/editor/cm6Keys.ts": "export const keys = 3;\n",
  "src/editor/cm6Clip.ts": "export const clip = 4;\n",
  "src/editor/outline.ts": "export const outline = 5;\n",
};

test("render components are entered through the render index", () => {
  const render = {
    "src/render/index.ts": 'export { Block } from "./BlockView";\n',
    "src/render/BlockView.tsx": 'import { chrome } from "./block/rowChrome";\nexport const Block = chrome;\n',
    "src/render/block/rowChrome.tsx": "export const chrome = 1;\n",
    "src/render/parse.ts": "export const parse = 2;\n",
    "src/page.ts": 'export { Block } from "./render";\n',
    "src/document/load.ts": 'export { parse } from "../render/parse";\n',
    "src/direct.test.ts": 'export { Block } from "./render/BlockView";\n',
  };
  assert.deepEqual(violations(render), []);
  assert.deepEqual(violations({
    ...render,
    "src/eager.ts": 'export { Block } from "./render/BlockView";\n',
    "src/lazy.ts": 'export const load = () => import("./render/block/rowChrome");\n',
    "src/types.ts": 'export type Block = typeof import("./render/BlockView").Block;\n',
  }), [
    "render-index-only: src/eager.ts -> src/render/BlockView.tsx",
    "render-index-only: src/lazy.ts -> src/render/block/rowChrome.tsx",
    "render-index-only: src/types.ts -> src/render/BlockView.tsx",
  ]);
});

test("src/editor is entered through its index or cycle-free leaf only, by every import form", () => {
  assert.deepEqual(violations({
    ...editorFolder,
    "src/through-index.ts": 'import { cm6On } from "./editor";\nexport const x = [cm6On];\n',
    "src/through-leaf.ts": 'import { anchor, row } from "./editor/leaf";\nexport const l = [anchor, row];\n',
    "src/render/BlockView.tsx": 'import { Editor } from "../editor/ClassicBlockEditor";\nexport const b = Editor;\n',
    "src/sheet/SheetTable.tsx": 'import { Editor } from "../editor/ClassicBlockEditor";\nexport const s = Editor;\n',
    "src/components/WindowOverlays.tsx": 'import { FormulaEditor } from "../editor/FormulaEditor";\nexport const f = FormulaEditor;\n',
    "src/debug.ts": 'export const trace = () => import("./editor/imeTrace");\n',
    "src/editor/inside.ts": 'import { keys } from "./cm6Keys";\nexport const y = keys;\n',
    "src/mock.ts": 'export { clip } from "./editor/cm6Clip";\n',
    "src/deep.test.ts": 'export { clip } from "./editor/cm6Clip";\n',
    "src/tests/driver.ts": 'export { EditorGate } from "../editor/EditorGate";\n',
    "src/testSetup.render.ts": 'export type S = typeof import("./editor/cm6Setting");\n',
  }), []);
  assert.deepEqual(violations({
    ...editorFolder,
    "src/deep-named.ts": 'import { cm6On } from "./editor/cm6Setting";\nexport const a = cm6On;\n',
    "src/deep-namespace.ts": 'import * as g from "./editor/EditorGate";\nexport const b = g;\n',
    "src/deep-type.ts": 'import type { On } from "./editor/cm6Setting";\nexport const c: On = true;\n',
    "src/deep-star.ts": 'export * from "./editor/cm6Keys";\n',
    "src/deep-typeof.ts": 'export type G = typeof import("./editor/EditorGate");\n',
    "src/deep-dynamic.ts": 'export const lazy = () => import("./editor/Cm6BlockEditor");\n',
    "src/deep-classic.ts": 'import { Editor } from "./editor/ClassicBlockEditor";\nexport const d = Editor;\n',
    "src/deep-formula.ts": 'import { FormulaEditor } from "./editor/FormulaEditor";\nexport const f = FormulaEditor;\n',
    "src/editor/bad-formula.ts": 'import { FormulaEditor } from "./FormulaEditor";\nexport const f = FormulaEditor;\n',
    "src/deep-ime-trace.ts": 'export const trace = () => import("./editor/imeTrace");\n',
    "src/deep-outline.ts": 'import { outline } from "./editor/outline";\nexport const o = outline;\n',
    "src/deep-reexport.ts": 'export { clip } from "./editor/cm6Clip";\n',
    "src/editor/leaf.ts": 'import { cm6On } from "./cm6Setting";\nexport const bad = cm6On;\n',
    "src/editor/bad-kb.ts": 'import { run } from "../actions/keybindings";\nexport const k = run;\n',
  }), [
    "actions-keybindings-only: src/editor/bad-kb.ts -> src/actions/keybindings.ts",
    "editor-classic-only: src/deep-classic.ts -> src/editor/ClassicBlockEditor.tsx",
    "editor-formula-overlays-only: src/deep-formula.ts -> src/editor/FormulaEditor.tsx",
    "editor-formula-overlays-only: src/editor/bad-formula.ts -> src/editor/FormulaEditor.tsx",
    "editor-ime-trace-only: src/deep-ime-trace.ts -> src/editor/imeTrace.ts",
    "editor-index-only: src/deep-dynamic.ts -> src/editor/Cm6BlockEditor.tsx",
    "editor-index-only: src/deep-named.ts -> src/editor/cm6Setting.ts",
    "editor-index-only: src/deep-namespace.ts -> src/editor/EditorGate.tsx",
    "editor-index-only: src/deep-outline.ts -> src/editor/outline.ts",
    "editor-index-only: src/deep-reexport.ts -> src/editor/cm6Clip.ts",
    "editor-index-only: src/deep-star.ts -> src/editor/cm6Keys.ts",
    "editor-index-only: src/deep-type.ts -> src/editor/cm6Setting.ts",
    "editor-index-only: src/deep-typeof.ts -> src/editor/EditorGate.tsx",
    "editor-leaf-clean: src/editor/leaf.ts -> src/editor/cm6Setting.ts",
    "editor-no-actions-keybindings: src/editor/bad-kb.ts -> src/actions/keybindings.ts",
  ]);
});

test("src/query allows its model, result-identity, UI, render and settings entries, by every import form", () => {
  const query = {
    "src/query/index.ts": 'export { ir } from "./queryIr";\n',
    "src/query/queryIr.ts": "export const ir = 1;\nexport type Ir = number;\n",
    "src/query/queryResultIdentity.ts": "export const resolveResultRow = () => null;\n",
    "src/query/edn.ts": "export const edn = 2;\n",
    "src/query/ui.ts": 'export { QueryView } from "./QueryView";\n',
    "src/query/QueryView.tsx": "export const QueryView = () => null;\n",
    "src/query/BeginQuery.tsx": "export const BeginQuery = () => null;\n",
    "src/query/QueryMacro.tsx": "export const QueryMacro = () => null;\n",
    "src/query/QueryExportLimitSetting.tsx": "export const QueryExportLimitSetting = () => null;\n",
    "src/query/inside.ts": 'import { edn } from "./edn";\nexport const y = edn;\n',
    "src/site.ts": 'import { ir } from "./query";\nimport { resolveResultRow } from "./query/queryResultIdentity";\nexport const z = [ir, resolveResultRow];\n',
    "src/view.ts": 'export { QueryView } from "./query/ui";\n',
    "src/render.ts": 'export { BeginQuery } from "./query/BeginQuery";\nexport { QueryMacro } from "./query/QueryMacro";\n',
    "src/settings.ts": 'export { QueryExportLimitSetting } from "./query/QueryExportLimitSetting";\n',
    "src/mock.ts": 'export { edn } from "./query/edn";\n',
    "src/deep.test.ts": 'export { edn } from "./query/edn";\n',
    "src/tests/driver.ts": 'export { edn } from "../query/edn";\n',
    "src/testSetup.render.ts": 'export type S = typeof import("./query/queryIr");\n',
  };
  assert.deepEqual(violations(query), []);
  assert.deepEqual(violations({
    ...query,
    "src/deep-type.ts": 'import type { Ir } from "./query/queryIr";\nexport const c: Ir = 1;\n',
    "src/deep-dynamic.ts": 'export const lazy = () => import("./query/edn");\n',
    "src/deep-reexport.ts": 'export { edn } from "./query/edn";\n',
    "src/deep-view.ts": 'export { QueryView } from "./query/QueryView";\n',
  }), [
    "query-entry-only: src/deep-dynamic.ts -> src/query/edn.ts",
    "query-entry-only: src/deep-reexport.ts -> src/query/edn.ts",
    "query-entry-only: src/deep-type.ts -> src/query/queryIr.ts",
    "query-entry-only: src/deep-view.ts -> src/query/QueryView.tsx",
  ]);
});

test("extensionless query imports have one candidate on case-insensitive filesystems", () => {
  const files = fs.readdirSync(path.join(root, "src/query")).filter(file => /\.tsx?$/.test(file));
  const stems = files.map(file => file.replace(/\.tsx?$/, "").toLowerCase());
  assert.equal(new Set(stems).size, stems.length);
});

test("src/sheet is entered through its index only", () => {
  const sheet = {
    "src/sheet/index.ts": 'export { SheetTable } from "./SheetTable";\n',
    "src/sheet/SheetTable.tsx": "export const SheetTable = 1;\n",
    "src/sheet/config.ts": "export const config = 1;\nexport type Config = number;\n",
    "src/sheet/matrix.ts": "export const matrix = 1;\n",
    "src/sheet/aggregate.ts": "export const aggregate = 1;\n",
    "src/sheet/selection.ts": "export const selection = 1;\n",
    "src/sheet/tablePresentation.ts": "export const presentation = 1;\n",
    "src/sheet/inside.ts": 'export { config } from "./config";\n',
    "src/site.ts": 'export { SheetTable } from "./sheet";\n',
    "src/mock.ts": 'export { config } from "./sheet/config";\n',
    "src/site.test.tsx": 'export { SheetTable } from "./sheet/SheetTable";\n',
    "src/tests/driver.ts": 'export { config } from "../sheet/config";\n',
    "src/testSetup.render.ts": 'export type S = typeof import("./sheet/config");\n',
    "src/document/model.ts": 'export { config } from "../sheet/config";\n',
    "src/document/history.ts": 'export { matrix } from "../sheet/matrix";\n',
    "src/document/workingSet.ts": 'export { matrix } from "../sheet/matrix";\n',
    "src/navigation/panes.ts": 'export { selection } from "../sheet/selection";\n',
    "src/query/queryDisplayDraft.ts": 'export { aggregate } from "../sheet/aggregate";\nexport { presentation } from "../sheet/tablePresentation";\n',
    "src/query/queryViewProperties.ts": 'export { aggregate } from "../sheet/aggregate";\n',
  };
  assert.deepEqual(violations(sheet), []);
  assert.deepEqual(violations({
    ...sheet,
    "src/deep-component.ts": 'import { SheetTable } from "./sheet/SheetTable";\nexport const view = SheetTable;\n',
    "src/deep-dynamic.ts": 'export const lazy = () => import("./sheet/SheetTable");\n',
    "src/deep-reexport.ts": 'export { config } from "./sheet/config";\n',
    "src/deep-type.ts": 'import type { Config } from "./sheet/config";\nexport const c: Config = 1;\n',
    "src/document/model.ts": 'export { SheetTable } from "../sheet";\n',
    "src/document/history.ts": 'export { config } from "../sheet/config";\n',
    "src/navigation/panes.ts": 'export { SheetTable } from "../sheet";\n',
    "src/query/queryDisplayDraft.ts": 'export { SheetTable } from "../sheet";\n',
    "src/query/queryViewProperties.ts": 'export { presentation } from "../sheet/tablePresentation";\n',
  }), [
    "sheet-index-only: src/deep-component.ts -> src/sheet/SheetTable.tsx",
    "sheet-index-only: src/deep-dynamic.ts -> src/sheet/SheetTable.tsx",
    "sheet-index-only: src/deep-reexport.ts -> src/sheet/config.ts",
    "sheet-index-only: src/deep-type.ts -> src/sheet/config.ts",
    "sheet-document-matrix-only: src/document/history.ts -> src/sheet/config.ts",
    "sheet-document-config-only: src/document/model.ts -> src/sheet/index.ts",
    "sheet-panes-selection-only: src/navigation/panes.ts -> src/sheet/index.ts",
    "sheet-query-aggregate-only: src/query/queryViewProperties.ts -> src/sheet/tablePresentation.ts",
    "sheet-query-draft-codecs-only: src/query/queryDisplayDraft.ts -> src/sheet/index.ts",
  ].sort());
});

test("feature folders are entered through their indexes only", () => {
  for (const folder of ["comments", "references", "pdf", "plugins"]) {
    const feature = {
      [`src/${folder}/index.ts`]: 'export { view } from "./view";\n',
      [`src/${folder}/view.ts`]: "export const view = 1;\nexport type View = number;\n",
      [`src/${folder}/inside.ts`]: 'export { view } from "./view";\n',
      "src/site.ts": `export { view } from "./${folder}";\n`,
      "src/site.test.ts": `export { view } from "./${folder}/view";\n`,
      "src/mock.ts": `export { view } from "./${folder}/view";\n`,
    };
    assert.deepEqual(violations(feature), []);
    assert.deepEqual(violations({
      ...feature,
      "src/deep-dynamic.ts": `export const lazy = () => import("./${folder}/view");\n`,
      "src/deep-reexport.ts": `export { view } from "./${folder}/view";\n`,
      "src/deep-type.ts": `export type { View } from "./${folder}/view";\n`,
    }), ["deep-dynamic", "deep-reexport", "deep-type"].map(source =>
      `${folder}-index-only: src/${source}.ts -> src/${folder}/view.ts`));
  }
  const comments = {
    "src/comments/index.ts": 'export { quote } from "./comments";\n',
    "src/comments/comments.ts": "export const quote = 1;\n",
    "src/document/commentThreads.ts": 'export { quote } from "../comments/comments";\n',
  };
  assert.deepEqual(violations(comments), []);
  assert.deepEqual(violations({
    ...comments,
    "src/document/commentThreads.ts": 'export { quote } from "../comments";\n',
  }), ["comments-quote-only: src/document/commentThreads.ts -> src/comments/index.ts"]);
});

test("src/text and src/render/export are entered through their index only, and src/document never imports src/editor", () => {
  const folders = {
    ...documentFolder,
    "src/text/index.ts": 'export { props } from "./properties";\n',
    "src/text/properties.ts": "export const props = 1;\nexport type Props = number;\n",
    "src/text/outline.ts": "export const outline = 2;\n",
    "src/text/inside.ts": 'import { outline } from "./outline";\nexport const y = outline;\n',
    "src/render/export/index.ts": 'export { exportText } from "./exportText";\n',
    "src/render/export/exportText.ts": 'import { props } from "../../text";\nexport const exportText = props;\n',
    "src/render/block.ts": 'import { exportText } from "./export";\nexport const b = exportText;\n',
    "src/editor/caret.ts": 'import { props } from "../text";\nexport const c = props;\n',
    "src/document/b.ts": 'import { props } from "../text";\nimport type { exportText } from "../render/export";\nexport const b: typeof exportText = props;\n',
    "src/document/editor.test.ts": 'import { c } from "../editor/caret";\nexport const t = c;\n',
    "src/mock.ts": 'export { outline } from "./text/outline";\n',
    "src/deep.test.ts": 'export { outline } from "./text/outline";\n',
    "src/tests/driver.ts": 'export { exportText } from "../render/export/exportText";\n',
    "src/testSetup.render.ts": 'export type S = typeof import("./text/properties");\n',
  };
  assert.deepEqual(violations(folders), []);
  assert.deepEqual(violations({
    ...folders,
    "src/deep-type.ts": 'import type { Props } from "./text/properties";\nexport const c: Props = 1;\n',
    "src/deep-dynamic.ts": 'export const lazy = () => import("./render/export/exportText");\n',
    "src/deep-reexport.ts": 'export { outline } from "./text/outline";\n',
    "src/document/c.ts": 'import { c } from "../editor/caret";\nexport const d = c;\n',
  }), [
    "document-below-editor: src/document/c.ts -> src/editor/caret.ts",
    "editor-index-only: src/document/c.ts -> src/editor/caret.ts",
    "render-export-index-only: src/deep-dynamic.ts -> src/render/export/exportText.ts",
    "text-index-only: src/deep-reexport.ts -> src/text/outline.ts",
    "text-index-only: src/deep-type.ts -> src/text/properties.ts",
  ]);
});

test("src/names is entered through its index only, by every import form", () => {
  const names = {
    "src/names/index.ts": 'export { fromRow } from "./selection";\nexport { PageRefCue } from "./cue";\n',
    "src/names/selection.ts": "export const fromRow = 1;\nexport type Intent = number;\n",
    "src/names/cue.tsx": "export const PageRefCue = 2;\n",
    "src/names/inside.ts": 'import { fromRow } from "./selection";\nexport const y = fromRow;\n',
    "src/consumer.ts": 'import { fromRow, PageRefCue } from "./names";\nexport const z = [fromRow, PageRefCue];\n',
    "src/names/names.test.ts": 'import { fromRow } from "./selection";\nexport const t = fromRow;\n',
    "src/mock.ts": 'export { fromRow } from "./names/selection";\n',
  };
  assert.deepEqual(violations(names), []);
  assert.deepEqual(violations({
    ...names,
    "src/deep-type.ts": 'import type { Intent } from "./names/selection";\nexport const c: Intent = 1;\n',
    "src/deep-cue.ts": 'import { PageRefCue } from "./names/cue";\nexport const q = PageRefCue;\n',
    "src/deep-dynamic.ts": 'export const lazy = () => import("./names/inside");\n',
  }), [
    "names-index-only: src/deep-cue.ts -> src/names/cue.tsx",
    "names-index-only: src/deep-dynamic.ts -> src/names/inside.ts",
    "names-index-only: src/deep-type.ts -> src/names/selection.ts",
  ]);
});

test("src/interface is entered through its index only, and @tauri-apps/api/core stays inside interface/ipc.gen", () => {
  const iface = {
    "src/interface/index.ts": 'export { backend } from "./backend";\n',
    "src/interface/backend.ts": 'import { invoke } from "@tauri-apps/api/core";\nexport const backend = () => invoke;\nexport type Backend = unknown;\n',
    "src/interface/wasmBytes.ts": "export const base64ToBytes = () => new Uint8Array();\n",
    "src/interface/mock.ts": "export const mock = 1;\n",
    "src/ipc.gen.ts": 'export const k = () => import("@tauri-apps/api/core");\n',
    "src/render/parse.ts": 'import { base64ToBytes } from "../interface/wasmBytes";\nexport const p = base64ToBytes;\n',
    "src/consumer.ts": 'import { backend } from "./interface";\nexport const z = backend;\n',
    "src/deep.test.ts": 'import { mock } from "./interface/mock";\nimport { invoke } from "@tauri-apps/api/core";\nexport const t = [mock, invoke];\n',
  };
  assert.deepEqual(violations(iface), []);
  assert.deepEqual(violations({
    ...iface,
    "src/deep-type.ts": 'import type { Backend } from "./interface/backend";\nexport type B = Backend;\n',
    "src/deep-mock.ts": 'export const lazy = () => import("./interface/mock");\n',
    "src/deep-wasm.ts": 'import { base64ToBytes } from "./interface/wasmBytes";\nexport const w = base64ToBytes;\n',
    "src/raw-invoke.ts": 'import { invoke } from "@tauri-apps/api/core";\nexport const run = invoke;\n',
  }), [
    "interface-index-only: src/deep-mock.ts -> src/interface/mock.ts",
    "interface-index-only: src/deep-type.ts -> src/interface/backend.ts",
    "interface-wasm-bytes-only: src/deep-wasm.ts -> src/interface/wasmBytes.ts",
    "tauri-core-interface-only: src/raw-invoke.ts -> @tauri-apps/api/core",
  ]);
});
