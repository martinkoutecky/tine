// Pages, blocks and views open at a destination, here included, only through `open` in src/navigation/. Production
// sources under src/ are parsed and the verbs behind it fail outside src/navigation/ (router.ts and panes.ts among
// it) and the sidebar's implementation in ui.ts: an
// import (named or renamed), a namespace or instance member (`ui.openPageInSidebar`, `router.openInNewTab`), a
// destructured binding, and a string element access (`r["openInNewTab"]`). A name computed at run time is not
// caught.
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const VERBS = new Set([
  "openPageInSidebar", "openBlockInSidebar", "openRouteInOtherPane", "openInNewTab",
  "openPage", "openPageTarget", "openPageAtBlock", "zoomToBlock", "openRoute",
  "openQueryInNewTab", "reusableTab",
]);
const OWNERS = new Set(["src/ui.ts"]);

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
    found.push(`${file}:${parsed.getLineAndCharacterOfPosition(node.getStart()).line + 1}: ${what}`);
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
    'current().openPage("A", "page");',
    "router.openPageTarget(target, { inPlace: true });",
    "const { openPageAtBlock } = current();",
    "r.zoomToBlock(block);",
    'current()["openRoute"]({ kind: "journals" });',
  ].join("\n")]]).map((use) => use.replace(/^src\/plant\.ts:/, ""))).toEqual([
    "1: openPageInSidebar", "2: openBlockInSidebar", "3: openRouteInOtherPane", "4: openInNewTab", "5: openInNewTab",
    "6: openPageInSidebar", "7: openInNewTab", "8: openPage", "9: openPageTarget", "10: openPageAtBlock",
    "11: zoomToBlock", "12: openRoute",
  ]);
  expect(uses([["src/plant.ts", '// openInNewTab in a comment\nconst text = "openPageInSidebar";\n']])).toEqual([]);
  // The old Journals path has no exception.
  expect(uses([["src/journalsNavigation.ts", 'openRouteInOtherPane({ kind: "journals" });\nopenInNewTab({ kind: "journals" });']]))
    .toEqual(["src/journalsNavigation.ts:1: openRouteInOtherPane", "src/journalsNavigation.ts:2: openInNewTab"]);
});

// The one-feed rule lives in the router's `commit`; a second writer of the pane's tabs would bypass it.
it("writes a pane's tabs and selection only in commit", () => {
  const router = readFileSync("src/navigation/router.ts", "utf8");
  const start = router.indexOf("  function commit(");
  const body = router.slice(start, router.indexOf("\n  }\n", start));
  for (const writer of ["setTabs(", "setActiveId("]) {
    expect(router.split(writer).length).toBe(2);
    expect(body).toContain(writer);
  }
});
