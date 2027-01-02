// The walls in Rust: reads crates/*/src and app/src as syntax trees, resolves what `use` renames, and never compiles.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { createRequire } from "node:module";
import { Language, Parser, type Node } from "web-tree-sitter";
import { type Directions, type Refusal, type Rule, countLines, isBracket, isIn, isMarker, isSearched, moduleOf } from "./directions.ts";

type File = { path: string; crate: string; module: string; tree: Node; text: string; tests: [number, number][] };
export type RustResult = { refusals: Refusal[]; notes: string[]; interfaces: Map<string, string>; lines: Map<string, number> };

/** Bags without a type, whatever they are called where they are used. */
const BAGS = ["Value", "Map", "json", "value", "to_value", "from_value"].map((n) => ["serde_json", n]).concat([["std", "any", "Any"], ["core", "any", "Any"]]);
const SEARCH = /^(find|rfind|contains|starts_with|ends_with|r?split\w*|strip_\w+|r?match\w*|r?match_indices|replacen?|trim_\w+|eq|ne|position|memmem)$/;
const COMMENTS = new Set(["line_comment", "block_comment"]);
const ITEMS = new Set(["struct_item", "enum_item", "union_item", "type_item", "const_item", "static_item", "trait_item", "function_item", "use_declaration", "extern_crate_declaration"]);

const all = (n: Node, ...types: string[]): Node[] => n.descendantsOfType(types).filter((x): x is Node => x !== null);
const kids = (n: Node): Node[] => n.children.filter((x): x is Node => x !== null);
const named = (n: Node, type: string): Node[] => kids(n).filter((x) => x.type === type);

/** `a::b::<T>::c` as [a, b, c]; undefined for paths that begin with a type. */
function path(n: Node | null): string[] | undefined {
  if (!n) return [];
  if (n.type === "generic_type" || n.type === "generic_type_with_turbofish") return path(n.childForFieldName("type"));
  if (/^(scoped_identifier|scoped_type_identifier)$/.test(n.type)) {
    const before = path(n.childForFieldName("path"));
    return before && [...before, plainName(n.childForFieldName("name")!)];
  }
  return /^(identifier|type_identifier|crate|self|super|metavariable)$/.test(n.type) ? [plainName(n)] : undefined;
}
const plainName = (n: Node): string => n.text.replace(/^r#/, "");

type Use = { path: string[]; name: string; glob: boolean; at: Node; public: boolean };

/** Every name that a `use` brings, with its whole path. */
function uses(tree: Node): Use[] {
  const found: Use[] = [];
  for (const u of all(tree, "use_declaration")) {
    const isPublic = named(u, "visibility_modifier").length > 0;
    const walk = (n: Node, before: string[]): void => {
      const add = (p: string[], name: string, glob = false): void => void found.push({ path: p, name, glob, at: n, public: isPublic });
      if (n.type === "use_list") kids(n).filter((k) => k.isNamed && !COMMENTS.has(k.type)).forEach((k) => walk(k, before));
      else if (n.type === "scoped_use_list") walk(n.childForFieldName("list")!, [...before, ...(path(n.childForFieldName("path")) ?? [])]);
      else if (n.type === "use_as_clause") add(clean([...before, ...(path(n.childForFieldName("path")) ?? [])]), n.childForFieldName("alias")!.text);
      else if (n.type === "use_wildcard") add([...before, ...(path(kids(n)[0] ?? null) ?? [])], "*", true);
      else {
        const p = clean([...before, ...(path(n) ?? [])]);
        add(p, p.at(-1) ?? "");
      }
    };
    walk(u.childForFieldName("argument")!, []);
  }
  for (const e of all(tree, "extern_crate_declaration")) {
    const name = e.childForFieldName("name")!.text;
    found.push({ path: [name], name: e.childForFieldName("alias")?.text ?? name, glob: false, at: e, public: false });
  }
  return found;
}
const clean = (p: string[]): string[] => (p.length > 1 && p.at(-1) === "self" ? p.slice(0, -1) : p);

/** Rows of `#[cfg(test)]` and `#[test]` items, and the files that `#[cfg(test)] mod x;` names. */
function tests(tree: Node, file: string): { rows: [number, number][]; files: string[] } {
  const rows: [number, number][] = [];
  const files: string[] = [];
  for (const a of all(tree, "attribute_item", "inner_attribute_item")) {
    if (!/^#!?\[(cfg\(test\)|test)\]$/.test(a.text.replace(/\s/g, ""))) continue;
    if (a.type === "inner_attribute_item") rows.push([0, tree.endPosition.row]);
    let item = a.nextNamedSibling;
    while (item && (item.type === "attribute_item" || COMMENTS.has(item.type))) item = item.nextNamedSibling;
    if (!item) continue;
    rows.push([a.startPosition.row, item.endPosition.row]);
    if (item.type === "mod_item" && !item.childForFieldName("body")) {
      const folder = /\/(lib|main|mod)\.rs$/.test(file) ? file.replace(/[^/]+$/, "") : file.replace(/\.rs$/, "/");
      files.push(folder + item.childForFieldName("name")!.text);
    }
  }
  return { rows, files };
}

export async function checkRust(root: string, paths: string[], directions: Directions): Promise<RustResult> {
  await Parser.init();
  const parser = new Parser();
  parser.setLanguage(await Language.load(createRequire(import.meta.url).resolve("tree-sitter-rust/tree-sitter-rust.wasm")));
  const result: RustResult = { refusals: [], notes: [], interfaces: new Map(), lines: new Map() };

  let files: File[] = [];
  const testFiles: string[] = [];
  for (const p of paths.filter((p) => /^(crates\/[^/]+|app)\/src\/.*\.rs$/.test(p))) {
    const crate = p.startsWith("app/") ? "app" : p.split("/")[1]!;
    const module = moduleOf(p);
    if (!module || !directions.allowed.has(module)) {
      result.refusals.push({ file: p, line: 1, rule: "direction", what: `crates/${crate} stands in no line of design/directions.txt` });
      continue;
    }
    const text = readFileSync(join(root, p), "utf8");
    const tree = parser.parse(text.replace(/&raw\b(?!\s+(const|mut)\b)/g, "&rav"))!.rootNode; // the grammar takes a variable `raw` for `&raw const`
    // The grammar is a little behind the language. What it stumbles over is said, not refused: around it all is read, and rustc judges the rest.
    const error = tree.hasError ? all(tree, "ERROR")[0] : undefined;
    if (error) result.notes.push(`${p}:${error.startPosition.row + 1}: could not read this piece; look at it yourself: ${error.text.split("\n")[0]!.slice(0, 60)}`);
    const t = tests(tree, p);
    testFiles.push(...t.files);
    files.push({ path: p, crate, module, tree, text, tests: t.rows });
  }
  files = files.filter((f) => !testFiles.some((t) => f.path === `${t}.rs` || f.path.startsWith(`${t}/`)));

  for (const crate of new Set(files.map((f) => f.crate))) {
    const own = files.filter((f) => f.crate === crate);
    const crateWide = { literals: literalNames(own.map((f) => f.tree), "const_item", "static_item"), functions: functionsByName(own) };
    for (const f of own) result.refusals.push(...checkFile(f, directions, crateWide));
    if (crate !== "app") result.interfaces.set(crate, own.map(publicItems).filter(Boolean).join("\n") || "// nothing yet\n");
    for (const f of own) result.lines.set(f.path, countLines(f.text, f.tests));
  }
  result.refusals.push(...checkManifests(root, directions), ...missingNames(result.interfaces, directions));
  return result;
}

type CrateWide = { literals: Map<string, string[]>; functions: Map<string, Node[]> };

const literalText = (n: Node): string => kids(n).filter((k) => /content|escape/.test(k.type)).map((k) => k.text).join("") || n.text.replace(/^b?'|'$/g, "");
const LITERALS = ["string_literal", "raw_string_literal", "char_literal"];

/** Constants of the crate, or the `let`s of one function, whose value is made of literals: a search for the name is a search for the text. */
function literalNames(trees: Node[], ...types: string[]): Map<string, string[]> {
  const found = new Map<string, string[]>();
  for (const t of trees)
    for (const d of all(t, ...types)) {
      const name = d.childForFieldName("name") ?? d.childForFieldName("pattern");
      const value = d.childForFieldName("value");
      if (name?.type !== "identifier" || !value || !/^(string|raw_string|char)_literal$|^(array|reference)_expression$/.test(value.type)) continue;
      found.set(name.text, (LITERALS.includes(value.type) ? [value] : all(value, ...LITERALS)).map(literalText));
    }
  return found;
}

function functionsByName(files: File[]): Map<string, Node[]> {
  const found = new Map<string, Node[]>();
  for (const f of files)
    for (const fn of all(f.tree, "function_item")) {
      const name = fn.childForFieldName("name")!.text;
      found.set(name, [...(found.get(name) ?? []), fn]);
    }
  return found;
}

function checkFile(f: File, directions: Directions, crateWide: CrateWide): Refusal[] {
  const found: Refusal[] = [];
  const isTest = (n: Node): boolean => f.tests.some(([from, to]) => n.startPosition.row >= from && n.startPosition.row <= to);
  const refuse = (n: Node, rule: Rule, what: string): void => {
    const line = n.startPosition.row + 1;
    if (!isTest(n) && !found.some((r) => r.line === line && r.rule === rule)) found.push({ file: f.path, line, rule, what });
  };

  // --- names: resolve what `use` renames, then compare whole paths
  const brought = uses(f.tree).filter((u) => !isTest(u.at));
  const full = (p: string[], depth = 0): string[] => {
    const u = brought.find((u) => !u.glob && u.name === p[0] && !(u.path.length === 1 && u.path[0] === p[0]));
    return u && depth < 8 && u.path[0] !== p[0] ? full([...u.path, ...p.slice(1)], depth + 1) : p;
  };
  const kept = directions.keptFrom(f.module).filter((k) => k.length > 1);
  const judge = (n: Node, p: string[], alias: boolean): void => {
    const text = p.join("::");
    for (const k of kept) {
      if (isIn(p, k)) refuse(n, "only", `${text} in ${f.module}`);
      else if (alias && isIn(k, p)) refuse(n, "only", `another name or a \`*\` for ${text} hides ${k.join("::")}`);
    }
    for (const b of BAGS) {
      if (isIn(p, b)) refuse(n, "bag", text);
      else if (alias && b[0] === "serde_json" && isIn(b, p)) refuse(n, "bag", `another name or a \`*\` for ${text} hides ${b.join("::")}`);
    }
    const part = directions.onlyPart(f.module, p[0]!);
    if (part && (p.length > 1 ? p[1] !== part : alias)) refuse(n, "direction", `${text}: ${f.module} may use only ${p[0]}::${part}`);
  };
  for (const u of brought) {
    const p = full(u.path);
    judge(u.at, p, u.glob || u.name !== p.at(-1));
    if (u.public && directions.allowed.has(p[0]!) && p[0] !== f.crate && !/^[A-Z]/.test(p.at(-1)!.replace("*", ""))) {
      refuse(u.at, "direction", `\`pub use ${p.join("::")}\` hands on more than a type of another module`);
    }
    if (u.public && p[0] === "store") refuse(u.at, "direction", "what is of `store` is not handed on: make a type of your own");
  }
  for (const n of all(f.tree, "scoped_identifier", "scoped_type_identifier")) {
    if (n.parent && /^scoped_|^use_/.test(n.parent.type)) continue;
    const p = path(n);
    if (p) judge(n, full(p), false);
  }
  for (const t of all(f.tree, "token_tree")) for (const [n, p] of pathsInTokens(t)) judge(n, full(p), false);

  // --- code that this tool or the compiler would not see
  for (const m of all(f.tree, "macro_invocation")) if (m.childForFieldName("macro")?.text === "include") refuse(m, "hidden", "include!");
  for (const a of all(f.tree, "attribute_item", "inner_attribute_item")) if (/^#!?\[path\b/.test(a.text)) refuse(a, "hidden", a.text);

  // --- callbacks that are kept
  if (f.crate !== "app") for (const item of publicNodes(f)) for (const c of keptCallbacks(item)) refuse(c, "callback", c.text.replace(/\s+/g, " "));

  // --- syntax
  if (f.module !== "page" && f.module !== "queries") {
    for (const l of all(f.tree, ...LITERALS)) {
      const text = literalText(l);
      const inMacro = l.parent?.type === "token_tree"; // there `{{` is how format! writes a brace
      if (isBracket(text) && !(inMacro && /^[\s{}]+$/.test(text))) refuse(l, "syntax", l.text);
      else if (isSearched(text) && (isSearchedFor(l) || isSearchedForBy(l, crateWide.functions))) refuse(l, "syntax", l.text);
    }
    for (const a of all(f.tree, "array_expression")) if (all(a, ...LITERALS).filter((l) => isMarker(literalText(l))).length > 1) refuse(a, "syntax", a.text.slice(0, 60));
    const names = (tree: Node, literals: Map<string, string[]>): void => {
      for (const i of literals.size ? all(tree, "identifier") : []) {
        const text = literals.get(i.text)?.find(isSearched);
        if (text !== undefined && isSearchedFor(i)) refuse(i, "syntax", `${i.text}, which is ${JSON.stringify(text)}`);
      }
    };
    names(f.tree, crateWide.literals);
    for (const fn of all(f.tree, "function_item")) names(fn, literalNames([fn], "let_declaration"));
  }

  // --- wishes in answer to an accepted edit
  for (const arm of all(f.tree, "match_arm", "if_expression", "while_expression", "let_declaration")) {
    const pattern = arm.type === "match_arm" || arm.type === "let_declaration" ? arm.childForFieldName("pattern") : named(arm, "let_condition")[0]?.childForFieldName("pattern") ?? arm.childForFieldName("condition");
    if (!pattern || !all(pattern, "identifier", "type_identifier").some((i) => /^[A-Z]/.test(i.text) && directions.hearing.includes(i.text))) continue;
    const body = arm.childForFieldName("value") ?? arm.childForFieldName("consequence") ?? arm.childForFieldName("body");
    const call = body && callOfWish(body, directions.wishes, crateWide.functions);
    if (call) refuse(call.at, "reaction", `${call.at.text.split("\n")[0]!.slice(0, 60)}${call.through ? `, which reaches \`${call.through}\`` : ""}`);
  }
  return found;
}

/** Paths in the arguments of a macro, where the tree has only tokens. */
function* pathsInTokens(t: Node): Generator<[Node, string[]]> {
  const tokens = kids(t);
  for (let i = 0; i < tokens.length; i++) {
    if (!/^(identifier|crate|self|super)$/.test(tokens[i]!.type) || tokens[i - 1]?.text === "::") continue;
    const p = [plainName(tokens[i]!)];
    let j = i;
    while (tokens[j + 1]?.text === "::" && tokens[j + 2]?.type === "identifier") p.push(plainName(tokens[(j += 2)]!));
    if (p.length > 1) yield [tokens[i]!, p];
  }
}

/** Is a text looked for, compared or cut by this literal or name? */
function isSearchedFor(n: Node): boolean {
  let at = n;
  while (at.parent && /^(reference_expression|parenthesized_expression|array_expression|closure_expression|tuple_expression)$/.test(at.parent.type)) at = at.parent;
  const up = at.parent;
  if (!up) return false;
  if (/pattern$|^let_condition$/.test(up.type) && (up.type !== "let_condition" || up.childForFieldName("pattern")?.id === at.id)) return true;
  if (up.type === "binary_expression") return /^[=!]=$/.test(up.childForFieldName("operator")?.text ?? "");
  if (up.type === "arguments") {
    const called = up.parent?.childForFieldName("function");
    const name = called?.childForFieldName("field")?.text ?? called?.childForFieldName("name")?.text ?? called?.text ?? "";
    return SEARCH.test(name) || (path(called ?? null)?.some((p) => /^(Regex|memmem|memchr)/.test(p)) ?? false);
  }
  if (up.type === "field_expression") return SEARCH.test(up.childForFieldName("field")?.text ?? ""); // MARKERS.contains(..)
  if (up.type === "token_tree") {
    const before = up.previousSibling;
    if (before?.type === "identifier" && SEARCH.test(before.text)) return true;
    if (up.parent?.type === "macro_invocation" && /matches$/.test(up.parent.childForFieldName("macro")?.text ?? "")) return true;
    return [at.previousSibling, at.nextSibling].some((s) => /^[=!]=$/.test(s?.text ?? ""));
  }
  return false;
}

/** `has(text, "TODO")`, where `has` is a function of this crate that searches for what it is given there. */
function isSearchedForBy(n: Node, functions: Map<string, Node[]>): boolean {
  if (n.parent?.type !== "arguments") return false;
  const called = n.parent.parent?.childForFieldName("function");
  const name = called?.childForFieldName("field")?.text ?? called?.childForFieldName("name")?.text ?? called?.text ?? "";
  const place = kids(n.parent).filter((k) => k.isNamed && !COMMENTS.has(k.type)).findIndex((k) => k.id === n.id);
  const fns = functions.get(name) ?? [];
  return fns.some((fn) => {
    const parameter = named(fn.childForFieldName("parameters")!, "parameter")[place]?.childForFieldName("pattern")?.text;
    const body = fn.childForFieldName("body");
    return body !== null && parameter !== undefined && all(body, "identifier").some((i) => i.text === parameter && isSearchedFor(i));
  });
}

/** The first call under `body` that hands in a wish, by itself or through functions of this crate whose name is unmistakable. */
function callOfWish(body: Node, wishes: string[], functions: Map<string, Node[]>, seen = new Set<string>()): { at: Node; through?: string } | undefined {
  for (const call of all(body, "call_expression")) {
    const called = call.childForFieldName("function")!;
    const name = called.childForFieldName("field")?.text ?? called.childForFieldName("name")?.text ?? called.text;
    if (wishes.includes(name)) return { at: call };
    const own = functions.get(name);
    if (own?.length !== 1 || seen.has(name)) continue;
    seen.add(name);
    const inner = own[0]!.childForFieldName("body");
    const deeper = inner && callOfWish(inner, wishes, functions, seen);
    if (deeper) return { at: call, through: deeper.through ?? deeper.at.text.split("(")[0]! };
  }
  return undefined;
}

// --- public interfaces. That whatever says `pub` can be reached from outside is seen to by the compiler (`unreachable_pub`).

const isPublic = (n: Node): boolean => named(n, "visibility_modifier")[0]?.text === "pub";

/** Public items, and the public part of `impl`s; without tests. */
function publicNodes(f: File): Node[] {
  const isTest = (n: Node): boolean => f.tests.some(([from, to]) => n.startPosition.row >= from && n.startPosition.row <= to);
  const makers = new Set(named(f.tree, "macro_definition").filter((m) => /\bpub (use|enum|struct|type|trait|fn|const|mod) /.test(m.text)).map((m) => m.childForFieldName("name")!.text));
  return all(f.tree, ...ITEMS, "function_signature_item", "impl_item", "macro_definition", "macro_invocation").filter((n) => {
    if (isTest(n)) return false;
    // public items that a macro of this file makes are shown as they are written: the macro and what it is given
    if (n.type === "macro_definition") return makers.has(n.childForFieldName("name")!.text);
    if (n.type === "macro_invocation") return makers.has(n.childForFieldName("macro")!.text) && /^(source_file|declaration_list)$/.test((n.parent?.type === "expression_statement" ? n.parent.parent : n.parent)?.type ?? "");
    const holder = n.parent?.type === "declaration_list" ? n.parent.parent : null;
    if (n.type === "impl_item") return true;
    if (holder?.type === "trait_item" || (holder?.type === "impl_item" && holder.childForFieldName("trait"))) return false;
    return isPublic(n) && !all(f.tree, "block").some((b) => b.startIndex < n.startIndex && b.endIndex > n.endIndex);
  });
}

function keptCallbacks(item: Node): Node[] {
  if (item.type === "impl_item") return [];
  const body = item.type === "function_item" ? item.childForFieldName("body") : null;
  const inside = (n: Node): boolean => !body || n.endIndex <= body.startIndex;
  const isCall = (n: Node): boolean => /\b(Fn|FnMut|FnOnce)\s*\(/.test(n.text);
  const inPrivateField = (n: Node): boolean => {
    for (let p = n.parent; p && p.id !== item.id; p = p.parent) if (p.type === "field_declaration") return !isPublic(p);
    return false;
  };
  const boxed = all(item, "dynamic_type").filter((d) => isCall(d) && d.parent?.type !== "reference_type");
  const lasting = all(item, "trait_bounds", "bounded_type").filter((b) => isCall(b) && /'static/.test(b.text));
  return [...boxed, ...lasting].filter((n) => inside(n) && !inPrivateField(n));
}

/** The text of a node without some of its parts, comments and empty lines. */
function without(n: Node, parts: (Node | null)[]): string {
  const cut = [...parts, ...all(n, "line_comment", "block_comment")].filter((x): x is Node => x !== null).sort((a, b) => a.startIndex - b.startIndex);
  let text = "";
  let at = n.startIndex;
  for (const c of cut) {
    if (c.startIndex < at) continue;
    text += n.text.slice(at - n.startIndex, c.startIndex - n.startIndex);
    at = c.endIndex;
  }
  const lines = (text + n.text.slice(at - n.startIndex)).split("\n").map((l) => l.trimEnd()).filter(Boolean);
  const indent = Math.min(...lines.slice(1).map((l) => /^ */.exec(l)![0].length), 99);
  return lines.map((l, i) => (i ? l.slice(indent) : l)).join("\n");
}

function publicItems(f: File): string {
  const place = f.path.replace(/^crates\/[^/]+\/src\//, "").replace(/(^|\/)(lib|mod)?\.rs$/, "").replace(/\.rs$/, "").replaceAll("/", "::");
  const inline = (n: Node): string => {
    const mods: string[] = place ? [place] : [];
    const inner: string[] = [];
    for (let p = n.parent; p; p = p.parent) if (p.type === "mod_item") inner.unshift(p.childForFieldName("name")!.text);
    return [...mods, ...inner].join("::");
  };
  const derives = (n: Node): string => {
    let text = "";
    for (let p = n.previousNamedSibling; p && (p.type === "attribute_item" || COMMENTS.has(p.type)); p = p.previousNamedSibling) if (/^#\[(derive|must_use|non_exhaustive|repr|wasm_bindgen)/.test(p.text)) text = `${p.text}\n${text}`;
    return text;
  };
  const signature = (fn: Node): string => {
    const body = fn.childForFieldName("body");
    return body ? `${without(fn, [body])};` : without(fn, []);
  };
  const sections = new Map<string, string[]>();
  for (const n of publicNodes(f)) {
    const holder = n.parent?.type === "declaration_list" ? n.parent.parent : null;
    if (holder?.type === "impl_item") continue; // shown with its impl
    let text: string;
    if (n.type === "impl_item") {
      const body = n.childForFieldName("body");
      const fns = body ? kids(body).filter((k) => /^(function_item|const_item)$/.test(k.type) && isPublic(k) && !f.tests.some(([from]) => k.startPosition.row === from)) : [];
      if (!n.childForFieldName("trait") && !fns.length) continue;
      const head = without(n, [body]).trimEnd();
      text = n.childForFieldName("trait") ? `${head};` : `${head} {\n${fns.map((k) => signature(k).replace(/^/gm, "    ")).join("\n")}\n}`;
    } else if (n.type === "function_item") text = signature(n);
    else if (n.type === "struct_item") {
      const fields = n.childForFieldName("body");
      const secret = fields ? named(fields, "field_declaration").filter((d) => !isPublic(d)) : [];
      text = without(n, secret).replace(/^\s*,$/gm, "").replace(/\n{2,}/g, "\n");
      if (secret.length) text = text.replace(/\n?\}$/, "\n    // and private fields\n}");
    } else if (n.type === "trait_item") text = without(n, all(n, "function_item").map((k) => k.childForFieldName("body")));
    else text = without(n, []);
    const where = inline(n);
    sections.set(where, [...(sections.get(where) ?? []), derives(n) + text]);
  }
  return [...sections].map(([where, items]) => (where ? `// ${where}\n` : "") + items.join("\n") + "\n").join("\n");
}

/** A name that only some may use has to exist, or a new name for the same thing would slip through. */
function missingNames(interfaces: Map<string, string>, directions: Directions): Refusal[] {
  return directions.only.flatMap(({ name }) => {
    const [crate, item] = name.split("::");
    const text = interfaces.get(crate!);
    if (!item || !text || !/^\s*pub fn/m.test(text) || new RegExp(`\\b${item}\\b`).test(text)) return [];
    return [{ file: "design/directions.txt", line: 1, rule: "only" as const, what: `there is no ${name} any more: how is it called now?` }];
  });
}

type Package = { name: string; manifest_path: string; dependencies: { name: string; rename: string | null; kind: string | null }[] };

function checkManifests(root: string, directions: Directions): Refusal[] {
  if (!existsSync(join(root, "Cargo.toml"))) return [];
  const found: Refusal[] = [];
  const cargo = spawnSync("cargo", ["metadata", "--no-deps", "--offline", "--format-version", "1"], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
  if (cargo.status !== 0) return [{ file: "Cargo.toml", line: 1, rule: "unreadable", what: `cargo: ${cargo.stderr.trim().replace(/\s*\n\s*/g, "; ")}` }];
  const text = cargo.stdout;
  for (const p of (JSON.parse(text) as { packages: Package[] }).packages) {
    const file = relative(root, p.manifest_path);
    const module = moduleOf(file);
    if (!module) continue;
    const lines = readFileSync(p.manifest_path, "utf8").split("\n");
    for (const d of p.dependencies.filter((d) => d.kind === null)) {
      const isModule = directions.allowed.has(d.name) || /^(near|lsdoc)$/.test(d.name);
      const allowed = isModule ? directions.mayImport(module, d.name === "near" ? "surface" : d.name) : directions.mayUse(module, d.name);
      if (allowed) continue;
      const line = lines.findIndex((l) => new RegExp(`^(\\[.*dependencies\\.)?"?${d.rename ?? d.name}\\b(?!-)`).test(l)) + 1;
      found.push({ file, line: Math.max(line, 1), rule: isModule ? "direction" : "library", what: `${module} -> ${d.name}` });
    }
  }
  return found;
}
