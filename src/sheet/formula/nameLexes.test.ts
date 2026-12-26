import { describe, expect, it } from "vitest";
import { formulasOf } from "../formulaFields";
import { planSheetFieldRename, propertyOccurrences } from "../renameField";
import { newFormulaNameValid } from "./encode";

describe("formula names", () => {
  it("takes a new name only when `formula.<name>` reads as that formula", () => {
    for (const name of ["total", "price-2", "a-b"]) expect(newFormulaNameValid(name), name).toBe(true);
    for (const name of ["2024-total", "2nd-price", "0", "-x", "Total", "a_b"]) expect(newFormulaNameValid(name), name).toBe(false);
  });

  it("still reads a stored formula with such a name, and rewrites it on a field rename", () => {
    expect([...formulasOf([["tine.formula.2024-total", "qty * 2"]])]).toEqual([["2024-total", "qty * 2"]]);
    const raw = "Table\ntine.view:: table\ntine.fields:: qty=number\ntine.formula.2024-total:: qty * 2";
    const row = "Row\nqty:: 2";
    const source = (id: string, text: string) => ({ id, raw: text, format: "md" as const, page: "p",
      recognizedProperties: propertyOccurrences(text, "md").map((item) => [item.key, item.value] as [string, string]) });
    const result = planSheetFieldRename({
      rowSource: "children", ownerWritable: true, schemaHome: "block",
      owner: source("table", raw), rows: [source("row", row)], oldField: "prop:qty", newName: "amount",
    });
    expect(result.ok && result.plan.ownerRaw).toContain("tine.formula.2024-total:: amount * 2");
  });
});
