import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { facetsOf } from "../text/facets";
import { planSheetFieldRename } from "./renameField";

it("asks the owner of field identity, and folds no spelling itself", () => {
  const source = readFileSync(new URL("./renameField.ts", import.meta.url), "utf8");
  expect(source).not.toMatch(/toLowerCase|toLocaleLowerCase|\.normalize\(/);
  expect(source).toContain("fieldIdentity(`prop:${name}`)");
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
  expect(planSheetFieldRename({ ...input, rows: [{ ...row, recognizedProperties: [["x", "y"], ["qty", "3"]] }] }).ok).toBe(false);
  expect(planSheetFieldRename({ ...input, recognizeProperties: raw => raw.startsWith("Row") ? [["price", "3"], ["x", "y"]]
    : facetsOf(raw, "md").properties })).toEqual({ ok: false, error: "The renamed row row does not round-trip through the canonical property parser." });
  expect(planSheetFieldRename({ ...input, rows: [source("bad", "Row\nprice:: y\nQTY:: 2")] }))
    .toEqual({ ok: false, error: 'price is already used in "Row". No fields were renamed.' });
});
