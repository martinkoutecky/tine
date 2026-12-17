import { readFileSync } from "node:fs";
import ts from "typescript";
import { expect, it } from "vitest";
import { facetsOf } from "../render/facets";
import { planSheetFieldRename, renameCanonicalPropertyKey, rewriteSchemaValueLosslessly } from "./renameField";

// All of the planner's authored-spelling comparisons must stay behind the
// same decision. The column identity deliberately coalesces separators.
function decisions(source: string) {
  const file = ts.createSourceFile("renameField.ts", source, ts.ScriptTarget.Latest, true);
  const uses: Record<string, string[]> = {};
  function visit(node: ts.Node, owner: string) {
    if (ts.isFunctionDeclaration(node)) owner = node.name?.text ?? "";
    if (ts.isCallExpression(node)) {
      const expr = node.expression;
      const name = ts.isPropertyAccessExpression(expr) ? expr.name.text : expr.getText(file);
      if (["toLowerCase", "toLocaleLowerCase", "includeSpelling", "agreesWithFacets", "rowMatch",
        "propertyKeyIdentities", "propertyKeyNorm", "fieldIdentity"].includes(name)) {
        (uses[name] ??= []).push(owner);
      }
    }
    ts.forEachChild(node, child => visit(child, owner));
  }
  visit(file, "");
  return uses;
}

it("uses one case rule, one match decision and one ordered projection check", () => {
  const source = readFileSync(new URL("./renameField.ts", import.meta.url), "utf8");
  const expected = {
    toLowerCase: ["renameCase"],
    includeSpelling: ["rowMatch", "rewriteSchemaValueLosslessly"],
    rowMatch: ["renameCanonicalPropertyKey", "planSheetFieldRename"],
    agreesWithFacets: ["recognizedOccurrences", "planSheetFieldRename", "planSheetFieldRename"],
  };
  expect(decisions(source)).toEqual(expected);
  expect(decisions(source + "\nfunction twin(k:string) {return k.toLowerCase()}")).not.toEqual(expected);
});

it("distinguishes authored exactness, ambiguity and absence in a row and schema", () => {
  for (const [name, other, conflict] of [["ΟΣ", "Ος", true], ["due_date", "due-date", false], ["qty", "qty", true]] as const) {
    const row = `R\n${name}:: 2\n${other}:: 3`;
    const fields = `${name}=number; ${other}=unknown`;
    const edit = renameCanonicalPropertyKey(row, "md", name, "price");
    const schema = rewriteSchemaValueLosslessly(fields, name, "price");
    expect(edit.ok).toBe(!conflict);
    expect(schema.ok).toBe(!conflict);
    if (!conflict) {
      expect(edit).toEqual({ ok: true, count: 1, raw: row.replace(name, "price") });
      expect(schema).toEqual({ ok: true, value: fields.replace(name, "price") });
    }
  }
  expect(renameCanonicalPropertyKey("R", "md", "qty", "price")).toEqual({ ok: true, count: 0, raw: "R" });
  expect(rewriteSchemaValueLosslessly("x=text", "qty", "price").ok).toBe(false);
});

it("keeps the first refusal and checks the ordered projection before and after the edit", () => {
  const source = (id: string, raw: string) => ({
    id, page: "Sheet", raw, format: "md" as const, recognizedProperties: facetsOf(raw, "md").properties,
  });
  const owner = source("table", "Table\ntine.fields:: qty=number");
  const row = source("row", "Row\nqty:: 2\nx:: y");
  const input = { rowSource: "children" as const, ownerWritable: true, schemaHome: "block" as const,
    owner, rows: [row], oldField: "prop:qty", newName: "price" };
  expect(planSheetFieldRename({ ...input, rows: [{ ...row, recognizedProperties: [[" QTY ", " 2 "], ["x", "y"]] }] }).ok).toBe(true);
  expect(planSheetFieldRename({ ...input, rows: [{ ...row, recognizedProperties: [["x", "y"], ["qty", "2"]] }] }).ok).toBe(false);
  expect(planSheetFieldRename({ ...input, recognizeProperties: raw => raw.startsWith("Row") ? [["price", "3"], ["x", "y"]]
    : facetsOf(raw, "md").properties })).toEqual({ ok: false, error: "The renamed row row does not round-trip through the canonical property parser." });
  expect(planSheetFieldRename({ ...input, rows: [source("bad", "Row\nprice:: y\nQTY:: 2")] }))
    .toEqual({ ok: false, error: "Row bad has a duplicated or ambiguously-cased qty property." });
});
