// Only src/prefs/ touches the window's localStorage or sessionStorage. Production sources under src/ are parsed and
// these forms fail outside src/prefs/: the identifier (bare, `window.`, `globalThis.`, destructured), a string or
// template element access (`["localStorage"]`), and the `Storage` type. A key computed at run time is not caught.
// The one listed exception outside src/ is public/assets/startup-theme.js, the pre-paint theme reader, which runs
// before the module graph and cannot import the door.
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const STORES = new Set(["localStorage", "sessionStorage"]);

function sourceFiles(dir = "src"): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.posix.join(dir, entry.name);
    return entry.isDirectory() ? (file === "src/prefs" ? [] : sourceFiles(file))
      : /\.[jt]sx?$/.test(file) && !file.includes(".test.") && !file.endsWith(".d.ts") && !file.endsWith("/mock.ts") ? [file] : [];
  });
}

function storageUses(file: string, source: string): string[] {
  const found: string[] = [];
  const parsed = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, file.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const at = (node: ts.Node, what: string) =>
    found.push(`${file}:${parsed.getLineAndCharacterOfPosition(node.getStart()).line + 1}: ${what}`);
  const visit = (node: ts.Node): void => {
    if (ts.isIdentifier(node) && STORES.has(node.text)) at(node, node.text);
    else if (ts.isElementAccessExpression(node) && ts.isStringLiteralLike(node.argumentExpression)
      && STORES.has(node.argumentExpression.text)) at(node, `[${node.argumentExpression.text}]`);
    else if (ts.isTypeReferenceNode(node) && ts.isIdentifier(node.typeName) && node.typeName.text === "Storage") at(node, "Storage");
    ts.forEachChild(node, visit);
  };
  visit(parsed);
  return found;
}

const uses = (files: [string, string][]) => files.flatMap(([file, source]) => storageUses(file, source));

it("no production source outside src/prefs/ touches the window's storage", () => {
  expect(uses(sourceFiles().map((file) => [file, readFileSync(file, "utf8")]))).toEqual([]);
}, 30_000);

it("catches each form it claims", () => {
  expect(uses([["src/plant.ts", [
    'localStorage.getItem("k");',
    'window.sessionStorage.setItem("k", "v");',
    'globalThis.localStorage.removeItem("k");',
    "const { localStorage: store } = window;",
    'window["localStorage"].clear();',
    "window[`sessionStorage`].clear();",
    "let s: Storage | undefined;",
  ].join("\n")]]).map((use) => use.replace(/^src\/plant\.ts:/, ""))).toEqual([
    "1: localStorage", "2: sessionStorage", "3: localStorage", "4: localStorage", "5: [localStorage]",
    "6: [sessionStorage]", "7: Storage",
  ]);
  expect(uses([["src/plant.ts", '// localStorage in a comment\nconst text = "localStorage";\n']])).toEqual([]);
});
