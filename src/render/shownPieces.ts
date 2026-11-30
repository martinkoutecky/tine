// The pieces of a block's shown text with their final class as the window draws
// them: each piece's shown range, its source range in `raw` (UTF-16) and whether
// the window draws those source bytes unchanged (`copy`). The window's decisions
// are its own exported functions (media links, property rows, sanitized HTML).
import type { ShownText } from "./shownText";
import { bareLinkDrawsMedia, isOgOrgPageRefImageTarget } from "./inline";
import { visiblePropertyRows } from "./PropertyRows";
import { renderedProperties } from "./facets";
import { propertyKeyNorm } from "./block";
import { rawHtmlPresentation } from "./htmlSanitize";

export interface ShownPiece { kind: string; cls: "copy" | "drawn" | "undrawn"; shown: [number, number]; source: [number, number]; text: string }

/** The pieces as drawn for `blockId`; O(pieces) plus one sanitizer pass per HTML fragment. */
export function shownPieces(s: ShownText, blockId?: string): ShownPiece[] {
  const { pieces, html, links } = s.native;
  const entries = renderedProperties(s.raw, s.format);
  const drawnRows = new Set(visiblePropertyRows(entries, blockId, s.format).map(([k]) => k));
  const lastRow = new Map(entries.map(([k], i) => [propertyKeyNorm(k), i]));
  const htmlCopy = html.map((h, i) => {
    const box = document.createElement("div");
    box.innerHTML = rawHtmlPresentation(h, true).html;
    return box.textContent === pieces.filter((p) => p.h === i && p.c === "literal").map((p) => p.t).join("");
  });
  const out: ShownPiece[] = [];
  pieces.forEach((p, i) => {
    const start = s.at[i];
    if (start === null) return;
    const text = s.texts[i];
    let source = p.s;
    let copy = p.c === "literal" && !s.glyphs;
    // A filled timestamp or URL is copy where its text occurs once in its source.
    if (p.g && p.c !== "undrawn" && !s.glyphs && (p.g.k === "timestamp" || p.g.k === "link" && p.g.url.type !== "block_ref")) {
      const k = s.raw.slice(p.s[0], p.s[1]).indexOf(text);
      copy = text !== "" && k >= 0 && s.raw.slice(p.s[0] + k + 1, p.s[1]).indexOf(text) < 0;
      if (copy) source = [p.s[0] + k, p.s[0] + k + text.length];
    }
    const link = p.m === null ? undefined : links[p.m];
    if (link && (link.url.type === "page_ref" && s.format === "org" && isOgOrgPageRefImageTarget(link.url.v) || bareLinkDrawsMedia(link))) copy = false;
    const key = p.row && propertyKeyNorm(entries[p.row[1]]?.[0] ?? "");
    if (p.row && !(p.row[0] === 0 && lastRow.get(key!) === p.row[1] && drawnRows.has(key!))) copy = false;
    if (p.h !== null && !htmlCopy[p.h]) copy = false;
    const end = Math.min(start + text.length, s.text.length);
    out.push({ kind: p.k, cls: p.c === "undrawn" ? "undrawn" : copy ? "copy" : "drawn", shown: [Math.min(start, end), end], source, text });
  });
  return out;
}
