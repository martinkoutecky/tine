import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import ts from "typescript";
import { callsImported } from "./tests/sourceOwnership";

function structuralRegexes(source: string): string[] {
  const file = ts.createSourceFile("paste.ts", source, ts.ScriptTarget.Latest, true);
  const found: string[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isRegularExpressionLiteral(node) && node.text.includes("A-Za-z0-9") && node.text.includes(":")) found.push(node.text);
    ts.forEachChild(node, visit);
  };
  visit(file);
  return found;
}

describe("OG-P11 parser ownership", () => {
  it("I-12: clipboard ID claims come from the outline kernel's parser", () => {
    const path = "src/document/edits/paste.ts";
    expect(structuralRegexes(readFileSync(path, "utf8"))).toEqual([]);
    expect(callsImported(path, "pasteIds", "src/text/parse")).toBe(true);
    expect(readFileSync("crates/tine-outline/src/outline/insert.rs", "utf8")).toContain("editor_text::Pasted::read(&node.raw, from_org)");
    expect(readFileSync("crates/tine-text/src/editor_text.rs", "utf8")).toContain("let regions = block_regions::parse(raw, org);");
  });
  it("detects an ASCII property scanner planted back in the client", () => {
    expect(structuralRegexes("const key = /^([A-Za-z0-9_]+)::/.exec(raw);")).toHaveLength(1);
  });
  it("I-12: asset targets come from tine_text::bound::parse_inline_bounded, never delimiter scanning", () => {
    // og-surface (3d3d32bc9) moved the one collector from tine-store's model.rs
    // to tine-core, where Corpus::asset_refs and the store both call it.
    expect(readFileSync("crates/tine-store/src/model.rs", "utf8")).not.toContain("fn collect_asset_refs(");
    const source = readFileSync("crates/tine-names/src/asset_refs.rs", "utf8");
    const collector = source.slice(source.indexOf("pub fn collect_asset_refs("), source.indexOf("fn insert_asset_path("));
    expect(collector).toContain("walk_inline_refs(");
    expect(collector).not.toMatch(/\.find\(|\.lines\(|Regex|regex/);
    expect(collector).toContain("conservative_asset_mentions(text, into)");
    const links = readFileSync("crates/tine-text/src/links.rs", "utf8");
    expect(links).toContain("bound::parse_inline_bounded(");
    expect(links).toContain("Inline::Link");
  });
  it("I-12: durability race tests call the production updater in tine-files", () => {
    const store = readFileSync("crates/tine-store/src/model.rs", "utf8");
    const production = readFileSync("crates/tine-files/src/atomic_file.rs", "utf8");
    expect(store).not.toContain("fn atomic_update_with_hooks(");
    for (const name of ["atomic_update_retries_on_external_change_without_losing_it", "atomic_update_absent_publish_preserves_a_concurrent_creator"]) {
      expect(store).not.toContain(`fn ${name}`);
      // Stop at the test's own closing brace, before any neighbouring updater call.
      const body = new RegExp(`^([ \\t]*)fn ${name}\\(\\)\\s*\\{([\\s\\S]*?)^\\1\\}`, "m").exec(production)?.[2];
      expect(body, name).toMatch(/^\s*atomic_update_with_hooks\s*\(/m);
    }
    expect(production).not.toContain("CONFIG_LOCK");
  });
});


const OUTLINE_LITERAL_REGEX = /[`~]|BEGIN_(?:SRC|EXAMPLE|QUOTE)/i;

function outlineLiteralScanners(source: string): string[] {
  const file = ts.createSourceFile("outline.ts", source, ts.ScriptTarget.Latest, true);
  const found: string[] = [];
  const declCounts = new Map<string, number>();
  const constInits = new Map<string, { init: ts.Expression; scope: ts.Node }>();
  const localFns = new Map<string, ts.FunctionDeclaration>();
  const idUses = new Map<string, ts.Identifier[]>();

  const countDecl = (name: string) => declCounts.set(name, (declCounts.get(name) ?? 0) + 1);
  const collect = (node: ts.Node) => {
    if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name)) {
      countDecl(node.name.text);
      const list = node.parent;
      const isConst = ts.isVariableDeclarationList(list) && (list.flags & ts.NodeFlags.Const) !== 0;
      if (isConst && node.initializer && ts.isVariableStatement(list.parent)) {
        constInits.set(node.name.text, { init: node.initializer, scope: list.parent.parent });
      }
    } else if ((ts.isParameter(node) || ts.isBindingElement(node)) && ts.isIdentifier(node.name)) {
      countDecl(node.name.text);
    } else if (ts.isFunctionDeclaration(node) && node.name) {
      countDecl(node.name.text);
      const exported = node.modifiers?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword);
      if (!exported && node.parent === file) localFns.set(node.name.text, node);
    } else if (ts.isImportSpecifier(node) || ts.isImportClause(node) || ts.isNamespaceImport(node)) {
      if (node.name) countDecl(node.name.text);
    }
    if (ts.isIdentifier(node)) {
      const uses = idUses.get(node.text);
      if (uses) uses.push(node);
      else idUses.set(node.text, [node]);
    }
    ts.forEachChild(node, collect);
  };
  collect(file);

  const encloses = (scope: ts.Node, target: ts.Node): boolean => {
    for (let cur: ts.Node | undefined = target; cur; cur = cur.parent) if (cur === scope) return true;
    return false;
  };

  const resolveExpr = (expr: ts.Expression, at: ts.Node, params: ReadonlyMap<string, string> | null, seen: Set<string>): string | null => {
    if (ts.isStringLiteralLike(expr)) return expr.text;
    if (ts.isTemplateExpression(expr)) {
      let out = expr.head.text;
      for (const span of expr.templateSpans) {
        const part = resolveExpr(span.expression, at, params, seen);
        if (part === null) return null;
        out += part + span.literal.text;
      }
      return out;
    }
    if (ts.isIdentifier(expr)) {
      const name = expr.text;
      if (params?.has(name)) return params.get(name)!;
      const entry = constInits.get(name);
      if (!entry || declCounts.get(name) !== 1 || !encloses(entry.scope, at) || seen.has(name)) return null;
      seen.add(name);
      const value = resolveExpr(entry.init, entry.init, null, seen);
      seen.delete(name);
      return value;
    }
    return null;
  };

  // Closed-world resolution for a non-exported top-level helper function whose every use is a direct call.
  const fnCallBindings = (fn: ts.FunctionDeclaration): Map<string, string>[] | null => {
    if (!fn.name || declCounts.get(fn.name.text) !== 1) return null;
    if (!fn.parameters.every((p) => ts.isIdentifier(p.name) && !p.dotDotDotToken)) return null;
    const calls: ts.CallExpression[] = [];
    for (const id of idUses.get(fn.name.text) ?? []) {
      if (id === fn.name) continue;
      if (ts.isCallExpression(id.parent) && id.parent.expression === id) calls.push(id.parent);
      else return null;
    }
    if (!calls.length) return null;
    const bindings: Map<string, string>[] = [];
    for (const call of calls) {
      if (call.arguments.length !== fn.parameters.length) return null;
      const map = new Map<string, string>();
      for (let i = 0; i < fn.parameters.length; i++) {
        const arg = call.arguments[i];
        if (ts.isSpreadElement(arg)) return null;
        const val = resolveExpr(arg, call, null, new Set());
        if (val === null) return null;
        map.set((fn.parameters[i].name as ts.Identifier).text, val);
      }
      bindings.push(map);
    }
    return bindings;
  };

  const isRegExpCtor = (expr: ts.Expression): boolean =>
    (ts.isIdentifier(expr) && expr.text === "RegExp")
    || (ts.isPropertyAccessExpression(expr) && expr.name.text === "RegExp");

  const visit = (node: ts.Node, enclosingFn: ts.FunctionDeclaration | null) => {
    if (ts.isRegularExpressionLiteral(node) && OUTLINE_LITERAL_REGEX.test(node.text)) found.push(node.text);
    if ((ts.isNewExpression(node) || ts.isCallExpression(node)) && isRegExpCtor(node.expression)) {
      const pattern = node.arguments?.[0];
      if (!pattern || ts.isSpreadElement(pattern)) {
        found.push(node.getText(file));
      } else {
        const contexts: (ReadonlyMap<string, string> | null)[] = enclosingFn?.name && localFns.get(enclosingFn.name.text) === enclosingFn
          ? (fnCallBindings(enclosingFn) ?? [null])
          : [null];
        const unsafe = contexts.some((ctx) => {
          const expanded = resolveExpr(pattern, node, ctx, new Set());
          return expanded === null || OUTLINE_LITERAL_REGEX.test(expanded);
        });
        if (unsafe) found.push(node.getText(file));
      }
    }
    if (ts.isStringLiteralLike(node) && /BEGIN_(?:SRC|EXAMPLE|QUOTE)|```|~~~/i.test(node.text)) found.push(node.text);
    const nextFn = ts.isFunctionDeclaration(node) ? node
      : (ts.isFunctionExpression(node) || ts.isArrowFunction(node) || ts.isMethodDeclaration(node)) ? null
      : enclosingFn;
    ts.forEachChild(node, (child) => visit(child, nextFn));
  };
  visit(file, null);
  return found;
}

describe("OG-P11B one parser door", () => {
  it("I-12: outline paste delegates to Rust via render/parse.ts and inlineLiteral uses blockRegions, never a fence/src recognizer", () => {
    const source = readFileSync("src/text/outline.ts", "utf8");
    const literal = readFileSync("src/text/inlineLiteral.ts", "utf8");
    expect(source).toContain('from "./parse"');
    expect(literal).toMatch(/blockRegions\((\w+), format\)\.literals/);
    expect(outlineLiteralScanners(source)).toEqual([]);
    expect(outlineLiteralScanners(literal)).toEqual([]);
  });
  it("detects planted fence and src recognition in outline paste", () => {
    for (const source of [
      "const fence = /^`{3,}/.exec(line);",
      'const src = line.startsWith("#+BEGIN_SRC");',
      'const close = new RegExp(marker);',
      'const fence = "```"; const close = new RegExp(`^${fence}`);',
      "new RegExp(marker);",
      "new RegExp(`${f()}`);",
      'const fence = "`{3,}"; const close = new RegExp(`^${fence}`);',
      'function r(s: string) { return new RegExp(`^${s}`); } const x = r("```");',
      'function r(s: string) { return new RegExp(`^${s}`); } const x = r(marker);',
    ]) {
      expect(outlineLiteralScanners(source), source).not.toEqual([]);
    }
    expect(outlineLiteralScanners('const fence = "```"; const close = new RegExp(`^${fence}`);'))
      .toContain("new RegExp(`^${fence}`)");
  });
  it("I-12: BEGIN_QUERY payloads use query_edn::inspect_begin_query via native and wasm adapters", () => {
    const native = readFileSync("crates/tine-render/src/render.rs", "utf8");
    const wasm = readFileSync("crates/lsdoc-wasm/src/lib.rs", "utf8");
    const live = readFileSync("src/render/beginQuery.ts", "utf8");
    expect(native).toContain("tine_query::query_edn::inspect_begin_query(payload)");
    expect(wasm).toContain("query_edn::inspect_begin_query(source)");
    expect(live).toContain('query_edn_json(payload, "begin_query", "")');
    expect(live).toContain('query_edn_json(raw, "begin_query_payload", "")');
    expect(wasm).toContain("tine_query::begin_query_payload(source)");
    expect(native).not.toMatch(/fn (?:skip_edn_trivia|edn_\w+_end|parse_begin_query_map|unquote_begin_query_title|has_edn_keyword)\(/);
    expect(live).not.toMatch(/readEdn|ednSlice|unquoteEdnString|function queryMap/);
  });
});

function propertyOrMarkerScanners(source: string): string[] {
  const file = ts.createSourceFile("client.ts", source, ts.ScriptTarget.Latest, true);
  const found: string[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isRegularExpressionLiteral(node) && /::|TODO|DOING|\[\^?ABC/.test(node.text)) found.push(node.text);
    if (ts.isNewExpression(node) && node.expression.getText(file) === "RegExp") found.push(node.getText(file));
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)
        && ["indexOf", "lastIndexOf", "split", "startsWith"].includes(node.expression.name.text)
        && node.arguments.some((arg) => ts.isStringLiteralLike(arg) && /::|TODO|DOING/.test(arg.text))) {
      found.push(node.getText(file));
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  return found;
}

describe("OG-P12 parser-owned properties, references and header spans", () => {
  it("I-12: property clients use render/parse.ts blockRegions or native property_line_json; imitate sheet/renameField.ts", () => {
    const rename = readFileSync("src/sheet/renameField.ts", "utf8");
    expect(rename).toContain("blockRegions(raw, format).properties");
    expect(rename).not.toMatch(/mdOccurrence|orgOccurrence|PROP_LINE/);
    expect(propertyOrMarkerScanners(rename)).toEqual([]);
    const block = readFileSync("src/render/block.ts", "utf8");
    const lineReader = block.slice(block.indexOf("export function isPropertyLine"), block.indexOf("/** A page-property"));
    expect(lineReader).toContain("acceptedPropertyLine(line)");
    expect(propertyOrMarkerScanners(lineReader)).toEqual([]);
    const props = readFileSync("src/text/properties.ts", "utf8");
    for (const name of ["readPropertyValue", "pagePropertyEntries"]) {
      const start = props.indexOf(`export function ${name}`);
      const next = props.indexOf("\nexport ", start + 1);
      expect(propertyOrMarkerScanners(props.slice(start, next < 0 ? undefined : next))).toEqual([]);
    }
    expect(props).toContain("property_line_json(line)");
    expect(props).toContain('page_regions_json(parts, format === "org", authored)');
  });
  it("I-12: reference targets and accepted nested nodes use native block_regions policies; imitate text/pageRefs.ts", () => {
    const frontend = readFileSync("src/text/pageRefs.ts", "utf8");
    expect(frontend).toContain("reference_target_name(");
    expect(frontend).not.toMatch(/decode_page_name|lastIndexOf|new RegExp|\.indexOf\(|\.match(?:All)?\(|\.exec\(|\.test\(/);
    // A block's page references are the evidence's own walk, in wasm too.
    expect(readFileSync("src/actions/blockSwipeWiring.ts", "utf8")).toContain("block_reference_names(raw,");
    expect(readFileSync("crates/lsdoc-wasm/src/lib.rs", "utf8")).toContain("tine_text::reference_evidence::project_with_config(");
    const native = readFileSync("crates/tine-text/src/reference_evidence/walk.rs", "utf8");
    expect(native).toContain("use crate::{block_regions, property_refs};");
    expect(native).toContain("block_regions::reference_target_name(");
    expect(native).not.toMatch(/fn nested_names|fn local_asset/);
    const model = readFileSync("crates/tine-store/src/model.rs", "utf8");
    // The referenced-name collector's property share (CM step 2 batch 5 renamed
    // `property_refs` to `visit_block_property_and_evidence_names`).
    const anchor = model.indexOf("fn visit_block_property_and_evidence_names");
    expect(anchor).toBeGreaterThan(-1);
    const references = model.slice(anchor, model.indexOf("pub(crate) enum Withdrawal"));
    expect(references).not.toContain("parse_property_line");
    expect(references).toContain("reference_evidence::linkable_property_names(");
    expect(references).toContain("projection.reference_source()");
  });
  it("recognizes planted second property and task grammars", () => {
    for (const source of ['const p = /^foo::/.test(raw)', 'const m = /^(TODO|DOING) /.exec(raw)', 'const p = raw.indexOf("::")', 'const m = raw.startsWith("TODO ")', 'const p = new RegExp(grammar)']) {
      expect(propertyOrMarkerScanners(source)).toHaveLength(1);
    }
  });
});

// OG-P12B: header properties, code fences and task markers each have ONE answerer, the parser.
function fenceRecognizers(source: string): string[] {
  const file = ts.createSourceFile("client.ts", source, ts.ScriptTarget.Latest, true);
  const found: string[] = [];
  const fence = /`{3}|~{3}|BEGIN_(?:SRC|EXAMPLE|QUOTE)/i;
  const visit = (node: ts.Node) => {
    if (ts.isRegularExpressionLiteral(node) && (/[`~]{2,}|[`~]\{3|BEGIN_/i.test(node.text) || /\[`~\]/.test(node.text))) found.push(node.text);
    if (ts.isNewExpression(node) && node.expression.getText(file) === "RegExp") {
      const pattern = node.arguments?.[0];
      const text = !pattern ? "" : ts.isStringLiteralLike(pattern) ? pattern.text
        : ts.isTemplateExpression(pattern) ? pattern.head.text + pattern.templateSpans.map((span) => span.literal.text).join("") : "";
      if (/[`~]\{|[`~]{2,}|BEGIN_/i.test(text) || /\[`~\]/.test(text)) found.push(node.getText(file));
    }
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)
        && ["indexOf", "lastIndexOf", "split", "startsWith", "endsWith", "match", "matchAll", "test", "exec"].includes(node.expression.name.text)
        && node.arguments.some((arg) => ts.isStringLiteralLike(arg) && fence.test(arg.text))) {
      found.push(node.getText(file));
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  return found;
}

function priorityOrMarkerRecognizers(source: string): string[] {
  const file = ts.createSourceFile("client.ts", source, ts.ScriptTarget.Latest, true);
  const found: string[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isRegularExpressionLiteral(node) && /\\\[#|\[#|TODO|DOING|NOW|LATER|WAITING/.test(node.text)) found.push(node.text);
    if (ts.isNewExpression(node) && node.expression.getText(file) === "RegExp") found.push(node.getText(file));
    ts.forEachChild(node, visit);
  };
  visit(file);
  return found;
}

describe("OG-P12B one answerer for page headers, fences and task markers", () => {
  it("I-12: the Markdown page header is render/parse.ts-owned page_header_json; imitate text/properties.ts pageHeader", () => {
    const props = readFileSync("src/text/properties.ts", "utf8");
    expect(props, "I-12: page-header recognition belongs to the wasm door page_header_json (Rust block_regions::page_header)").toContain("page_header_json(raw)");
    for (const name of ["isPageHeaderPropertiesOnly", "splitPagePreamble", "pagePropertyEntries"]) {
      const start = props.indexOf(`export function ${name}`);
      const next = props.indexOf("\nexport ", start + 1);
      expect(propertyOrMarkerScanners(props.slice(start, next < 0 ? undefined : next)),
        `I-12: ${name} must read the parser's page_header_json, not scan lines`).toEqual([]);
    }
    expect(props).not.toMatch(/function parsePageHeaderPropertyLine/);
    // The ONE header predicate (`PageHeader::candidate` computed in `page_header_in`
    // from `header.whole`, exposed via `header_root` and `promotable_first_root`) lives
    // in tine-text; unchanged_save.rs calls them, and no file in tine-store/src
    // duplicates the predicate or childless check (GH #210).
    const header = readFileSync("crates/tine-text/src/page_header.rs", "utf8");
    const preamble = readFileSync("crates/tine-text/src/page_preamble.rs", "utf8");
    expect(preamble, "I-12: PageHeader::candidate is computed from header.whole").toMatch(/candidate\s*=\s*header\.whole/);
    expect(header, "I-12: is_page_header_candidate reads page_header(raw).candidate").toMatch(/fn is_page_header_candidate[\s\S]{0,120}page_header\(raw\)\.candidate/);
    const unchanged = readFileSync("crates/tine-store/src/model/unchanged_save.rs", "utf8");
    const layoutRetention = readFileSync("crates/tine-text/src/layout_retention.rs", "utf8");
    expect(unchanged).toContain("header_root(");
    expect(layoutRetention).toContain("promotable_first_root(");
    const storeFiles = readdirSync("crates/tine-store/src", { recursive: true, withFileTypes: true })
      .filter((e) => e.isFile() && e.name.endsWith(".rs"))
      .map((e) => join(e.parentPath, e.name));
    for (const file of storeFiles) {
      const src = readFileSync(file, "utf8");
      expect(src, `${file} must not name is_page_header_candidate`).not.toContain("is_page_header_candidate");
      expect(src, `${file} must not spell children.is_empty() && `).not.toContain("children.is_empty() && ");
    }
    const store = readFileSync("crates/tine-store/src/model.rs", "utf8");
    expect(store).not.toMatch(/fn page_header_property_line|fn page_header_properties_only/);
    const query = readFileSync("crates/tine-store/src/query.rs", "utf8");
    expect(query).toContain("tine_text::page_header::page_alias_spellings(");
    expect(query).not.toMatch(/page_header_only\(|fn is_properties_only/);
    const conflicts = readFileSync("crates/tine-pagehost/src/conflicts.rs", "utf8")
      + readFileSync("crates/tine-pagehost/src/conflicts/queue.rs", "utf8");
    expect(conflicts, "I-12: conflict preambles are read through block_regions::parse_document").toContain("tine_text::block_regions::parse_document(");
    expect(conflicts).not.toMatch(/fn pre_property\(/);
  });
  it("I-12: code fences come from the parser's literal_blocks (src/text/fences.ts); imitate editor/codeFence.ts", () => {
    for (const path of ["src/text/fences.ts", "src/editor/codeFence.ts", "src/text/calc.ts", "src/editor/autocomplete.ts", "src/render/block.ts"]) {
      expect(fenceRecognizers(readFileSync(path, "utf8")),
        `I-12: ${path} must not recognize fences itself; use codeFences()/caretInFence() in src/text/fences.ts (blockRegions literal_blocks)`).toEqual([]);
    }
    const fences = readFileSync("src/text/fences.ts", "utf8");
    expect(fences).toContain("literal_blocks");
    expect(fences).toContain("open_fence");
    const rust = readFileSync("crates/tine-text/src/block_regions.rs", "utf8");
    expect(rust, "the unclosed-fence editor policy has exactly one home").toMatch(/fn open_fence\(/);
  });
  it("I-12: marker and priority spans come from markers.ts headerTokens (the parser's header)", () => {
    for (const path of ["src/markers.ts", "src/render/block.ts", "src/sheet/fields.ts"]) {
      expect(priorityOrMarkerRecognizers(readFileSync(path, "utf8")),
        `I-12: ${path} must not recognize markers/priority; use headerTokens() in src/markers.ts`).toEqual([]);
    }
    const format = readFileSync("src/text/format.ts", "utf8");
    const setPriority = format.slice(format.indexOf("export function setPriority"), format.indexOf("\nexport ", format.indexOf("export function setPriority") + 1));
    expect(priorityOrMarkerRecognizers(setPriority), "I-12: setPriority must edit the parser's priority span").toEqual([]);
    expect(readFileSync("src/markers.ts", "utf8")).toContain("header_tokens_json(");
  });
  it("detects planted second fence and marker grammars", () => {
    for (const source of ['const f = /^`{3,}/.exec(line);', 'const f = /^\\s*(`{3,}|~{3,})/.exec(line)', 'const s = line.startsWith("#+BEGIN_SRC");', 'const g = new RegExp("^(`{3,}|~{3,})")', 'const t = line.match("```")']) {
      expect(fenceRecognizers(source)).not.toEqual([]);
    }
    for (const source of ['const p = /^\\[#[ABC]\\]/.exec(raw)', 'const m = /^(TODO|DOING)\\b/.exec(raw)']) {
      expect(priorityOrMarkerRecognizers(source)).not.toEqual([]);
    }
  });
});
