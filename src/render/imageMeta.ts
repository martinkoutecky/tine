// Logseq image braces use EDN delimiters and also accept bare CSS lengths
// and repeated keys. The shared reader supplies the ordered entries.
import { readImageMeta, type EdnItem } from "./edn";

const SIZE = /^(?:\d+%?|\d+px)$/;

function sizeOf(item: EdnItem): string | undefined {
  if (item.kind !== "string" && item.kind !== "atom") return undefined;
  // The reader already accepted this string, so unquoting cannot refuse.
  const value = item.kind === "string" ? item.string : item.text;
  if (!SIZE.test(value)) return undefined;
  return /^\d+$/.test(value) ? `${value}px` : value;
}

/** Width/height CSS lengths of an image metadata brace; a bare number is px.
 * An unreadable brace yields no size. O(brace bytes) with one WASM read. */
export function parseImageMetaBrace(brace: string | undefined): { width?: string; height?: string } {
  if (!brace) return {};
  const form = readImageMeta(brace);
  if (!form || form.kind !== "map") return {};
  const out: { width?: string; height?: string } = {};
  for (let i = 0; i + 1 < form.items.length; i += 2) {
    const key = form.items[i].text;
    if ((key !== ":width" && key !== ":height") || out[key.slice(1) as "width" | "height"] !== undefined) continue;
    const size = sizeOf(form.items[i + 1]);
    if (size !== undefined) out[key.slice(1) as "width" | "height"] = size;
  }
  return out;
}
