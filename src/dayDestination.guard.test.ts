import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const bindingNames = [
  "DayDestination", "AdmittedJournalDay", "admitSelectedJournalDay", "appendToSelectedJournalDay",
  "journalAdmissionCurrent", "selectedJournalDay", "loadedDayDestination", "holdsDayDestination",
  "journalFeedDestination", "proposalPath",
];
const dayBindings = new Set(bindingNames);

function* sourceFiles(root: string): Generator<ts.SourceFile> {
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    const path = join(root, entry.name);
    if (entry.isDirectory()) yield* sourceFiles(path);
    else if (/\.tsx?$/.test(path) && path !== "src/dayDestination.ts" && !path.endsWith("_bytes.ts")) {
      yield ts.createSourceFile(path, readFileSync(path, "utf8"), ts.ScriptTarget.Latest, true);
    }
  }
}

it("keeps day destination construction in the day owner and ratchets external mentions", () => {
  const violations: string[] = [];
  const external: string[] = [];
  for (const source of sourceFiles("src")) {
    const path = source.fileName;
    const outsideOwner = path !== "src/routeTypes.ts" && !path.startsWith("src/document/") && !path.includes(".test.");
    function visit(node: ts.Node) {
      if (path !== "src/routeTypes.ts" && (ts.isAsExpression(node) || ts.isTypeAssertionExpression(node)) && /\bDayDestination\b/.test(node.type.getText(source))) {
        const { line } = source.getLineAndCharacterOfPosition(node.getStart(source));
        violations.push(`${path}:${line + 1}`);
      }
      if (outsideOwner && ts.isIdentifier(node) && dayBindings.has(node.text)) {
        external.push(`${path}: ${node.text}`);
      }
      ts.forEachChild(node, visit);
    }
    visit(source);
  }
  expect(violations).toEqual([]);
  expect(readFileSync("src/routeTypes.ts", "utf8")).toContain("declare const selectedDay: unique symbol");
  expect(external.length, external.join("\n")).toBeLessThanOrEqual(46);
});

it("keeps share intake out of day selection and recovery", () => {
  const path = "src/shareIngest.ts";
  const source = ts.createSourceFile(path, readFileSync(path, "utf8"), ts.ScriptTarget.Latest, true);
  const recoveryNames = new Set([...bindingNames, "journalDay", "destination", "armed", "revision"]);
  const mentions: string[] = [];
  function visit(node: ts.Node) {
    if (ts.isIdentifier(node) && recoveryNames.has(node.text)) mentions.push(node.text);
    ts.forEachChild(node, visit);
  }
  visit(source);
  expect(mentions).toEqual([]);
});
