// What a block shows as text (tine-render's `shown`), filled the way the window
// fills it. Find and rendered Copy read `text`; Replace reads the pieces through
// shownPieces.ts, which adds the window's own drawing decisions. This module stays
// free of the renderer's components so Copy and Find do not load them.
import { shown_text_json } from "./wasm/lsdoc_wasm.js";
import type { Format, Inline, LinkInline } from "./ast";
import { typographic } from "./typography";
import { latexInlineText, resolvedBlockRefText, resolvedMacroText, timestampText, type RenderedTextOptions } from "./renderedText";
import { urlDest } from "./urlDest";

type NativePiece = { k: string; c: "literal" | "drawn" | "undrawn"; s: [number, number]; t: string | null; g: Inline | null; nl: string; run: number; row: [number, number] | null; h: number | null; m: number | null };
type Native = { blocks: [boolean, number, number][]; pieces: NativePiece[]; html: string[]; links: LinkInline[] };

function fill(g: Inline, o: RenderedTextOptions): string {
  switch (g.k) {
    case "link": return g.url.type === "block_ref" ? resolvedBlockRefText(g.url.v, o) : urlDest(g.url);
    case "macro": return resolvedMacroText(g.name, g.args, o);
    case "latex": return latexInlineText(g, o);
    case "timestamp": return timestampText(g).text;
    default: return "";
  }
}

let calls = 0;
export const shownTextCallCountForTests = (): number => calls;
export const resetShownTextCallCountForTests = (): void => { calls = 0; };

export class ShownText {
  /** `texts[i]` is piece i's filled text; `at[i]` its start in `text`, null when its block draws nothing. */
  private constructor(readonly raw: string, readonly format: Format, readonly glyphs: boolean, readonly native: Native, readonly texts: string[], readonly at: (number | null)[], readonly text: string) {}

  /** One native read; O(block bytes) plus the fills. */
  static read(raw: string, format: Format, o: RenderedTextOptions): ShownText {
    calls++;
    const native: Native = JSON.parse(shown_text_json(raw, format === "org", o.stripLinks, o.removeTags, o.removeProperties));
    const ps = native.pieces;
    const texts = ps.map((p) => (p.g ? fill(p.g, o).replaceAll("\n", `\n${p.nl}`) : p.t ?? ""));
    // Glyphs apply per plain node, as the window draws them; never to property rows.
    for (let i = 0, j = 1; o.typographicGlyphs && i < ps.length; i = j, j = i + 1) {
      while (ps[i].run && j < ps.length && ps[j].run === ps[i].run) j++;
      if (ps[i].run) texts.splice(i, j - i, typographic(texts.slice(i, j).join("")), ...Array<string>(j - i - 1).fill(""));
    }
    const at: (number | null)[] = ps.map(() => null);
    let text = "";
    let kept = 0;
    for (const [flow, a, b] of native.blocks) {
      // A whitespace-only paragraph or header draws nothing, not a blank line.
      if (flow && texts.slice(a, b).join("").trim() === "") continue;
      if (kept++) text += "\n";
      for (let i = a; i < b; i++) { at[i] = text.length; text += texts[i]; }
    }
    for (let nl = text.lastIndexOf("\n"); nl >= 0 && text.slice(nl + 1).trim() === ""; nl = text.lastIndexOf("\n")) text = text.slice(0, nl);
    return new ShownText(raw, format, o.typographicGlyphs, native, texts, at, text);
  }
}

export function shownText(raw: string, format: Format, o: RenderedTextOptions): ShownText {
  return ShownText.read(raw, format, o);
}
