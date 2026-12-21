import type { Format, Inline } from "../text/ast";
import { isQueryMacroName, queryMacroExtents, type MacroExtent } from "../text";
import { utf8ByteToUtf16Offset } from "./spans";
import { utf8ByteLength } from "../text/utf16Cursor";
import { query_suffix_json } from "../interface/wasm/lsdoc_wasm.js";

export function hasQueryMacroCandidate(inlines: Inline[]): boolean {
  return inlines.some(inline => inline.k === "macro" && isQueryMacroName(inline.name) && !!inline.span);
}

/** Bind confirmed flows to one source. Index its query bytes on the first
 * spanned candidate and reparse only markup crossing a recovered end. */
export function queryItems(raw: string, format?: Format) {
  let index: Map<number, { extent: MacroExtent; end: number }> | undefined;
  return function reconcile(nodes: Inline[]): { inline: Inline; extent?: MacroExtent }[] {
    const out: { inline: Inline; extent?: MacroExtent }[] = [];
    let claimed = -1;
    for (let inline of nodes) {
      if (inline.span && inline.span[0] < claimed) {
        if (inline.span[1] <= claimed) continue;
        if (inline.k === "plain") {
          const map = inline.span_map ?? [[0, inline.span[0], utf8ByteLength(inline.text)]];
          const survivor = map.find(([, source, length]) => source + length > claimed);
          if (!survivor) continue;
          const cut = survivor[0] + Math.max(0, claimed - survivor[1]);
          inline = { ...inline, text: inline.text.slice(utf8ByteToUtf16Offset(inline.text, cut)),
            span: [claimed, inline.span[1]],
            span_map: map.flatMap(([text, source, length]) => {
              const skipped = Math.max(0, claimed - source);
              return skipped >= length ? [] : [[text + skipped - cut, source + skipped, length - skipped]];
            }),
          };
        } else {
          // Markup can open inside a truncated argument and close after the real
          // macro. Parse only the surviving bytes: that opener belongs to the
          // query, so retaining its AST wrapper would leak or restyle the suffix.
          const suffix = raw.slice(utf8ByteToUtf16Offset(raw, claimed),
            utf8ByteToUtf16Offset(raw, inline.span[1]));
          const parsed = JSON.parse(query_suffix_json(suffix, format === "org", claimed)) as { inline: Inline[] }[] | null;
          const tail: Inline[] = parsed?.[0].inline ?? [{ k: "plain", text: suffix, span: [claimed, claimed + utf8ByteLength(suffix)] }];
          out.push(...reconcile(tail));
          continue;
        }
      }
      const recovered = inline.k === "macro" && isQueryMacroName(inline.name) && inline.span
        ? (index ??= new Map(queryMacroExtents(raw, (extent, start, end) => [start, { extent, end }] as const)))
          .get(inline.span[0]) : undefined;
      if (recovered) claimed = recovered.end;
      out.push({ inline, extent: recovered?.extent });
    }
    return out;
  };
}
