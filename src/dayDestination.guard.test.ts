import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

function destinationCasts(root: string): string[] {
  return readdirSync(root, { withFileTypes: true }).flatMap(entry => {
    const path = join(root, entry.name);
    if (entry.isDirectory()) return destinationCasts(path);
    if (!/\.tsx?$/.test(path) || path === "src/dayDestination.ts" || path.endsWith("_bytes.ts")) return [];
    const source = ts.createSourceFile(path, readFileSync(path, "utf8"), ts.ScriptTarget.Latest, true);
    const violations: string[] = [];
    const visit = (node: ts.Node) => {
      if ((ts.isAsExpression(node) || ts.isTypeAssertionExpression(node)) && /\bDayDestination\b/.test(node.type.getText(source))) {
        const { line } = source.getLineAndCharacterOfPosition(node.getStart(source));
        violations.push(`${path}:${line + 1}`);
      }
      ts.forEachChild(node, visit);
    };
    visit(source);
    return violations;
  });
}

it("keeps day destination construction in the day owner", () => {
  expect(destinationCasts("src")).toEqual([]);
  expect(readFileSync("src/dayDestination.ts", "utf8")).toContain("declare const selectedDay: unique symbol");
});
