// Every frontend read of "now" goes through `journalClock.now()` (src/journal.ts), never
// a bare `new Date()` (GH #607).
//
// The backend's time-zone rules decide which calendar day it is: journal
// membership, the journal feed's `as_of_day`, relative queries. A WebView can
// carry older zone rules than the OS — the Linux AppImage bundles its own ICU,
// which still applied Mexico City's abolished daylight saving time — and a
// frontend "today" read from `new Date()` then disagreed with the backend's for
// an hour every night. The journal feed refuses a response for a different day
// than the one it asked about, so journals stopped loading. `journalClock.now()` carries
// the correction; a bare `new Date()` silently reintroduces the split.
//
// Exempt: the clock itself, and backends that have no native clock to defer to
// (the in-browser mock and the published export, where the browser IS the
// authority). A constructed date (`new Date(y, m, d)`, `new Date(ms)`) is not a
// read of "now" and is not matched.
import { describe, expect, it } from "vitest";
import ts from "typescript";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const srcDir = path.dirname(fileURLToPath(import.meta.url));
const EXEMPT = new Set(["journal.ts", "interface/mock.ts", "interface/publishedBackend.ts"]);

function productFiles(dir: string): string[] {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return productFiles(full);
    if (!/\.tsx?$/.test(entry.name) || /\.test\.tsx?$/.test(entry.name)) return [];
    return [full];
  });
}

export function bareNowSites(source: string): number[] {
  return source.split("\n").flatMap((line, index) => {
    const code = line.replace(/\/\/.*$/, "");
    if (/^\s*\*/.test(code)) return [];
    return /\bnew Date\(\s*\)/.test(code) ? [index + 1] : [];
  });
}

describe("app clock authority (GH #607)", () => {
  it("detects a bare read of now and ignores constructed dates and comments", () => {
    expect(bareNowSites("const d = new Date();")).toEqual([1]);
    expect(bareNowSites("const d = new Date(2026, 0, 1);\n// new Date()\nnew Date(ms)")).toEqual([]);
  });

  it("no product file reads the wall clock except through journalClock.now()", () => {
    const offenders = productFiles(srcDir)
      .filter((file) => !EXEMPT.has(path.relative(srcDir, file)))
      .flatMap((file) =>
        bareNowSites(fs.readFileSync(file, "utf8")).map((line) => `${path.relative(srcDir, file)}:${line}`)
      );
    expect(
      offenders,
      "Read 'now' with journalClock.now() from src/journal.ts (GH #607): the backend's zone rules are the calendar " +
        "authority, and a WebView's bundled ICU can disagree with them. Exemplar: src/actions/carry.ts."
    ).toEqual([]);
  });
});

// Follow local names through imports, destructuring and simple initializers.
// A date explicitly supplied by a caller and a feed freshness stamp are legal.
function calendarCopies(file: string, source: string): string[] {
  if (!/inventoryRows|pageIndex|names\//.test(file) && !/journalClock|journalTitle|appNow|currentDayKey|\bDate\b|setInterval|setTimeout/.test(source)) return [];
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, false);
  const hits: string[] = [];
  const visit = (node: ts.Node, names: Map<string, string>) => {
    if (ts.isBlock(node)) names = new Map(names);
    const form = (n: ts.Node): string => {
      if (ts.isIdentifier(n)) return names.get(n.text) ?? n.text;
      if (ts.isPropertyAccessExpression(n)) return form(n.expression) + "." + n.name.text;
      if (ts.isParenthesizedExpression(n) || ts.isAsExpression(n)) return form(n.expression);
      if (ts.isCallExpression(n)) return form(n.expression) + "(" + n.arguments.map(form).join(",") + ")";
      return n.getText(tree);
    };
    if (ts.isImportSpecifier(node) && node.propertyName) names.set(node.name.text, node.propertyName.text);
    if (ts.isVariableDeclaration(node) && node.initializer) {
      const value = form(node.initializer);
      if (ts.isIdentifier(node.name)) names.set(node.name.text, value);
      else if (ts.isArrayBindingPattern(node.name) && value === "createSignal(journalClock.now())") {
        names.set(node.name.elements[0].getText(tree), "journalClock.now");
      }
      else if (ts.isObjectBindingPattern(node.name)) {
        for (const part of node.name.elements) names.set(part.name.getText(tree), value + "." + (part.propertyName ?? part.name).getText(tree));
      }
    }
    const fail = () => hits.push(file + ":" + (tree.getLineAndCharacterOfPosition(node.getStart(tree)).line + 1) + " " + node.getText(tree));
    if (ts.isNewExpression(node) && form(node.expression) === "Date" && /Date\.now\(\)/.test(node.arguments?.map(form).join() ?? "")) fail();
    if (ts.isCallExpression(node)) {
      const fn = form(node.expression), arg = node.arguments.length ? form(node.arguments[0]) : "";
      if (fn.endsWith("appNow") || fn.endsWith("currentDayKey")) fail();
      if (fn.endsWith("journalTitle") && (
        /localDateFromDayKey\(.*(?:shown|localDayKey)\(\)/.test(arg) ||
        (arg.endsWith("journalClock.now()") && file !== "editor/templateVars.ts" && file !== "journalSlash.ts")
      )) fail();
      if (fn.endsWith("journalClock.title") && (file === "query/QueryMacro.tsx" ? arg !== "journalClock.shown()" : !!arg)) fail();
      if (fn.endsWith("journalClock.shown") && !["render/Page.tsx", "query/QueryMacro.tsx", "sheet/formulaEval.ts"].includes(file)) fail();
      if (/set(?:Timeout|Interval)$/.test(fn) && /midnight|rollover|86_?400_?000|resyncDay/i.test(node.arguments.map(form).join())) fail();
      if (/inventoryRows|pageIndex|names\//.test(file) && /\\d|0-9/.test(fn) && fn.endsWith(".test")) fail();
    }
    if (ts.isBinaryExpression(node) && /^(?:!==?|===?)$/.test(node.operatorToken.getText(tree))) {
      const sides = [form(node.left), form(node.right)];
      if (sides.some(x => x.endsWith("journalClock.shown()")) && !sides.includes("untrack(journalClock.shown)")) fail();
      if (sides.some(x => /journalClock\.now\(\)\.get(?:FullYear|Month|Date)\(\)/.test(x))) fail();
    }
    ts.forEachChild(node, child => visit(child, names));
  };
  visit(tree, new Map());
  return hits;
}

it.each([
  ["other.ts", "const stamp = Date.now(); new Date(stamp)"],
  ["other.ts", "import { journalClock as c, journalTitle as f } from './journal'; const n = c.now; const d = n(); f(d)"],
  ["other.ts", "const {shown:s} = journalClock; const d = localDateFromDayKey(s()); journalTitle(d)"],
  ["render/Page.tsx", "const k = journalClock.shown(); page.day === k"],
  ["picker.ts", "const [t] = createSignal(journalClock.now()); view.y === t().getFullYear()"],
  ["legacy.ts", "import {appNow as a} from './journal'; journalTitle(a())"],
  ["legacy.ts", "const k = currentDayKey(); k === page.day"],
  ["picker.ts", "const n = journalClock.now(); const m = n.getMonth(); view.m === m"],
  ["query/QueryMacro.tsx", "const c = journalClock; c.title()"],
  ["actions/pageCollapse.ts", "journalClock.title(journalClock.shown())"],
  ["timer.ts", "const delay = localDayRolloverDelay(); setTimeout(sync, delay)"],
  ["names/inventory.ts", String.raw`const digits = /\d/; digits.test(name)`],
])("rejects a second calendar decision in %s (%s)", (file, code) => {
  expect(calendarCopies(file, code)).not.toEqual([]);
});

it("keeps calendar decisions in the window clock", () => {
  const hits = productFiles(srcDir).flatMap(file => {
    const name = path.relative(srcDir, file).split(path.sep).join("/");
    return EXEMPT.has(name) ? [] : calendarCopies(name, fs.readFileSync(file, "utf8"));
  });
  expect(hits).toEqual([]);
});
