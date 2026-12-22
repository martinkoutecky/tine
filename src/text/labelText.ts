import type { Inline } from "./ast";
import { LABELS } from "../interface/wasm/lsdoc_wasm_bytes";
import { linkDestination } from "../names";

const FIELDS: Partial<Record<string, string>> = LABELS.fields;

/** Read a label from parsed inline nodes in O(nodes and text), `drawn` as the window shows it (full destinations,
 * hash-prefixed tags) or `bare` as names and tab summaries spell it. Which field holds a kind's text, and what each
 * spelling writes, is `tine_text::render`'s answer, shared as `LABELS`. */
export function labelText(inlines: readonly Inline[], spelling: "drawn" | "bare"): string {
  const { tag, full } = LABELS[spelling];
  let out = "";
  for (const node of inlines) {
    if (node.k === "tag") out += tag;
    const part = (node as unknown as Record<string, string | Inline[] | undefined>)[FIELDS[node.k] ?? ""];
    if (typeof part === "string") out += part;
    else if (part?.length) out += labelText(part, spelling);
    else if (node.k === "link") out += full || node.url.type !== "complex" ? linkDestination(node.url, node.full) : node.url.link ?? "";
  }
  return out;
}
