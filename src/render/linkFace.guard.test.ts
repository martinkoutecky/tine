import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

const inline = readFileSync("src/render/inline.tsx", "utf8");

function bypassesFace(source: string) {
  const count = (pattern: RegExp) => source.match(pattern)?.length ?? 0;
  if (/export\s+(?:function|type|\{[^}]*?)\s*(?:slot|expansionSlot|linkFace|referenceBody|Face)\b/.test(source)) return true;
  if (/data-foreign-source|(?:closest|matches|querySelector\w*)\([^)]*(?:macro-blocks|block-ref|embed-block|macro-host|block-content|cm6-preview)/.test(source)) return true;
  if (count(/\bslot\s*\(/g) !== 3 || count(/\bFOREIGN_SOURCE_ATTR\b/g) !== 2) return true;
  if (!source.includes("spanMode && !macroExpansion ? s.span : undefined")
    || !source.includes("span: hostSpan(s, spanMode, macroExpansion)")
    || !source.includes("full: s.full, metadata: s.metadata, span: spanMode ? s.span : undefined")) return true;
  if (count(/\binlineLabel\s*\(/g) !== 2 || count(/\bflat\s*\(/g) !== 4
    || count(/\balt\s*\(/g) !== 2 || !source.includes("alt: source ? alt()") || !source.includes("const alt = () =>")) return true;
  if (count(/\brich\s*\(\s*face\.label/g) !== 1 || !source.includes("alias={alias}")) return true;
  return source.split(/^(?:export )?function /m).some(body => {
    if (!body.startsWith("linkFace(") && /\.type\s*===?\s*["'](?:block_ref|page_ref)["']/.test(body)) return true;
    if (!body.startsWith("drawFace(") && /<BlockRefView\b|<PdfAssetLink\b/.test(body)) return true;
    return !body.startsWith("referenceBody(") && /\bleadingMarker\s*\(|\b(?:alias|label)\s*[!=]==?\s*undefined/.test(body);
  });
}

it("keeps link selection and the two private foreign bindings together", () => {
  expect(bypassesFace(inline)).toBe(false);
  for (const [before, after] of [
    ["alias={alias}", "alias={rich(face.label)}"],
    ["const alt = () =>", "const alt ="],
    ["source ? alt()", "source ? alt"],
    ["referenceBody(flat())", "referenceBody(flat() ?? flat())"],
    ["function expansionSlot", "export function expansionSlot"],
    ["span: hostSpan(s, spanMode, macroExpansion)", "span: s.span"],
    ["span: spanMode ? s.span", "span: !macroExpansion && spanMode ? s.span"],
  ]) expect(bypassesFace(inline.replace(before, after)), after).toBe(true);
  for (const copy of [
    'function other(link) { if (link.url.type === "block_ref") return <BlockRefView /> }',
    "function marker(label) { return label === undefined ? leadingMarker(raw, fmt) : null }",
    'el.setAttribute(FOREIGN_SOURCE_ATTR, "block-ref")',
    '<div data-foreign-source="macro" />',
    'node.closest(".block-content")',
    'node.querySelector(".cm6-preview .macro-blocks")',
    'export { slot as bind }',
  ]) expect(bypassesFace(inline + "\n" + copy), copy).toBe(true);
});
