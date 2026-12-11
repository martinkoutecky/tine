import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("I-12: query macro extents compile the native reader; exemplar tine-query macro_extent.rs", () => {
  const source = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
  const frontend = source("./queryMacro.ts");
  expect(frontend).toContain("query_macro_extents_json(raw)");
  expect(frontend).not.toMatch(/function\*? (?:scanBraces|macroAt|ednStringEnd|tqlStringEnd|pageRefEnd|queryMacroExtentFrom)/);
  expect(source("../../crates/lsdoc-wasm/src/lib.rs")).toContain("tine_query::query_macro_extents(raw)");
  expect(source("../../crates/lsdoc-wasm/src/lib.rs")).toContain("tine_base::macro_names::is_query_macro_name(name)");
  expect(source("../../crates/tine-query/src/lib.rs")).toContain(
    "pub use macro_extent::{query_macro_extents, FormFamily};",
  );
});
