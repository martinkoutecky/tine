import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// Live query preview delegates its authored text and task-marker policy to
// render/block.ts (`authoredPreviewExcerpt`). Existing query readers
// (`QueryMacro.tsx` legacy table, `blockHits.ts` Search hits) remain allowed
// readers of `authoredBlockExcerpt`; no independent preview policy, renamed
// helper, aliased unmarked import, raw fallback, marker join or copied property
// filter may live in query preview or another query module.

const ALLOWED_UNMARKED_EXCERPT_READERS = new Set(["QueryMacro.tsx", "blockHits.ts"]);

function querySources(dir = "src/query"): [string, string][] {
  return readdirSync(dir).flatMap((name): [string, string][] => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return querySources(path);
    return /\.tsx?$/.test(name) && !/\.test\./.test(name)
      ? [[path.slice("src/query/".length).replace(/\\/g, "/"), readFileSync(path, "utf8")]]
      : [];
  });
}

function stripComments(source: string): string {
  return source.replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, "");
}

function blockImportSpecifiers(source: string): string[] {
  const code = stripComments(source);
  const found: string[] = [];
  for (const match of code.matchAll(/import\s+([\s\S]*?)\s+from\s+["'][^"']*render\/block["']/g)) {
    found.push(match[1].trim());
  }
  return found;
}

function importsUnmarkedExcerpt(source: string): boolean {
  return blockImportSpecifiers(source).some((spec) =>
    /\*\s+as\b/.test(spec)
    || /\b(authoredBlockExcerpt|visibleBody|authoredBlockLine)\b/.test(spec),
  );
}

function hasPreviewPolicy(source: string): boolean {
  const code = stripComments(source);
  return (
    /\b(previewBlocks|PreviewBlock)\b/.test(code)
    || /\bfunction\s+without\b/.test(code)
    // Marker joining in any helper name (array join or ternary concatenation).
    || /\[\s*[\w.?]+\.marker\b[^\]]*\]\s*\.\s*filter\s*\(\s*Boolean\s*\)\s*\.\s*join\b/.test(code)
    || /\bmarker\s*\?\s*(?:\([^)]*\bmarker\b|\bmarker\b\s*\+|\s*`\$\{[^}]*marker)/.test(code)
    || /[\w.?]+\.marker\s*\?\s*[\s\S]{0,80}\+\s*["']\s+["']/.test(code)
    // Independent unknown-format raw fallback.
    || /\b(?:format|source|fmt)\s*\?[^;\n]*:\s*[\w.?]+\.raw\b/.test(code)
    || /!\s*(?:format|source|fmt)\b[^;\n]*\b[\w.?]+\.raw\b/.test(code)
    // Copied property filter or metadata stripping.
    || /\b(splitProps|isPropertyLine|acceptedPropertyLine)\b/.test(code)
    || /:PROPERTIES:|:LOGBOOK:|::/.test(code.replace(/["'][^"']*["']/g, (s) => (s.includes(":PROPERTIES:") || s.includes(":LOGBOOK:") ? s : '""')))
  );
}

function livePreviewUsesOwner(source: string): {
  importsOwner: boolean;
  callsOwnerInPreviewRows: boolean;
  twinUsesPreviewRows: boolean;
  singleUsesPreviewRows: boolean;
  pageBranchSkipsPreviewRows: boolean;
} {
  const code = stripComments(source);
  const importsOwner = blockImportSpecifiers(code).some((spec) => /\bauthoredPreviewExcerpt\b/.test(spec));
  const previewRowsStart = code.indexOf("function previewRows(");
  const contentStart = code.indexOf("function QueryLivePreviewContent(");
  const previewRowsBody = previewRowsStart >= 0 && contentStart > previewRowsStart
    ? code.slice(previewRowsStart, contentStart)
    : "";
  const callsOwnerInPreviewRows = /\bauthoredPreviewExcerpt\s*\(/.test(previewRowsBody);

  const twinIdx = code.indexOf("if (req.both)", contentStart);
  const pageIdx = code.indexOf('if (result.anchor === "page")', twinIdx);
  const resourceEnd = code.indexOf("const shown =", pageIdx);
  const twinArm = twinIdx >= 0 && pageIdx > twinIdx ? code.slice(twinIdx, pageIdx) : "";
  const postTwin = pageIdx >= 0 && resourceEnd > pageIdx ? code.slice(pageIdx, resourceEnd) : "";
  const pageEnd = postTwin.indexOf("return {");
  const pageClose = pageEnd >= 0 ? postTwin.indexOf("}", pageEnd) : -1;
  const pageArm = pageClose >= 0 ? postTwin.slice(0, pageClose + 1) : "";
  const singleArm = pageClose >= 0 ? postTwin.slice(pageClose + 1) : "";

  return {
    importsOwner,
    callsOwnerInPreviewRows,
    twinUsesPreviewRows: /\bpreviewRows\s*\(\s*twin\.blockGroups\s*\)/.test(twinArm),
    singleUsesPreviewRows: /\bpreviewRows\s*\(\s*result\.groups\s*,\s*props\.hostBlockId\s*\)/.test(singleArm),
    pageBranchSkipsPreviewRows: pageArm.length > 0 && !/\b(previewRows|authoredPreviewExcerpt|sourceFormatForPage)\b/.test(pageArm),
  };
}

describe("query live preview owner guard", () => {
  it("keeps live preview presentation in render/block.ts and allows existing Search readers", () => {
    const preview = readFileSync("src/query/QueryLivePreview.tsx", "utf8");
    expect(importsUnmarkedExcerpt(preview)).toBe(false);
    expect(hasPreviewPolicy(preview)).toBe(false);
    expect(livePreviewUsesOwner(preview)).toEqual({
      importsOwner: true,
      callsOwnerInPreviewRows: true,
      twinUsesPreviewRows: true,
      singleUsesPreviewRows: true,
      pageBranchSkipsPreviewRows: true,
    });

    const unmarkedReaders: string[] = [];
    for (const [file, source] of querySources()) {
      if (importsUnmarkedExcerpt(source)) unmarkedReaders.push(file);
      if (file !== "QueryLivePreview.tsx" && !ALLOWED_UNMARKED_EXCERPT_READERS.has(file)) {
        expect(hasPreviewPolicy(source), file).toBe(false);
      }
    }
    expect(unmarkedReaders.sort()).toEqual([...ALLOWED_UNMARKED_EXCERPT_READERS].sort());
  });

  it("rejects planted independent preview choices, aliases, fallbacks, marker joins and property filters", () => {
    const preview = readFileSync("src/query/QueryLivePreview.tsx", "utf8");

    // 1. Aliased import of the unmarked excerpt.
    const aliased = preview.replace(
      'import { authoredPreviewExcerpt } from "../render/block";',
      'import { authoredBlockExcerpt as excerpt } from "../render/block";',
    );
    expect(importsUnmarkedExcerpt(aliased)).toBe(true);

    // 2. Namespace import of render/block.
    const ns = preview.replace(
      'import { authoredPreviewExcerpt } from "../render/block";',
      'import * as renderBlock from "../render/block";',
    );
    expect(importsUnmarkedExcerpt(ns)).toBe(true);

    // 3. Renamed helper with marker array join.
    const renamedArrayJoin = preview + '\nconst mapPreview = (b: any, f: any) => [b.marker, f(b.raw)].filter(Boolean).join(" ");';
    expect(hasPreviewPolicy(renamedArrayJoin)).toBe(true);

    // 4. Renamed helper with ternary marker join.
    const renamedTernaryJoin = preview + '\nconst mapPreview = (b: any, body: string) => b.marker ? (body ? b.marker + " " + body : b.marker) : body;';
    expect(hasPreviewPolicy(renamedTernaryJoin)).toBe(true);

    // 5. Independent raw fallback on unknown format.
    const rawFallbackTernary = preview.replace(
      "text: authoredPreviewExcerpt(block, source)",
      "text: source ? authoredPreviewExcerpt(block, source) : block.raw",
    );
    expect(hasPreviewPolicy(rawFallbackTernary)).toBe(true);

    const rawFallbackIf = preview + "\nfunction formatPreview(b: any, source: any) { if (!source) return b.raw; return ''; }";
    expect(hasPreviewPolicy(rawFallbackIf)).toBe(true);

    // 6. Copied property filter.
    expect(hasPreviewPolicy(preview + '\nimport { splitProps } from "../text";')).toBe(true);
    expect(hasPreviewPolicy(preview + "\nconst clean = (s: string) => s.split('\\n').filter(l => !/^[a-z]+::/.test(l));")).toBe(true);
    expect(hasPreviewPolicy(preview + '\nconst dropDrawer = (s: string) => s.includes(":PROPERTIES:");')).toBe(true);

    // 7. Old helpers reintroduced.
    expect(hasPreviewPolicy(preview + "\nconst previewBlocks = () => [];")).toBe(true);
    expect(hasPreviewPolicy(preview + "\nfunction without(g: any) { return g; }")).toBe(true);

    // 8. Bypassing previewRows in either resource arm.
    const bypassedTwin = preview.replace("previewRows(twin.blockGroups)", "[]");
    expect(livePreviewUsesOwner(bypassedTwin).twinUsesPreviewRows).toBe(false);

    const bypassedSingle = preview.replace("previewRows(result.groups, props.hostBlockId)", "[]");
    expect(livePreviewUsesOwner(bypassedSingle).singleUsesPreviewRows).toBe(false);

    const bypassedOwner = preview.replace("authoredPreviewExcerpt(block, source)", "block.raw");
    expect(livePreviewUsesOwner(bypassedOwner).callsOwnerInPreviewRows).toBe(false);
  });
});
