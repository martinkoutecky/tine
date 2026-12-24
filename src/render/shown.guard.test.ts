import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";
import type { BlockKind, InlineKind } from "../text/ast";

// Adding an AST arm requires deciding which of its fields preview visits.
it("accounts for every preview container and leaf", () => {
  const blocks = {
    paragraph: "inline", heading: "inline", bullet: "inline", footnote_def: "inline",
    quote: "children", custom: "children", list: "items", table: "cells",
    src: null, raw_html: null, displayed_math: null, drawer: null, directive: null,
    comment: null, export: null, comment_block: null, example: null, latex_env: null, properties: null, hr: null, hiccup: null,
  } satisfies Record<BlockKind, string | null>;
  const inlines = {
    emphasis: "children", subscript: "children", superscript: "children", tag: "children", link: "label",
    plain: null, code: null, verbatim: null, break: null, hardbreak: null, nested_link: null, target: null,
    macro: null, latex: null, timestamp: null, fnref: null, inline_html: null, email: null, entity: null, hiccup: null,
  } satisfies Record<InlineKind, string | null>;
  const ast = readFileSync("src/text/ast.ts", "utf8");
  for (const [key, arms] of [["kind", blocks], ["k", inlines]] as const) {
    expect([...ast.matchAll(new RegExp("^  " + key + ': "(\\w+)";', "gm"))].map(m => m[1]).sort())
      .toEqual(Object.keys(arms).sort());
  }
});

function copiesPreview(source: string, file: string) {
  if (file !== "text/typography.ts" && /<-->/.test(source) && /<->/.test(source) && /-->/.test(source)) return true;
  if (file !== "render/previewItems.ts") {
    if (/\\\[!|calloutParts/.test(source) && /findIndex\([^)]*["']break["']/.test(source)) return true;
    if (file.startsWith("editor/") && (/\btypographicSegments\b/.test(source)
      || /\bparseBlock\b/.test(source) && /revealFrom|Object\.values\(|\.span_start/.test(source))) return true;
  }
  return source.split(/^(?:export )?function /m).some(body =>
    /Math\.max\(/.test(body) && /Math\.min\(/.test(body) && /\.push\(\[/.test(body)
    && /utf8ByteLength|typographicSegments/.test(body) && !body.startsWith("glyphCopyAttrs("));
}

function unsafeDraw(source: string) {
  const draw = source.split("function renderPlain(")[1]?.split("// A passage")[0] ?? source;
  return /\btypographicSegments\s*\(/.test(draw.replace(/span && glyphCopyAttrs\([^\n]+, typographicSegments\(sourceText\)\)/, ""))
    || /\bglyphsShown\(\)/.test(draw.split("if (glyphs === sourceText) return")[0]);
}

it("rejects copied glyph, callout and preview decisions even under renamed imports", () => {
  for (const copy of [
    'const other = /<-->|<->|-->/g',
    'import { calloutParts as parts } from "./previewItems"; parts(b); xs.findIndex(x => x.k === "break")',
    'import { parseBlock as parse } from "../text/parse"; Object.values(parse(raw)).forEach(visit)',
    'import { typographicSegments as runs } from "./typography"; runs(raw)',
    'import { utf8ByteLength as bytes } from "./spans"; out.push([Math.max(t,u),s,Math.min(v,t+n)])',
  ]) expect(copiesPreview(copy, "editor/other.ts")).toBe(true);
  const plain = readFileSync("src/render/plainText.tsx", "utf8");
  expect(unsafeDraw(plain)).toBe(false);
  expect(unsafeDraw(plain.replace("span &&", ""))).toBe(true);
  expect(unsafeDraw(plain.replace("const glyphs =", "const hits = typographicSegments(sourceText); const glyphs ="))).toBe(true);
  expect(unsafeDraw(plain.replace("const draw =", "const use = glyphsShown(); const draw ="))).toBe(true);
  const zero = (s: string) => /if \(!hits\.length\) return plainSpanAttrs\(span, inner\)/.test(s);
  const spans = readFileSync("src/render/spans.ts", "utf8");
  expect(zero(spans)).toBe(true);
  expect(zero(spans.replace("span, inner)", "span, [[0, 0, text.length]])"))).toBe(false);
});

function copiesCardBinding(source: string, path: string) {
  if (path === "render/body.tsx") {
    const block = source.slice(source.indexOf("function CodeBlock("), source.indexOf("function CalcBlock("));
    if (!/class="code-text" ref=\{text => \{\s*bindCard\(text\)/.test(block)) return true;
    source = source.replace("import { bindCard,", "").replace("bindCard(text)", "");
  }
  if (path === "render/shown.ts") {
    const owner = source.slice(source.indexOf("function shownCard("), source.indexOf("export type SpanDomData"));
    const walk = owner.match(/let current = root\.firstElementChild;\s*while \(current && current !== card\) \{[\s\S]*?\n  \}/)?.[0];
    if (!walk || /querySelector|createTreeWalker|for\s*\(/.test(walk)) return true;
    if (source.match(/\bslots\.set\s*\(/g)?.length !== 1) return true;
    source = source.replace(walk, "").replace("function bindCard(", "");
  }
  if (/\bbindCard\b|\.code-text\b|(?:getElementsByClassName|querySelector)(?:<[^>]+>)?\([^)]*code-text/.test(source)) return true;
  if (/querySelector[^)]*hljs[^)]*\)\??\.textContent\??\.length/.test(source)) return true;
  if (/renderedSelection\.ts$/.test(path) && /\b(?:codeFences|codeBodyProjection|codeBodyEnd|openEnd|closeStart)\b/.test(source)) return true;
  if (path === "pdf/print.ts") source = source.replace('parsed.querySelectorAll<HTMLElement>("pre.code-block > code")', "");
  return source.split(/^(?:export )?(?:function|class|const) /m).some(body =>
    /code-block/.test(body) && /\.children\b|firstElementChild|(?:next|previous)(?:Element)?Sibling|createTreeWalker|querySelectorAll/.test(body));
}

it("rejects a second card walk, body lookup or ref registration", () => {
  for (const copy of [
    'function renamed(root) { for (let c = root.firstElementChild; c; c = c.nextElementSibling) if (c.classList.contains("code-block")) n++ }',
    'root.querySelectorAll("pre.code-block").length',
    'Array.from(root.children).filter(el => el.matches("pre.code-block")).length',
    'card.querySelector("code.hljs").textContent.length',
    'card.querySelector<HTMLElement>("[class~=code-text]")',
    'const w = document.createTreeWalker(host); if (w.nextNode().matches("pre.code-block")) n++',
    'text.querySelector(".code-text").textContent.length',
    'import { bindCard as register } from "./shown"',
    'import { codeFences as solve } from "../text"',
  ]) expect(copiesCardBinding(copy, "render/renderedSelection.ts")).toBe(true);
  const owner = readFileSync("src/render/shown.ts", "utf8");
  expect(copiesCardBinding(owner + "\nfunction copy() { slots.set(other, {...slots.get(card)!, root}) }", "render/shown.ts")).toBe(true);
});

function copiesFindProjection(source: string) {
  return source.split(/^(?:export )?(?:async )?(?:function|class|const) /m).some(body => {
    const walk = /\b(?:createTreeWalker|nextNode|childNodes|firstChild|nextSibling)\b/.test(body);
    const reads = /\b(?:SHOW_TEXT|TEXT_NODE|textContent|nodeValue|data-inpage-find-text)\b|\.data\b/.test(body);
    const slots = /\{[^{}]*\bnode\b[^{}]*\bstart\b[^{}]*\bend\b[^{}]*\}/.test(body);
    return (walk && reads) || (slots && /\.length\b/.test(body))
      || (/\.(?:find|findIndex)\s*\(|for\s*\([^)]*(?:\bof\b|=\s*0\b)/.test(body)
        && /\.end\b/.test(body) && /setStart|setEnd|return\s+[^;\n]*\.node\b/.test(body));
  });
}

it("rejects duplicated Find emission and endpoint searches", () => {
  for (const copy of [
    "const w = doc.createTreeWalker(host, NodeFilter.SHOW_TEXT)",
    "const {createTreeWalker: walk} = doc; for (let n = walk(r).nextNode(); n; n = w.nextNode()) s += n.data",
    "function other(n) { if (n.nodeType === 3) return n.nodeValue; n.childNodes.forEach(other) }",
    "out.push({node: leaf, start: s.length, end: s.length + n})",
    "for (const h of hits) range.setStart(rows.find(x => x.end > h.start).node, 0)",
    "for (let i = 0; i < a.length; i++) if (p < a[i].end) return a[i].node",
  ]) expect(copiesFindProjection(copy)).toBe(true);
  for (const file of ["inpageFind.ts", "inpageReplace.ts", "render/renderedText.ts", "references/view/InPageFind.tsx"]) {
    expect(copiesFindProjection(readFileSync("src/" + file, "utf8")), file).toBe(false);
  }
});

function bypassesBinding(source: string, path = "") {
  const reader = /^(?:render\/renderedSelection|render\/renderedSelectionActions|comments\/view\/resolvedCommentAnchor|sheet\/interactions)\.ts$/.test(path);
  const conversion = /\b(?:rawOffsetToVisibleOffset|visibleOffsetToRawByte|editorOffsetOfRaw|rawByteOfEditor)\b/.test(source);
  if (reader && (conversion || /\b(?:ShownText|utf8ByteToUtf16Offset|TextDecoder)\b/.test(source))) return true;
  if (conversion && /\b(?:startContainer|closestSpanElement|spanDataFromElement|ShownText)\b|\bdata-so\b/.test(source)) return true;
  if (/querySelectorAll\s*\([^)]*\[data-so\]/.test(source)) return true;
  if (path !== "render/spans.ts" && /\bmountedEditor\b/.test(source)) return true;
  if (/\bPlainRuns\b/.test(source)) return true;
  return source.split(/^(?:export )?(?:function|class|const) /m).some(body => {
    const triples = /for\s*\(\s*(?:let|const)\s*\[\s*\w+\s*,\s*\w+\s*,\s*\w+\s*\]\s+of/.test(body);
    const lookup = triples && /(?:return|=)\s*\w+\s*\+\s*\(\s*\w+\s*-\s*\w+\s*\)/.test(body);
    const ownership = /parentElement/.test(body) && /data-so|hasForeignSourceWithin/.test(body)
      && /\.span\s*\[|\.kind\s*===?\s*["']plain/.test(body);
    return lookup || ownership;
  });
}

it("detects copied segment and ownership decisions and aliased cursor imports", () => {
  expect(bypassesBinding("for (const [a,b,n] of parts) if (x < a+n) return b + (x-a)")).toBe(true);
  expect(bypassesBinding('for (let p = e.parentElement; p; p = p.parentElement) if (p.hasAttribute("data-so") && d.span[0] < low) return null')).toBe(true);
  expect(bypassesBinding('import { PlainRuns as Alias } from "./shown"')).toBe(true);
});

it("rejects a second mounted projection while allowing unrelated text conversions", () => {
  const editor = "render/renderedSelectionActions.ts";
  const alias = 'import { rawOffsetToVisibleOffset as visible } from "../text";';
  expect(bypassesBinding(alias + 'function renamed(r) { return visible(raw, find(r.startContainer), hide) }')).toBe(true);
  expect(bypassesBinding('for (const x of node.querySelectorAll("[data-so]")) visit(x)')).toBe(true);
  expect(bypassesBinding('import { mountedEditor as other } from "./shown"')).toBe(true);
  expect(bypassesBinding(alias + 'visible(raw, n, hide)', editor)).toBe(true);
  expect(bypassesBinding('import { visibleOffsetToRawByte as byte } from "../text"', "sheet/interactions.ts")).toBe(true);
  expect(bypassesBinding(alias + 'visible(raw, n, hide)')).toBe(false);
  expect(bypassesBinding('return { "data-so": String(span[0]) }')).toBe(false);
});

it("keeps the logical text walk and plain segment decisions in shown.ts", () => {
  const others = readdirSync("src", { recursive: true, encoding: "utf8" }).filter(path => {
    if (!/\.tsx?$/.test(path) || /\.test\.|_bytes\.ts$/.test(path)) return false;
    const file = path.replaceAll("\\", "/");
    const source = readFileSync(`src/${path}`, "utf8");
    if (copiesCardBinding(source, file) || copiesPreview(source, file)) return true;
    if (file === "render/shown.ts") return false;
    if (bypassesBinding(source, path.replaceAll("\\\\", "/"))) return true;
    return /\b(?:childNodes|firstChild|createTreeWalker)\b/.test(source)
      && /\b(?:TEXT_NODE|textContent|nodeValue)\b/.test(source)
      && /(?:===?|case)\s*["']br["']/i.test(source) && /["']img["']/i.test(source)
      && /["']alt["']|\.alt\b/.test(source);
  });
  expect(others).toEqual([]);
});

it("asks the browser which character a press names in one place", () => {
  const askers = readdirSync("src", { recursive: true, encoding: "utf8" })
    .filter(path => /\.tsx?$/.test(path) && !/\.test\./.test(path) && /\bcaret(?:RangeFrom|PositionFrom)Point\b/.test(readFileSync(`src/${path}`, "utf8")))
    .map(path => path.replaceAll("\\", "/"));
  expect(askers).toEqual(["render/renderedSelection.ts"]);
});
