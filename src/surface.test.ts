import { readFileSync } from "node:fs";
import ts from "typescript";
import { describe, expect, it } from "vitest";

// Window modules entered through one index (.dependency-cruiser.cjs): each index exports exactly its SURFACE.txt.
// A name on SURFACE_BASE.txt needs no reason; any other needs '# why: <reason; batch>'.
const MODULES = ["src/actions", "src/document", "src/editor", "src/interface", "src/navigation", "src/prefs", "src/query", "src/render", "src/render/export", "src/sheet", "src/text"];

function checkSurface(rule: string, source: string, lines: string[], legacy: string[]): void {
  const file = ts.createSourceFile("index.ts", source, ts.ScriptTarget.Latest, true);
  const declarations = file.statements.filter(ts.isExportDeclaration);
  if (!declarations.every((statement) => statement.exportClause && ts.isNamedExports(statement.exportClause))) throw new Error(rule);
  if (file.statements.some((statement) => ts.isExportAssignment(statement) ||
    (!ts.isExportDeclaration(statement) && ts.canHaveModifiers(statement) &&
      ts.getModifiers(statement)?.some((modifier) => modifier.kind === ts.SyntaxKind.ExportKeyword)))) throw new Error(rule);
  const actual = file.statements.flatMap((statement) =>
    ts.isExportDeclaration(statement) && statement.exportClause && ts.isNamedExports(statement.exportClause)
      ? statement.exportClause.elements.map((element) => element.name.text)
      : []
  );
  const entries = lines.map((line) => /^(\w+)(?:  # why: (.+))?$/.exec(line));
  if (entries.some((entry) => !entry)) throw new Error(rule);
  if (entries.some((entry) => entry?.[2] && !/^.+;\s*batch\S*$/.test(entry[2]))) throw new Error(rule);
  const listed = entries.map((entry) => entry![1]);
  if (listed.some((name, i) => !legacy.includes(name) && !entries[i]![2])) throw new Error(rule);
  if (listed.some((name, i) => legacy.includes(name) && entries[i]![2])) throw new Error(rule);
  if (listed.join("\n") !== [...new Set(listed)].sort().join("\n") || actual.sort().join("\n") !== listed.join("\n"))
    throw new Error(rule);
}

describe.each(MODULES)("%s/index.ts", (dir) => {
  const rule = `${dir}/index.ts exports exactly SURFACE.txt; names not on SURFACE_BASE.txt require '# why: <reason; batch>'`;
  const source = () => readFileSync(`${dir}/index.ts`, "utf8");
  const lines = () => readFileSync(`${dir}/SURFACE.txt`, "utf8").trim().split("\n");
  const legacy = () => readFileSync(`${dir}/SURFACE_BASE.txt`, "utf8").trim().split("\n");
  const check = (text: string, listed: string[]) => () => checkSurface(rule, text, listed, legacy());

  it("pins the public surface", () => {
    check(source(), lines())();
  });

  it("rejects a planted unlisted export", () => {
    expect(check(source() + '\nexport { planted } from "./model";\n', lines())).toThrow(rule);
  });

  it("rejects a listed name missing from index", () => {
    expect(check(source(), [...lines(), "planted  # why: planted; batch-test"].sort())).toThrow(rule);
  });

  it("rejects a new line without its justification", () => {
    expect(check(source() + '\nexport { planted } from "./model";\n', [...lines(), "planted"].sort())).toThrow(rule);
  });

  it("permits a justified new export", () => {
    expect(check(source() + '\nexport { planted } from "./model";\n', [...lines(), "planted  # why: new workflow; batch03"].sort())).not.toThrow();
  });
});
