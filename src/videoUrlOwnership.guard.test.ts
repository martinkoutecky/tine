import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

interface SourceEntry {
  path: string;
  content: string;
}

const PROVIDER_HOST_RE =
  /(?:youtube\\?\.com|youtu\\?\.be|y2u\\?\.be|youtube-nocookie\\?\.com|vimeo\\?\.com|bilibili\\?\.com|loom\\?\.com)/i;
const BARE_VIDEO_ID_RE = /\^\[\\w-\]\{11\}\$|\^BV\[0-9A-Za-z\]\+\$/;
const LEGACY_PASTE_HELPER_RE = /\b(?:VIDEO_PROVIDER_RE|embeddableVideoMacro|videoPasteMacro)\b/;
const STATIC_SPLIT_RE =
  /\.split\(\s*"(?:v=|youtu\.be\/|youtube\.com\/embed\/)"\s*\)|\bfn\s+youtube_id\b|\.contains\(\s*"youtube\.com"\s*\)/;
const MEDIA_MACRO_RECHECK_RE =
  /(?:youtube\\?\.com\\?\/embed|youtube-nocookie\\?\.com|player\\?\.vimeo\\?\.com|player\\?\.bilibili\\?\.com|vimeo\\?\.com|bilibili\\?\.com|youtu\\?\.be)/i;

function stripRustTests(src: string): string {
  const cut = src.indexOf("\n#[cfg(test)]");
  return cut === -1 ? src : src.slice(0, cut);
}

function stripTsComments(source: ts.SourceFile): Array<{ text: string; line: number; kind: ts.SyntaxKind }> {
  const out: Array<{ text: string; line: number; kind: ts.SyntaxKind }> = [];
  function visit(node: ts.Node) {
    if (
      ts.isRegularExpressionLiteral(node) ||
      ts.isStringLiteral(node) ||
      ts.isNoSubstitutionTemplateLiteral(node) ||
      ts.isTemplateHead(node) ||
      ts.isTemplateMiddle(node) ||
      ts.isTemplateTail(node) ||
      ts.isIdentifier(node)
    ) {
      const { line } = source.getLineAndCharacterOfPosition(node.getStart(source));
      out.push({ text: node.getText(source), line: line + 1, kind: node.kind });
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
  return out;
}

export function checkVideoUrlOwnership(entries: readonly SourceEntry[]): string[] {
  const violations: string[] = [];
  for (const { path, content } of entries) {
    if (path.endsWith(".rs")) {
      if (path === "crates/tine-text/src/render.rs") continue;
      if (path === "src-tauri/src/youtube_identity.rs" || path === "src-tauri/src/youtube_web_extension.rs") continue;
      const prod = stripRustTests(content);
      const lines = prod.split("\n");
      for (let i = 0; i < lines.length; i++) {
        const line = lines[i];
        const trimmed = line.trim();
        if (trimmed.startsWith("//")) continue;
        if (STATIC_SPLIT_RE.test(line)) {
          violations.push(`${path}:${i + 1}: duplicate static YouTube split/matcher`);
          continue;
        }
        if (PROVIDER_HOST_RE.test(line)) {
          // Permit the static export iframe template and CSP frame-src in graph-features render.rs.
          if (
            path === "crates/tine-graph-features/src/render.rs" &&
            (line.includes("https://www.youtube.com/embed/{}") || line.includes("Content-Security-Policy"))
          ) {
            continue;
          }
          violations.push(`${path}:${i + 1}: video provider host outside tine-text::render`);
        }
      }
      continue;
    }

    if (path.endsWith(".ts") || path.endsWith(".tsx")) {
      const sf = ts.createSourceFile(path, content, ts.ScriptTarget.Latest, true);
      const tokens = stripTsComments(sf);

      // 1. Raw VIDEO constant consumption is restricted to src/videoUrl.ts.
      if (path !== "src/videoUrl.ts") {
        function checkImports(node: ts.Node) {
          if (ts.isImportDeclaration(node) && ts.isStringLiteral(node.moduleSpecifier)) {
            if (node.moduleSpecifier.text.includes("lsdoc_wasm_bytes")) {
              const bindings = node.importClause?.namedBindings;
              if (bindings && ts.isNamedImports(bindings)) {
                for (const spec of bindings.elements) {
                  const imported = (spec.propertyName ?? spec.name).text;
                  if (imported === "VIDEO") {
                    const { line } = sf.getLineAndCharacterOfPosition(spec.getStart(sf));
                    violations.push(`${path}:${line + 1}: raw VIDEO consumer outside src/videoUrl.ts`);
                  }
                }
              }
            }
          }
          ts.forEachChild(node, checkImports);
        }
        checkImports(sf);
      }

      // 2. Evaluator itself knows no provider hosts.
      if (path === "src/videoUrl.ts") {
        for (const tok of tokens) {
          if (PROVIDER_HOST_RE.test(tok.text) || LEGACY_PASTE_HELPER_RE.test(tok.text)) {
            violations.push(`${path}:${tok.line}: hardcoded provider/legacy symbol in evaluator (${tok.text})`);
          }
        }
        continue;
      }

      // 3. VideoMacro may not recheck formatted iframe URLs or match providers locally.
      if (path === "src/render/MediaMacros.tsx") {
        for (const tok of tokens) {
          if (tok.text === '"https://www.youtube.com/iframe_api"') continue;
          if (MEDIA_MACRO_RECHECK_RE.test(tok.text) || BARE_VIDEO_ID_RE.test(tok.text)) {
            violations.push(`${path}:${tok.line}: video provider or iframe-src recheck in MediaMacros (${tok.text})`);
          }
        }
        continue;
      }

      // 4. Existing player identification and raw-HTML iframe referrer policy are permitted.
      const isPlayerId = path === "src/youtubePlayer.ts";
      const isRawHtmlReferrer = path === "src/render/rawHtml.tsx";

      for (const tok of tokens) {
        if (LEGACY_PASTE_HELPER_RE.test(tok.text)) {
          violations.push(`${path}:${tok.line}: legacy video classifier symbol (${tok.text})`);
          continue;
        }
        if (tok.kind === ts.SyntaxKind.RegularExpressionLiteral && (PROVIDER_HOST_RE.test(tok.text) || BARE_VIDEO_ID_RE.test(tok.text))) {
          if (isRawHtmlReferrer && tok.text.includes("(?:^|\\.)(?:youtube\\.com|")) continue;
          violations.push(`${path}:${tok.line}: video provider regex outside owner (${tok.text})`);
          continue;
        }
        if (
          (tok.kind === ts.SyntaxKind.StringLiteral || tok.kind === ts.SyntaxKind.NoSubstitutionTemplateLiteral) &&
          PROVIDER_HOST_RE.test(tok.text)
        ) {
          if (isPlayerId && tok.text === '"youtube.com"') continue;
          violations.push(`${path}:${tok.line}: video provider host literal outside owner (${tok.text})`);
        }
      }
    }
  }
  return violations;
}

function walk(dir: string, out: SourceEntry[]): void {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (
        entry.name === "target" ||
        entry.name === "node_modules" ||
        entry.name === "tests" ||
        entry.name === "examples" ||
        entry.name === "fixtures" ||
        entry.name === "mock" ||
        p === "src/render/wasm" ||
        p === "src/render/wasm-core"
      ) {
        continue;
      }
      walk(p, out);
      continue;
    }
    if (p.includes(".test.") || p.includes(".test-") || p.endsWith("_tests.rs")) continue;
    if (p.endsWith(".rs") || p.endsWith(".ts") || p.endsWith(".tsx")) {
      out.push({ path: p, content: readFileSync(p, "utf8") });
    }
  }
}

describe("Q37 video URL single-owner guard", () => {
  it("allows no second video URL classifier across production Rust and TypeScript", () => {
    const files: SourceEntry[] = [];
    for (const root of ["src", "crates", "src-tauri/src"]) walk(root, files);
    expect(files.length).toBeGreaterThan(100);
    expect(checkVideoUrlOwnership(files)).toEqual([]);
  });

  it("fails on an injected URL match, renamed paste helper, second static split, VideoMacro src recheck, and raw VIDEO consumer", () => {
    expect(
      checkVideoUrlOwnership([
        { path: "src/editor/extra.ts", content: "export const hit = (u: string) => /youtu\\.be\\/[\\w-]+/.test(u);" },
      ]).length,
    ).toBeGreaterThan(0);

    expect(
      checkVideoUrlOwnership([
        {
          path: "src/pasteVideoHelper.ts",
          content: "export function myVideoPaste(u: string) { return /vimeo\\.com\\/\\d+/.test(u) ? `{{video ${u}}}` : null; }",
        },
      ]).length,
    ).toBeGreaterThan(0);

    expect(
      checkVideoUrlOwnership([
        {
          path: "crates/tine-graph-features/src/render.rs",
          content: 'fn alt(u: &str) -> Option<&str> { u.split("youtu.be/").nth(1) }',
        },
      ]).length,
    ).toBeGreaterThan(0);

    expect(
      checkVideoUrlOwnership([
        {
          path: "src/render/MediaMacros.tsx",
          content: 'const isVimeo = (src: string) => src.includes("player.vimeo.com");',
        },
      ]).length,
    ).toBeGreaterThan(0);

    expect(
      checkVideoUrlOwnership([
        {
          path: "src/shareShape.ts",
          content: 'import { VIDEO } from "./render/wasm/lsdoc_wasm_bytes"; export const x = VIDEO.insert;',
        },
      ]).length,
    ).toBeGreaterThan(0);
  });
});
