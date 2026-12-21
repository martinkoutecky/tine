import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

// One name answerer: the store. The frontend caches `page_inventory` only in
// src/pageIndex.ts and answers names only through it; imitate that file.
const RULE = "I-12/I-25: one name answerer: the store; the frontend caches `page_inventory` only in pageIndex.ts " +
  "(imitate src/pageIndex.ts: look a name up there, never build a name/alias map)";

const INVENTORY_OWNER = "src/pageIndex.ts";
// The one reader of an alias's first owner: the pure row readers `pageIndex.ts`
// applies to its held inventory (and the published site to a snapshot's rows).
const OWNER_READER = "src/names/inventory.ts";
// `resolvePage` answers ONE name for a save that has no file id yet (B15b): the
// journal seed/template, QuickSwitcher Create, query materialize and the day
// move's check that its destination is the confirmed file (renameHelpers.ts).
// (A working-set page's first save resolves inside the `page_open` port, STEP3
// §3.1.) A published permalink also resolves one explicit name while its
// inventory loads. These calls never feed a name map.
const DIRECT_RESOLVE = new Set([
  "src/graph.ts",
  "src/renameHelpers.ts",
  "src/references/view/QuickSwitcher.tsx",
  "src/query/QueryWorkspace.tsx",
  "src/publishedPermalink.ts",
]);
// Backends that implement `page_open` (which resolves a page with no file yet),
// including the test-only page-host fakes that stand in for the native port.
const DEFINITIONS = new Set(["src/interface/backend.ts", "src/interface/mock.ts",
  "src/components/fileHost.test.support.ts", "src/diskHost.test.support.ts"]);
const FORBIDDEN_NAMES = new Set(["aliasMap", "setAliasMap", "resolveAlias"]);
const DELETED_METHODS = new Set(["listPages", "pageAliases", "referencedPageNames", "pageExistsBatch", "pageIsMissing"]);
const DELETED_COMMANDS = new Set(["list_pages", "page_aliases", "referenced_page_names"]);
const ITERATORS = new Set(["map", "flatMap", "forEach", "reduce", "filter", "some", "every", "all", "allSettled"]);

function sourceFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(dir, entry.name);
    if (entry.isDirectory()) return sourceFiles(file);
    return /\.tsx?$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name) ? [file] : [];
  });
}

function insideIteration(node: ts.Node): boolean {
  for (let at: ts.Node | undefined = node.parent; at; at = at.parent) {
    if (ts.isForStatement(at) || ts.isForOfStatement(at) || ts.isForInStatement(at) ||
      ts.isWhileStatement(at) || ts.isDoStatement(at)) return true;
    if (ts.isCallExpression(at) && ts.isPropertyAccessExpression(at.expression) &&
      ITERATORS.has(at.expression.name.text)) return true;
    if (ts.isFunctionDeclaration(at) || ts.isMethodDeclaration(at)) return false;
  }
  return false;
}

function generatedInventoryForward(node: ts.StringLiteralLike): boolean {
  const call = node.parent;
  if (!ts.isCallExpression(call) || call.arguments[0] !== node
    || !ts.isPropertyAccessExpression(call.expression) || call.expression.name.text !== "call"
    || call.expression.expression.kind !== ts.SyntaxKind.ThisKeyword
    || !ts.isReturnStatement(call.parent) || !ts.isBlock(call.parent.parent)) return false;
  const method = call.parent.parent.parent;
  return ts.isMethodDeclaration(method) && method.name.getText() === "pageInventory"
    && ts.isClassDeclaration(method.parent) && method.parent.name?.text === "NativePassThrough";
}

function generatedPolicyMember(node: ts.StringLiteralLike): boolean {
  const members = node.parent;
  const set = members.parent;
  if (!ts.isArrayLiteralExpression(members) || !ts.isNewExpression(set)
    || set.expression.getText() !== "Set" || set.arguments?.[0] !== members
    || !ts.isAsExpression(set.parent)) return false;
  const property = set.parent.parent;
  if (!ts.isPropertyAssignment(property) || !ts.isIdentifier(property.name)) return false;
  const policy = property.parent.parent;
  return ts.isAsExpression(policy) && ts.isVariableDeclaration(policy.parent)
    && policy.parent.name.getText() === "COMMAND_POLICY";
}

export function nameAnswererViolations(file: string, source: string): string[] {
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true,
    file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const violations: string[] = [];
  const report = (node: ts.Node, message: string) => {
    const { line } = sf.getLineAndCharacterOfPosition(node.getStart(sf));
    violations.push(`${file}:${line + 1}: ${message} — ${RULE}`);
  };
  const visit = (node: ts.Node) => {
    if (ts.isIdentifier(node) && FORBIDDEN_NAMES.has(node.text)) {
      report(node, `frontend name map \`${node.text}\``);
    }
    if (ts.isIdentifier(node) && DELETED_METHODS.has(node.text)) {
      report(node, `deleted backend method \`${node.text}\``);
    }
    if (ts.isStringLiteralLike(node) && DELETED_COMMANDS.has(node.text)) {
      report(node, `deleted command "${node.text}"`);
    }
    if (ts.isStringLiteralLike(node) && node.text === "page_inventory" && file !== "src/interface/backend.ts" &&
        !ts.isLiteralTypeNode(node.parent) && !(file === "src/interface/ipc.gen.ts" &&
          (generatedInventoryForward(node) || generatedPolicyMember(node)))) {
      report(node, "page_inventory invoked outside the native backend");
    }
    // CM step 2 (I-12): which file an alias opens is the backend's first owner,
    // read through `ownerPath` in inventoryRows.ts only, never by indexing `owners`.
    const ownersList = (expr: ts.Expression) =>
      (ts.isIdentifier(expr) && expr.text === "owners") ||
      (ts.isPropertyAccessExpression(expr) && expr.name.text === "owners");
    if (file !== OWNER_READER && ts.isElementAccessExpression(node) && ownersList(node.expression)) {
      report(node, "alias owner picked by indexing `owners` (use ownerPath from pageIndex.ts)");
    }
    if (file !== OWNER_READER && ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) &&
      ["at", "find", "shift"].includes(node.expression.name.text) && ownersList(node.expression.expression)) {
      report(node, "alias owner picked from `owners` (use ownerPath from pageIndex.ts)");
    }
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
      const method = node.expression.name.text;
      if (method === "pageInventory" && file !== INVENTORY_OWNER) {
        report(node, "pageInventory() called outside pageIndex.ts");
      }
      if (method === "resolvePage") {
        if (!DIRECT_RESOLVE.has(file) && !DEFINITIONS.has(file)) {
          report(node, "resolvePage() used outside the single-name save and permalink callers");
        } else if (insideIteration(node)) {
          report(node, "resolvePage() called per name in a loop (a name map)");
        }
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return violations;
}

describe("page index guard (Rule 3: one answerer, frontend included)", () => {
  it("keeps page_inventory in pageIndex.ts and no other frontend name map", () => {
    const root = process.cwd();
    const violations = sourceFiles(path.join(root, "src")).flatMap((absolute) => {
      const relative = path.relative(root, absolute).replaceAll(path.sep, "/");
      return nameAnswererViolations(relative, readFileSync(absolute, "utf8"));
    });
    expect(violations).toEqual([]);
  });

  it("rejects planted maps, deleted commands and stray inventory/resolve callers", () => {
    const planted = [
      'export const [aliasMap, setAliasMap] = createSignal({});',
      'const pages = await backend().listPages();',
      'invoke("page_aliases");',
      'const inv = await backend().pageInventory();',
      'const target = await backend().resolvePage(name, "page");',
    ].join("\n");
    expect(nameAnswererViolations("src/components/Planted.tsx", planted)).toHaveLength(6);
    const loop = 'for (const n of names) await backend().resolvePage(n, "page");\n' +
      'await Promise.all(names.map((n) => backend().resolvePage(n, "page")));';
    expect(nameAnswererViolations("src/document/save/engine.ts", loop)).toHaveLength(2);
    expect(nameAnswererViolations("src/publishedPermalink.ts", loop)).toHaveLength(2);
    expect(nameAnswererViolations("src/publishedPermalink.ts", 'await backend().resolvePage(name, "page");')).toEqual([]);
    expect(nameAnswererViolations("src/pageIndex.ts", "await backend().pageInventory();")).toEqual([]);
    expect(nameAnswererViolations("src/interface/ipc.gen.ts", 'type Command = "page_inventory";')).toEqual([]);
    expect(nameAnswererViolations("src/interface/ipc.gen.ts", 'class NativePassThrough { pageInventory() { return this.call("page_inventory"); } }')).toEqual([]);
    expect(nameAnswererViolations("src/interface/ipc.gen.ts", 'class NativePassThrough { other() { return this.call("page_inventory"); } }')).toHaveLength(1);
    expect(nameAnswererViolations("src/interface/ipc.gen.ts", 'const COMMAND_POLICY = { timed: new Set(["page_inventory"]) as ReadonlySet<string> } as const;')).toEqual([]);
    expect(nameAnswererViolations("src/interface/ipc.gen.ts", 'const COMMAND_POLICY = { timed: new Set([invoke("page_inventory")]) as ReadonlySet<string> } as const;')).toHaveLength(1);
    expect(nameAnswererViolations("src/components/Planted.tsx", 'invoke("page_inventory");')).toHaveLength(1);
  });

  it("rejects a planted second alias-owner pick (CM step 2 OW, I-12)", () => {
    const planted = [
      'const path = target.kind === "alias" ? target.owners[0] : undefined;',
      'void landAliasDraft(c, name, owners[0]);',
      'const first = reply.owners.at(0);',
      'const sorted = [...owners].sort()[0];',
    ].join("\n");
    expect(nameAnswererViolations("src/navigation/router.ts", planted)).toHaveLength(3);
    // The one reader moved with the pure row readers (CM Q13): only it may index.
    expect(nameAnswererViolations("src/names/inventory.ts", 'return target.owners[0];')).toEqual([]);
    expect(nameAnswererViolations("src/pageIndex.ts", 'return target.owners[0];')).toHaveLength(1);
  });
});

it("I-12/I-25: link existence reuses resolvedTarget (exemplar src/render/inline.tsx -> src/names/inventory.ts), never a second batch/cache", () => {
  const inline = readFileSync("src/render/inline.tsx", "utf8");
  const missing = inline.slice(inline.indexOf("const missing ="), inline.indexOf("const followTo ="));
  expect(missing).toContain("description().missing");
  expect(missing.match(/\bdescription\(\)/g)).toHaveLength(1);
  const inventory = readFileSync("src/names/inventory.ts", "utf8");
  const describe = inventory.slice(inventory.indexOf("export function describeWritten("), inventory.indexOf("export function canonicalDisplay("));
  expect(describe).toContain("resolvedTarget(dest.name, dest.kind)");
  expect(describe).toContain('resolved?.kind === "absent"');
  expect(nameAnswererViolations("src/render/inline.tsx", "backend().pageExistsBatch(names); backend().pageInventory();")).toHaveLength(2);
});
