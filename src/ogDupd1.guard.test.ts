import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import ts from "typescript";
import { callsImported } from "./tests/sourceOwnership";
const read = (path: string) => readFileSync(path, "utf8");
function regexes(source: string): string[] {
  const file = ts.createSourceFile("reader.ts", source, ts.ScriptTarget.Latest, true);
  const out: string[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isRegularExpressionLiteral(node)) out.push(node.text);
    ts.forEachChild(node, visit);
  };
  visit(file); return out;
}
describe("OG-DUPD1 parser ownership", () => {
  it("I-12: annotation metadata comes from facetsOf and pageHeaderProperties; imitate document/annotation.ts", () => {
    const source = read("src/document/annotation.ts");
    expect(regexes(source), "I-12: metadata belongs to the parser and PDF paths belong to the shared Rust resolver").toEqual([]);
    expect(callsImported("src/document/annotation.ts", "pdf_asset_file", "src/interface/wasm/lsdoc_wasm", "pdfAssetFile"), "I-12: PDF paths use the same resolver as the highlights writer").toBe(true);
    expect(callsImported("src/document/annotation.ts", "facetsOf", "src/text"), "I-12: block annotation metadata is read through facetsOf").toBe(true);
    expect(callsImported("src/editor/ClassicBlockEditor.tsx", "annotationInfo", "src/document"), "I-12: ClassicBlockEditor reads annotation metadata through annotationInfo").toBe(true);
    expect(callsImported("src/document/annotation.ts", "pageHeaderProperties", "src/document/edits/properties"), "I-12: page annotations read pageHeaderProperties").toBe(true);
  });
  it("I-12: loaded collision and merge identity read accepted ids; imitate blockIdentity.ts existingBlockId", () => {
    const model = read("src/document/model.ts");
    expect(regexes(model), "I-12: loaded identities must use existingBlockId, never raw ID patterns").toEqual([]);
    expect(callsImported("src/document/model.ts", "pasteIds", "src/text/parse"), "I-12: loaded identity claims come from pasteIds").toBe(true);
    expect(callsImported("src/document/edits/blocks.ts", "loadedHolders", "src/document/model"), "I-12: outline import asks the loaded holder index").toBe(true);
    expect(callsImported("src/document/edits/paste.ts", "loadedHolders", "src/document/model"), "I-12: paste asks the same loaded holder index").toBe(true);
    const blocks = read("src/document/edits/blocks.ts");
    expect(blocks).not.toMatch(/const idPresent|const idLine/);
    expect(callsImported("src/blockIdentity.ts", "authoredIdOf", "src/text"), "I-12: accepted ids come from the text reader's authoredIdOf").toBe(true);
    expect(callsImported("src/text/facets.ts", "blockRegions", "src/text/parse"), "I-12: authoredIdOf reads the parser's blockRegions").toBe(true);
  });
  it("I-12: caret link recognition belongs to parseBlock AST spans; imitate actions/nearestLink.ts", () => {
    const source = read("src/actions/nearestLink.ts");
    expect(regexes(source), "I-12: caret links/tags may not have a second lexical grammar").toEqual([]);
    expect(callsImported("src/actions/nearestLink.ts", "parseBlock", "src/text/parse"), "I-12: caret links come from parseBlock").toBe(true);
    expect(source).toContain("inline.span");
    expect(regexes("const scan = /#\\S+/g;")).toHaveLength(1);
  });
});
