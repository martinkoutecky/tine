import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { callsImported, declaresArrayConstant, declaresFunction, importsFrom } from "./tests/sourceOwnership";

const source = (path: string) => readFileSync(path, "utf8");
describe("OG-DUPAL1 shared computation owners", () => {
  it("F04 I-12: leaf classification belongs to query/queryIr.ts and native visitation to Filter::visit_leaves", () => {
    for (const path of ["src/query/queryBuilder.ts", "src/query/querySheetParts.tsx"]) {
      expect(importsFrom(path, "isLeafLike", "src/query/queryIr"), `I-12: ${path} must import isLeafLike from query/queryIr.ts`).toBe(true);
      expect(declaresFunction(path, "isLeafLike"), `I-12: ${path} must not declare its own isLeafLike`).toBe(false);
    }
    expect(source("src/query/index.ts"), "I-12: the query door must re-export isLeafLike from query/queryIr.ts").toMatch(/^export \{[^}]*\bisLeafLike\b[^}]*\} from "\.\/queryIr";$/m);
    const native = source("crates/tine-query/src/ir.rs");
    for (const name of ["any_leaf", "for_each_leaf"]) {
      const start = native.indexOf(`pub fn ${name}`);
      const end = native.indexOf("\n    }", start);
      expect(native.slice(start, end), "I-12: use Filter::visit_leaves; preserve ControlFlow short-circuiting").toContain("self.visit_leaves(");
    }
  });
  it("F06 I-12: sanitizer inventories belong to fixtures/html-sanitize-policy.json (single table, no browser.attributes)", () => {
    expect(importsFrom("src/render/htmlSanitize.ts", "default", "fixtures/html-sanitize-policy.json")).toBe(true);
    expect(source("crates/tine-core/src/html_sanitize.rs")).toContain('include_str!("../../../fixtures/html-sanitize-policy.json")');
    expect(declaresArrayConstant("src/render/htmlSanitize.ts", /^RAW_HTML_(?:TAGS|ATTRS)$/)).toBe(false);
    expect(source("src/render/htmlSanitize.ts")).not.toMatch(/policy\.browser\.attributes|\bRAW_HTML_ATTRS\b/);
    expect(source("src/render/htmlSanitize.ts")).toContain("policy.genericAttributes");
    expect(source("src/render/htmlSanitize.ts")).toContain("policy.tagAttributes");
    expect(source("src/render/htmlSanitize.ts")).toContain("policy.schemes");
    expect(source("src/render/htmlSanitize.ts")).toContain("ALLOWED_URI_REGEXP");
    expect(source("crates/tine-core/src/html_sanitize.rs")).not.toMatch(/const TAGS|tag_attrs\.insert/);
    const rawPolicy = JSON.parse(source("fixtures/html-sanitize-policy.json")) as Record<string, unknown>;
    expect(rawPolicy.browser).toBeUndefined();
    expect(rawPolicy.native).toBeUndefined();
    expect((rawPolicy.export as Record<string, unknown>)?.denyDataTagAttributes).toBeUndefined();
  });
  it("F09 I-12: link destination formatting belongs to src/names (tine_names::link)", () => {
    for (const path of ["src/render/inline.tsx", "src/render/renderedText.ts", "src/render/inlineLabel.ts", "src/actions/nearestLink.ts"]) {
      expect(declaresFunction(path, "urlDest"), `I-12: ${path} must not declare its own urlDest`).toBe(false);
    }
    expect(importsFrom("src/render/renderedText.ts", "linkDestination", "src/names")).toBe(true);
    expect(importsFrom("src/render/inlineLabel.ts", "linkDestination", "src/names")).toBe(true);
  });
  it("F11 I-12: schema guard mechanics belong to schemaGuards.ts; schemas own diagnostics and plain-text policy", () => {
    for (const path of ["src/plugins/manifest.ts", "src/plugins/settings.ts", "src/plugins/registry.ts", "src/prefs/themes/manifest.ts"]) {
      expect(callsImported(path, "schemaGuards", "src/schemaGuards"), `I-12: ${path} must build its guards with schemaGuards()`).toBe(true);
      for (const name of ["record", "object", "knownKeys", "stringField", "text"]) {
        expect(declaresFunction(path, name), `I-12: ${path} must not declare its own ${name}()`).toBe(false);
      }
    }
  });
});
