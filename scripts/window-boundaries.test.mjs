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
