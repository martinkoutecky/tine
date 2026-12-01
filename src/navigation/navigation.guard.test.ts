// Pages and blocks open at a destination only through `open` in src/navigation/. Production sources under src/ are
// parsed and the verbs behind it fail outside their owners (router.ts, panes.ts, ui.ts) and src/navigation/: an
// import (named or renamed), a namespace or instance member (`ui.openPageInSidebar`, `router.openInNewTab`), a
// destructured binding, and a string element access (`r["openInNewTab"]`). A name computed at run time is not
// caught. The listed exceptions open routes that are not a page or a block: the journals feed and a query.
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const VERBS = new Set(["openPageInSidebar", "openBlockInSidebar", "openRouteInOtherPane", "openInNewTab"]);
const OWNERS = new Set(["src/router.ts", "src/panes.ts", "src/ui.ts"]);
const ALLOWED: Record<string, string[]> = {
  "src/journalsNavigation.ts": ["openInNewTab", "openRouteInOtherPane"], // the journals route
  "src/components/QueryMacroActions.tsx": ["openInNewTab"], // a query route
};

function sourceFiles(dir = "src"): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.posix.join(dir, entry.name);
    return entry.isDirectory() ? (file === "src/navigation" ? [] : sourceFiles(file))
      : /\.[jt]sx?$/.test(file) && !file.includes(".test.") && !file.endsWith(".d.ts") && !OWNERS.has(file) ? [file] : [];
  });
}

function verbUses(file: string, source: string): string[] {
  const found: string[] = [];
  const parsed = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, file.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const at = (node: ts.Node, what: string) => {
    if (!ALLOWED[file]?.includes(what)) found.push(`${file}:${parsed.getLineAndCharacterOfPosition(node.getStart()).line + 1}: ${what}`);
  };
  const visit = (node: ts.Node): void => {
    if (ts.isIdentifier(node) && VERBS.has(node.text)) at(node, node.text);
    else if (ts.isElementAccessExpression(node) && ts.isStringLiteralLike(node.argumentExpression)
      && VERBS.has(node.argumentExpression.text)) at(node, node.argumentExpression.text);
    ts.forEachChild(node, visit);
  };
  visit(parsed);
  return found;
}

const uses = (files: [string, string][]) => files.flatMap(([file, source]) => verbUses(file, source));

// The current pane is read as `current()`: panes.ts's `focusedRouter` (and the old `focusedRouterOf`) by any name
// form, and a router looked up by the focused pane's id (`paneRouter(focusedPaneId())`), fail outside panes.ts.
const CURRENT = new Set(["focusedRouter", "focusedRouterOf"]);
const calleeName = (e: ts.Expression) => ts.isIdentifier(e) ? e.text : ts.isPropertyAccessExpression(e) ? e.name.text : "";
function currentUses(file: string, source: string): string[] {
  const found: string[] = [];
  const parsed = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, file.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const at = (node: ts.Node, what: string) => found.push(`${file}:${parsed.getLineAndCharacterOfPosition(node.getStart()).line + 1}: ${what}`);
  const visit = (node: ts.Node): void => {
    if (ts.isIdentifier(node) && CURRENT.has(node.text)) at(node, node.text);
    else if (ts.isElementAccessExpression(node) && ts.isStringLiteralLike(node.argumentExpression)
      && CURRENT.has(node.argumentExpression.text)) at(node, node.argumentExpression.text);
    else if (ts.isCallExpression(node) && calleeName(node.expression) === "paneRouter" && node.arguments.length === 1
      && ts.isCallExpression(node.arguments[0]) && calleeName(node.arguments[0].expression) === "focusedPaneId")
      at(node, "paneRouter(focusedPaneId())");
    ts.forEachChild(node, visit);
  };
  visit(parsed);
  return found;
}
const currents = (files: [string, string][]) => files.flatMap(([file, source]) => currentUses(file, source));

it("no production source outside src/navigation/ and the owners opens a page or block at a destination itself", () => {
  expect(uses(sourceFiles().map((file) => [file, readFileSync(file, "utf8")]))).toEqual([]);
}, 30_000);

it("no production source outside src/navigation/ and the owners reads the focused pane's router except through current()", () => {
  expect(currents(sourceFiles().map((file) => [file, readFileSync(file, "utf8")]))).toEqual([]);
}, 30_000);

it("catches each current-pane form it claims", () => {
  expect(currents([["src/plant.ts", [
    'import { focusedRouter } from "./panes";',
    'import { focusedRouterOf as of } from "./panes";',
    "P.focusedRouter().goBack();",
    "const r = paneRouter(focusedPaneId());",
    "P.paneRouter(P.focusedPaneId(\"w\")).route();",
    "const { focusedRouter: f } = P;",
    'P["focusedRouter"]();',
  ].join("\n")]]).map((use) => use.replace(/^src\/plant\.ts:/, ""))).toEqual([
    "1: focusedRouter", "2: focusedRouterOf", "3: focusedRouter", "4: paneRouter(focusedPaneId())",
    "5: paneRouter(focusedPaneId())", "6: focusedRouter", "7: focusedRouter",
  ]);
  expect(currents([["src/plant.ts", '// focusedRouter in a comment\nconst r = paneRouter(id);\ncurrent().goBack();\n']])).toEqual([]);
});

it("catches each form it claims", () => {
  expect(uses([["src/plant.ts", [
    'import { openPageInSidebar } from "./ui";',
    'import { openBlockInSidebar as side } from "./ui";',
    'ui.openRouteInOtherPane({ kind: "journals" });',
    'focusedRouter().openInNewTab(route, true);',
    "const { openInNewTab: tab } = router;",
    'router["openPageInSidebar"]("A");',
    "router[`openInNewTab`](route);",
  ].join("\n")]]).map((use) => use.replace(/^src\/plant\.ts:/, ""))).toEqual([
    "1: openPageInSidebar", "2: openBlockInSidebar", "3: openRouteInOtherPane", "4: openInNewTab", "5: openInNewTab",
    "6: openPageInSidebar", "7: openInNewTab",
  ]);
  expect(uses([["src/plant.ts", '// openInNewTab in a comment\nconst text = "openPageInSidebar";\n']])).toEqual([]);
  // An allowance is per file and per verb.
  expect(uses([["src/journalsNavigation.ts", 'openInNewTab({ kind: "journals" });\nopenPageInSidebar("A");']]))
    .toEqual(["src/journalsNavigation.ts:2: openPageInSidebar"]);
});
