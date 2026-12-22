import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const source = (path: string) => readFileSync(path, "utf8");
describe("OG-DUPAL1 shared computation owners", () => {
  it("F07 I-12: reference collapse mutations belong to referenceGroupCollapse.ts", () => {
    for (const panel of ["LinkedReferences", "UnlinkedReferences"]) {
      const text = source(`src/references/view/${panel}.tsx`);
      expect(text).toContain(panel === "LinkedReferences" ? "createReferenceGroupCollapse(" : "<ReferenceSection");
      expect(text).not.toMatch(/setCollapsedGroupsFor|setCollapsedGroupsSignal|createReferenceFetcher/);
    }
  });
  it("F08 I-12: sheet focus, offset and menu primitives use sheet/selection.ts and sheet/interactions.ts", () => {
    for (const panel of ["SheetBoard", "SheetTable", "SheetGrid"]) {
      const text = source(`src/sheet/${panel}.tsx`);
      expect(text).toContain("cellIsSelected(");
      expect(text).toContain("sheetCellMenu(");
      expect(text).not.toMatch(/openSheetCellContextMenu|caretRangeFromPoint|Math\.ceil\(\(row \+ 1\)/);
    }
    expect(source("src/sheet/SheetGrid.tsx")).toContain("cellIsInLegacyRange(");
    const grid = source("src/sheet/SheetGrid.tsx");
    expect(grid.slice(grid.indexOf("function inSelectedRange"), grid.indexOf("function SheetGridCell"))).not.toMatch(/Math\.min\(sel\.anchor/);
  });
  it("F10 I-12: clipboard and export share the dashed outline formatter", () => {
    const clipboard = source("src/document/edits/serialize.ts");
    const exported = source("src/render/export/exportText.ts");
    expect(clipboard).not.toMatch(/raw\.split\("\\n"\)/);
    expect(clipboard.match(/block\.split\("\\n"\)/g)).toHaveLength(1);
    expect(exported).not.toMatch(/block\.split\("\\n"\)/);
    expect(clipboard.match(/dashedOutlineBlockLines\(/g)).toHaveLength(2);
    expect(exported.match(/dashedOutlineBlockLines\(/g)).toHaveLength(1);
  });
  it("F10 I-12: clipboard selection ancestry belongs to edits/serialize.ts", () => {
    const text = source("src/document/edits/serialize.ts");
    // One memoised ancestry walk answers "is an ancestor selected" (GH #793), for
    // live and for cold selections: the owner and its three callers.
    expect(text.match(/doc\.byId\[id\]\?\.parent/g)).toHaveLength(1);
    expect(text.match(/selectionRoots\(/g)).toHaveLength(4);
  });
});
