import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";

const root = new URL("../", import.meta.url);
const tests = (readdirSync(root, { recursive: true }) as string[])
  .filter((file) => file.endsWith(".test.tsx"))
  .map((file) => [file, readFileSync(new URL(file, root), "utf8")] as const);
const files = (pattern: RegExp) => tests.filter(([, source]) => pattern.test(source)).map(([file]) => file);

// A test that names no editor runs on CM6. A branch for the old text box is then
// dead, and an early return for the other editor passes without checking anything.
it("no test returns early for an editor kind", () => {
  expect(files(/\.kind [!=]== "(textarea|cm6)"\) return( dispose\(\))?;/)).toEqual([]);
});

it("a test with a text-box branch names the editors it runs on", () => {
  const unnamed = files(/\.kind (===|!==) "textarea"|\.kind !== "cm6"/)
    .filter((file) => !/useEditorKind\(|onBothEditors\(|setCm6EditorEnabled\(/.test(tests.find(([name]) => name === file)![1]));
  expect(unnamed).toEqual([]);
});
