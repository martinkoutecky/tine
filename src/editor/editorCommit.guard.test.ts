import path from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const owner = "src/editor/commitExit.ts";
const commitCalls = new Set(["editorCommitRecovery", "editorMarkerBaseline", "serializeCalcExitCommit"]);

it("keeps editor commit decisions in commitExit", () => {
  const files = ts.sys.readDirectory("src", [".ts", ".tsx"], [
    "src/tests/**", "src/mock/**", "src/fixtures/**", "src/testSetup.*", "**/*.test.*", "**/*.d.ts",
  ]);
  const config = ts.readConfigFile("tsconfig.json", ts.sys.readFile);
  const { options } = ts.parseJsonConfigFileContent(config.config, ts.sys, ".");
  const program = ts.createProgram(files, options);
  const checker = program.getTypeChecker();
  const violations: string[] = [];

  for (const file of files) {
    if (file === owner) continue;
    const source = program.getSourceFile(file)!;
    function visit(node: ts.Node): void {
      if (ts.isCallExpression(node)) {
        const callee = node.expression;
        const name = ts.isIdentifier(callee) ? callee.text : ts.isPropertyAccessExpression(callee) ? callee.name.text : "";
        const declaration = name === "join" && checker.getResolvedSignature(node)?.getDeclaration();
        const sessionJoin = declaration && path.relative(".", declaration.getSourceFile().fileName) === path.join("src", "editor", "propertySession.ts");
        if (commitCalls.has(name) || name === "rawToWrite" && !file.startsWith("src/document/") || sessionJoin) {
          const line = source.getLineAndCharacterOfPosition(node.getStart()).line + 1;
          violations.push(`${file}:${line}: ${callee.getText(source)}`);
        }
      }
      ts.forEachChild(node, visit);
    }
    visit(source);
  }
  expect(violations).toEqual([]);
});
