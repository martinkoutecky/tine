import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

// Each exemption is one-page by construction; multi-page intents must call
// persistTransfer (host/wiring.ts, STEP3 §8; formerly persistTogether) in the
// same function that marks or flushes their pages.
const ONE_PAGE = new Map([
  ["src/document/history.ts::applyEntry", "raw replay changes one page; snapshot replay delegates all multi-page dirties to undo/redo"],
  ["src/document/edits/blocks.ts::replaceChildOrders", "callers pass orders from one page"],
  ["src/document/edits/blocks.ts::splitBlock", "both branches change the block's one page"],
  ["src/document/edits/capture.ts::captureOutlineInto", "capture writes one named destination"],
  ["src/document/edits/properties.ts::setPageProperty", "both branches change one named page"],
  ["src/document/edits/identity.ts::ensureBlockId", "stamps one block's page"],
  ["src/document/edits/identity.ts::stampBlockId", "stamps one block's page (ensureStableBlockId body, GH #373)"],
]);

// I-3 as amended by Q-TS1 (STEP3 §8): an intent whose per-page edits are
// independent (no block moves between pages) is K page submits, one per page;
// each entry says why nothing transfers.
const INDEPENDENT = new Map([
  ["src/document/edits/properties.ts::applyBlockProperty", "rewrites each selected block's properties on its own page"],
  ["src/document/edits/properties.ts::writeFoldBatch", "rewrites fold properties in place on each page; no block changes page (extracted from setCollapsedTrees)"],
  ["src/document/edits/moves.ts::moveRoots", "reorders siblings within each page; no block changes page"],
  ["src/document/edits/manyBlocks.ts::cycleTasks", "rewrites each selected block's marker in place"],
  ["src/document/edits/manyBlocks.ts::deleteRoots", "removes blocks from their own pages; nothing is inserted elsewhere"],
  ["src/document/edits/manyBlocks.ts::setHeadings", "rewrites each selected block's heading in place"],
  ["src/renameHelpers.ts::applyHelperEdits", "rewrites one header property (alias:: or tags::) in place on each page; no block changes page (D-20261115-HELP, D-20261116-TAGH)"],
]);

function sourceFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(dir, entry.name);
    if (entry.isDirectory()) return sourceFiles(file);
    return /\.tsx?$/.test(file) && !/\.test\.tsx?$/.test(file) ? [file] : [];
  });
}

export function crossPageSaveViolations(file: string, source: string): string[] {
  file = file.replaceAll("\\", "/");
  const functions = [...source.matchAll(/^(?:export\s+)?(?:async\s+)?function\s+(\w+)\s*\(/gm)];
  const found: string[] = [];
  for (let i = 0; i < functions.length; i++) {
    const name = functions[i][1];
    let body = source.slice(functions[i].index, functions[i + 1]?.index ?? source.length);
    const kernel = file === "src/document/kernel.ts" && name === "commitBlockEdit";
    if (kernel) {
      // Only the caller's page loop belongs to the call site. Ignore the declaration too.
      body = body.slice(functions[i][0].length)
        .replace(/\bfor\s*\(const page of list\)\s*markDirty\(page, kinds\);/, "");
    }
    const calls = [...body.matchAll(/\b(?:markDirty|addDirty|flushPage|persistTransfer|commitBlockEdit)\s*\(/g)];
    if (kernel) {
      if (calls.length) found.push(`${file}::${name}`);
      continue;
    }
    const looping = /\bfor\s*\([^\n]+\)\s*(?:\{\s*)?(?:markDirty|addDirty|flushPage|commitBlockEdit)\s*\(/.test(body);
    // Only known scalar page expressions can bypass review of a block edit.
    const multiple = /\bcommitBlockEdit\s*\([^,]+,(?!\s*(?:pageName|page|\w+\.page|"[^"]*"|'[^']*')\s*,)/.test(body);
    const cross = calls.length > 1 || looping || multiple;
    if (cross && !/\bpersistTransfer\s*\(/.test(body) && !ONE_PAGE.has(`${file}::${name}`) && !INDEPENDENT.has(`${file}::${name}`)) found.push(`${file}::${name}`);
  }
  return found;
}

function assertRatchet(file: string, source: string): void {
  const found = crossPageSaveViolations(file, source);
  if (found.length) throw new Error(`I-3: a new multi-page intent needs one below-UI operation; exemplar crates/tine-ops/src/pages.rs rename_page_expected.\n${found.join("\n")}`);
}

describe("I-3 cross-page save ratchet", () => {
  it("does not grow inherited frontend choreography", () => {
    const root = process.cwd();
    for (const absolute of sourceFiles(path.join(root, "src"))) {
      assertRatchet(path.relative(root, absolute), readFileSync(absolute, "utf8"));
    }
  });

  it("fails a planted new multi-page action", () => {
    expect(() => assertRatchet("src/newAction.ts", "function sweep(pages) { for (const page of pages) markDirty(page); }"))
      .toThrow(/I-3:.*exemplar crates\/tine-ops\/src\/pages\.rs/s);
  });

  it.each(["/", "\\"])("allows only the caller's page loop in the kernel with %s paths", sep => {
    const file = ["src", "document", "kernel.ts"].join(sep);
    const kernel = "function commitBlockEdit(tag, pages) { for (const page of list) markDirty(page, kinds);";
    expect(crossPageSaveViolations(file, kernel + " }")).toEqual([]);
    expect(crossPageSaveViolations(file, kernel + " flushPage(other); }")).toEqual(["src/document/kernel.ts::commitBlockEdit"]);
    expect(crossPageSaveViolations(["src", "document", "history.ts"].join(sep),
      "function applyEntry() { markDirty(page); flushPage(page); }")).toEqual([]);
  });

  it.each([
    'commitBlockEdit("x", pages, () => {});',
    'commitBlockEdit("x", [a, b], () => {});',
    'commitBlockEdit("x", targets, () => {});',
    'commitBlockEdit("x", a.page, write); commitBlockEdit("y", b.page, write);',
    'for (const page of pages) commitBlockEdit("x", page, write);',
    'commitBlockEdit("x", page, write); markDirty(other);',
  ])("rejects a multi-page block edit: %s", (body) => {
    expect(() => assertRatchet("src/newAction.ts", `function sweep(pages) { ${body} }`)).toThrow(/I-3:/);
  });

  it("flags a second dirty page even after an await", () => {
    expect(crossPageSaveViolations("src/newAction.ts", "async function delayed() { markDirty('A'); await load(); markDirty('B'); }"))
      .toEqual(["src/newAction.ts::delayed"]);
  });
});
