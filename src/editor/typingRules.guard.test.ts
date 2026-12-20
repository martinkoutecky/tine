import ts from "typescript";
import { expect, it } from "vitest";

const typingKernels = /\b(?:autoPairInsertOnInput|backspacePairEdit|wrapSelectionEdit|SELECTION_WRAP|fullWidthRefReplace|fullWidthCloserEdit)\b/;
const compositionInputReads = new Map([
  ["src/editor/ClassicBlockEditor.tsx", 1], ["src/editor/Cm6BlockEditor.tsx", 1],
  ["src/editor/cm6Typing.ts", 1], ["src/editor/imeTrace.ts", 2],
]);
const dispatchAdapters = new Set(["src/editor/ClassicBlockEditor.tsx", "src/editor/Cm6BlockEditor.tsx"]);

it("keeps editor typing and keyboard composition rules behind their owners", () => {
  const violations: string[] = [];
  const files = ts.sys.readDirectory("src", [".ts", ".tsx"], ["**/*.test.*", "tests/**", "render/wasm*/**", "interface/wasm-core/**"]);
  for (const file of files) {
    const source = ts.sys.readFile(file)!;
    if (file !== "src/actions/shortcutKey.ts" && /\.keyCode\s*[!=]==?\s*229\b/.test(source)) violations.push(`${file}: legacy composition key`);
    if (file !== "src/actions/shortcutKey.ts" && (source.match(/\.isComposing\b/g)?.length ?? 0) > (compositionInputReads.get(file) ?? 0))
      violations.push(`${file}: composition flag`);
    if (file !== "src/editor/cm6Typing.ts" && /\.compositionStarted\b/.test(source))
      violations.push(`${file}: CM composition flag`);
    if (dispatchAdapters.has(file) && /\b(?:editorCommandFor|ctrlArrowAlias)\(/.test(source))
      violations.push(`${file}: editor chord resolution`);
    if (file === "src/editor/typingRules.ts") continue;
    const syntax = ts.createSourceFile(file, source, ts.ScriptTarget.Latest);
    for (const statement of syntax.statements) {
      if (ts.isImportDeclaration(statement) && typingKernels.test(statement.getText(syntax)))
        violations.push(`${file}: typing kernel import`);
    }
  }
  expect(violations).toEqual([]);
});
