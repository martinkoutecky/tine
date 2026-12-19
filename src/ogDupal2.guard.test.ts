import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

const read = (path: string) => readFileSync(path, "utf8");
it("I-12: visible preorder belongs to document/tree.ts collect; find traversal to inpageFind.ts createLiveMatches", () => {
  const tree = read("src/document/tree.ts");
  expect(tree.match(/function collect\(/g)).toHaveLength(1);
  expect(tree).not.toContain("const walk =");
  expect(tree.match(/collect\((?:page\.roots|page\(\)|outline\.roots|roots\b)/g)).toHaveLength(5);
  const find = read("src/inpageFind.ts");
  expect(find).not.toContain("const walk =");
  expect(find.match(/visit\(scope\.roots\)/g)).toHaveLength(1);
  expect(find.match(/visit\(block\.children\)/g)).toHaveLength(1);
});
it("I-12: imported outline construction and deletion use the outline kernel. moves.ts and carry.ts write no block's page", () => {
  const blocks = read("src/document/edits/blocks.ts");
  expect(blocks).toContain('verb: "insert_outline"');
  expect(blocks).not.toMatch(/function createOutline|function outlineRaw|const create =/);
  // One owner asks the kernel for every imported outline: insertOutlineWithEdit (og-enter-family-1109).
  expect(blocks.match(/importedOutlineChange\(\w+, nodes/g)).toHaveLength(1);
  // Block and selection deletion are the kernel's verb (outline-kernel M1).
  expect(blocks).toContain('outlineChange({ verb: "delete", keys: [id] }');
  expect(blocks).not.toMatch(/removeSubtree|delete s\.byId/);
  const selection = read("src/document/edits/manyBlocks.ts");
  expect(selection).toContain('outlineChange({ verb: "delete", keys: ids }');
  expect(selection).not.toMatch(/removeSubtree|delete s\.byId/);
  for (const name of ["blocks", "manyBlocks"]) expect(read(`src/document/edits/${name}.ts`)).not.toContain("const rm =");
  const moves = read("src/document/edits/moves.ts");
  expect(moves).not.toContain("const reassign =");
  expect(moves).not.toMatch(/\.page\s*=(?!=)/);
  expect(read("src/document/edits/carry.ts")).not.toMatch(/\.page\s*=(?!=)/);
});
it("I-12: page properties and raw history use the outline kernel to place or remove a header", () => {
  for (const path of ["src/document/edits/properties.ts", "src/document/history.ts"]) {
    const source = read(path);
    expect(source).toContain('verb: "insert_page_start"');
    expect(source).toContain('verb: "remove_page_header"');
    expect(source).not.toMatch(/\.roots(?:\s*=(?!=)|\.(?:shift|unshift|splice)\()/);
  }
});
it("I-12: external opening, month stepping and option publication use components/primitives.ts; raw formula commits use FormulaEditor.tsx createAstCommit", () => {
  for (const [path, prim] of [
    ["src/prefs/view/AboutTab.tsx", "../../components/primitives"],
    ["src/actions/HelpShortcuts.tsx", "../components/primitives"],
  ] as const) {
    const source = read(path);
    expect(source).toContain(`from "${prim}"`);
    expect(source).not.toContain(".openExternal(");
  }
  for (const name of ["CalendarJump", "DatePicker"]) {
    const source = read(`src/components/${name}.tsx`);
    expect(source).toContain("stepMonth(view(), delta)");
    expect(source).not.toContain("% 12");
  }
  for (const path of ["src/references/view/ExportModal.tsx", "src/pdf/view/PdfExportDialog.tsx"]) {
    const source = read(path);
    expect(source).toContain("optionsUpdater(opts, setOpts,");
    expect(source).not.toContain("...patch");
  }
  const formula = read("src/editor/FormulaEditor.tsx");
  expect(formula.match(/parseAstText\(value\(\)\)/g)).toHaveLength(1);
  expect(formula.match(/= createAstCommit\(/g)).toHaveLength(2);
  const check = read("crates/tine-store/src/bin/tine-check.rs");
  expect(check).toContain("use tine_text::org::trailing_newlines;");
  expect(check).not.toContain("fn trailing_newlines(");
});
it("I-12: board field and formula reference codecs belong to sheet/boardColumns.ts", () => {
  for (const path of ["src/components/ContextMenu.tsx", "src/sheet/SheetBoard.tsx", "src/sheet/SheetTable.tsx"]) {
    const source = read(path);
    expect(source).toContain("formulaReferenceName");
    expect(source).not.toContain("function formulaReferenceName(");
  }
  const menu = read("src/components/ContextMenu.tsx");
  expect(menu).toContain("groupFieldForToken(props.groupBy)");
  expect(menu).not.toContain('raw.startsWith("formula.")');
});
it("I-12: body and standalone macro viewport lifecycle use createNearBlockMount.ts", () => {
  for (const path of ["src/render/body.tsx", "src/render/DeferredStandaloneMacro.tsx"]) {
    const source = read(path);
    expect(source).toContain("createNearBlockMount(props");
    expect(source).not.toMatch(/observeNear\(|unobserveNear\(|renderedBlocks\.(?:add|has)/);
  }
});
