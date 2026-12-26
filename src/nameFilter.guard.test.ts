import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

/** Files that compare lower-cased text for another question than a filter over names: file -> how many, and why. */
const OTHER_QUESTIONS: Record<string, [number, string]> = {
  "src/actions/ContextMenu.tsx": [1, "is a template name taken: Logseq refuses one that differs only by case (handler/page.cljs template-exists?)"],
  "src/references/refOccurrence.ts": [1, "does a reference's text name its target"],
  "src/settings/HelpShortcuts.tsx": [1, "the search in Settings, over interface text"],
  "src/settings/settingsSearch.ts": [4, "the search in Settings, over interface text"],
  "src/editor/autocomplete.ts": [1, "fuzzyScore, OG's ranking of commands, languages and property keys and values"],
  "src/editor/editorCompletions.ts": [2, "is a typed property value already offered (accents tell values apart); does /t spell the keyword template"],
  "src/i18n/index.ts": [2, "language tags"],
  "src/names/selection.ts": [1, "a file id against a path"],
  "src/query/queryBuilder.ts": [2, "a value against the words for true and false"],
  "src/render/body.tsx": [1, "a block's type against the callout types"],
  "src/render/inline.tsx": [1, "an image macro's alignment word"],
  "src/update.ts": [1, "words in an updater's error message"],
  "src/query/QueryBuilderView.tsx": [1, "is a suggested property key the word already written"],
};

const LOWERS = /\.to(Locale)?LowerCase\(/;
const EQUALS = new Set([ts.SyntaxKind.EqualsEqualsEqualsToken, ts.SyntaxKind.ExclamationEqualsEqualsToken]);

/** Comparisons of lower-cased text with something typed or held: a substring or prefix test with either side
 *  lower-cased (also through a variable or a helper's parameter list) and a needle that is not a literal, or an
 *  equality of two lower-cased sides. */
function lowerComparisons(source: string, file = "probe.tsx"): number {
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  const held = new Set<string>();
  const lowered = (node: ts.Node): boolean => LOWERS.test(node.getText(tree)) || (ts.isIdentifier(node) && held.has(node.text));
  let found = 0;
  const walk = (node: ts.Node, visit: (node: ts.Node) => void) => { visit(node); ts.forEachChild(node, (child) => walk(child, visit)); };
  walk(tree, (node) => {
    if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.initializer
      && !ts.isArrowFunction(node.initializer) && LOWERS.test(node.initializer.getText(tree))) held.add(node.name.text);
  });
  walk(tree, (node) => {
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)
      && ["includes", "indexOf", "startsWith"].includes(node.expression.name.text)) {
      const needle = node.arguments[0];
      if (needle && !ts.isStringLiteralLike(needle) && (lowered(needle) || lowered(node.expression.expression))) found++;
    } else if (ts.isBinaryExpression(node) && EQUALS.has(node.operatorToken.kind) && lowered(node.left) && lowered(node.right)) found++;
  });
  return found;
}

function* production(root: string): Generator<string> {
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    const path = join(root, entry.name);
    if (entry.isDirectory()) yield* production(path);
    else if (/\.tsx?$/.test(path) && !/\.test\.|\.gen\.ts$|_bytes\.ts$/.test(path)) yield path.replaceAll("\\", "/");
  }
}

// Whether a name matches what was typed is `nameFilter`'s answer (src/query/searchQuery.ts). Do not lower-case and compare.
it("no list compares a typed filter by lower-casing", () => {
  expect(lowerComparisons("const q = s.trim().toLowerCase(); xs.filter((x) => x.name.toLowerCase().includes(q))")).toBe(1);
  expect(lowerComparisons("const q = s.toLocaleLowerCase(); xs.filter((x) => x.lower.indexOf(q) >= 0)")).toBe(1);
  expect(lowerComparisons("const hit = (needle, text) => text.toLowerCase().includes(needle)")).toBe(1);
  expect(lowerComparisons("a.toLowerCase() === b.toLowerCase(); path.toLowerCase().startsWith('x'); v.toLowerCase() === 'true'")).toBe(1);
  const found = Object.fromEntries([...production("src")]
    .map((path) => [path, lowerComparisons(readFileSync(path, "utf8"), path)] as const)
    .filter(([, count]) => count > 0));
  expect(found).toEqual(Object.fromEntries(Object.entries(OTHER_QUESTIONS).map(([path, [count]]) => [path, count])));
});
