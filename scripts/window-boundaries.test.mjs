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
      "export const z: A = a.a;",
    ].join("\n"),
  }), ["a", "b", "c", "d", "e"].map((f) => `document-index-only: src/deep.ts -> src/document/${f}.ts`));
});

test("src/prefs is entered through its index only, and imports only the toasts and the catalog", () => {
  const prefs = {
    "src/toasts.ts": 'import { msg } from "./i18n";\nexport const toast = msg;\n',
    "src/i18n/index.ts": "export const msg = 1;\n",
    "src/ui.ts": "export const ui = 1;\n",
    "src/prefs/index.ts": 'import { toast } from "../toasts";\nimport { msg } from "../i18n";\nexport { table } from "./table";\nexport const x = [toast, msg];\n',
    "src/prefs/table.ts": "export const table = 1;\n",
    "src/prefs/door.test.ts": 'import { ui } from "../ui";\nexport const y = ui;\n',
    "src/owner.ts": 'import { table } from "./prefs";\nexport const z = table;\n',
  };
  assert.deepEqual(violations(prefs), []);
  assert.deepEqual(violations({
    ...prefs,
    "src/prefs/index.ts": 'import { ui } from "../ui";\nimport "solid-js";\nexport const x = ui;\n',
    "src/deep.ts": 'export { table } from "./prefs/table";\n',
  }), [
    "prefs-index-only: src/deep.ts -> src/prefs/table.ts",
    "prefs-leaf: src/prefs/index.ts -> solid-js",
    "prefs-leaf: src/prefs/index.ts -> src/ui.ts",
  ]);
});

test("src/navigation is entered through its index only", () => {
  const navigation = {
    "src/navigation/index.ts": 'export { open } from "./open";\n',
    "src/navigation/open.ts": "export const open = 1;\n",
    "src/navigation/inside.ts": 'import { open } from "./open";\nexport const y = open;\n',
    "src/navigation/navigation.test.ts": 'import { open } from "./open";\nexport const t = open;\n',
    "src/site.ts": 'import { open } from "./navigation";\nexport const z = open;\n',
    "src/deep.test.ts": 'export { open } from "./navigation/open";\n',
  };
  assert.deepEqual(violations(navigation), []);
  assert.deepEqual(violations({
    ...navigation,
    "src/deep.ts": 'import type { open } from "./navigation/open";\nexport const lazy = () => import("./navigation/inside");\nexport type O = typeof open;\n',
  }), [
    "navigation-index-only: src/deep.ts -> src/navigation/inside.ts",
    "navigation-index-only: src/deep.ts -> src/navigation/open.ts",
  ]);
});

test("src/actions is entered through its index only, and src/document never imports it", () => {
  const actions = {
    ...documentFolder,
    "src/actions/index.ts": 'export { select } from "./selection";\n',
    "src/actions/selection.ts": 'import { a } from "../document";\nexport const select = a;\n',
    "src/actions/selection.test.ts": 'import { select } from "./selection";\nexport const t = select;\n',
    "src/document/door.test.ts": 'import { select } from "../actions/selection";\nexport const t = select;\n',
    "src/keys.ts": 'import { select } from "./actions";\nexport const k = select;\n',
    "src/deep.test.ts": 'export { select } from "./actions/selection";\n',
  };
  assert.deepEqual(violations(actions), []);
  assert.deepEqual(violations({
    ...actions,
    "src/keys.ts": 'import type { select } from "./actions/selection";\nexport type K = typeof select;\n',
    "src/document/b.ts": 'export const lazy = () => import("../actions");\n',
  }), [
    "actions-index-only: src/keys.ts -> src/actions/selection.ts",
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
