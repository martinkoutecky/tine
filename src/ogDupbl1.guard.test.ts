import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
const source = (path: string) => readFileSync(path, "utf8");
describe("OG-DUPBL1 one answerer", () => {
  it("keeps list-type key matching at the text owner", () => {
    for (const path of ["src/document/edits/properties.ts", "src/components/ContextMenu.tsx", "crates/tine-graph-features/src/render_facets.rs"]) {
      expect(source(path), path).not.toMatch(/["']logseq\.order[-_]list[-_]type["']/);
    }
  });
  it("I-12: ordered glyphs belong to tine-core ordinal, with a thin wasm adapter", () => {
    expect(source("src/document/edits/properties.ts")).toContain("ordered_list_glyph(idx, depth)");
    expect(source("src/document/edits/properties.ts")).not.toMatch(/function toLetters|function toRoman/);
    expect(source("crates/tine-graph-features/src/render_facets.rs")).toContain("tine_core::ordinal::glyph(");
    expect(source("crates/tine-graph-features/src/render_facets.rs")).not.toMatch(/fn letters|fn roman/);
    expect(source("crates/lsdoc-wasm/src/lib.rs")).toContain('tine_core::ordinal::glyph(');
  });
  it("I-4/I-12: PDF identity sanitization belongs to tine-ops pdf_key, never a frontend twin", () => {
    expect(source("src/pdf/pdf.ts")).toContain("pdf_asset_key(filename, true)");
    expect(source("src/pdf/pdf.ts")).not.toMatch(/function sanitize|codePointAt\(|replace\(/);
    expect(source("crates/tine-ops/src/pdf.rs")).toContain("crate::pdf_key::asset_key(");
    expect(source("crates/tine-ops/src/pdf.rs")).not.toContain("fn sanitize_filename");
    expect(source("crates/lsdoc-wasm/src/lib.rs")).toContain('tine_ops::pdf_key::asset_key(');
  });
  it("I-4/I-12: favorites reads no page metadata of its own (it never takes over an existing page)", () => {
    expect(source("src/favorites.ts")).not.toContain("hasMarker(");
    expect(source("src/favorites.ts")).toContain('await import("./document")');
    expect(source("src/favorites.ts")).not.toContain("pagePropertyEntries");
    expect(source("src/favorites.ts")).not.toContain("IS_ARRANGEMENT_PAGE");
  });

});
