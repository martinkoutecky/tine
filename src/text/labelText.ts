import type { Inline, Url } from "./ast";
import { LABELS } from "../interface/wasm/lsdoc_wasm_bytes";
import { linkDestination } from "../names";

const STEPS: Partial<Record<string, readonly string[]>> = LABELS.fields;

/** Read a label from parsed inline nodes in O(nodes and text), `drawn` as the window shows it (full destinations,
 * hash-prefixed tags) or `bare` as names and tab summaries spell it. What each kind writes, in which order, is
 * `tine_text::render`'s answer, shared as `LABELS`: its mark, the field with its text, the URL read without one. */
export function labelText(inlines: readonly Inline[], spelling: "drawn" | "bare"): string {
  const { marks, full } = LABELS[spelling];
  let out = "";
  for (const node of inlines) {
    const steps = STEPS[node.k];
    if (!steps) continue;
    const fields = node as unknown as Record<string, string | Inline[] | undefined>;
    const part = fields[steps[1]], url = fields[steps[2]] as unknown as Url | undefined;
    if (marks) out += steps[0];
    if (part?.length) out += typeof part === "string" ? part : labelText(part, spelling);
    else if (url) out += full || url.type !== "complex" ? linkDestination(url, fields.full as string) : url.link ?? "";
  }
  return out;
}
