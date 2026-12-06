// Only src/prefs/ touches the window's localStorage or sessionStorage. Production sources under src/ are parsed and
// these forms fail outside src/prefs/: the identifier (bare, `window.`, `globalThis.`, destructured), a string or
// template element access (`["localStorage"]`), and the `Storage` type. A key computed at run time is not caught.
// The one listed exception outside src/ is public/assets/startup-theme.js, the pre-paint theme reader, which runs
// before the module graph and cannot import the door.
// Dot calls to the generic settings-file readers stay behind prefs, except for the explicit arguments below.
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const STORES = new Set(["localStorage", "sessionStorage"]);
const FILE_READS = new Set(["getAppBool", "getAppString"]);
const DIRECT_READS = new Map([
  ["src/components/Macro.tsx", ["CROSSING_NOTICE_KEY", "false"]],
  ["src/launcherRanking.ts", ["PINYIN_KEY", "fallback"]],
  ["src/mediaEditorSettings.ts", ["e.settingKey", "defaultCommand"]],
  ["src/nativeChrome.ts", ["KEY_NATIVE_FRAME", "startupNativeFrame"]],
]);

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
    else if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)
      && FILE_READS.has(node.expression.name.text)) {
      const allowed = DIRECT_READS.get(file);
      if (!allowed || allowed.length !== node.arguments.length
        || !node.arguments.every((argument, index) => argument.getText(parsed) === allowed[index])) {
        at(node, node.expression.name.text);
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(parsed);
  return found;
}

const uses = (files: [string, string][]) => files.flatMap(([file, source]) => storageUses(file, source));

it("keeps window storage and fixed settings-file defaults behind prefs", () => {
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

it("catches direct app-setting reads with a caller-provided key or fallback", () => {
  expect(uses([["src/plant.ts", 'backend().getAppBool("some-key", true); api.getAppString(key, fallback);']]))
    .toEqual(["src/plant.ts:1: getAppBool", "src/plant.ts:1: getAppString"]);
  expect(uses([["src/nativeChrome.ts", "backend().getAppBool(KEY_NATIVE_FRAME, startupNativeFrame)"]])).toEqual([]);
});
