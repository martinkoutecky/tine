import { readNow } from "../tests/shownNow.test.support";
import { readFileSync } from "node:fs";
import path from "node:path";
import ts from "typescript";
import { beforeAll, describe, expect, it, vi } from "vitest";
import * as doc from "../document";
import * as renderBlock from "../render/block";
import { initParser } from "../text/parse";
import type { BlockDto, QueryHit, RefGroup } from "../types";
import { dslBlockHits } from "./blockHits";

beforeAll(initParser);

function makeBlock(id: string, raw: string): BlockDto {
  return { id, raw, properties: [], children: [], collapsed: false, breadcrumb: [] };
}

describe("dslBlockHits", () => {
  it("projects macro and workspace hits with exact key order, own path policy, block identity and fresh evidence", () => {
    const b1 = makeBlock("b1", "TODO [#A] **Ship** it\nid:: b1\nsecond line");
    const b2 = makeBlock("b2", "plain line");
    const groups: RefGroup[] = [
      { page: "Plan", kind: "page", format: "md", blocks: [b1], ...readNow() },
      { page: "Notes", kind: "journal", path: "journals/2026_01_02.org", format: "org", blocks: [b2], ...readNow() },
    ];

    const macro = dslBlockHits(groups, "macro");
    const ws = dslBlockHits(groups, "workspace");

    expect(macro).toHaveLength(2);
    expect(ws).toHaveLength(2);

    expect(Object.keys(macro[0])).toEqual(["entity", "page", "kind", "readAt", "block", "display_text", "evidence"]);
    expect(Object.hasOwn(macro[0], "path")).toBe(false);
    expect(Object.hasOwn(macro[1], "path")).toBe(false);

    expect(Object.keys(ws[0])).toEqual(["entity", "page", "kind", "path", "readAt", "block", "display_text", "evidence"]);
    expect(Object.hasOwn(ws[0], "path")).toBe(true);
    expect(ws[0].entity === "block" && ws[0].path).toBeUndefined();
    expect(ws[1].entity === "block" && ws[1].path).toBe("journals/2026_01_02.org");

    // Same original block reference and fresh independent evidence arrays.
    expect(macro[0].entity === "block" && macro[0].block).toBe(b1);
    expect(ws[0].entity === "block" && ws[0].block).toBe(b1);
    expect(macro[0].display_text).toBe("**Ship** it second line");
    expect(ws[0].display_text).toBe("**Ship** it second line");
    expect(macro[0].evidence).toEqual([]);
    expect(ws[0].evidence).toEqual([]);
    expect(macro[0].evidence).not.toBe(ws[0].evidence);
    expect(macro[0].evidence).not.toBe(macro[1].evidence);
  });

  it("retains raw text on unknown format and respects explicit format over conflicting path extension", () => {
    const raw = "TODO [#B] *Heading*\nkey:: value\nbody";
    const block = makeBlock("u1", raw);

    const unknown = dslBlockHits([{ page: "", kind: "page", blocks: [block], ...readNow() }], "macro");
    expect(unknown[0].display_text).toBe(raw);

    // Conflicting explicit format ("org") beats ".md" path extension.
    const orgBlock = makeBlock("c1", "line\n:PROPERTIES:\n:ID: x\n:END:\ntail");
    const explicitOrg = dslBlockHits(
      [{ page: "Conflict", kind: "page", path: "pages/Conflict.md", format: "org", blocks: [orgBlock], ...readNow() }],
      "workspace",
    );
    expect(explicitOrg[0].display_text).toBe("line tail");
  });

  it("resolves format once per group including empty groups, projects once per block, and skips sparse holes", () => {
    const fmtSpy = vi.spyOn(doc, "sourceFormatForPage");
    const excerptSpy = vi.spyOn(renderBlock, "authoredBlockExcerpt");
    try {
      const b0 = makeBlock("h0", "first");
      const b2 = makeBlock("h2", "third");
      const sparseBlocks: BlockDto[] = [];
      sparseBlocks[0] = b0;
      sparseBlocks[2] = b2;
      const sparseGroups: RefGroup[] = [];
      sparseGroups[0] = { page: "Empty", kind: "page", format: "md", blocks: [], ...readNow() };
      sparseGroups[2] = { page: "Sparse", kind: "page", format: "md", blocks: sparseBlocks, ...readNow() };

      const out = dslBlockHits(sparseGroups, "macro");
      expect(out.map((h) => h.display_text)).toEqual(["first", "third"]);
      expect(fmtSpy).toHaveBeenCalledTimes(2);
      expect(fmtSpy).toHaveBeenNthCalledWith(1, "Empty", "page", undefined, "md");
      expect(fmtSpy).toHaveBeenNthCalledWith(2, "Sparse", "page", undefined, "md");
      expect(excerptSpy).toHaveBeenCalledTimes(2);
    } finally {
      fmtSpy.mockRestore();
      excerptSpy.mockRestore();
    }
  });

  it("appends onto a fresh page prefix without mutating unrelated retained arrays", () => {
    const pageHit: QueryHit = {
      entity: "page",
      page: { name: "Alpha", kind: "page", path: "pages/Alpha.md", date_key: null },
      display_text: "Alpha",
      evidence: [],
      score: 0,
    };
    const retainedNative: QueryHit[] = [pageHit];
    const freshPrefix: QueryHit[] = [...retainedNative];
    const b = makeBlock("b1", "body");

    const combined = dslBlockHits([{ page: "Alpha", kind: "page", format: "md", blocks: [b], ...readNow() }], "workspace", freshPrefix);
    expect(combined).toBe(freshPrefix);
    expect(combined.map((h) => h.entity)).toEqual(["page", "block"]);
    expect(retainedNative).toHaveLength(1);
  });
});

describe("DSL Search block-hit owner guard", () => {
  it("removes local DSL projectors in QueryMacro and QueryWorkspace while keeping legacy table", () => {
    const root = process.cwd();
    const cfg = ts.parseJsonConfigFileContent(
      ts.readConfigFile(path.join(root, "tsconfig.json"), ts.sys.readFile).config,
      ts.sys,
      root,
    );
    const prog = ts.createProgram(cfg.fileNames, cfg.options);
    const checker = prog.getTypeChecker();

    const macroSf = prog.getSourceFile(path.join(root, "src/query/QueryMacro.tsx"));
    const wsSf = prog.getSourceFile(path.join(root, "src/query/QueryWorkspace.tsx"));
    const ownerSf = prog.getSourceFile(path.join(root, "src/query/blockHits.ts"));
    expect(macroSf).toBeDefined();
    expect(wsSf).toBeDefined();
    expect(ownerSf).toBeDefined();

    // 1. Locate the single guarded Search createMemo in QueryMacro.tsx independent of its variable name.
    const memos: Record<string, number>[] = [];
    const visitMacro = (node: ts.Node) => {
      if (ts.isCallExpression(node) && node.expression.getText(macroSf!) === "createMemo") {
        const counts = { sourceFormatForPage: 0, authoredBlockExcerpt: 0, flatMap: 0, map: 0, display_text: 0, dslBlockHits: 0 };
        const calls = new Set<string>();
        const count = (n: ts.Node) => {
          if (ts.isCallExpression(n)) {
            const expr = n.expression;
            const key = ts.isPropertyAccessExpression(expr) ? expr.name.getText(macroSf!) : expr.getText(macroSf!);
            calls.add(key);
            if (Object.hasOwn(counts, key)) counts[key as keyof typeof counts]++;
          }
          if (ts.isPropertyAssignment(n) && n.name.getText(macroSf!) === "display_text") counts.display_text++;
          ts.forEachChild(n, count);
        };
        if (node.arguments[0]) count(node.arguments[0]);
        if (calls.has("currentView") && calls.has("friendlySearch") && calls.has("displayed")) memos.push(counts);
      }
      ts.forEachChild(node, visitMacro);
    };
    visitMacro(macroSf!);
    expect(memos).toHaveLength(1);
    expect(memos[0]).toEqual({
      sourceFormatForPage: 0,
      authoredBlockExcerpt: 0,
      flatMap: 0,
      map: 0,
      display_text: 0,
      dslBlockHits: 1,
    });

    // 2. Verify every resolved reference to dslBlockHits across production src/ comes only from QueryMacro and QueryWorkspace,
    //    and no production file under src/query/ outside blockHits.ts builds a block QueryHit with authoredBlockExcerpt.
    const dslCallers: string[] = [];
    const localBlockHitProjectors: string[] = [];
    let legacyTableExcerptCalls = 0;

    for (const sf of prog.getSourceFiles()) {
      const rel = path.relative(root, sf.fileName).replace(/\\/g, "/");
      if (!rel.startsWith("src/query/") || /\.test\.|\.d\.ts/.test(rel)) continue;
      const walk = (n: ts.Node) => {
        if (ts.isCallExpression(n) && ts.isIdentifier(n.expression)) {
          let sym = checker.getSymbolAtLocation(n.expression);
          if (sym && (sym.flags & ts.SymbolFlags.Alias)) sym = checker.getAliasedSymbol(sym);
          const declFile = sym?.valueDeclaration?.getSourceFile().fileName;
          if (declFile && path.resolve(declFile) === path.resolve(ownerSf!.fileName) && sym?.name === "dslBlockHits") {
            dslCallers.push(rel);
          }
          if (rel === "src/query/QueryMacro.tsx" && sym?.name === "authoredBlockExcerpt") {
            legacyTableExcerptCalls++;
          }
        }
        if (rel !== "src/query/blockHits.ts" && ts.isObjectLiteralExpression(n)) {
          const propNames = new Set(n.properties.map((p) => (ts.isPropertyAssignment(p) || ts.isShorthandPropertyAssignment(p)) ? p.name.getText(sf) : ""));
          if (propNames.has("entity") && propNames.has("display_text") && propNames.has("evidence") && propNames.has("block")) {
            localBlockHitProjectors.push(rel);
          }
        }
        ts.forEachChild(n, walk);
      };
      walk(sf);
    }

    expect(dslCallers.sort()).toEqual([
      "src/query/QueryMacro.tsx",
      "src/query/QueryWorkspace.tsx",
      "src/query/QueryWorkspace.tsx",
    ]);
    expect(localBlockHitProjectors).toEqual([]);
    // Unrelated legacy table still uses authoredBlockExcerpt once.
    expect(legacyTableExcerptCalls).toBe(1);

    // 3. Old projector names are gone from both files.
    const macroSource = readFileSync(path.join(root, "src/query/QueryMacro.tsx"), "utf8");
    const wsSource = readFileSync(path.join(root, "src/query/QueryWorkspace.tsx"), "utf8");
    expect(macroSource).not.toMatch(/\bsearchPresentationHits\b/);
    expect(wsSource).not.toMatch(/\birToExecution\b/);
  });
});
