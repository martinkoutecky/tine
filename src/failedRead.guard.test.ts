import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const RULE = "I-2/I-9: a failed read is not empty/absent; preserve the last good value and reportUiFailure, or propagate the typed error. Exemplar src/pageIndex.ts and crates/tine-ops/src/assets.rs orphan_assets";

function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(dir, entry.name);
    return entry.isDirectory() ? sources(file) : /\.tsx?$/.test(file) && !/\.test\.tsx?$/.test(file) ? [file] : [];
  });
}
function emptyValue(node: ts.Expression): boolean {
  if (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isTypeAssertionExpression(node)) return emptyValue(node.expression);
  return node.kind === ts.SyntaxKind.NullKeyword || ts.isIdentifier(node) && node.text === "undefined"
    || ts.isStringLiteral(node) && node.text === ""
    || ts.isArrayLiteralExpression(node) && node.elements.length === 0
    || ts.isObjectLiteralExpression(node) && node.properties.length === 0;
}
function fabricated(source: string): number {
  let count = 0;
  const tree = ts.createSourceFile("source.tsx", source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  function returns(node: ts.Node) {
    if (ts.isFunctionLike(node)) return;
    if (ts.isReturnStatement(node) && node.expression && emptyValue(node.expression)) count++;
    ts.forEachChild(node, returns);
  }
  function handler(node: ts.Node) {
    if (ts.isArrowFunction(node) || ts.isFunctionExpression(node)) {
      if (ts.isBlock(node.body)) ts.forEachChild(node.body, returns);
      else if (emptyValue(node.body)) count++;
    }
  }
  function visit(node: ts.Node) {
    if (ts.isCatchClause(node)) ts.forEachChild(node.block, returns);
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === "catch") {
      node.arguments.forEach(handler);
    }
    ts.forEachChild(node, visit);
  }
  visit(tree);
  return count;
}

// Remaining pre-existing failures, frozen after OG-B-FAIL. Counts are per file
// rather than line numbers so formatting cannot add exceptions. They may fall.
const TS_BASELINE: Record<string, number> = {
  "src/assetCache.ts": 1,
  "src/interface/backend.ts": 1,
  "src/references/view/ExportModal.tsx": 1,
  "src/references/view/LinkedReferences.tsx": 1,
  "src/render/MediaMacros.tsx": 1,
  "src/references/view/UnlinkedReferences.tsx": 1,
  "src/editor/htmlPaste.ts": 1,
  "src/favorites.ts": 1,
  "src/gpu.ts": 1,
  "src/prefs/mediaEditorSettings.ts": 1,
  // The preference door: a refused read gives the default with a toast (it replaced ten such catches).
  "src/prefs/index.ts": 1,
  "src/publishedPermalink.ts": 1,
  "src/render/hiccup.ts": 1,
  "src/render/inline.tsx": 1,
  "src/navigation/session.ts": 1,
  "src/sheet/exportSheets.ts": 1,
  "src/prefs/themeGallery.ts": 1,
  "src/workspaces.ts": 1
};

it("ratchets catches that fabricate empty answers in production TS", () => {
  for (const file of sources("src")) {
    expect(fabricated(readFileSync(file, "utf8")), `${RULE}: ${file}`).toBeLessThanOrEqual(TS_BASELINE[file] ?? 0);
  }
});
it("detects multiline, cast and expression-body fabricated catch results", () => {
  expect(fabricated(`try { work(); } catch (e) { return []; }
    try { work(); } catch { if (x) return null; return undefined; }
    work().catch(() => ({} as Counts));
    work().catch(e => { report(e); return ""; });`)).toBe(5);
  expect(fabricated(`try { work(); } catch (e) { reportUiFailure("page-inventory", e); return; }`)).toBe(0);
});

function rustFabricated(source: string): number {
  const production = source.replace(/#\[cfg\(test\)\]\s*mod\s+\w+\s*\{[\s\S]*?^\}/gm, "");
  return [...production.matchAll(/\b(?:read|read_to_string|read_parse_input|read_bounded|read_line|open|metadata|scan_area)\s*\([^;]*?(?:\.ok\(\)|\.unwrap_or_default\(\))/g)].length;
}
const RUST_BASELINE: Record<string, number> = {
  "crates/tine-engine/src/io_error.rs": 0,
  "crates/tine-store/src/io_error.rs": 0,
  "crates/tine-graph-features/src/lib.rs": 0,
  "crates/tine-render/src/lib.rs": 0,
  "crates/tine-ops/src/assets.rs": 0,
  "crates/tine-ops/src/journals.rs": 0,
  "crates/tine-ops/src/templates.rs": 0,
  "crates/tine-store/src/parsed_text.rs": 0,
  "crates/tine-pagehost/src/journals.rs": 0,
  "crates/tine-interface/src/journals.rs": 0,
  "crates/tine-ops/src/config.rs": 0,
  "crates/tine-ops/src/custom_css.rs": 0,
  "crates/tine-pagehost/src/conflicts.rs": 0,
  "crates/tine-pagehost/src/conflicts/queue.rs": 0,
  "crates/tine-ops/src/graph_verification.rs": 0,
  "crates/tine-engine/src/transaction/read_checks.rs": 0,
  "crates/tine-store/src/model.rs": 6,
  "crates/tine-store/src/model/page_identity.rs": 1,
  "src-tauri/src/commands.rs": 0,
  "src-tauri/src/backup.rs": 4,
  "src-tauri/src/plugins.rs": 1,
  "src-tauri/src/settings.rs": 8,
};
it("ratchets IO reads converted to defaults in touched Rust modules", () => {
  for (const [file, baseline] of Object.entries(RUST_BASELINE)) {
    expect(rustFabricated(readFileSync(file, "utf8")), `${RULE}: ${file}`).toBeLessThanOrEqual(baseline);
  }
  expect(rustFabricated("let config = read_parse_input(path).map(Config::parse).unwrap_or_default();")).toBe(1);
  expect(rustFabricated("let bytes = fs::read(path).ok()?; let line = reader.read_line(&mut text).ok()?;")).toBe(2);
});

it("rollback restore failures keep recovery evidence instead of discarding move-back errors", () => {
  const source = readFileSync("crates/tine-store/src/model.rs", "utf8");
  expect(source, RULE).not.toMatch(/let _ = move_file_noreplace\(&staged,\s*path\)/);
});

it("I-2: trash asset checks use the latest publication under the writer; exemplar transaction/read_checks.rs", () => {
  const transaction = readFileSync("crates/tine-engine/src/transaction.rs", "utf8");
  const preflight = readFileSync("crates/tine-engine/src/transaction/preflight.rs", "utf8");
  const checks = readFileSync("crates/tine-engine/src/transaction/read_checks.rs", "utf8");
  // Commit and plan both run every step's preflight (`prepare_steps`) after taking the writer.
  const plan = readFileSync("crates/tine-engine/src/transaction/plan.rs", "utf8");
  for (const [source, acquisition] of [
    [transaction, "let writing = self.door().section();"],
    [plan, "let writing = self.door().section_by(deadline).ok_or_else(planning_busy)?;"],
  ]) {
    const writer = source.indexOf(acquisition);
    expect(writer, RULE).toBeGreaterThan(-1);
    expect(writer, RULE).toBeLessThan(source.indexOf("self.prepare_steps("));
  }
  const door = readFileSync("crates/tine-store/src/write_door.rs", "utf8");
  expect(door, RULE).toContain("self.0.writing()");
  expect(door, RULE).toContain("self.0.writing_by(deadline)");
  expect(preflight).toMatch(/fn prepare_steps[\s\S]*?\.preflight\(step/);
  expect(preflight).toContain("self.check_orphan_asset(section, file, plan)?");
  expect(checks).toContain("plan.latest(self.store)");
  // `PlanView::latest` is the newest publication, no walk and no older view.
  const planView = readFileSync("crates/tine-store/src/store/plan_view.rs", "utf8");
  expect(planView).toMatch(/pub fn latest\([^)]*\)[^{]*\{\s*store\.whole_graph\(\)\.map\(PlanView\)\s*\}/);
  expect(checks).toContain(".asset_referenced_in(&view, name)");
  // The inventory fails on unreadable files and includes set-aside files (audit L8-03).
  // Parsed pages answer from the view's asset index (cost-model audit row 9a).
  const inventory = readFileSync("crates/tine-store/src/store/asset_inventory.rs", "utf8");
  expect(inventory).toContain("view.unreadable_files()");
  expect(inventory).toContain("view.graph.asset_refs().references(name)");
  expect(inventory).toContain("set_aside.contains(name)");
  expect(inventory).toContain("self.names.physical().all_paths()");
  const commands = readFileSync("src-tauri/src/commands.rs", "utf8");
  const trash = commands.slice(commands.indexOf("pub(crate) async fn trash_asset"), commands.indexOf("pub(crate) async fn asset_trash_stats"));
  expect(trash, "I-22: the reference check can wait for initial parsing; keep trash off the UI thread").toContain("spawn_blocking");
});


it("I-9: verification cancellation is typed; exemplar native VerificationFailure and GraphVerification.tsx", () => {
  const source = readFileSync("src/prefs/view/GraphVerification.tsx", "utf8");
  expect(source, RULE).toContain('=== "cancelled"');
  expect(source, RULE).not.toMatch(/String\(error\).*cancelled|includes\(["']cancelled/);
  expect(readFileSync("src-tauri/src/graph_verification.rs", "utf8"), RULE).toContain("VerificationFailure::Cancelled");
});

it("I-22: launch config errors belong to the original read, never a second read; exemplar Graph::open_inner", () => {
  const source = readFileSync("crates/tine-store/src/store.rs", "utf8");
  const open = source.slice(source.indexOf("    pub fn open("), source.indexOf("    pub fn config("));
  expect(open, RULE).toContain("graph.config_read_problem.clone()");
  expect(open, RULE).not.toContain("read_parse_input(&config_path)");
});
