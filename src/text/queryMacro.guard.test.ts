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

const read = (file: string) => readFileSync(new URL(file, import.meta.url), "utf8");

it("only the suffix serializer relocates nested positions", () => {
  const view = read("../render/queryItems.ts");
  const bypass = /\bparse_inline_json\b|\.(?:children|label)\s*\.map\b|\.span_map\s*(?:=|\.\s*map\b)|\b(?:indexOf|lastIndexOf)\(["']}}/;
  expect(view).not.toMatch(bypass);
  for (const extra of [
    "node.children.map(relocate)", "node.label.map(relocate)", "plain.span_map = moved",
    'raw.indexOf("}}")', "import { parse_inline_json as parse } from './wasm/lsdoc_wasm.js'",
  ]) expect(view + extra).toMatch(bypass);
  expect(view.match(/\bqueryMacroExtents\(/g)).toHaveLength(1);
  expect(view.match(/\bquery_suffix_json\(/g)).toHaveLength(1);
  const generic = read("../render/parse.ts");
  const overlay = /\b(?:queryItems|query_suffix_json|query_macro_extents_json|queryMacroExtents)\b/;
  expect(generic).not.toMatch(overlay);
  expect(generic + "queryItems(raw)(inline)").toMatch(overlay);
  const extraScan = /\b(?:queryMacroExtents|query_macro_extents_json|query_suffix_json)\b/;
  for (const caller of ["../render/inline.tsx", "../render/body.tsx", "../inpageFindHosts.ts"]) {
    expect(read(caller)).not.toMatch(extraScan);
    expect(read(caller) + "queryMacroExtents(raw)").toMatch(extraScan);
  }
});

it("keeps mutable native block and inline visitors in their established owners", () => {
  const visitors = (source: string) => Array.from(source.matchAll(
    /\bfn\s+(\w+)[^{;]*?:\s*&mut\s+(?:Vec<|\[)?(?:Block|Inline|ListItem|Table)\b/g,
  ), match => match[1]);
  const files = ["tine-text/src/block", "tine-text/src/render", "tine-graph-features/src/render",
    "tine-graph-features/src/render_query_source", "tine-graph-features/src/publication_source"];
  expect(files.flatMap(file => visitors(read("../../crates/" + file + ".rs")))).toEqual([
    "restore_inlines", "restore_list_items", "restore_blocks", "restore_bare_task", "body_html",
    "visit_inlines", "visit_nodes", "restore_arguments",
  ]);
  for (const type of ["Block", "ListItem", "Table"]) {
    expect(visitors("fn second(nodes: &mut [" + type + "]) {}")).toEqual(["second"]);
    expect(visitors("fn inspect(nodes: &[" + type + "]) {}")).toEqual([]);
  }
});
